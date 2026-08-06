use std::{
    fs,
    path::{Path, PathBuf},
    process,
};

use quartors_core::{ACTION_SIZE, Action, Outcome, Piece, Player, Position, State};
use quartors_data::{Dataset, DatasetError, DatasetWriter, TrainingSample};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "quartors-validation-{name}-{}-{:?}",
        process::id(),
        std::thread::current().id()
    ))
}

fn create_dataset(name: &str) -> PathBuf {
    let path = temp_path(name);
    let state = State::initial(Player::P0)
        .apply(Action::give_only(Piece::try_from(3).unwrap()))
        .unwrap()
        .apply(Action::place_and_give(
            Position::try_from(3).unwrap(),
            Piece::try_from(4).unwrap(),
        ))
        .unwrap();
    let mut visits = [0; ACTION_SIZE];
    visits[Action::place_and_give(Position::try_from(0).unwrap(), Piece::try_from(0).unwrap())
        .index()] = 5;
    let sample = TrainingSample::new(state, visits, 8, 13, Outcome::P1Win).unwrap();
    let mut writer = DatasetWriter::create(&path, 1, Value::Null).unwrap();
    writer.append(sample).unwrap();
    writer.close().unwrap();
    path
}

fn manifest(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path.join("manifest.json")).unwrap()).unwrap()
}

fn write_manifest(path: &Path, value: &Value) {
    fs::write(
        path.join("manifest.json"),
        serde_json::to_vec_pretty(value).unwrap(),
    )
    .unwrap();
}

#[test]
fn completed_manifest_with_incomplete_marker_is_rejected() {
    let path = create_dataset("marker");
    fs::write(path.join(".incomplete"), b"stale").unwrap();

    assert!(matches!(
        Dataset::open(&path),
        Err(DatasetError::Incomplete(_))
    ));

    fs::remove_dir_all(path).unwrap();
}

#[test]
fn deep_validation_detects_one_byte_checksum_corruption() {
    let path = create_dataset("checksum");
    let shard = path.join("shards/000000.qds");
    let mut bytes = fs::read(&shard).unwrap();
    bytes[32 + 24 + 4] ^= 1;
    fs::write(&shard, bytes).unwrap();

    let dataset = Dataset::open(&path).unwrap();
    assert!(matches!(
        dataset.validate(true),
        Err(DatasetError::Corrupt(_))
    ));

    fs::remove_dir_all(path).unwrap();
}

#[test]
fn opening_detects_truncated_shard_and_manifest_count_mismatch() {
    let truncated = create_dataset("truncated");
    let shard = truncated.join("shards/000000.qds");
    let mut bytes = fs::read(&shard).unwrap();
    bytes.pop();
    fs::write(&shard, bytes).unwrap();
    assert!(matches!(
        Dataset::open(&truncated),
        Err(DatasetError::Corrupt(_))
    ));
    fs::remove_dir_all(truncated).unwrap();

    let mismatch = create_dataset("count-mismatch");
    let mut value = manifest(&mismatch);
    value["sample_count"] = 2.into();
    write_manifest(&mismatch, &value);
    assert!(matches!(
        Dataset::open(&mismatch),
        Err(DatasetError::Corrupt(_))
    ));
    fs::remove_dir_all(mismatch).unwrap();
}

#[test]
fn deep_validation_detects_manifest_game_count_mismatch() {
    let path = create_dataset("game-count-mismatch");
    let mut value = manifest(&path);
    value["game_count"] = 2.into();
    write_manifest(&path, &value);

    let dataset = Dataset::open(&path).unwrap();
    assert!(matches!(
        dataset.validate(true),
        Err(DatasetError::Corrupt(_))
    ));

    fs::remove_dir_all(path).unwrap();
}

#[test]
fn opening_distinguishes_unknown_version_and_incomplete_manifest() {
    let unknown = create_dataset("unknown-version");
    let mut value = manifest(&unknown);
    value["dataset_format_version"] = 3.into();
    write_manifest(&unknown, &value);
    assert!(matches!(
        Dataset::open(&unknown),
        Err(DatasetError::VersionMismatch(_))
    ));
    fs::remove_dir_all(unknown).unwrap();

    let incomplete = create_dataset("incomplete-manifest");
    let mut value = manifest(&incomplete);
    value["complete"] = false.into();
    write_manifest(&incomplete, &value);
    assert!(matches!(
        Dataset::open(&incomplete),
        Err(DatasetError::Incomplete(_))
    ));
    fs::remove_dir_all(incomplete).unwrap();
}

#[test]
fn deep_validation_rejects_illegal_visits_even_with_matching_checksum() {
    let path = create_dataset("illegal-visits");
    let shard = path.join("shards/000000.qds");
    let mut bytes = fs::read(&shard).unwrap();
    let illegal_action =
        Action::place_and_give(Position::try_from(3).unwrap(), Piece::try_from(0).unwrap()).index();
    let offset = 32 + 24 + illegal_action * 4;
    bytes[offset..offset + 4].copy_from_slice(&1_u32.to_le_bytes());
    fs::write(&shard, &bytes).unwrap();

    let mut value = manifest(&path);
    value["shards"][0]["sha256"] = format!("{:x}", Sha256::digest(&bytes)).into();
    write_manifest(&path, &value);

    let dataset = Dataset::open(&path).unwrap();
    assert!(matches!(
        dataset.validate(true),
        Err(DatasetError::Corrupt(_))
    ));

    fs::remove_dir_all(path).unwrap();
}

#[test]
fn batch_read_rejects_decodable_terminal_sample_instead_of_exposing_it() {
    let path = create_dataset("terminal-sample");
    let terminal = State::initial(Player::P0)
        .apply(Action::give_only(Piece::try_from(0).unwrap()))
        .unwrap()
        .apply(Action::place_and_give(
            Position::try_from(0).unwrap(),
            Piece::try_from(3).unwrap(),
        ))
        .unwrap()
        .apply(Action::place_and_give(
            Position::try_from(1).unwrap(),
            Piece::try_from(5).unwrap(),
        ))
        .unwrap()
        .apply(Action::place_and_give(
            Position::try_from(2).unwrap(),
            Piece::try_from(6).unwrap(),
        ))
        .unwrap()
        .apply(Action::place_only(Position::try_from(3).unwrap()))
        .unwrap();
    assert!(terminal.is_terminal());

    let shard = path.join("shards/000000.qds");
    let mut bytes = fs::read(&shard).unwrap();
    bytes[32..56].copy_from_slice(&terminal.encode_v2());
    fs::write(&shard, &bytes).unwrap();
    let mut value = manifest(&path);
    value["shards"][0]["sha256"] = format!("{:x}", Sha256::digest(&bytes)).into();
    write_manifest(&path, &value);

    let dataset = Dataset::open(&path).unwrap();
    assert!(matches!(
        dataset.iter_batches(1),
        Err(DatasetError::Corrupt(_))
    ));

    fs::remove_dir_all(path).unwrap();
}
