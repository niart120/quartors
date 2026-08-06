use std::path::PathBuf;

use quartors_core::{Action, Outcome, Piece, Player, Position};
use quartors_data::{Dataset, DatasetError};

fn fixture_path(version: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(format!("tests/fixtures/dataset-{version}"))
}

#[test]
fn checked_in_v1_fixture_is_rejected_without_a_compatibility_reader() {
    assert!(matches!(
        Dataset::open(fixture_path("v1")),
        Err(DatasetError::VersionMismatch(_))
    ));
}

#[test]
fn checked_in_v2_fixture_preserves_logical_samples() {
    let dataset = Dataset::open(fixture_path("v2")).unwrap();
    dataset.validate(true).unwrap();
    assert_eq!(dataset.len(), 2);
    assert_eq!(dataset.metadata()["fixture"], "dataset-v2");

    let samples: Vec<_> = dataset
        .iter_batches(1)
        .unwrap()
        .flat_map(|batch| batch.unwrap().into_samples())
        .collect();
    assert_eq!(samples[0].state().actor(), Some(Player::P0));
    assert_eq!(
        samples[0].visit_counts()[Action::give_only(Piece::try_from(0).unwrap()).index()],
        12
    );
    assert_eq!(samples[0].game_id(), 10);
    assert_eq!(samples[0].model_version(), 7);
    assert_eq!(samples[0].final_outcome(), Outcome::P0Win);
    assert_eq!(samples[0].value_target(), 1.0);

    assert_eq!(samples[1].state().actor(), Some(Player::P1));
    assert_eq!(
        samples[1].visit_counts()[Action::place_and_give(
            Position::try_from(2).unwrap(),
            Piece::try_from(0).unwrap(),
        )
        .index()],
        9
    );
    assert_eq!(samples[1].game_id(), 11);
    assert_eq!(samples[1].model_version(), 8);
    assert_eq!(samples[1].final_outcome(), Outcome::P1Win);
    assert_eq!(samples[1].value_target(), 1.0);
}
