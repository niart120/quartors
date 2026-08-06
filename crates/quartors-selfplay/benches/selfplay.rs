use criterion::{Criterion, criterion_group, criterion_main};
use quartors_core::MAX_PLIES;
use quartors_search::{Evaluation, MctsConfig, UniformEvaluator};
use quartors_selfplay::{SelfPlayConfig, SelfPlaySession, run_blocking};

fn config(games: u64, concurrent_games: usize) -> SelfPlayConfig {
    SelfPlayConfig::new(
        games,
        concurrent_games,
        MctsConfig::new(8, 1.5, None).expect("search config"),
    )
    .expect("self-play config")
    .with_seed(2026)
    .with_max_buffered_samples(usize::max(
        65_536,
        concurrent_games * usize::from(MAX_PLIES),
    ))
    .expect("sample buffer")
}

fn complete_external(config: SelfPlayConfig, max_batch_size: usize) -> (usize, usize) {
    let mut session = SelfPlaySession::new(config);
    let mut batch_count = 0;
    let mut row_count = 0;
    while !session.is_finished() {
        if let Some(batch) = session
            .next_inference_batch(max_batch_size)
            .expect("advance")
        {
            batch_count += 1;
            row_count += batch.len();
            session
                .submit_inference(batch.id(), &vec![Evaluation::uniform(); batch.len()])
                .expect("submit");
        } else {
            let _ = session.drain_samples(None).expect("drain");
        }
    }
    while session.drain_samples(None).expect("final drain").is_some() {}
    (batch_count, row_count)
}

fn selfplay_benchmarks(criterion: &mut Criterion) {
    let mut blocking = criterion.benchmark_group("blocking_uniform_games");
    for concurrent_games in [1, 4] {
        blocking.bench_function(format!("concurrent_{concurrent_games}"), |bencher| {
            bencher.iter(|| {
                run_blocking(config(8, concurrent_games), UniformEvaluator).expect("self-play")
            });
        });
    }
    blocking.finish();

    let mut external = criterion.benchmark_group("external_uniform_session");
    for max_batch_size in [1, 32] {
        external.bench_function(format!("max_batch_{max_batch_size}"), |bencher| {
            bencher.iter(|| complete_external(config(8, 8), max_batch_size));
        });
    }
    external.finish();
}

criterion_group!(benches, selfplay_benchmarks);
criterion_main!(benches);
