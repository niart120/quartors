//! Self-play scheduling and training sample generation for quartors.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::{collections::VecDeque, error::Error, fmt, path::Path, thread};

use quartors_core::{MAX_PLIES, Outcome, Player, State};
use quartors_data::{DatasetError, DatasetWriter, SampleBatch, SampleError, TrainingSample};
use quartors_search::{
    ActionSelectionError, BatchEvaluator, Evaluation, EvaluationError, LeafRequest, Mcts,
    MctsConfig, RootNoise, RootNoiseError, SearchAdvance, SearchError, SearchMachine,
    SearchMachineError,
};

const DEFAULT_MAX_BUFFERED_SAMPLES: usize = 65_536;

/// Validated settings shared by blocking and cooperative self-play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfPlayConfig {
    games: u64,
    concurrent_games: usize,
    mcts: MctsConfig,
    temperature: f32,
    temperature_until_ply: u8,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
    seed: u64,
    model_version: u64,
    max_buffered_samples: usize,
}

impl SelfPlayConfig {
    /// Construct settings with the documented self-play defaults.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when no game can be scheduled, the concurrency is outside
    /// `1..=games`, or the default sample buffer cannot reserve every concurrent game.
    pub fn new(games: u64, concurrent_games: usize, mcts: MctsConfig) -> Result<Self, ConfigError> {
        if games == 0 {
            return Err(ConfigError::ZeroGames);
        }
        if concurrent_games == 0
            || u64::try_from(concurrent_games).map_or(true, |value| value > games)
        {
            return Err(ConfigError::InvalidConcurrentGames {
                games,
                concurrent_games,
            });
        }
        let config = Self {
            games,
            concurrent_games,
            mcts,
            temperature: 1.0,
            temperature_until_ply: 12,
            dirichlet_alpha: 0.3,
            root_noise_fraction: 0.25,
            seed: 0,
            model_version: 0,
            max_buffered_samples: DEFAULT_MAX_BUFFERED_SAMPLES,
        };
        config.validate_sample_buffer(DEFAULT_MAX_BUFFERED_SAMPLES)?;
        Ok(config)
    }

    /// Set the exploratory action-selection temperature and its exclusive ply limit.
    pub fn with_temperature_schedule(
        mut self,
        temperature: f32,
        temperature_until_ply: u8,
    ) -> Result<Self, ConfigError> {
        if !temperature.is_finite() || temperature < 0.0 {
            return Err(ConfigError::InvalidTemperature);
        }
        if temperature_until_ply > MAX_PLIES {
            return Err(ConfigError::InvalidTemperatureUntilPly(
                temperature_until_ply,
            ));
        }
        self.temperature = temperature;
        self.temperature_until_ply = temperature_until_ply;
        Ok(self)
    }

    /// Set Dirichlet root-noise parameters.
    pub fn with_root_noise(
        mut self,
        dirichlet_alpha: f32,
        root_noise_fraction: f32,
    ) -> Result<Self, ConfigError> {
        if !dirichlet_alpha.is_finite() || dirichlet_alpha <= 0.0 {
            return Err(ConfigError::InvalidDirichletAlpha);
        }
        if !root_noise_fraction.is_finite() || !(0.0..=1.0).contains(&root_noise_fraction) {
            return Err(ConfigError::InvalidRootNoiseFraction);
        }
        self.dirichlet_alpha = dirichlet_alpha;
        self.root_noise_fraction = root_noise_fraction;
        Ok(self)
    }

    /// Set the base seed used to derive stable per-game streams.
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Set the model version copied to every generated sample.
    #[must_use]
    pub const fn with_model_version(mut self, model_version: u64) -> Self {
        self.model_version = model_version;
        self
    }

    /// Set the bounded completed-sample capacity.
    pub fn with_max_buffered_samples(
        mut self,
        max_buffered_samples: usize,
    ) -> Result<Self, ConfigError> {
        self.validate_sample_buffer(max_buffered_samples)?;
        self.max_buffered_samples = max_buffered_samples;
        Ok(self)
    }

