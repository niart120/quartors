use quartors_arena::{AgentSpec, ArenaConfig, ArenaSession, SessionError};
use quartors_core::{Action, Piece};
use quartors_search::{Evaluation, EvaluationError, MctsConfig, SearchError, SearchMachineError};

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

#[test]
fn two_external_agents_route_mixed_batches_to_their_model_slots() {
    let config = ArenaConfig::new(4, 4, true).unwrap().with_seed(101);
    let mcts = MctsConfig::new(8, 1.5, None).unwrap();
    let mut session = ArenaSession::new(
        config,
        AgentSpec::external_mcts(0, mcts),
        AgentSpec::external_mcts(1, mcts),
    );
    let mut saw_mixed_batch = false;

    while !session.is_finished() {
        let Some(batch) = session.next_inference_batch(16).unwrap() else {
            assert!(
                session.is_finished(),
                "unfinished external Arena returned no batch"
            );
            continue;
        };
        saw_mixed_batch |= batch.model_slots().contains(&0) && batch.model_slots().contains(&1);
        let evaluations = batch
            .model_slots()
            .iter()
            .map(|slot| {
                let mut evaluation = Evaluation::uniform();
                let preferred_piece = if *slot == 0 { 0 } else { 15 };
                let preferred_action =
                    Action::give_only(Piece::try_from(preferred_piece).unwrap()).index();
                evaluation.policy_logits[preferred_action] = 4.0;
                evaluation.value_for_actor = if *slot == 0 { 0.25 } else { -0.25 };
                evaluation
            })
            .collect::<Vec<_>>();
        session.submit_inference(batch.id(), &evaluations).unwrap();
    }

    assert!(saw_mixed_batch);
    assert_eq!(session.finish().unwrap().games(), 4);
}

#[test]
fn arena_session_preserves_outstanding_requests_after_recoverable_protocol_errors() {
    let config = ArenaConfig::new(1, 1, false).unwrap();
    let mcts = MctsConfig::new(2, 1.5, None).unwrap();
    let mut session = ArenaSession::new(
        config,
        AgentSpec::external_mcts(0, mcts),
        AgentSpec::random(),
    );
    assert_eq!(session.finish(), Err(SessionError::NotFinished));
    assert_eq!(
        session.next_inference_batch(0),
        Err(SessionError::ZeroMaxBatchSize)
    );

    let batch = session.next_inference_batch(1).unwrap().unwrap();
    assert_eq!(
        session.next_inference_batch(1),
        Err(SessionError::BatchOutstanding {
            batch_id: batch.id()
        })
    );
    assert_eq!(
        session.submit_inference(batch.id() + 1, &[Evaluation::uniform()]),
        Err(SessionError::BatchIdMismatch {
            expected: batch.id(),
            received: batch.id() + 1,
        })
    );
    assert_eq!(
        session.submit_inference(batch.id(), &[]),
        Err(SessionError::EvaluationCountMismatch {
            expected: 1,
            received: 0,
        })
    );
    let mut invalid = Evaluation::uniform();
    let legal_action = Action::give_only(Piece::try_from(3).unwrap()).index();
    invalid.policy_logits[legal_action] = f32::NAN;
    assert_eq!(
        session.submit_inference(batch.id(), &[invalid]),
        Err(SessionError::InvalidEvaluation(
            EvaluationError::NonFinitePolicyLogit {
                state_index: 0,
                action: legal_action,
            }
        ))
    );
    invalid = Evaluation::uniform();
    invalid.value_for_actor = f32::INFINITY;
    assert_eq!(
        session.submit_inference(batch.id(), &[invalid]),
        Err(SessionError::InvalidEvaluation(
            EvaluationError::NonFiniteValue { state_index: 0 }
        ))
    );
    invalid.value_for_actor = 1.01;
    assert_eq!(
        session.submit_inference(batch.id(), &[invalid]),
        Err(SessionError::InvalidEvaluation(
            EvaluationError::ValueOutOfRange { state_index: 0 }
        ))
    );

    session
        .submit_inference(batch.id(), &[Evaluation::uniform()])
        .unwrap();
    assert_eq!(
        session.submit_inference(batch.id(), &[Evaluation::uniform()]),
        Err(SessionError::BatchAlreadySubmitted {
            batch_id: batch.id()
        })
    );
    assert_eq!(
        session.submit_inference(batch.id() + 99, &[Evaluation::uniform()]),
        Err(SessionError::UnknownBatch {
            batch_id: batch.id() + 99
        })
    );
}

#[test]
fn nonrecoverable_external_search_error_makes_the_arena_session_terminal() {
    let config = ArenaConfig::new(1, 1, false).unwrap();
    let mcts = MctsConfig::new(2, 1.5, Some(2)).unwrap();
    let mut session = ArenaSession::new(
        config,
        AgentSpec::external_mcts(0, mcts),
        AgentSpec::random(),
    );
    let batch = session.next_inference_batch(1).unwrap().unwrap();

    assert_eq!(
        session.submit_inference(batch.id(), &[Evaluation::uniform()]),
        Err(SessionError::Machine(SearchMachineError::Search(
            SearchError::NodeLimitExceeded {
                max_nodes: 2,
                required_nodes: 17,
            }
        )))
    );
    assert_eq!(
        session.next_inference_batch(1),
        Err(SessionError::SessionFailed)
    );
    assert_eq!(session.finish(), Err(SessionError::SessionFailed));
}
