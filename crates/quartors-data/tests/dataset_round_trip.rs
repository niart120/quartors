use std::{fs, path::PathBuf, process};

use quartors_core::{ACTION_SIZE, Action, Outcome, Piece, Player, Position, State};
use quartors_data::{Dataset, DatasetError, DatasetWriter, TrainingSample};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "quartors-data-{name}-{}-{:?}",
        process::id(),
        std::thread::current().id()
    ))
}

fn sample(index: u64) -> TrainingSample {
    let selected = Piece::try_from((index % 16) as u8).unwrap();
    let state = State::initial(Player::P0)
        .apply(Action::give_only(selected))
        .unwrap();
    let give_piece = Piece::try_from(((index + 1) % 16) as u8).unwrap();
    let position = Position::try_from((index % 16) as u8).unwrap();
    let mut visits = [0; ACTION_SIZE];
    visits[Action::place_and_give(position, give_piece).index()] = index as u32 + 1;
    TrainingSample::new(state, visits, index, 100 + index, Outcome::P0Win).unwrap()
}

fn round_trip(sample_count: u64, shard_samples: usize) {
    let path = temp_path(&format!("round-trip-{sample_count}-{shard_samples}"));
    let expected: Vec<_> = (0..sample_count).map(sample).collect();

    let mut writer =
        DatasetWriter::create(&path, shard_samples, serde_json::json!({"run": 7})).unwrap();
    for item in &expected {
        writer.append(item.clone()).unwrap();
    }
    writer.close().unwrap();

    let dataset = Dataset::open(&path).unwrap();
    assert_eq!(dataset.len(), expected.len());
    assert_eq!(dataset.metadata(), &serde_json::json!({"run": 7}));
    let actual: Vec<_> = dataset
        .iter_batches(2)
        .unwrap()
        .flat_map(|batch| batch.unwrap().into_samples())
        .collect();
    assert_eq!(actual, expected);

    fs::remove_dir_all(path).unwrap();
}

#[test]
fn writer_reader_round_trip_one_and_shard_boundaries() {
    round_trip(1, 2);
    round_trip(2, 2);
    round_trip(3, 2);
    round_trip(7, 2);
}

#[test]
fn dataset_is_incomplete_until_close() {
    let path = temp_path("incomplete");
    let mut writer = DatasetWriter::create(&path, 2, serde_json::Value::Null).unwrap();
    writer.append(sample(0)).unwrap();

    assert!(matches!(
        Dataset::open(&path),
        Err(DatasetError::Incomplete(_))
    ));

    drop(writer);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn writer_rejects_existing_path_and_empty_close() {
    let existing = temp_path("existing");
    fs::create_dir(&existing).unwrap();
    assert!(matches!(
        DatasetWriter::create(&existing, 2, serde_json::Value::Null),
        Err(DatasetError::AlreadyExists(_))
    ));
    fs::remove_dir(existing).unwrap();

    let empty = temp_path("empty");
    let writer = DatasetWriter::create(&empty, 2, serde_json::Value::Null).unwrap();
    assert!(matches!(writer.close(), Err(DatasetError::EmptyDataset)));
    fs::remove_dir_all(empty).unwrap();

    let invalid_metadata = temp_path("invalid-metadata");
    assert!(matches!(
        DatasetWriter::create(
            &invalid_metadata,
            2,
            serde_json::json!(["not", "a", "mapping"])
        ),
        Err(DatasetError::InvalidMetadata)
    ));
    assert!(!invalid_metadata.exists());
}