    fn validate_sample_buffer(&self, provided: usize) -> Result<(), ConfigError> {
        let minimum = self
            .concurrent_games
            .checked_mul(usize::from(MAX_PLIES))
            .ok_or(ConfigError::SampleBufferCapacityOverflow)?;
        if provided < minimum {
            return Err(ConfigError::SampleBufferTooSmall { minimum, provided });
        }
        Ok(())
    }

    /// Return the requested game count.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }

    /// Return the maximum number of active games.
    #[must_use]
    pub const fn concurrent_games(self) -> usize {
        self.concurrent_games
    }

    /// Return the per-move search settings.
    #[must_use]
    pub const fn mcts(self) -> MctsConfig {
        self.mcts
    }

    /// Return the action-selection temperature for `ply`.
    #[must_use]
    pub fn temperature_for_ply(self, ply: u8) -> f32 {
        if ply < self.temperature_until_ply {
            self.temperature
        } else {
            0.0
        }
    }

    /// Return the Dirichlet concentration used at every self-play root.
    #[must_use]
    pub const fn dirichlet_alpha(self) -> f32 {
        self.dirichlet_alpha
    }

    /// Return the fraction of the root prior replaced by noise.
    #[must_use]
    pub const fn root_noise_fraction(self) -> f32 {
        self.root_noise_fraction
    }

    /// Return the base seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }

    /// Return the fixed model version.
    #[must_use]
    pub const fn model_version(self) -> u64 {
        self.model_version
    }

    /// Return the maximum number of completed samples retained in memory.
    #[must_use]
    pub const fn max_buffered_samples(self) -> usize {
        self.max_buffered_samples
    }
}

/// Invalid self-play settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// At least one game is required.
    ZeroGames,
    /// Concurrency must be within `1..=games`.
    InvalidConcurrentGames {
        /// Requested total games.
        games: u64,
        /// Requested concurrent games.
        concurrent_games: usize,
    },
    /// Temperature must be finite and non-negative.
    InvalidTemperature,
    /// Temperature scheduling cannot extend beyond the maximum game length.
    InvalidTemperatureUntilPly(u8),
    /// Dirichlet alpha must be finite and positive.
    InvalidDirichletAlpha,
    /// Root-noise fraction must be finite and within `[0, 1]`.
    InvalidRootNoiseFraction,
    /// The reservation calculation overflowed the platform capacity.
    SampleBufferCapacityOverflow,
    /// The sample buffer cannot reserve every active game to its maximum length.
    SampleBufferTooSmall {
        /// Required minimum capacity.
        minimum: usize,
        /// Rejected capacity.
        provided: usize,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroGames => formatter.write_str("games must be at least 1"),
            Self::InvalidConcurrentGames {
                games,
                concurrent_games,
            } => write!(
                formatter,
                "concurrent_games must be within 1..={games}, got {concurrent_games}"
            ),
            Self::InvalidTemperature => {
                formatter.write_str("temperature must be finite and at least 0")
            }
            Self::InvalidTemperatureUntilPly(value) => write!(
                formatter,
                "temperature_until_ply must be within 0..={MAX_PLIES}, got {value}"
            ),
            Self::InvalidDirichletAlpha => {
                formatter.write_str("dirichlet_alpha must be finite and greater than 0")
            }
            Self::InvalidRootNoiseFraction => {
                formatter.write_str("root_noise_fraction must be finite and within [0, 1]")
            }
            Self::SampleBufferCapacityOverflow => {
                formatter.write_str("sample buffer reservation exceeds platform capacity")
            }
            Self::SampleBufferTooSmall { minimum, provided } => write!(
                formatter,
                "max_buffered_samples must be at least {minimum}, got {provided}"
            ),
        }
    }
}

impl Error for ConfigError {}

/// Aggregate counters for one completed self-play run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfPlaySummary {
    games_completed: u64,
    samples_generated: usize,
    p0_wins: u64,
    p1_wins: u64,
    draws: u64,
    average_plies: f32,
}

