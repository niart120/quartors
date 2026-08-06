use quartors_core::{ACTION_SIZE, Action, Outcome, Piece, Player, Position, State};
use quartors_data::{SampleError, TrainingSample};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn terminal_state() -> State {
    State::initial(Player::P0)
        .apply(Action::give_only(piece(0)))
        .unwrap()
        .apply(Action::place_and_give(position(0), piece(3)))
        .unwrap()
        .apply(Action::place_and_give(position(1), piece(5)))
        .unwrap()
        .apply(Action::place_and_give(position(2), piece(6)))
        .unwrap()
        .apply(Action::place_only(position(3)))
        .unwrap()
}

#[test]
fn training_sample_derives_actor_value_and_preserves_payload() {
    let state = State::initial(Player::P0)
        .apply(Action::give_only(piece(3)))
        .unwrap();
    let mut visits = [0_u32; ACTION_SIZE];
    visits[Action::place_and_give(position(0), piece(0)).index()] = 7;
    visits[Action::place_and_give(position(15), piece(15)).index()] = 2;

    let sample = TrainingSample::new(state, visits, 41, 9, Outcome::P0Win).unwrap();

    assert_eq!(sample.state(), state);
    assert_eq!(sample.visit_counts(), &visits);
    assert_eq!(sample.game_id(), 41);
    assert_eq!(sample.model_version(), 9);
    assert_eq!(sample.final_outcome(), Outcome::P0Win);
    assert_eq!(sample.value_target(), -1.0);
}

#[test]
fn training_sample_rejects_terminal_state() {
    assert_eq!(
        TrainingSample::new(terminal_state(), [0; ACTION_SIZE], 0, 0, Outcome::P0Win),
        Err(SampleError::TerminalState)
    );
}

#[test]
fn training_sample_rejects_visits_on_illegal_and_reserved_actions() {
    let state = State::initial(Player::P0)
        .apply(Action::give_only(piece(3)))
        .unwrap();
    let illegal = Action::place_and_give(position(0), piece(3)).index();
    let mut visits = [0_u32; ACTION_SIZE];
    visits[illegal] = 1;

    assert_eq!(
        TrainingSample::new(state, visits, 0, 0, Outcome::Draw),
        Err(SampleError::IllegalVisitCount {
            action: illegal,
            count: 1
        })
    );

    let mut reserved = [0_u32; ACTION_SIZE];
    reserved[ACTION_SIZE - 1] = 2;
    assert_eq!(
        TrainingSample::new(state, reserved, 0, 0, Outcome::Draw),
        Err(SampleError::IllegalVisitCount {
            action: ACTION_SIZE - 1,
            count: 2
        })
    );
}
