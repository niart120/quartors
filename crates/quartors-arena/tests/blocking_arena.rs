use quartors_arena::{AgentSpec, ArenaConfig, ArenaError, run_arena};
use quartors_core::MAX_PLIES;
use quartors_search::MctsConfig;

#[test]
fn random_agents_finish_and_report_consistent_role_statistics() {
    let config = ArenaConfig::new(12, 4, true).unwrap().with_seed(42);

    let first = run_arena(config, AgentSpec::random(), AgentSpec::random()).unwrap();
    let repeated = run_arena(config, AgentSpec::random(), AgentSpec::random()).unwrap();

    assert_eq!(first, repeated);
    assert_eq!(first.games(), 12);
    assert_eq!(
        first.agent_a_wins() + first.agent_b_wins() + first.draws(),
        first.games()
    );
    assert_eq!(
        first.agent_a_as_p0_wins() + first.agent_a_as_p1_wins(),
        first.agent_a_wins()
    );
    assert_eq!(
        first.agent_b_as_p0_wins() + first.agent_b_as_p1_wins(),
        first.agent_b_wins()
    );
    assert!((1.0..=f64::from(MAX_PLIES)).contains(&first.average_plies()));
}

#[test]
fn rollout_mcts_beats_random_on_the_fixed_paired_regression_set() {
    let config = ArenaConfig::new(40, 4, true).unwrap().with_seed(7);
    let mcts = MctsConfig::new(64, 1.5, None).unwrap();
    let rollout = AgentSpec::rollout_mcts(mcts, 2).unwrap();

    let result = run_arena(config, rollout, AgentSpec::random()).unwrap();

    assert!(
        result.agent_a_wins() > result.agent_b_wins(),
        "rollout wins={}, random wins={}, draws={}",
        result.agent_a_wins(),
        result.agent_b_wins(),
        result.draws()
    );
}

#[test]
fn blocking_arena_rejects_external_agents_before_starting_games() {
    let config = ArenaConfig::new(2, 1, true).unwrap();
    let mcts = MctsConfig::new(8, 1.5, None).unwrap();

    assert_eq!(
        run_arena(
            config,
            AgentSpec::external_mcts(0, mcts),
            AgentSpec::random()
        ),
        Err(ArenaError::ExternalAgentRequiresSession)
    );
}
