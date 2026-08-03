use quartors_core::{ACTION_SIZE, Player, State};
use quartors_search::{
    BatchEvaluator, ConfigError, Evaluation, EvaluationError, MctsConfig, UniformEvaluator,
    masked_softmax,
};

#[test]
fn config_accepts_valid_values_and_rejects_each_invalid_boundary() {
    let config = MctsConfig::new(64, 1.5, Some(512)).expect("valid config");
    assert_eq!(config.simulations(), 64);
    assert_eq!(config.c_puct(), 1.5);
    assert_eq!(config.max_nodes(), Some(512));

    assert_eq!(
        MctsConfig::new(0, 1.5, None),
        Err(ConfigError::ZeroSimulations)
    );
    assert_eq!(
        MctsConfig::new(1, 0.0, None),
        Err(ConfigError::InvalidCPuct)
    );
    assert_eq!(
        MctsConfig::new(1, f32::NAN, None),
        Err(ConfigError::InvalidCPuct)
    );
    assert_eq!(
        MctsConfig::new(1, 1.5, Some(1)),
        Err(ConfigError::MaxNodesTooSmall { provided: 1 })
    );
}

#[test]
fn evaluation_validation_reports_the_invalid_field() {
    let state = State::initial(Player::P0);
    let mut invalid_policy = Evaluation::uniform();
    invalid_policy.policy_logits[3] = f32::NAN;
    assert_eq!(
        invalid_policy.validate_for(&state, 2),
        Err(EvaluationError::NonFinitePolicyLogit {
            state_index: 2,
            action: 3,
        })
    );

    let invalid_value = Evaluation {
        policy_logits: [0.0; ACTION_SIZE],
        value_for_actor: 1.01,
    };
    assert_eq!(
        invalid_value.validate_for(&state, 4),
        Err(EvaluationError::ValueOutOfRange { state_index: 4 })
    );
}

#[test]
fn masked_softmax_normalizes_only_legal_actions_and_stays_finite() {
    let state = State::initial(Player::P0);
    let probabilities =
        masked_softmax(&[f32::MAX; ACTION_SIZE], state.legal_actions()).expect("valid logits");

    assert!(probabilities.iter().all(|value| value.is_finite()));
    assert!((probabilities.iter().sum::<f32>() - 1.0).abs() < 1e-6);

    let state = state
        .apply(0_u8.try_into().expect("action"))
        .expect("select");
    let state = state
        .apply(0_u8.try_into().expect("action"))
        .expect("place");
    let probabilities =
        masked_softmax(&[0.0; ACTION_SIZE], state.legal_actions()).expect("valid logits");
    assert_eq!(probabilities[0], 0.0);
    for probability in &probabilities[1..] {
        assert!((*probability - (1.0 / 15.0)).abs() < 1e-6);
    }
}

#[test]
fn masked_softmax_rejects_non_finite_legal_logits() {
    let mut logits = [0.0; ACTION_SIZE];
    logits[7] = f32::INFINITY;
    assert_eq!(
        masked_softmax(&logits, State::initial(Player::P0).legal_actions()),
        Err(EvaluationError::NonFinitePolicyLogit {
            state_index: 0,
            action: 7,
        })
    );
}

#[test]
fn uniform_evaluator_returns_zero_value_and_uniform_legal_priors() {
    let initial = State::initial(Player::P0);
    let after_select = initial
        .apply(0_u8.try_into().expect("action"))
        .expect("select");
    let states = [initial, after_select];
    let mut outputs = [Evaluation::uniform(); 2];

    UniformEvaluator
        .evaluate_batch(&states, &mut outputs)
        .expect("evaluation succeeds");

    for (state, evaluation) in states.iter().zip(outputs) {
        assert_eq!(evaluation.value_for_actor, 0.0);
        let probabilities = masked_softmax(&evaluation.policy_logits, state.legal_actions())
            .expect("valid uniform logits");
        let legal_count = u8::try_from(state.legal_actions().len()).expect("at most 16 actions");
        let expected = 1.0 / f32::from(legal_count);
        for (action, probability) in probabilities.iter().enumerate() {
            if state.action_mask()[action] {
                assert!((*probability - expected).abs() < 1e-6);
            } else {
                assert_eq!(*probability, 0.0);
            }
        }
    }
}

#[test]
fn evaluator_rejects_output_length_mismatch_and_terminal_states() {
    let initial = State::initial(Player::P0);
    let mut no_outputs = [];
    assert_eq!(
        UniformEvaluator.evaluate_batch(&[initial], &mut no_outputs),
        Err(EvaluationError::OutputLengthMismatch {
            states: 1,
            outputs: 0,
        })
    );

    let mut state = initial;
    for raw_action in [0, 4, 1, 5, 2, 6, 3, 7] {
        state = state
            .apply(raw_action.try_into().expect("action"))
            .expect("scripted terminal game");
    }
    assert!(state.is_terminal());
    let mut output = [Evaluation::uniform()];
    assert_eq!(
        UniformEvaluator.evaluate_batch(&[state], &mut output),
        Err(EvaluationError::TerminalState { state_index: 0 })
    );
}
