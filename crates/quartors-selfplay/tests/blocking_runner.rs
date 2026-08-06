use quartors_core::{Action, MAX_PLIES};
use quartors_data::TrainingSample;
use quartors_search::{MctsConfig, RolloutEvaluator, UniformEvaluator};
use quartors_selfplay::{SelfPlayConfig, run_blocking};

fn config(games: u64, concurrent_games: usize) -> SelfPlayConfig {
    SelfPlayConfig::new(
        games,
        concurrent_games,
        MctsConfig::new(2, 1.5, None).unwrap(),
    )
    .unwrap()
    .with_temperature_schedule(1.0, 12)
    .unwrap()
    .with_root_noise(0.3, 0.25)
    .unwrap()
    .with_seed(42)
    .with_model_version(7)
}

fn assert_sample_contract(sample: &TrainingSample) {
    sample.validate().unwrap();
    assert_eq!(sample.model_version(), 7);
    assert!(!sample.state().is_terminal());
    assert!(
        sample
            .visit_counts()
            .iter()
            .enumerate()
            .all(|(index, &count)| count == 0
                || Action::from_index(index)
                    .is_ok_and(|action| sample.state().legal_actions().contains(action)))
    );
    assert_eq!(
        sample.value_target(),
        sample
            .final_outcome()
            .value_for(sample.state().actor().unwrap())
    );
}

#[test]
fn uniform_runner_completes_games_reproducibly_with_stable_ids() {
    let first = run_blocking(config(4, 2), UniformEvaluator).unwrap();
    let second = run_blocking(config(4, 1), UniformEvaluator).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.summary().games_completed(), 4);
    assert_eq!(
        first.summary().p0_wins() + first.summary().p1_wins() + first.summary().draws(),
        4
    );
    assert_eq!(first.summary().samples_generated(), first.samples().len());
    assert!((1.0..=f32::from(MAX_PLIES)).contains(&first.summary().average_plies()));
    assert!(
        first
            .samples()
            .iter()
            .fold(std::collections::BTreeMap::new(), |mut counts, sample| {
                *counts.entry(sample.game_id()).or_insert(0_usize) += 1;
                counts
            })
            .values()
            .all(|count| *count <= usize::from(MAX_PLIES))
    );
    assert_eq!(
        first
            .samples()
            .iter()
            .map(TrainingSample::game_id)
            .collect::<std::collections::BTreeSet<_>>(),
        [0, 1, 2, 3].into_iter().collect()
    );
    assert!(first.samples().iter().all(|sample| {
        assert_sample_contract(sample);
        true
    }));
}

#[test]
fn rollout_runner_completes_with_the_same_sample_contract() {
    let evaluator = RolloutEvaluator::new(1, MAX_PLIES).unwrap();
    let output = run_blocking(config(1, 1), evaluator).unwrap();

    assert_eq!(output.summary().games_completed(), 1);
    assert!(!output.samples().is_empty());
    output.samples().iter().for_each(assert_sample_contract);
}
