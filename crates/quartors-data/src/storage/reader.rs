//! Completed dataset opening, reading, and validation.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    TrainingSample,
    format_v1::{HEADER_SIZE, RECORD_SIZE, decode_header, decode_record},
};

use super::{
    BatchIter, DatasetError, INCOMPLETE_NAME, MANIFEST_NAME, Manifest, SampleBatch, io_error,
    map_format_error, sha256_hex, validate_manifest_versions, validate_shard_path,
};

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
