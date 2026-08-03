use std::{
    collections::HashSet,
    error::Error,
    fmt,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use quartors_core::{ACTION_ENCODING_VERSION, STATE_ENCODING_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    TrainingSample,
    format_v1::{
        DATASET_FORMAT_VERSION, FormatError, HEADER_SIZE, RECORD_SIZE, decode_header,
        decode_record, encode_header, encode_record,
    },
};

const MANIFEST_NAME: &str = "manifest.json";
const INCOMPLETE_NAME: &str = ".incomplete";

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    dataset_format_version: u16,
    engine_version: String,
    action_encoding_version: u16,
    observation_version: u16,
    state_encoding_version: u16,
    complete: bool,
    sample_count: u64,
    game_count: u64,
    metadata: Value,
    shards: Vec<ShardManifest>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ShardManifest {
    path: String,
    sample_count: u64,
    sha256: String,
}

/// A dataset operation failed without returning partial logical data.
#[derive(Debug)]
#[non_exhaustive]
pub enum DatasetError {
    /// The target path already exists and is never overwritten.
    AlreadyExists(PathBuf),
    /// A dataset has not been finalized successfully.
    Incomplete(PathBuf),
    /// Format or encoding versions are unsupported.
    VersionMismatch(String),
    /// Bytes or manifest fields violate the declared format.
    Corrupt(String),
    /// A completed dataset must contain at least one sample.
    EmptyDataset,
    /// Shards must contain a positive configured number of samples.
    InvalidShardSamples(usize),
    /// Batch size must be positive.
    InvalidBatchSize(usize),
    /// Metadata must be a JSON object, matching the public mapping contract.
    InvalidMetadata,
    /// A filesystem operation failed.
    Io {
        operation: &'static str,
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for DatasetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists(path) => {
                write!(formatter, "dataset path already exists: {}", path.display())
            }
            Self::Incomplete(path) => {
                write!(formatter, "dataset is incomplete: {}", path.display())
            }
            Self::VersionMismatch(message) => formatter.write_str(message),
            Self::Corrupt(message) => write!(formatter, "corrupt dataset: {message}"),
            Self::EmptyDataset => formatter.write_str("a completed dataset cannot be empty"),
            Self::InvalidShardSamples(value) => {
                write!(formatter, "shard_samples must be positive, got {value}")
            }
            Self::InvalidBatchSize(value) => {
                write!(formatter, "batch_size must be positive, got {value}")
            }
            Self::InvalidMetadata => formatter.write_str("metadata must be a JSON object"),
            Self::Io {
                operation,
                path,
                source,
            } => write!(
                formatter,
                "failed to {operation} {}: {source}",
                path.display()
            ),
        }
    }
}

impl Error for DatasetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// An immutable contiguous group of logical training samples.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleBatch {
    samples: Vec<TrainingSample>,
}

impl SampleBatch {
    fn new(samples: Vec<TrainingSample>) -> Self {
        Self { samples }
    }

    /// Construct a batch from already validated immutable samples.
    #[must_use]
    pub fn from_samples(samples: Vec<TrainingSample>) -> Self {
        Self::new(samples)
    }

    /// Return the number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Return whether this batch is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Borrow samples in saved order.
    #[must_use]
    pub fn samples(&self) -> &[TrainingSample] {
        &self.samples
    }

    /// Consume the batch and return samples in saved order.
    #[must_use]
    pub fn into_samples(self) -> Vec<TrainingSample> {
        self.samples
    }
}

/// Builder for one new directory dataset.
pub struct DatasetWriter {
    root: PathBuf,
    shard_samples: usize,
    metadata: Value,
    pending: Vec<TrainingSample>,
    shards: Vec<ShardManifest>,
    sample_count: u64,
    game_ids: HashSet<u64>,
}

