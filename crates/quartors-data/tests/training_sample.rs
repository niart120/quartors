use quartors_core::{Action, Outcome, Player, State};
use quartors_data::{SampleError, TrainingSample};

fn state_after(actions: &[u8]) -> State {
    actions
        .iter()
        .fold(State::initial(Player::P0), |state, &id| {
            state.apply(Action::try_from(id).unwrap()).unwrap()
        })
}

#[test]
fn training_sample_derives_actor_value_and_preserves_payload() {
    let state = state_after(&[3]);
    let mut visits = [0_u32; 16];
    visits[0] = 7;
    visits[15] = 2;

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
    let terminal = state_after(&[0, 0, 1, 1, 2, 2, 3, 3]);

    assert_eq!(
        TrainingSample::new(terminal, [0; 16], 0, 0, Outcome::P0Win),
        Err(SampleError::TerminalState)
    );
}

#[test]
fn training_sample_rejects_visits_on_illegal_actions() {
    let state = state_after(&[3, 3]);
    let mut visits = [0_u32; 16];
    visits[3] = 1;

    assert_eq!(
        TrainingSample::new(state, visits, 0, 0, Outcome::Draw),
        Err(SampleError::IllegalVisitCount {
            action: 3,
            count: 1
        })
    );
}
