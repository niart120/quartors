use std::path::PathBuf;

use quartors_core::{ACTION_SIZE, Action, Outcome, Piece, Player, Position, State};
use quartors_data::{DatasetWriter, TrainingSample};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/fixtures/dataset-v2");
    std::fs::create_dir_all(root.parent().expect("fixture path has a parent"))?;
    let mut writer = DatasetWriter::create(
        &root,
        1,
        serde_json::json!({"fixture": "dataset-v2", "samples": 2}),
    )?;

    let initial = State::initial(Player::P0);
    let mut initial_visits = [0; ACTION_SIZE];
    initial_visits[Action::give_only(Piece::try_from(0)?).index()] = 12;
    writer.append(TrainingSample::new(
        initial,
        initial_visits,
        10,
        7,
        Outcome::P0Win,
    )?)?;

    let placing = initial.apply(Action::give_only(Piece::try_from(3)?))?;
    let mut placing_visits = [0; ACTION_SIZE];
    placing_visits[Action::place_and_give(Position::try_from(2)?, Piece::try_from(0)?).index()] = 9;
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