impl SelfPlaySummary {
    /// Return the number of terminal games.
    #[must_use]
    pub const fn games_completed(self) -> u64 {
        self.games_completed
    }

    /// Return the number of finalized training positions.
    #[must_use]
    pub const fn samples_generated(self) -> usize {
        self.samples_generated
    }

    /// Return games won by player zero.
    #[must_use]
    pub const fn p0_wins(self) -> u64 {
        self.p0_wins
    }

    /// Return games won by player one.
    #[must_use]
    pub const fn p1_wins(self) -> u64 {
        self.p1_wins
    }

    /// Return drawn games.
    #[must_use]
    pub const fn draws(self) -> u64 {
        self.draws
    }

    /// Return the arithmetic mean terminal ply.
    #[must_use]
    pub const fn average_plies(self) -> f32 {
        self.average_plies
    }
}

/// In-memory output of a blocking self-play run.
#[derive(Clone, Debug, PartialEq)]
pub struct SelfPlayOutput {
    samples: Vec<TrainingSample>,
    summary: SelfPlaySummary,
}

impl SelfPlayOutput {
    /// Borrow finalized samples in game-ID and trajectory order.
    #[must_use]
    pub fn samples(&self) -> &[TrainingSample] {
        &self.samples
    }

    /// Consume the output and return finalized samples.
    #[must_use]
    pub fn into_samples(self) -> Vec<TrainingSample> {
        self.samples
    }

    /// Return aggregate run counters.
    #[must_use]
    pub const fn summary(&self) -> SelfPlaySummary {
        self.summary
    }
}

/// Blocking self-play could not complete without violating a contract.
#[derive(Debug)]
pub enum SelfPlayError {
    /// Root-noise settings could not be constructed.
    RootNoise(RootNoiseError),
    /// MCTS failed for one game position.
    Search(SearchError),
    /// Temperature action selection failed.
    ActionSelection(ActionSelectionError),
    /// A generated sample violated the data contract.
    Sample(SampleError),
    /// Search returned an action rejected by the corresponding game state.
    InvalidSearchAction,
    /// A scoped game worker panicked.
    WorkerPanicked,
    /// A bounded counter exceeded its representation.
    CounterOverflow,
}

impl fmt::Display for SelfPlayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootNoise(error) => write!(formatter, "invalid root noise: {error}"),
            Self::Search(error) => write!(formatter, "self-play search failed: {error}"),
            Self::ActionSelection(error) => {
                write!(formatter, "self-play action selection failed: {error}")
            }
            Self::Sample(error) => write!(formatter, "generated sample is invalid: {error}"),
            Self::InvalidSearchAction => {
                formatter.write_str("search selected an action rejected by the game state")
            }
            Self::WorkerPanicked => formatter.write_str("self-play game worker panicked"),
            Self::CounterOverflow => formatter.write_str("self-play counter overflowed"),
        }
    }
}

impl Error for SelfPlayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RootNoise(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::ActionSelection(error) => Some(error),
            Self::Sample(error) => Some(error),
            Self::InvalidSearchAction | Self::WorkerPanicked | Self::CounterOverflow => None,
        }
    }
}

/// Dataset creation or self-play failed before publication completed.
#[derive(Debug)]
pub enum SelfPlayDatasetError {
    /// Game generation failed.
    SelfPlay(SelfPlayError),
    /// Dataset creation, append, or finalization failed.
    Dataset(DatasetError),
}

impl fmt::Display for SelfPlayDatasetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SelfPlay(error) => write!(formatter, "self-play failed: {error}"),
            Self::Dataset(error) => write!(formatter, "dataset output failed: {error}"),
        }
    }
}

impl Error for SelfPlayDatasetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SelfPlay(error) => Some(error),
            Self::Dataset(error) => Some(error),
        }
    }
}

impl From<SelfPlayError> for SelfPlayDatasetError {
    fn from(error: SelfPlayError) -> Self {
        Self::SelfPlay(error)
    }
}

