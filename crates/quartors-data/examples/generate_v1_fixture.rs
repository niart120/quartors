use std::path::PathBuf;

use quartors_core::{Action, Outcome, Player, State};
use quartors_data::{DatasetWriter, TrainingSample};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/fixtures/dataset-v1");
    std::fs::create_dir_all(root.parent().expect("fixture path has a parent"))?;
    let mut writer = DatasetWriter::create(
        &root,
        1,
        serde_json::json!({"fixture": "dataset-v1", "samples": 2}),
    )?;

    let initial = State::initial(Player::P0);
    let mut initial_visits = [0; 16];
    initial_visits[0] = 12;
    writer.append(TrainingSample::new(
        initial,
        initial_visits,
        10,
        7,
        Outcome::P0Win,
    )?)?;

    let placing = initial.apply(Action::try_from(3)?)?;
    let mut placing_visits = [0; 16];
    placing_visits[2] = 9;
    writer.append(TrainingSample::new(
        placing,
        placing_visits,
        11,
        8,
        Outcome::P1Win,
    )?)?;

    writer.close()?;
    println!("generated {}", root.display());
    Ok(())
}
