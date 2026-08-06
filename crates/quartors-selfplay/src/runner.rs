//! Blocking self-play execution and dataset publication.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

use quartors_core::{MAX_PLIES, Player, State};
use quartors_data::{DatasetWriter, TrainingSample};
use quartors_search::{BatchEvaluator, Mcts, RootNoise};

use crate::{
    SelfPlayConfig, SelfPlayDatasetError, SelfPlayError, SelfPlayOutput, SelfPlaySummary,
    scheduler::{game_seed, stream_seed},
    summary::SummaryAccumulator,
    trajectory::{GameResult, PendingSample},
};

/// Run all configured games with a Rust evaluator and return their training samples.
///
/// Games are distributed across at most `concurrent_games` scoped workers. Per-game random
/// streams depend only on the base seed and game ID, and returned samples are sorted by game ID.
///
/// # Errors
///
/// Returns [`SelfPlayError`] when search, action selection, sample finalization, or a worker fails.
pub fn run_blocking<E>(
    config: SelfPlayConfig,
    evaluator: E,
) -> Result<SelfPlayOutput, SelfPlayError>
where
    E: BatchEvaluator + Clone + Send,
{
    let mut games = Vec::new();
    run_games(config, evaluator, |game| {
        games.push(game);
        Ok::<(), SelfPlayError>(())
    })?;
    games.sort_unstable_by_key(|game| game.game_id);
    build_output(games)
}

/// Generate blocking self-play games and publish them as one format-v2 dataset.
///
/// The destination must not already exist. Dataset publication remains incomplete if game
/// generation, sample append, or finalization fails.
///
/// # Errors
///
/// Returns [`SelfPlayDatasetError`] for game-generation and dataset-storage failures.
pub fn selfplay_to_dataset<E>(
    output_path: impl AsRef<Path>,
    config: SelfPlayConfig,
    evaluator: E,
    shard_samples: usize,
    metadata: serde_json::Value,
) -> Result<SelfPlaySummary, SelfPlayDatasetError>
where
    E: BatchEvaluator + Clone + Send,
{
    let mut writer = DatasetWriter::create(output_path, shard_samples, metadata)
        .map_err(SelfPlayDatasetError::Dataset)?;
    let mut summary = SummaryAccumulator::default();
    run_games(config, evaluator, |game| {
        summary.record(&game)?;
        for sample in game.samples {
            writer
                .append(sample)
                .map_err(SelfPlayDatasetError::Dataset)?;
        }
        Ok::<(), SelfPlayDatasetError>(())
    })?;
    writer.close().map_err(SelfPlayDatasetError::Dataset)?;
    summary.finish().map_err(SelfPlayDatasetError::SelfPlay)
}

fn run_games<E, F, T>(config: SelfPlayConfig, evaluator: E, mut consume: F) -> Result<(), T>
where
    E: BatchEvaluator + Clone + Send,
    F: FnMut(GameResult) -> Result<(), T>,
    T: From<SelfPlayError>,
{
    let next_game = Arc::new(AtomicU64::new(0));
    let cancelled = Arc::new(AtomicBool::new(false));
    let available_workers = thread::available_parallelism().map_or(1, usize::from);
    let worker_count = config.concurrent_games().min(available_workers);
    let (sender, receiver) = mpsc::sync_channel(worker_count);

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let next_game = Arc::clone(&next_game);
            let cancelled = Arc::clone(&cancelled);
            let sender = sender.clone();
            let evaluator = evaluator.clone();
            workers.push(scope.spawn(move || {
                while !cancelled.load(Ordering::Relaxed) {
                    let game_id = next_game.fetch_add(1, Ordering::Relaxed);
                    if game_id >= config.games() {
                        break;
                    }
                    let result = run_one_game(config, evaluator.clone(), game_id);
                    let failed = result.is_err();
                    if failed {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                    if sender.send(result).is_err() || failed {
                        break;
                    }
                }
            }));
        }
        drop(sender);

        let mut completed = 0_u64;
        let mut failure = None;
        while let Ok(result) = receiver.recv() {
            if failure.is_some() {
                continue;
            }
            match result {
                Ok(game) => match consume(game) {
                    Ok(()) => completed += 1,
                    Err(error) => {
                        cancelled.store(true, Ordering::Relaxed);
                        failure = Some(error);
                    }
                },
                Err(error) => {
                    cancelled.store(true, Ordering::Relaxed);
                    failure = Some(T::from(error));
                }
            }
        }
        for worker in workers {
            if worker.join().is_err() && failure.is_none() {
                failure = Some(T::from(SelfPlayError::WorkerPanicked));
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        if completed != config.games() {
            return Err(T::from(SelfPlayError::WorkerPanicked));
        }
        Ok(())
    })
}

fn run_one_game<E>(
    config: SelfPlayConfig,
    evaluator: E,
    game_id: u64,
) -> Result<GameResult, SelfPlayError>
where
    E: BatchEvaluator,
{
    let seed = game_seed(config.seed(), game_id);
    let root_noise = RootNoise::new(config.dirichlet_alpha(), config.root_noise_fraction())
        .map_err(SelfPlayError::RootNoise)?;
    let mut mcts = Mcts::new(config.mcts(), evaluator);
    let mut state = State::initial(Player::P0);
    let mut pending = Vec::with_capacity(usize::from(MAX_PLIES));

    while state.outcome().is_none() {
        let ply = state.ply();
        let search_seed = stream_seed(seed, ply, 0);
        let result = mcts
            .search_with_root_noise(state, search_seed, root_noise)
            .map_err(SelfPlayError::Search)?;
        pending.push(PendingSample {
            state,
            visit_counts: *result.visit_counts(),
        });
        let action = result
            .select_action(config.temperature_for_ply(ply), stream_seed(seed, ply, 1))
            .map_err(SelfPlayError::ActionSelection)?;
        state = state
            .apply(action)
            .map_err(|_| SelfPlayError::InvalidSearchAction)?;
    }

    let outcome = state.outcome().ok_or(SelfPlayError::InvalidSearchAction)?;
    let samples = pending
        .into_iter()
        .map(|sample| {
            TrainingSample::new(
                sample.state,
                sample.visit_counts,
                game_id,
                config.model_version(),
                outcome,
            )
            .map_err(SelfPlayError::Sample)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(GameResult {
        game_id,
        outcome,
        terminal_ply: state.ply(),
        samples,
    })
}

fn build_output(games: Vec<GameResult>) -> Result<SelfPlayOutput, SelfPlayError> {
    let mut summary = SummaryAccumulator::default();
    let samples_generated = games.iter().map(|game| game.samples.len()).sum();
    let mut samples = Vec::with_capacity(samples_generated);

    for game in games {
        summary.record(&game)?;
        samples.extend(game.samples);
    }
    Ok(SelfPlayOutput {
        samples,
        summary: summary.finish()?,
    })
}