#[derive(Clone, Copy, Debug)]
struct PendingSample {
    state: State,
    visit_counts: [u32; 16],
}

#[derive(Debug)]
struct GameResult {
    game_id: u64,
    outcome: Outcome,
    terminal_ply: u8,
    samples: Vec<TrainingSample>,
}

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

/// Generate blocking self-play games and publish them as one format-v1 dataset.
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

#[derive(Clone, Copy, Default)]
struct SummaryAccumulator {
    games_completed: u64,
    samples_generated: usize,
    p0_wins: u64,
    p1_wins: u64,
    draws: u64,
    total_plies: u64,
}

impl SummaryAccumulator {
    fn record(&mut self, game: &GameResult) -> Result<(), SelfPlayError> {
        self.games_completed = self
            .games_completed
            .checked_add(1)
            .ok_or(SelfPlayError::CounterOverflow)?;
        self.samples_generated = self
            .samples_generated
            .checked_add(game.samples.len())
            .ok_or(SelfPlayError::CounterOverflow)?;
        match game.outcome {
            Outcome::P0Win => self.p0_wins += 1,
            Outcome::P1Win => self.p1_wins += 1,
            Outcome::Draw => self.draws += 1,
        }
        self.total_plies = self
            .total_plies
            .checked_add(u64::from(game.terminal_ply))
            .ok_or(SelfPlayError::CounterOverflow)?;
        Ok(())
    }

    fn finish(self) -> Result<SelfPlaySummary, SelfPlayError> {
        if self.games_completed == 0 {
            return Err(SelfPlayError::WorkerPanicked);
        }
        Ok(SelfPlaySummary {
            games_completed: self.games_completed,
            samples_generated: self.samples_generated,
            p0_wins: self.p0_wins,
            p1_wins: self.p1_wins,
            draws: self.draws,
            average_plies: self.total_plies as f32 / self.games_completed as f32,
        })
    }
}

/// One externally evaluated batch of non-terminal search leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct InferenceBatch {
    id: u64,
    states: Vec<State>,
    model_slots: Vec<u8>,
}

impl InferenceBatch {
    /// Return the session-local batch identifier.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Return the number of inference rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Return whether this batch contains no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// Borrow non-terminal states in submission order.
    #[must_use]
    pub fn states(&self) -> &[State] {
        &self.states
    }

    /// Borrow model slots in submission order. Self-play always uses slot zero.
    #[must_use]
    pub fn model_slots(&self) -> &[u8] {
        &self.model_slots
    }
}

/// Observable cooperative-session counters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelfPlayProgress {
    games_started: u64,
    games_completed: u64,
    active_games: usize,
    buffered_samples: usize,
    waiting_for_inference: usize,
    has_outstanding_batch: bool,
}

impl SelfPlayProgress {
    /// Return the number of allocated stable game IDs.
    #[must_use]
    pub const fn games_started(self) -> u64 {
        self.games_started
    }

    /// Return the number of terminal games.
    #[must_use]
    pub const fn games_completed(self) -> u64 {
        self.games_completed
    }

    /// Return the number of games currently holding state.
    #[must_use]
    pub const fn active_games(self) -> usize {
        self.active_games
    }

    /// Return finalized samples awaiting drain.
    #[must_use]
    pub const fn buffered_samples(self) -> usize {
        self.buffered_samples
    }

    /// Return active searches waiting for an external evaluation.
    #[must_use]
    pub const fn waiting_for_inference(self) -> usize {
        self.waiting_for_inference
    }

    /// Return whether a returned batch must be submitted.
    #[must_use]
    pub const fn has_outstanding_batch(self) -> bool {
        self.has_outstanding_batch
    }
}

