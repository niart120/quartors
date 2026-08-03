use std::path::PathBuf;

use quartors_core::{Outcome, Phase, Player};
use quartors_data::Dataset;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/fixtures/dataset-v1")
}

#[test]
fn checked_in_v1_fixture_preserves_logical_samples() {
    let dataset = Dataset::open(fixture_path()).unwrap();
    dataset.validate(true).unwrap();
    assert_eq!(dataset.len(), 2);
    assert_eq!(dataset.metadata()["fixture"], "dataset-v1");

    let samples: Vec<_> = dataset
        .iter_batches(1)
        .unwrap()
        .flat_map(|batch| batch.unwrap().into_samples())
        .collect();
    assert_eq!(samples[0].state().actor(), Some(Player::P0));
    assert_eq!(samples[0].state().phase(), Some(Phase::Select));
    assert_eq!(samples[0].visit_counts()[0], 12);
    assert_eq!(samples[0].game_id(), 10);
    assert_eq!(samples[0].model_version(), 7);
    assert_eq!(samples[0].final_outcome(), Outcome::P0Win);
    assert_eq!(samples[0].value_target(), 1.0);

    assert_eq!(samples[1].state().actor(), Some(Player::P1));
    assert_eq!(samples[1].state().phase(), Some(Phase::Place));
    assert_eq!(samples[1].visit_counts()[2], 9);
    assert_eq!(samples[1].game_id(), 11);
    assert_eq!(samples[1].model_version(), 8);
    assert_eq!(samples[1].final_outcome(), Outcome::P1Win);
    assert_eq!(samples[1].value_target(), 1.0);
}