impl DatasetWriter {
    /// Create a new incomplete dataset directory without overwriting any path.
    pub fn create(
        path: impl AsRef<Path>,
        shard_samples: usize,
        metadata: Value,
    ) -> Result<Self, DatasetError> {
        if shard_samples == 0 {
            return Err(DatasetError::InvalidShardSamples(shard_samples));
        }
        let metadata = match metadata {
            Value::Null => Value::Object(serde_json::Map::new()),
            Value::Object(_) => metadata,
            _ => return Err(DatasetError::InvalidMetadata),
        };
        let root = path.as_ref().to_path_buf();
        match fs::create_dir(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(DatasetError::AlreadyExists(root));
            }
            Err(source) => return Err(io_error("create dataset directory", &root, source)),
        }
        let shards_path = root.join("shards");
        fs::create_dir(&shards_path)
            .map_err(|source| io_error("create shard directory", &shards_path, source))?;
        let marker = root.join(INCOMPLETE_NAME);
        write_synced(&marker, b"quartors dataset creation in progress\n")?;
        Ok(Self {
            root,
            shard_samples,
            metadata,
            pending: Vec::with_capacity(shard_samples),
            shards: Vec::new(),
            sample_count: 0,
            game_ids: HashSet::new(),
        })
    }

    /// Append one already validated logical sample.
    pub fn append(&mut self, sample: TrainingSample) -> Result<(), DatasetError> {
        sample
            .validate()
            .map_err(|error| DatasetError::Corrupt(error.to_string()))?;
        self.game_ids.insert(sample.game_id());
        self.pending.push(sample);
        self.sample_count += 1;
        if self.pending.len() == self.shard_samples {
            self.flush_shard()?;
        }
        Ok(())
    }

    /// Flush all shards and atomically publish the completed manifest.
    pub fn close(mut self) -> Result<(), DatasetError> {
        if self.sample_count == 0 {
            return Err(DatasetError::EmptyDataset);
        }
        self.flush_shard()?;
        let manifest = Manifest {
            dataset_format_version: DATASET_FORMAT_VERSION,
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            action_encoding_version: ACTION_ENCODING_VERSION,
            observation_version: quartors_core::OBSERVATION_VERSION,
            state_encoding_version: STATE_ENCODING_VERSION,
            complete: true,
            sample_count: self.sample_count,
            game_count: self.game_ids.len() as u64,
            metadata: std::mem::take(&mut self.metadata),
            shards: std::mem::take(&mut self.shards),
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|error| DatasetError::Corrupt(error.to_string()))?;
        let temporary = self.root.join("manifest.json.tmp");
        write_synced(&temporary, &manifest_bytes)?;
        let final_path = self.root.join(MANIFEST_NAME);
        fs::rename(&temporary, &final_path)
            .map_err(|source| io_error("finalize manifest", &final_path, source))?;
        let marker = self.root.join(INCOMPLETE_NAME);
        fs::remove_file(&marker)
            .map_err(|source| io_error("remove incomplete marker", &marker, source))?;
        Ok(())
    }

    fn flush_shard(&mut self) -> Result<(), DatasetError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let index = self.shards.len();
        let relative = format!("shards/{index:06}.qds");
        let final_path = self.root.join(Path::new(&relative));
        let temporary = final_path.with_extension("qds.tmp");
        let sample_count = self.pending.len() as u64;
        let mut bytes = Vec::with_capacity(HEADER_SIZE + self.pending.len() * RECORD_SIZE);
        bytes.extend_from_slice(&encode_header(sample_count));
        for sample in &self.pending {
            bytes.extend_from_slice(&encode_record(sample));
        }
        write_synced(&temporary, &bytes)?;
        fs::rename(&temporary, &final_path)
            .map_err(|source| io_error("finalize shard", &final_path, source))?;
        self.shards.push(ShardManifest {
            path: relative,
            sample_count,
            sha256: sha256_hex(&bytes),
        });
        self.pending.clear();
        Ok(())
    }
}

/// One completed versioned training dataset.
pub struct Dataset {
    root: PathBuf,
    manifest: Manifest,
}

