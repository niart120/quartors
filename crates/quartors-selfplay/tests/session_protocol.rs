use quartors_core::{Action, Piece};
use quartors_search::{Evaluation, EvaluationError, MctsConfig, SearchError, SearchMachineError};
use quartors_selfplay::{SelfPlayConfig, SelfPlaySession, SessionError};

fn config(games: u64, concurrent_games: usize, max_buffered_samples: usize) -> SelfPlayConfig {
    SelfPlayConfig::new(
        games,
        concurrent_games,
        MctsConfig::new(2, 1.5, None).unwrap(),
    )
    .unwrap()
    .with_seed(55)
    .with_max_buffered_samples(max_buffered_samples)
    .unwrap()
}

fn next_batch(session: &mut SelfPlaySession, size: usize) -> quartors_selfplay::InferenceBatch {
    session.next_inference_batch(size).unwrap().unwrap()
}

#[test]
fn outstanding_batch_rejects_protocol_and_value_errors_without_losing_the_request() {
    let mut session = SelfPlaySession::new(config(1, 1, 32));
    assert_eq!(session.finish(), Err(SessionError::NotFinished));
    assert_eq!(
        session.next_inference_batch(0),
        Err(SessionError::ZeroMaxBatchSize)
    );

    let batch = next_batch(&mut session, 8);
    assert_eq!(
        session.next_inference_batch(8),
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
    invalid.value_for_actor = -1.01;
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
fn sample_reservation_stops_new_games_and_drain_resumes_them() {
    let mut session = SelfPlaySession::new(config(20, 2, 64));

    while let Some(batch) = session.next_inference_batch(16).unwrap() {
        session
            .submit_inference(batch.id(), &vec![Evaluation::uniform(); batch.len()])
            .unwrap();
    }
    let stopped = session.progress();
    assert!(!session.is_finished());
    assert!(stopped.games_started() < 20);
    assert!(stopped.buffered_samples() <= 64);
    assert_eq!(stopped.active_games(), 0);

    let drained = session.drain_samples(None).unwrap().unwrap();
    assert!(!drained.is_empty());
    let resumed = next_batch(&mut session, 16);
    assert!(session.progress().games_started() > stopped.games_started());
    session
        .submit_inference(resumed.id(), &vec![Evaluation::uniform(); resumed.len()])
        .unwrap();

    while !session.is_finished() {
        if let Some(batch) = session.next_inference_batch(16).unwrap() {
            session
                .submit_inference(batch.id(), &vec![Evaluation::uniform(); batch.len()])
                .unwrap();
        } else {
            session.drain_samples(None).unwrap();
        }
    }
    assert_eq!(session.finish().unwrap().games_completed(), 20);
}

#[test]
fn nonrecoverable_search_error_moves_the_session_to_failed() {
    let config = SelfPlayConfig::new(1, 1, MctsConfig::new(2, 1.5, Some(2)).unwrap())
        .unwrap()
        .with_max_buffered_samples(32)
        .unwrap();
    let mut session = SelfPlaySession::new(config);
    let batch = next_batch(&mut session, 1);

    assert_eq!(
        session.submit_inference(batch.id(), &[Evaluation::uniform()]),
        Err(SessionError::Search(SearchMachineError::Search(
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
    assert_eq!(
        session.submit_inference(batch.id(), &[Evaluation::uniform()]),
        Err(SessionError::SessionFailed)
    );
    assert_eq!(
        session.drain_samples(None),
        Err(SessionError::SessionFailed)
    );
    assert_eq!(session.finish(), Err(SessionError::SessionFailed));
}
