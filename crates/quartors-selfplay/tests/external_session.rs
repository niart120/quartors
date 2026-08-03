use quartors_search::{Evaluation, MctsConfig};
use quartors_selfplay::{SelfPlayConfig, SelfPlaySession};

fn config() -> SelfPlayConfig {
    SelfPlayConfig::new(5, 3, MctsConfig::new(2, 1.5, None).unwrap())
        .unwrap()
        .with_seed(101)
        .with_model_version(29)
        .with_max_buffered_samples(96)
        .unwrap()
}

fn run_with_batch_size(max_batch_size: usize) -> (usize, quartors_selfplay::SelfPlaySummary) {
    let mut session = SelfPlaySession::new(config());
    let mut samples = Vec::new();
    let mut saw_short_batch = false;

    while !session.is_finished() {
        if let Some(batch) = session.next_inference_batch(max_batch_size).unwrap() {
            assert!(!batch.is_empty());
            assert!(batch.len() <= max_batch_size);
            assert!(batch.states().iter().all(|state| !state.is_terminal()));
            assert!(batch.model_slots().iter().all(|&slot| slot == 0));
            saw_short_batch |= batch.len() < max_batch_size;
            let evaluations = vec![Evaluation::uniform(); batch.len()];
            session.submit_inference(batch.id(), &evaluations).unwrap();
        } else if let Some(batch) = session.drain_samples(None).unwrap() {
            samples.extend(batch.into_samples());
        }
    }
    while let Some(batch) = session.drain_samples(Some(7)).unwrap() {
        samples.extend(batch.into_samples());
    }
    let summary = session.finish().unwrap();

    assert!(saw_short_batch || max_batch_size == 1);
    assert_eq!(summary.games_completed(), 5);
    assert_eq!(summary.samples_generated(), samples.len());
    assert!(samples.iter().all(|sample| sample.model_version() == 29));
    (samples.len(), summary)
}

#[test]
fn external_session_completes_with_single_row_batches() {
    let (samples, _) = run_with_batch_size(1);
    assert!(samples > 0);
}

#[test]
fn external_session_completes_with_partial_batches() {
    let (samples, _) = run_with_batch_size(2);
    assert!(samples > 0);
}

#[test]
fn external_session_completes_with_a_batch_larger_than_concurrency() {
    let (samples, _) = run_with_batch_size(128);
    assert!(samples > 0);
}