impl Dataset {
    /// Open a completed dataset and validate its manifest and shard structure.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DatasetError> {
        let root = path.as_ref().to_path_buf();
        if root.join(INCOMPLETE_NAME).exists() {
            return Err(DatasetError::Incomplete(root));
        }
        let manifest_path = root.join(MANIFEST_NAME);
        let bytes = match fs::read(&manifest_path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound && root.exists() => {
                return Err(DatasetError::Incomplete(root));
            }
            Err(source) => return Err(io_error("read manifest", &manifest_path, source)),
        };
        let manifest: Manifest = serde_json::from_slice(&bytes)
            .map_err(|error| DatasetError::Corrupt(format!("invalid manifest JSON: {error}")))?;
        validate_manifest_versions(&manifest)?;
        if !manifest.complete {
            return Err(DatasetError::Incomplete(root));
        }
        if !manifest.metadata.is_object() {
            return Err(DatasetError::Corrupt(
                "manifest metadata is not a JSON object".to_owned(),
            ));
        }
        if manifest.sample_count == 0 {
            return Err(DatasetError::Corrupt(
                "completed manifest has zero samples".to_owned(),
            ));
        }
        let dataset = Self { root, manifest };
        dataset.validate(false)?;
        Ok(dataset)
    }

    /// Return the declared number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.manifest.sample_count as usize
    }

    /// Return whether this dataset is empty. Completed version 1 datasets are not empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.manifest.sample_count == 0
    }

    /// Return user metadata from the manifest.
    #[must_use]
    pub const fn metadata(&self) -> &Value {
        &self.manifest.metadata
    }

    /// Read logical samples in saved order and group them into batches.
    pub fn iter_batches(&self, batch_size: usize) -> Result<BatchIter, DatasetError> {
        if batch_size == 0 {
            return Err(DatasetError::InvalidBatchSize(batch_size));
        }
        let samples = self.read_all_samples()?;
        let batches = samples
            .chunks(batch_size)
            .map(|chunk| Ok(SampleBatch::new(chunk.to_vec())))
            .collect::<Vec<_>>()
            .into_iter();
        Ok(BatchIter { inner: batches })
    }

    /// Validate structure, and optionally checksums and semantic sample invariants.
    pub fn validate(&self, deep: bool) -> Result<(), DatasetError> {
        let mut total = 0_u64;
        let mut game_ids = deep.then(HashSet::new);
        for (index, shard) in self.manifest.shards.iter().enumerate() {
            validate_shard_path(index, &shard.path)?;
            let path = self.root.join(Path::new(&shard.path));
            let bytes = fs::read(&path).map_err(|source| io_error("read shard", &path, source))?;
            let expected_len = HEADER_SIZE
                .checked_add(
                    usize::try_from(shard.sample_count)
                        .map_err(|_| DatasetError::Corrupt("shard sample count overflows".into()))?
                        .checked_mul(RECORD_SIZE)
                        .ok_or_else(|| DatasetError::Corrupt("shard size overflows".into()))?,
                )
                .ok_or_else(|| DatasetError::Corrupt("shard size overflows".into()))?;
            if bytes.len() != expected_len {
                return Err(DatasetError::Corrupt(format!(
                    "{} has {} bytes; expected {expected_len}",
                    shard.path,
                    bytes.len()
                )));
            }
            let header_count = decode_header(&bytes[..HEADER_SIZE]).map_err(map_format_error)?;
            if header_count != shard.sample_count {
                return Err(DatasetError::Corrupt(format!(
                    "{} header count {header_count} differs from manifest count {}",
                    shard.path, shard.sample_count
                )));
            }
            if deep {
                if sha256_hex(&bytes) != shard.sha256 {
                    return Err(DatasetError::Corrupt(format!(
                        "{} checksum mismatch",
                        shard.path
                    )));
                }
                for record in bytes[HEADER_SIZE..].chunks_exact(RECORD_SIZE) {
                    let sample = decode_record(record).map_err(map_format_error)?;
                    sample
                        .validate()
                        .map_err(|error| DatasetError::Corrupt(error.to_string()))?;
                    if let Some(game_ids) = &mut game_ids {
                        game_ids.insert(sample.game_id());
                    }
                }
            }
            total = total
                .checked_add(shard.sample_count)
                .ok_or_else(|| DatasetError::Corrupt("dataset sample count overflows".into()))?;
        }
        if total != self.manifest.sample_count {
            return Err(DatasetError::Corrupt(format!(
                "manifest sample count {} differs from shard total {total}",
                self.manifest.sample_count
            )));
        }
        if let Some(game_ids) = game_ids {
            if game_ids.len() as u64 != self.manifest.game_count {
                return Err(DatasetError::Corrupt(format!(
                    "manifest game count {} differs from record total {}",
                    self.manifest.game_count,
                    game_ids.len()
                )));
            }
        }
        Ok(())
    }

    fn read_all_samples(&self) -> Result<Vec<TrainingSample>, DatasetError> {
        let mut samples = Vec::with_capacity(self.len());
        for shard in &self.manifest.shards {
            let path = self.root.join(Path::new(&shard.path));
            let mut file =
                File::open(&path).map_err(|source| io_error("open shard", &path, source))?;
            let mut header = [0_u8; HEADER_SIZE];
            file.read_exact(&mut header)
                .map_err(|source| io_error("read shard header", &path, source))?;
            let count = decode_header(&header).map_err(map_format_error)?;
            for _ in 0..count {
                let mut record = [0_u8; RECORD_SIZE];
                file.read_exact(&mut record)
                    .map_err(|source| io_error("read sample record", &path, source))?;
                let sample = decode_record(&record).map_err(map_format_error)?;
                sample
                    .validate()
                    .map_err(|error| DatasetError::Corrupt(error.to_string()))?;
                samples.push(sample);
            }
        }
        Ok(samples)
    }
}

