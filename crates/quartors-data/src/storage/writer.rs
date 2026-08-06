//! Atomic dataset construction and publication.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use quartors_core::{ACTION_ENCODING_VERSION, STATE_ENCODING_VERSION};
use serde_json::Value;

use crate::{
    TrainingSample,
    format_v2::{DATASET_FORMAT_VERSION, HEADER_SIZE, RECORD_SIZE, encode_header, encode_record},
};

use super::{
    DatasetError, INCOMPLETE_NAME, MANIFEST_NAME, Manifest, ShardManifest, io_error, sha256_hex,
    write_synced,
};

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
