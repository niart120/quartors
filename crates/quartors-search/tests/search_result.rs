use quartors_core::{ACTION_SIZE, Action, Piece, Player, Position, State};
use quartors_search::{
    ActionSelectionError, Mcts, MctsConfig, RootNoise, RootNoiseError, UniformEvaluator,
};

#[test]
fn policy_is_normalized_and_temperature_zero_selects_a_maximum_visit_action() {
    let piece = |id| Piece::try_from(id).unwrap();
    let position = |id| Position::try_from(id).unwrap();
    let state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(0)))
        .expect("give")
        .apply(Action::PlaceAndGive {
            position: position(0),
            give_piece: piece(1),
        })
        .expect("place and give");
    let mut mcts = Mcts::new(
        MctsConfig::new(64, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    let result = mcts.search(state, 42).expect("search succeeds");

    assert!((result.policy().iter().sum::<f32>() - 1.0).abs() < 1e-6);
    assert_eq!(result.policy()[ACTION_SIZE - 1], 0.0);
    let selected = result
        .select_action(0.0, 91)
        .expect("valid deterministic selection");
    let maximum = result
        .visit_counts()
        .iter()
        .copied()
        .max()
        .expect("actions");
    assert_eq!(result.visit_counts()[selected.index()], maximum);
    assert_eq!(result.select_action(0.0, 91), Ok(selected));
}

#[test]
fn positive_temperature_sampling_is_seeded_and_never_selects_zero_visits() {
    let mut mcts = Mcts::new(
        MctsConfig::new(128, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    let result = mcts
        .search(State::initial(Player::P0), 7)
        .expect("search succeeds");

    let first = result
        .select_action(0.75, 1234)
        .expect("temperature selection");
    let second = result
        .select_action(0.75, 1234)
        .expect("temperature selection");
    assert_eq!(first, second);
    assert!(result.visit_counts()[first.index()] > 0);
}

#[test]
fn smallest_positive_temperature_selects_a_visited_action() {
    let mut mcts = Mcts::new(
        MctsConfig::new(1, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    let result = mcts
        .search(State::initial(Player::P0), 17)
        .expect("search succeeds");

    let selected = result
        .select_action(f32::from_bits(1), 23)
        .expect("minimum positive temperature selection");

    assert!(result.visit_counts()[selected.index()] > 0);
}

#[test]
fn smallest_positive_temperature_selects_only_visited_actions() {
    let mut mcts = Mcts::new(
        MctsConfig::new(32, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    let result = mcts
        .search(State::initial(Player::P0), 29)
        .expect("search succeeds");
    assert!(
        result
            .visit_counts()
            .iter()
            .filter(|count| **count > 0)
            .count()
            > 1
    );

    let selected = result
        .select_action(f32::from_bits(1), 31)
        .expect("minimum positive temperature selection");

    assert!(result.visit_counts()[selected.index()] > 0);
}

#[test]
fn invalid_temperature_is_rejected() {
    let mut mcts = Mcts::new(
        MctsConfig::new(1, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    let result = mcts
        .search(State::initial(Player::P0), 1)
        .expect("search succeeds");

    assert_eq!(
        result.select_action(-0.1, 0),
        Err(ActionSelectionError::InvalidTemperature)
    );
    assert_eq!(
        result.select_action(f32::NAN, 0),
        Err(ActionSelectionError::InvalidTemperature)
    );
    assert_eq!(
        result.select_action(f32::INFINITY, 0),
        Err(ActionSelectionError::InvalidTemperature)
    );
    assert_eq!(
        result.select_action(f32::NEG_INFINITY, 0),
        Err(ActionSelectionError::InvalidTemperature)
    );
}

#[test]
fn root_noise_validation_rejects_invalid_parameters() {
    assert_eq!(RootNoise::new(0.0, 0.25), Err(RootNoiseError::InvalidAlpha));
    assert_eq!(
        RootNoise::new(f32::NAN, 0.25),
        Err(RootNoiseError::InvalidAlpha)
    );
    assert_eq!(
        RootNoise::new(0.3, -0.1),
        Err(RootNoiseError::InvalidFraction)
    );
    assert_eq!(
        RootNoise::new(0.3, 1.1),
        Err(RootNoiseError::InvalidFraction)
    );
}

#[test]
fn root_noise_is_reproducible_and_changes_root_exploration() {
    let config = MctsConfig::new(128, 1.5, None).expect("valid config");
    let state = State::initial(Player::P0);
    let mut baseline_mcts = Mcts::new(config, UniformEvaluator);
    let baseline = baseline_mcts.search(state, 55).expect("baseline search");
    let mut zero_noise_mcts = Mcts::new(config, UniformEvaluator);
    let zero_noise = zero_noise_mcts
        .search_with_root_noise(
            state,
            55,
            RootNoise::new(0.3, 0.0).expect("valid zero noise"),
        )
        .expect("zero-noise search");
    assert_eq!(zero_noise, baseline);
    let noise = RootNoise::new(0.03, 1.0).expect("valid root noise");

    let search_with_noise = || {
        let mut mcts = Mcts::new(config, UniformEvaluator);
        mcts.search_with_root_noise(state, 55, noise)
            .expect("noisy search")
    };
    let first = search_with_noise();
    let second = search_with_noise();

    assert_eq!(first, second);
    assert_ne!(first.visit_counts(), baseline.visit_counts());
    assert_eq!(first.visit_counts().iter().sum::<u32>(), 128);
    assert!((first.policy().iter().sum::<f32>() - 1.0).abs() < 1e-6);
}

#[test]
fn extremely_small_positive_dirichlet_alpha_stays_finite() {
    let config = MctsConfig::new(32, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);
    let result = mcts
        .search_with_root_noise(
            State::initial(Player::P0),
            77,
            RootNoise::new(f32::MIN_POSITIVE, 1.0).expect("positive alpha"),
        )
        .expect("finite noisy search");

    assert!(
        result
            .policy()
            .iter()
            .all(|probability| probability.is_finite())
    );
    assert!((result.policy().iter().sum::<f32>() - 1.0).abs() < 1e-6);
}