/// Iterator over fallible logical sample batches.
pub struct BatchIter {
    inner: std::vec::IntoIter<Result<SampleBatch, DatasetError>>,
}

impl Iterator for BatchIter {
    type Item = Result<SampleBatch, DatasetError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl ExactSizeIterator for BatchIter {}
impl std::iter::FusedIterator for BatchIter {}

fn validate_manifest_versions(manifest: &Manifest) -> Result<(), DatasetError> {
    for (field, actual, expected) in [
        (
            "dataset format",
            manifest.dataset_format_version,
            DATASET_FORMAT_VERSION,
        ),
        (
            "action encoding",
            manifest.action_encoding_version,
            ACTION_ENCODING_VERSION,
        ),
        (
            "observation",
            manifest.observation_version,
            quartors_core::OBSERVATION_VERSION,
        ),
        (
            "state encoding",
            manifest.state_encoding_version,
            STATE_ENCODING_VERSION,
        ),
    ] {
        if actual != expected {
            return Err(DatasetError::VersionMismatch(format!(
                "unsupported {field} version {actual}; expected {expected}"
            )));
        }
    }
    Ok(())
}

fn validate_shard_path(index: usize, actual: &str) -> Result<(), DatasetError> {
    let expected = format!("shards/{index:06}.qds");
    if actual == expected {
        Ok(())
    } else {
        Err(DatasetError::Corrupt(format!(
            "unexpected shard path {actual:?}; expected {expected:?}"
        )))
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), DatasetError> {
    let mut file = File::create(path).map_err(|source| io_error("create file", path, source))?;
    file.write_all(bytes)
        .map_err(|source| io_error("write file", path, source))?;
    file.flush()
        .map_err(|source| io_error("flush file", path, source))?;
    file.sync_all()
        .map_err(|source| io_error("sync file", path, source))
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn map_format_error(error: FormatError) -> DatasetError {
    match error {
        FormatError::VersionMismatch { .. } => DatasetError::VersionMismatch(error.to_string()),
        _ => DatasetError::Corrupt(error.to_string()),
    }
}

fn io_error(operation: &'static str, path: &Path, source: io::Error) -> DatasetError {
    DatasetError::Io {
        operation,
        path: path.to_path_buf(),
        source,
    }
}
