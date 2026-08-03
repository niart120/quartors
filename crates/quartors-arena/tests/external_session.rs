use quartors_arena::{AgentSpec, ArenaConfig, ArenaSession};
use quartors_search::{Evaluation, MctsConfig};

#[test]
fn external_agent_against_random_completes_with_non_terminal_batches() {
    let config = ArenaConfig::new(4, 2, true).unwrap().with_seed(23);
    let mcts = MctsConfig::new(8, 1.5, None).unwrap();
    let mut session = ArenaSession::new(
        config,
        AgentSpec::external_mcts(7, mcts),
        AgentSpec::random(),
    );

    while !session.is_finished() {
        let Some(batch) = session.next_inference_batch(3).unwrap() else {
            assert!(session.is_finished(), "unfinished Arena returned no batch");
            continue;
        };
        assert!(batch.states().iter().all(|state| !state.is_terminal()));
        assert!(batch.model_slots().iter().all(|slot| *slot == 7));
        let evaluations = vec![Evaluation::uniform(); batch.len()];
        session.submit_inference(batch.id(), &evaluations).unwrap();
    }

    let result = session.finish().unwrap();
    assert_eq!(result.games(), 4);
    assert_eq!(
        result.agent_a_wins() + result.agent_b_wins() + result.draws(),
        result.games()
    );
}