/// Invalid operation or evaluation at the cooperative self-play boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionError {
    /// At least one row must be allowed in a requested batch.
    ZeroMaxBatchSize,
    /// A previously returned batch must be submitted first.
    BatchOutstanding {
        /// Outstanding session batch ID.
        batch_id: u64,
    },
    /// Submitted batch ID did not match the outstanding batch.
    BatchIdMismatch {
        /// Outstanding batch ID.
        expected: u64,
        /// Submitted batch ID.
        received: u64,
    },
    /// A batch was submitted successfully and cannot be submitted twice.
    BatchAlreadySubmitted {
        /// Previously accepted batch ID.
        batch_id: u64,
    },
    /// No outstanding or completed batch has this ID.
    UnknownBatch {
        /// Unrecognized batch ID.
        batch_id: u64,
    },
    /// One evaluation is required for every batch row.
    EvaluationCountMismatch {
        /// Required row count.
        expected: usize,
        /// Submitted evaluation count.
        received: usize,
    },
    /// An evaluation was not finite or its value was outside `[-1, 1]`.
    InvalidEvaluation(EvaluationError),
    /// A cooperative search failed.
    Search(SearchMachineError),
    /// Root-noise settings could not be constructed.
    RootNoise(RootNoiseError),
    /// Temperature action selection failed.
    ActionSelection(ActionSelectionError),
    /// A generated sample violated the data contract.
    Sample(SampleError),
    /// Search returned an action rejected by its root state.
    InvalidSearchAction,
    /// Summary was requested before all configured games reached terminal states.
    NotFinished,
    /// A non-recoverable scheduler or search failure already ended the session.
    SessionFailed,
    /// A session-local identifier or counter overflowed.
    CounterOverflow,
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroMaxBatchSize => formatter.write_str("max_batch_size must be at least 1"),
            Self::BatchOutstanding { batch_id } => {
                write!(formatter, "batch {batch_id} is still awaiting inference")
            }
            Self::BatchIdMismatch { expected, received } => write!(
                formatter,
                "batch ID mismatch: expected {expected}, received {received}"
            ),
            Self::BatchAlreadySubmitted { batch_id } => {
                write!(formatter, "batch {batch_id} was already submitted")
            }
            Self::UnknownBatch { batch_id } => write!(formatter, "batch {batch_id} is unknown"),
            Self::EvaluationCountMismatch { expected, received } => write!(
                formatter,
                "evaluation count mismatch: expected {expected}, received {received}"
            ),
            Self::InvalidEvaluation(error) => write!(formatter, "invalid inference: {error}"),
            Self::Search(error) => write!(formatter, "cooperative search failed: {error}"),
            Self::RootNoise(error) => write!(formatter, "invalid root noise: {error}"),
            Self::ActionSelection(error) => {
                write!(formatter, "self-play action selection failed: {error}")
            }
            Self::Sample(error) => write!(formatter, "generated sample is invalid: {error}"),
            Self::InvalidSearchAction => {
                formatter.write_str("search selected an action rejected by the game state")
            }
            Self::NotFinished => formatter.write_str("self-play session is not finished"),
            Self::SessionFailed => formatter.write_str("self-play session has failed"),
            Self::CounterOverflow => formatter.write_str("self-play session counter overflowed"),
        }
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidEvaluation(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::RootNoise(error) => Some(error),
            Self::ActionSelection(error) => Some(error),
            Self::Sample(error) => Some(error),
            _ => None,
        }
    }
}

struct ActiveGame {
    game_id: u64,
    seed: u64,
    state: State,
    pending: Vec<PendingSample>,
    search: Option<SearchMachine>,
    waiting: Option<LeafRequest>,
}

impl ActiveGame {
    fn new(config: SelfPlayConfig, game_id: u64) -> Self {
        Self {
            game_id,
            seed: game_seed(config.seed(), game_id),
            state: State::initial(Player::P0),
            pending: Vec::with_capacity(usize::from(MAX_PLIES)),
            search: None,
            waiting: None,
        }
    }

