use quartors_core::{ACTION_SIZE, Action, Piece, Player, Position, State};
use quartors_search::{
    BatchEvaluator, ConfigError, Evaluation, EvaluationError, MctsConfig, UniformEvaluator,
    masked_softmax,
};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn terminal_state() -> State {
    State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(0)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(0),
            give_piece: piece(3),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(1),
            give_piece: piece(5),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(2),
            give_piece: piece(6),
        })
        .unwrap()
        .apply(Action::PlaceOnly(position(3)))
        .unwrap()
}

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
fn evaluation_validation_checks_only_legal_policy_logits_and_all_values() {
    let state = State::initial(Player::P0);
    let legal_index = Action::GiveOnly(piece(3)).index();
    let mut invalid_policy = Evaluation::uniform();
    invalid_policy.policy_logits[legal_index] = f32::NAN;
    assert_eq!(
        invalid_policy.validate_for(&state, 2),
        Err(EvaluationError::NonFinitePolicyLogit {
            state_index: 2,
            action: legal_index,
        })
    );

    let mut ignored_non_legal = Evaluation::uniform();
    ignored_non_legal.policy_logits[ACTION_SIZE - 1] = f32::NAN;
    ignored_non_legal
        .validate_for(&state, 0)
        .expect("invalid slot is masked");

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
    let initial = State::initial(Player::P0);
    let mut logits = [f32::NAN; ACTION_SIZE];
    for action in initial.legal_actions() {
        logits[action.index()] = f32::MAX;
    }
    let probabilities = masked_softmax(&logits, initial.legal_actions()).expect("valid logits");

    assert!(probabilities.iter().all(|value| value.is_finite()));
    assert!((probabilities.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    for (index, probability) in probabilities.iter().copied().enumerate() {
        if initial.action_mask()[index] {
            assert!((probability - 1.0 / 16.0).abs() < 1e-6);
        } else {
            assert_eq!(probability, 0.0);
        }
    }
}

#[test]
fn masked_softmax_rejects_non_finite_legal_logits() {
    let state = State::initial(Player::P0);
    let action = Action::GiveOnly(piece(7));
    let mut logits = [0.0; ACTION_SIZE];
    logits[action.index()] = f32::INFINITY;
    assert_eq!(
        masked_softmax(&logits, state.legal_actions()),
        Err(EvaluationError::NonFinitePolicyLogit {
            state_index: 0,
            action: action.index(),
        })
    );
}

#[test]
fn uniform_evaluator_returns_zero_value_and_uniform_legal_priors() {
    let initial = State::initial(Player::P0);
    let maximum_branching = initial.apply(Action::GiveOnly(piece(0))).unwrap();
    let states = [initial, maximum_branching];
    let mut outputs = [Evaluation::uniform(); 2];

    UniformEvaluator
        .evaluate_batch(&states, &mut outputs)
        .expect("evaluation succeeds");

    for (state, evaluation) in states.iter().zip(outputs) {
        assert_eq!(evaluation.value_for_actor, 0.0);
        let probabilities = masked_softmax(&evaluation.policy_logits, state.legal_actions())
            .expect("valid uniform logits");
        let expected = 1.0 / state.legal_actions().len() as f32;
        for (index, probability) in probabilities.iter().copied().enumerate() {
            if state.action_mask()[index] {
                assert!((probability - expected).abs() < 1e-6);
            } else {
                assert_eq!(probability, 0.0);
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

    let mut output = [Evaluation::uniform()];
    assert_eq!(
        UniformEvaluator.evaluate_batch(&[terminal_state()], &mut output),
        Err(EvaluationError::TerminalState { state_index: 0 })
    );
}
