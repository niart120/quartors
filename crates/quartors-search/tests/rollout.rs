use quartors_core::{ACTION_SIZE, Action, MAX_PLIES, Piece, Player, Position, State};
use quartors_search::{
    BatchEvaluator, Evaluation, EvaluationError, RolloutConfigError, RolloutEvaluator,
};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn forced_final_win_state() -> State {
    let pieces: [u8; 16] = [0, 6, 10, 9, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 1];
    let mut state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(pieces[0])))
        .unwrap();
    for position_id in 0..15 {
        state = state
            .apply(Action::PlaceAndGive {
                position: position(position_id),
                give_piece: piece(pieces[usize::from(position_id) + 1]),
            })
            .unwrap();
    }
    state
}

#[test]
fn rollout_config_rejects_zero_work_and_defaults_to_the_v2_game_limit() {
    assert!(matches!(
        RolloutEvaluator::new(0, MAX_PLIES),
        Err(RolloutConfigError::ZeroRolloutsPerLeaf)
    ));
    assert!(matches!(
        RolloutEvaluator::new(1, 0),
        Err(RolloutConfigError::ZeroRolloutLimit)
    ));
    assert_eq!(RolloutEvaluator::default().rollout_limit(), MAX_PLIES);
}

#[test]
fn rollout_values_are_finite_bounded_and_reproducible_from_the_leaf_actor() {
    let initial = State::initial(Player::P0);
    let after_give = initial.apply(Action::GiveOnly(piece(3))).unwrap();
    let states = [initial, after_give];

    let mut first = RolloutEvaluator::new(16, MAX_PLIES).expect("valid rollout config");
    first.reseed(0x5eed);
    let mut first_outputs = [Evaluation::uniform(); 2];
    first
        .evaluate_batch(&states, &mut first_outputs)
        .expect("rollouts complete");

    let mut second = RolloutEvaluator::new(16, MAX_PLIES).expect("valid rollout config");
    second.reseed(0x5eed);
    let mut second_outputs = [Evaluation::uniform(); 2];
    second
        .evaluate_batch(&states, &mut second_outputs)
        .expect("rollouts complete");

    assert_eq!(first_outputs, second_outputs);
    for (state, output) in states.iter().zip(first_outputs) {
        output.validate_for(state, 0).expect("valid evaluation");
        assert!((-1.0..=1.0).contains(&output.value_for_actor));
        assert_eq!(output.policy_logits, [0.0; ACTION_SIZE]);
    }
}

#[test]
fn rollout_value_is_from_the_leaf_actor_perspective() {
    let state = forced_final_win_state();
    assert_eq!(state.legal_actions().len(), 1);
    let mut evaluator = RolloutEvaluator::new(1, MAX_PLIES).expect("valid rollout config");
    evaluator.reseed(42);
    let mut output = [Evaluation::uniform()];

    evaluator
        .evaluate_batch(&[state], &mut output)
        .expect("forced rollout completes");

    assert_eq!(output[0].value_for_actor, 1.0);
}

#[test]
fn rollout_cutoff_returns_a_neutral_value_without_mutating_the_input() {
    let state = State::initial(Player::P1);
    let encoded_before = state.encode_v2();
    let mut evaluator = RolloutEvaluator::new(4, 1).expect("valid rollout config");
    evaluator.reseed(7);
    let mut output = [Evaluation::uniform()];

    evaluator
        .evaluate_batch(&[state], &mut output)
        .expect("cutoff is a supported evaluation");

    assert_eq!(output[0].value_for_actor, 0.0);
    assert_eq!(state.encode_v2(), encoded_before);
}

#[test]
fn rollout_rejects_terminal_states_and_mismatched_output_lengths() {
    let initial = State::initial(Player::P0);
    let mut evaluator = RolloutEvaluator::new(1, MAX_PLIES).expect("valid rollout config");
    let mut no_outputs = [];
    assert_eq!(
        evaluator.evaluate_batch(&[initial], &mut no_outputs),
        Err(EvaluationError::OutputLengthMismatch {
            states: 1,
            outputs: 0,
        })
    );

    let mut terminal = initial;
    while !terminal.is_terminal() {
        terminal = terminal
            .apply(terminal.legal_actions().into_iter().next().unwrap())
            .unwrap();
    }
    let mut output = [Evaluation::uniform()];
    assert_eq!(
        evaluator.evaluate_batch(&[terminal], &mut output),
        Err(EvaluationError::TerminalState { state_index: 0 })
    );
}
