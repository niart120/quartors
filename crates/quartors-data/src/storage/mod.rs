//! Dataset storage types and shared format invariants.

mod batch;
mod reader;
mod writer;

use std::{
    error::Error,
    fmt,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};

use quartors_core::{ACTION_ENCODING_VERSION, STATE_ENCODING_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::format_v1::{DATASET_FORMAT_VERSION, FormatError};

pub use batch::{BatchIter, SampleBatch};
pub use reader::Dataset;
pub use writer::DatasetWriter;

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
