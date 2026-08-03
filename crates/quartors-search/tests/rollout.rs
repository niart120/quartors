use quartors_core::{Player, State};
use quartors_search::{
    BatchEvaluator, Evaluation, EvaluationError, RolloutConfigError, RolloutEvaluator,
};

#[test]
fn rollout_config_rejects_zero_work() {
    assert!(matches!(
        RolloutEvaluator::new(0, 32),
        Err(RolloutConfigError::ZeroRolloutsPerLeaf)
    ));
    assert!(matches!(
        RolloutEvaluator::new(1, 0),
        Err(RolloutConfigError::ZeroRolloutLimit)
    ));
}

#[test]
fn rollout_values_are_finite_bounded_and_reproducible_from_the_leaf_actor() {
    let initial = State::initial(Player::P0);
    let after_select = initial
        .apply(3_u8.try_into().expect("action"))
        .expect("select");
    let states = [initial, after_select];

    let mut first = RolloutEvaluator::new(16, 32).expect("valid rollout config");
    first.reseed(0x5eed);
    let mut first_outputs = [Evaluation::uniform(); 2];
    first
        .evaluate_batch(&states, &mut first_outputs)
        .expect("rollouts complete");

    let mut second = RolloutEvaluator::new(16, 32).expect("valid rollout config");
    second.reseed(0x5eed);
    let mut second_outputs = [Evaluation::uniform(); 2];
    second
        .evaluate_batch(&states, &mut second_outputs)
        .expect("rollouts complete");

    assert_eq!(first_outputs, second_outputs);
    for (state, output) in states.iter().zip(first_outputs) {
        output.validate_for(state, 0).expect("valid evaluation");
        assert!((-1.0..=1.0).contains(&output.value_for_actor));
        assert_eq!(output.policy_logits, [0.0; 16]);
    }
}

#[test]
fn rollout_seed_controls_the_playout_stream() {
    let states = [State::initial(Player::P0)];
    let evaluate = |seed| {
        let mut evaluator = RolloutEvaluator::new(31, 32).expect("valid rollout config");
        evaluator.reseed(seed);
        let mut outputs = [Evaluation::uniform()];
        evaluator
            .evaluate_batch(&states, &mut outputs)
            .expect("rollout succeeds");
        outputs[0]
    };

    assert_ne!(evaluate(1), evaluate(2));
}

#[test]
fn rollout_cutoff_returns_a_neutral_value_without_mutating_the_input() {
    let state = State::initial(Player::P1);
    let encoded_before = state.encode_v1();
    let mut evaluator = RolloutEvaluator::new(4, 1).expect("valid rollout config");
    evaluator.reseed(7);
    let mut output = [Evaluation::uniform()];

    evaluator
        .evaluate_batch(&[state], &mut output)
        .expect("cutoff is a supported evaluation");

    assert_eq!(output[0].value_for_actor, 0.0);
    assert_eq!(state.encode_v1(), encoded_before);
}

#[test]
fn rollout_rejects_terminal_states_and_mismatched_output_lengths() {
    let initial = State::initial(Player::P0);
    let mut evaluator = RolloutEvaluator::new(1, 32).expect("valid rollout config");
    let mut no_outputs = [];
    assert_eq!(
        evaluator.evaluate_batch(&[initial], &mut no_outputs),
        Err(EvaluationError::OutputLengthMismatch {
            states: 1,
            outputs: 0,
        })
    );

    let mut terminal = initial;
    for raw_action in [0, 4, 1, 5, 2, 6, 3, 7] {
        terminal = terminal
            .apply(raw_action.try_into().expect("action"))
            .expect("scripted terminal game");
    }
    let mut output = [Evaluation::uniform()];
    assert_eq!(
        evaluator.evaluate_batch(&[terminal], &mut output),
        Err(EvaluationError::TerminalState { state_index: 0 })
    );
}
