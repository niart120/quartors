use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use quartors_data::{Dataset, DatasetError};
use quartors_search::{MctsConfig, UniformEvaluator};
use quartors_selfplay::{SelfPlayConfig, SelfPlayDatasetError, selfplay_to_dataset};
use serde_json::json;

fn temporary_path(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-output");
    fs::create_dir_all(&root).unwrap();
    root.join(format!("selfplay-{name}-{}-{nonce}", std::process::id()))
}

fn config() -> SelfPlayConfig {
    SelfPlayConfig::new(3, 2, MctsConfig::new(2, 1.5, None).unwrap())
        .unwrap()
        .with_seed(17)
        .with_model_version(23)
}

#[test]
fn blocking_runner_writes_a_complete_deeply_valid_dataset() {
    let path = temporary_path("complete");
    let summary = selfplay_to_dataset(
        &path,
        config(),
        UniformEvaluator,
        17,
        json!({"model_version": 23}),
    )
    .unwrap();

    let dataset = Dataset::open(&path).unwrap();
    dataset.validate(true).unwrap();
    assert_eq!(dataset.len(), summary.samples_generated());
    assert_eq!(summary.games_completed(), 3);
    assert_eq!(dataset.metadata(), &json!({"model_version": 23}));
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn writer_creation_failure_does_not_publish_a_dataset() {
    let path = temporary_path("existing");
    fs::create_dir_all(&path).unwrap();

    let error = selfplay_to_dataset(&path, config(), UniformEvaluator, 17, json!({})).unwrap_err();
    assert!(matches!(
        error,
        SelfPlayDatasetError::Dataset(DatasetError::AlreadyExists(_))
    ));
    assert!(matches!(
        Dataset::open(&path),
        Err(DatasetError::Incomplete(_))
    ));
    fs::remove_dir_all(path).unwrap();
}
