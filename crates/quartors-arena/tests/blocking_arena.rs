use quartors_arena::{AgentSpec, ArenaConfig, run_arena};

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
    assert!((7.0..=32.0).contains(&first.average_plies()));
}