    fn advance(&mut self, config: SelfPlayConfig) -> Result<Option<GameResult>, SessionError> {
        if self.waiting.is_some() {
            return Ok(None);
        }
        loop {
            if self.search.is_none() {
                let noise = RootNoise::new(config.dirichlet_alpha(), config.root_noise_fraction())
                    .map_err(SessionError::RootNoise)?;
                self.search = Some(
                    SearchMachine::new_with_root_noise(
                        self.state,
                        config.mcts(),
                        stream_seed(self.seed, self.state.ply(), 0),
                        noise,
                    )
                    .map_err(SessionError::Search)?,
                );
            }
            match self
                .search
                .as_mut()
                .ok_or(SessionError::InvalidSearchAction)?
                .advance()
                .map_err(SessionError::Search)?
            {
                SearchAdvance::EvaluationRequired(request) => {
                    self.waiting = Some(request);
                    return Ok(None);
                }
                SearchAdvance::Complete(result) => {
                    let ply = self.state.ply();
                    self.pending.push(PendingSample {
                        state: self.state,
                        visit_counts: *result.visit_counts(),
                    });
                    let action = result
                        .select_action(
                            config.temperature_for_ply(ply),
                            stream_seed(self.seed, ply, 1),
                        )
                        .map_err(SessionError::ActionSelection)?;
                    self.state = self
                        .state
                        .apply(action)
                        .map_err(|_| SessionError::InvalidSearchAction)?;
                    self.search = None;
                    if let Some(outcome) = self.state.outcome() {
                        let samples = std::mem::take(&mut self.pending)
                            .into_iter()
                            .map(|sample| {
                                TrainingSample::new(
                                    sample.state,
                                    sample.visit_counts,
                                    self.game_id,
                                    config.model_version(),
                                    outcome,
                                )
                                .map_err(SessionError::Sample)
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        return Ok(Some(GameResult {
                            game_id: self.game_id,
                            outcome,
                            terminal_ply: self.state.ply(),
                            samples,
                        }));
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct OutstandingBatch {
    id: u64,
    rows: Vec<(u64, u64)>,
}

/// Single-owner cooperative self-play state machine for external batched inference.
pub struct SelfPlaySession {
    config: SelfPlayConfig,
    games_started: u64,
    active: Vec<ActiveGame>,
    buffered: VecDeque<TrainingSample>,
    summary: SummaryAccumulator,
    next_batch_id: u64,
    outstanding: Option<OutstandingBatch>,
    last_submitted_batch: Option<u64>,
    failed: Option<SessionError>,
}

impl SelfPlaySession {
    /// Create a session without starting games or invoking external code.
    #[must_use]
    pub fn new(config: SelfPlayConfig) -> Self {
        Self {
            config,
            games_started: 0,
            active: Vec::with_capacity(config.concurrent_games()),
            buffered: VecDeque::new(),
            summary: SummaryAccumulator::default(),
            next_batch_id: 1,
            outstanding: None,
            last_submitted_batch: None,
            failed: None,
        }
    }

    /// Return whether all configured games reached terminal states.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.summary.games_completed == self.config.games()
            && self.active.is_empty()
            && self.outstanding.is_none()
    }

    /// Return current scheduler, inference, and buffer counters.
    #[must_use]
    pub fn progress(&self) -> SelfPlayProgress {
        SelfPlayProgress {
            games_started: self.games_started,
            games_completed: self.summary.games_completed,
            active_games: self.active.len(),
            buffered_samples: self.buffered.len(),
            waiting_for_inference: self
                .active
                .iter()
                .filter(|game| game.waiting.is_some())
                .count(),
            has_outstanding_batch: self.outstanding.is_some(),
        }
    }

    /// Advance games and return at most `max_batch_size` non-terminal search leaves.
    pub fn next_inference_batch(
        &mut self,
        max_batch_size: usize,
    ) -> Result<Option<InferenceBatch>, SessionError> {
        self.ensure_operational()?;
        if max_batch_size == 0 {
            return Err(SessionError::ZeroMaxBatchSize);
        }
        if let Some(batch) = &self.outstanding {
            return Err(SessionError::BatchOutstanding { batch_id: batch.id });
        }

        loop {
            if let Err(error) = self.start_games() {
                return Err(self.fail(error));
            }
            let mut completed_any = false;
            let mut index = 0;
            while index < self.active.len() {
                match self.active[index].advance(self.config) {
                    Ok(Some(game)) => {
                        if self.summary.record(&game).is_err() {
                            return Err(self.fail(SessionError::CounterOverflow));
                        }
                        self.buffered.extend(game.samples);
                        self.active.remove(index);
                        completed_any = true;
                    }
                    Ok(None) => index += 1,
                    Err(error) => return Err(self.fail(error)),
                }
            }
            if completed_any {
                continue;
            }
            break;
        }

        let rows = self
            .active
            .iter()
            .filter_map(|game| {
                game.waiting
                    .map(|request| (game.game_id, request.request_id(), request.state()))
            })
            .take(max_batch_size)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Ok(None);
        }
        let id = self.next_batch_id;
        self.next_batch_id = self
            .next_batch_id
            .checked_add(1)
            .ok_or(SessionError::CounterOverflow)?;
        let states = rows.iter().map(|row| row.2).collect::<Vec<_>>();
        self.outstanding = Some(OutstandingBatch {
            id,
            rows: rows.iter().map(|row| (row.0, row.1)).collect(),
        });
        Ok(Some(InferenceBatch {
            id,
            model_slots: vec![0; states.len()],
            states,
        }))
    }

    /// Submit one validated evaluation for every outstanding batch row.
    pub fn submit_inference(
        &mut self,
        batch_id: u64,
        evaluations: &[Evaluation],
    ) -> Result<(), SessionError> {
        self.ensure_operational()?;
        let outstanding = match self.outstanding.as_ref() {
            Some(outstanding) => outstanding,
            None if self.last_submitted_batch == Some(batch_id) => {
                return Err(SessionError::BatchAlreadySubmitted { batch_id });
            }
            None => return Err(SessionError::UnknownBatch { batch_id }),
        };
        if outstanding.id != batch_id {
            return Err(SessionError::BatchIdMismatch {
                expected: outstanding.id,
                received: batch_id,
            });
        }
        if evaluations.len() != outstanding.rows.len() {
            return Err(SessionError::EvaluationCountMismatch {
                expected: outstanding.rows.len(),
                received: evaluations.len(),
            });
        }
        for (index, ((game_id, _), evaluation)) in
            outstanding.rows.iter().zip(evaluations).enumerate()
        {
            let game = self
                .active
                .iter()
                .find(|game| game.game_id == *game_id)
                .ok_or(SessionError::InvalidSearchAction)?;
            let state = game
                .waiting
                .ok_or(SessionError::InvalidSearchAction)?
                .state();
            evaluation
                .validate_for(&state, index)
                .map_err(SessionError::InvalidEvaluation)?;
        }
        let rows = outstanding.rows.clone();
        for ((game_id, request_id), evaluation) in rows.into_iter().zip(evaluations) {
            let game = self
                .active
                .iter_mut()
                .find(|game| game.game_id == game_id)
                .ok_or(SessionError::InvalidSearchAction)?;
            let submitted = game
                .search
                .as_mut()
                .ok_or(SessionError::InvalidSearchAction)?
                .submit_evaluations(request_id, std::slice::from_ref(evaluation))
                .map_err(SessionError::Search);
            if let Err(error) = submitted {
                return Err(self.fail(error));
            }
            game.waiting = None;
        }
        self.outstanding = None;
        self.last_submitted_batch = Some(batch_id);
        Ok(())
    }

    /// Remove up to `max_samples` finalized samples from the bounded buffer.
    pub fn drain_samples(
        &mut self,
        max_samples: Option<usize>,
    ) -> Result<Option<SampleBatch>, SessionError> {
        self.ensure_operational()?;
        let count = max_samples
            .unwrap_or(self.buffered.len())
            .min(self.buffered.len());
        if count == 0 {
            return Ok(None);
        }
        Ok(Some(SampleBatch::from_samples(
            self.buffered.drain(..count).collect(),
        )))
    }

    /// Return the final summary after every configured game completes.
    pub fn finish(&self) -> Result<SelfPlaySummary, SessionError> {
        self.ensure_operational()?;
        if !self.is_finished() {
            return Err(SessionError::NotFinished);
        }
        self.summary
            .finish()
            .map_err(|_| SessionError::CounterOverflow)
    }

    fn start_games(&mut self) -> Result<(), SessionError> {
        while self.games_started < self.config.games()
            && self.active.len() < self.config.concurrent_games()
        {
            let reserved = self
                .active
                .len()
                .checked_add(1)
                .and_then(|games| games.checked_mul(usize::from(MAX_PLIES)))
                .and_then(|samples| samples.checked_add(self.buffered.len()))
                .ok_or(SessionError::CounterOverflow)?;
            if reserved > self.config.max_buffered_samples() {
                break;
            }
            let game_id = self.games_started;
            self.games_started = self
                .games_started
                .checked_add(1)
                .ok_or(SessionError::CounterOverflow)?;
            self.active.push(ActiveGame::new(self.config, game_id));
        }
        Ok(())
    }

    fn ensure_operational(&self) -> Result<(), SessionError> {
        if self.failed.is_some() {
            Err(SessionError::SessionFailed)
        } else {
            Ok(())
        }
    }

    fn fail(&mut self, error: SessionError) -> SessionError {
        self.failed = Some(error);
        error
    }
}

fn game_seed(base_seed: u64, game_id: u64) -> u64 {
    mix_seed(base_seed ^ game_id.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

fn stream_seed(game_seed: u64, ply: u8, stream: u64) -> u64 {
    mix_seed(game_seed ^ u64::from(ply).wrapping_mul(2) ^ stream)
}

fn mix_seed(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use quartors_search::MctsConfig;

    use super::{ConfigError, SelfPlayConfig};

    #[test]
    fn config_validates_boundaries_and_applies_the_temperature_schedule() {
        let mcts = MctsConfig::new(8, 1.25, None).unwrap();
        let config = SelfPlayConfig::new(4, 2, mcts)
            .unwrap()
            .with_temperature_schedule(0.75, 12)
            .unwrap()
            .with_root_noise(0.4, 0.2)
            .unwrap()
            .with_seed(91)
            .with_model_version(7)
            .with_max_buffered_samples(64)
            .unwrap();

        assert_eq!(config.games(), 4);
        assert_eq!(config.concurrent_games(), 2);
        assert_eq!(config.mcts(), mcts);
        assert_eq!(config.temperature_for_ply(11), 0.75);
        assert_eq!(config.temperature_for_ply(12), 0.0);
        assert_eq!(config.dirichlet_alpha(), 0.4);
        assert_eq!(config.root_noise_fraction(), 0.2);
        assert_eq!(config.seed(), 91);
        assert_eq!(config.model_version(), 7);
        assert_eq!(config.max_buffered_samples(), 64);

        assert_eq!(SelfPlayConfig::new(0, 1, mcts), Err(ConfigError::ZeroGames));
        assert_eq!(
            SelfPlayConfig::new(2, 0, mcts),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 0,
            })
        );
        assert_eq!(
            SelfPlayConfig::new(2, 3, mcts),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 3,
            })
        );
        assert_eq!(
            config.with_temperature_schedule(f32::NAN, 12),
            Err(ConfigError::InvalidTemperature)
        );
        assert_eq!(
            config.with_temperature_schedule(1.0, 33),
            Err(ConfigError::InvalidTemperatureUntilPly(33))
        );
        assert_eq!(
            config.with_root_noise(0.0, 0.25),
            Err(ConfigError::InvalidDirichletAlpha)
        );
        assert_eq!(
            config.with_root_noise(0.3, 1.01),
            Err(ConfigError::InvalidRootNoiseFraction)
        );
        assert_eq!(
            config.with_max_buffered_samples(63),
            Err(ConfigError::SampleBufferTooSmall {
                minimum: 64,
                provided: 63,
            })
        );
    }
}
