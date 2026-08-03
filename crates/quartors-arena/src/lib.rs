//! Paired evaluation matches between quartors agents.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::{error::Error, fmt, thread};

use quartors_core::{Action, MAX_PLIES, Outcome, Player, State};
use quartors_search::{
    ActionSelectionError, Evaluation, EvaluationError, InferenceBatch, InferenceBatchError,
    LeafRequest, Mcts, MctsConfig, RolloutConfigError, RolloutEvaluator, SearchAdvance,
    SearchError, SearchMachine, SearchMachineError, SearchResult,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// One of the agent implementations supported by Arena.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentSpec {
    /// Uniformly choose one legal action.
    Random,
    /// Run MCTS with a seeded random-rollout evaluator.
    RolloutMcts {
        /// Per-move search settings.
        mcts: MctsConfig,
        /// Number of random playouts averaged for each evaluated leaf.
        rollouts_per_leaf: u32,
    },
    /// Run MCTS through the cooperative external-evaluation protocol.
    ExternalMcts {
        /// Model-routing value copied to every inference row for this agent.
        model_slot: u8,
        /// Per-move search settings.
        mcts: MctsConfig,
    },
}

impl AgentSpec {
    /// Construct a uniformly random legal-action agent.
    #[must_use]
    pub const fn random() -> Self {
        Self::Random
    }

    /// Construct a rollout-evaluated MCTS agent.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::ZeroRolloutsPerLeaf`] when no rollout was requested.
    pub const fn rollout_mcts(
        mcts: MctsConfig,
        rollouts_per_leaf: u32,
    ) -> Result<Self, ConfigError> {
        if rollouts_per_leaf == 0 {
            return Err(ConfigError::ZeroRolloutsPerLeaf);
        }
        Ok(Self::RolloutMcts {
            mcts,
            rollouts_per_leaf,
        })
    }

    /// Construct an externally evaluated MCTS agent.
    #[must_use]
    pub const fn external_mcts(model_slot: u8, mcts: MctsConfig) -> Self {
        Self::ExternalMcts { model_slot, mcts }
    }

    /// Return a stable diagnostic name for the selected implementation.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::RolloutMcts { .. } => "rollout_mcts",
            Self::ExternalMcts { .. } => "external_mcts",
        }
    }

    /// Return the MCTS settings for search-based agents.
    #[must_use]
    pub const fn mcts(&self) -> Option<MctsConfig> {
        match self {
            Self::Random => None,
            Self::RolloutMcts { mcts, .. } | Self::ExternalMcts { mcts, .. } => Some(*mcts),
        }
    }

    /// Return the rollout count for a rollout-evaluated agent.
    #[must_use]
    pub const fn rollouts_per_leaf(&self) -> Option<u32> {
        match self {
            Self::RolloutMcts {
                rollouts_per_leaf, ..
            } => Some(*rollouts_per_leaf),
            Self::Random | Self::ExternalMcts { .. } => None,
        }
    }

    /// Return the model slot for an externally evaluated agent.
    #[must_use]
    pub const fn model_slot(&self) -> Option<u8> {
        match self {
            Self::ExternalMcts { model_slot, .. } => Some(*model_slot),
            Self::Random | Self::RolloutMcts { .. } => None,
        }
    }
}

/// Validated scheduling settings shared by blocking and cooperative Arena runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArenaConfig {
    games: u64,
    concurrent_games: usize,
    seed: u64,
    paired_roles: bool,
}

impl ArenaConfig {
    /// Construct Arena scheduling settings.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when no game can be scheduled, concurrency is outside
    /// `1..=games`, or paired roles were requested with an odd game count.
    pub fn new(
        games: u64,
        concurrent_games: usize,
        paired_roles: bool,
    ) -> Result<Self, ConfigError> {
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
        if paired_roles && !games.is_multiple_of(2) {
            return Err(ConfigError::OddPairedGames(games));
        }
        Ok(Self {
            games,
            concurrent_games,
            seed: 0,
            paired_roles,
        })
    }

    /// Set the base seed used for pair- and role-specific game streams.
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Return the requested number of games.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }

    /// Return the maximum number of active games.
    #[must_use]
    pub const fn concurrent_games(self) -> usize {
        self.concurrent_games
    }

    /// Return the base seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }

    /// Return whether adjacent games form role-swapped pairs.
    #[must_use]
    pub const fn paired_roles(self) -> bool {
        self.paired_roles
    }
}

/// Invalid Arena configuration.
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
    /// Paired roles require an even number of games.
    OddPairedGames(u64),
    /// A rollout MCTS evaluator needs at least one rollout per leaf.
    ZeroRolloutsPerLeaf,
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
            Self::OddPairedGames(games) => write!(
                formatter,
                "paired_roles requires an even game count, got {games}"
            ),
            Self::ZeroRolloutsPerLeaf => {
                formatter.write_str("rollouts_per_leaf must be at least 1")
            }
        }
    }
}

impl Error for ConfigError {}

/// Aggregate counters for one completed Arena run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArenaResult {
    games: u64,
    agent_a_wins: u64,
    agent_b_wins: u64,
    draws: u64,
    agent_a_as_p0_wins: u64,
    agent_a_as_p1_wins: u64,
    agent_b_as_p0_wins: u64,
    agent_b_as_p1_wins: u64,
    average_plies: f64,
}

impl ArenaResult {
    /// Return the number of completed games.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }

    /// Return games won by agent A.
    #[must_use]
    pub const fn agent_a_wins(self) -> u64 {
        self.agent_a_wins
    }

    /// Return games won by agent B.
    #[must_use]
    pub const fn agent_b_wins(self) -> u64 {
        self.agent_b_wins
    }

    /// Return drawn games.
    #[must_use]
    pub const fn draws(self) -> u64 {
        self.draws
    }

    /// Return games agent A won while assigned player zero.
    #[must_use]
    pub const fn agent_a_as_p0_wins(self) -> u64 {
        self.agent_a_as_p0_wins
    }

    /// Return games agent A won while assigned player one.
    #[must_use]
    pub const fn agent_a_as_p1_wins(self) -> u64 {
        self.agent_a_as_p1_wins
    }

    /// Return games agent B won while assigned player zero.
    #[must_use]
    pub const fn agent_b_as_p0_wins(self) -> u64 {
        self.agent_b_as_p0_wins
    }

    /// Return games agent B won while assigned player one.
    #[must_use]
    pub const fn agent_b_as_p1_wins(self) -> u64 {
        self.agent_b_as_p1_wins
    }

    /// Return the arithmetic mean terminal ply.
    #[must_use]
    pub const fn average_plies(self) -> f64 {
        self.average_plies
    }
}

/// A blocking Arena run could not complete without violating a contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArenaError {
    /// Cooperative external evaluation must use [`ArenaSession`].
    ExternalAgentRequiresSession,
    /// A non-terminal state unexpectedly reported no legal action.
    NoLegalActions,
    /// An agent returned an action rejected by the corresponding state.
    InvalidAgentAction,
    /// A rollout evaluator could not be constructed from an agent specification.
    RolloutConfiguration(RolloutConfigError),
    /// A built-in MCTS search failed.
    Search(SearchError),
    /// A completed search could not choose a maximum-visit action.
    ActionSelection(ActionSelectionError),
    /// A scoped game worker panicked.
    WorkerPanicked,
    /// A result counter exceeded its representation.
    CounterOverflow,
}

impl fmt::Display for ArenaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExternalAgentRequiresSession => {
                formatter.write_str("external MCTS agents require ArenaSession")
            }
            Self::NoLegalActions => {
                formatter.write_str("non-terminal Arena state has no legal actions")
            }
            Self::InvalidAgentAction => {
                formatter.write_str("Arena agent selected an illegal action")
            }
            Self::RolloutConfiguration(error) => {
                write!(formatter, "invalid Arena rollout evaluator: {error}")
            }
            Self::Search(error) => write!(formatter, "Arena search failed: {error}"),
            Self::ActionSelection(error) => {
                write!(formatter, "Arena action selection failed: {error}")
            }
            Self::WorkerPanicked => formatter.write_str("Arena game worker panicked"),
            Self::CounterOverflow => formatter.write_str("Arena result counter overflowed"),
        }
    }
}

impl Error for ArenaError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RolloutConfiguration(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::ActionSelection(error) => Some(error),
            _ => None,
        }
    }
}

enum BuiltInAgent {
    Random,
    Rollout(Box<Mcts<RolloutEvaluator>>),
}

impl BuiltInAgent {
    fn new(spec: &AgentSpec) -> Result<Self, ArenaError> {
        match spec {
            AgentSpec::Random => Ok(Self::Random),
            AgentSpec::RolloutMcts {
                mcts,
                rollouts_per_leaf,
            } => Ok(Self::Rollout(Box::new(Mcts::new(
                *mcts,
                RolloutEvaluator::new(*rollouts_per_leaf, MAX_PLIES)
                    .map_err(ArenaError::RolloutConfiguration)?,
            )))),
            AgentSpec::ExternalMcts { .. } => Err(ArenaError::ExternalAgentRequiresSession),
        }
    }

    fn select_action(
        &mut self,
        state: State,
        seed: u64,
        random_rng: &mut ChaCha8Rng,
    ) -> Result<Action, ArenaError> {
        match self {
            Self::Random => {
                let legal = state.legal_actions();
                let index = random_rng.random_range(0..legal.len());
                legal
                    .into_iter()
                    .nth(index)
                    .ok_or(ArenaError::NoLegalActions)
            }
            Self::Rollout(mcts) => {
                let result = mcts.search(state, seed).map_err(ArenaError::Search)?;
                select_arena_action(&result, seed).map_err(ArenaError::ActionSelection)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct CompletedGame {
    assignment: GameAssignment,
    outcome: Outcome,
    terminal_ply: u8,
}

#[derive(Default)]
struct ResultAccumulator {
    games: u64,
    agent_a_wins: u64,
    agent_b_wins: u64,
    draws: u64,
    agent_a_as_p0_wins: u64,
    agent_a_as_p1_wins: u64,
    agent_b_as_p0_wins: u64,
    agent_b_as_p1_wins: u64,
    total_plies: u128,
}

impl ResultAccumulator {
    fn record(&mut self, game: CompletedGame) -> Result<(), ArenaError> {
        self.games = self
            .games
            .checked_add(1)
            .ok_or(ArenaError::CounterOverflow)?;
        self.total_plies = self
            .total_plies
            .checked_add(u128::from(game.terminal_ply))
            .ok_or(ArenaError::CounterOverflow)?;
        let agent_a_won = match game.outcome {
            Outcome::Draw => {
                self.draws = self
                    .draws
                    .checked_add(1)
                    .ok_or(ArenaError::CounterOverflow)?;
                return Ok(());
            }
            Outcome::P0Win => game.assignment.agent_a_role() == Player::P0,
            Outcome::P1Win => game.assignment.agent_a_role() == Player::P1,
        };
        if agent_a_won {
            self.agent_a_wins = self
                .agent_a_wins
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
            let role_count = if game.assignment.agent_a_role() == Player::P0 {
                &mut self.agent_a_as_p0_wins
            } else {
                &mut self.agent_a_as_p1_wins
            };
            *role_count = role_count
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
        } else {
            self.agent_b_wins = self
                .agent_b_wins
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
            let role_count = if game.assignment.agent_a_role() == Player::P0 {
                &mut self.agent_b_as_p1_wins
            } else {
                &mut self.agent_b_as_p0_wins
            };
            *role_count = role_count
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
        }
        Ok(())
    }

    fn finish(&self) -> Result<ArenaResult, ArenaError> {
        if self.games == 0 {
            return Err(ArenaError::CounterOverflow);
        }
        Ok(ArenaResult {
            games: self.games,
            agent_a_wins: self.agent_a_wins,
            agent_b_wins: self.agent_b_wins,
            draws: self.draws,
            agent_a_as_p0_wins: self.agent_a_as_p0_wins,
            agent_a_as_p1_wins: self.agent_a_as_p1_wins,
            agent_b_as_p0_wins: self.agent_b_as_p0_wins,
            agent_b_as_p1_wins: self.agent_b_as_p1_wins,
            average_plies: self.total_plies as f64 / self.games as f64,
        })
    }
}

enum SessionAgent {
    Random,
    Rollout(Box<Mcts<RolloutEvaluator>>),
    External { model_slot: u8, mcts: MctsConfig },
}

impl SessionAgent {
    fn new(spec: &AgentSpec) -> Result<Self, SessionError> {
        match spec {
            AgentSpec::Random => Ok(Self::Random),
            AgentSpec::RolloutMcts {
                mcts,
                rollouts_per_leaf,
            } => Ok(Self::Rollout(Box::new(Mcts::new(
                *mcts,
                RolloutEvaluator::new(*rollouts_per_leaf, MAX_PLIES)
                    .map_err(SessionError::RolloutConfiguration)?,
            )))),
            AgentSpec::ExternalMcts { model_slot, mcts } => Ok(Self::External {
                model_slot: *model_slot,
                mcts: *mcts,
            }),
        }
    }

    fn select_builtin_action(
        &mut self,
        state: State,
        seed: u64,
        random_rng: &mut ChaCha8Rng,
    ) -> Result<Option<Action>, SessionError> {
        match self {
            Self::Random => {
                let legal = state.legal_actions();
                let index = random_rng.random_range(0..legal.len());
                legal
                    .into_iter()
                    .nth(index)
                    .map(Some)
                    .ok_or(SessionError::NoLegalActions)
            }
            Self::Rollout(mcts) => {
                let result = mcts.search(state, seed).map_err(SessionError::Search)?;
                select_arena_action(&result, seed)
                    .map(Some)
                    .map_err(SessionError::ActionSelection)
            }
            Self::External { .. } => Ok(None),
        }
    }

    const fn external_spec(&self) -> Option<(u8, MctsConfig)> {
        match self {
            Self::External { model_slot, mcts } => Some((*model_slot, *mcts)),
            Self::Random | Self::Rollout(_) => None,
        }
    }
}

struct ActiveArenaGame {
    game_id: u64,
    assignment: GameAssignment,
    state: State,
    random_rng: ChaCha8Rng,
    agent_a: SessionAgent,
    agent_b: SessionAgent,
    search: Option<SearchMachine>,
    waiting: Option<(u8, LeafRequest)>,
}

impl ActiveArenaGame {
    fn new(
        game_id: u64,
        assignment: GameAssignment,
        agent_a: &AgentSpec,
        agent_b: &AgentSpec,
    ) -> Result<Self, SessionError> {
        Ok(Self {
            game_id,
            assignment,
            state: State::initial(Player::P0),
            random_rng: ChaCha8Rng::seed_from_u64(assignment.seed()),
            agent_a: SessionAgent::new(agent_a)?,
            agent_b: SessionAgent::new(agent_b)?,
            search: None,
            waiting: None,
        })
    }

    fn advance(&mut self) -> Result<Option<CompletedGame>, SessionError> {
        if self.waiting.is_some() {
            return Ok(None);
        }
        loop {
            let actor = self.state.actor().ok_or(SessionError::InvalidAgentAction)?;
            let agent = if actor == self.assignment.agent_a_role() {
                &mut self.agent_a
            } else {
                &mut self.agent_b
            };
            let seed = move_seed(self.assignment.seed(), self.state.ply(), actor);
            if let Some(action) =
                agent.select_builtin_action(self.state, seed, &mut self.random_rng)?
            {
                if let Some(completed) = self.apply_action(action)? {
                    return Ok(Some(completed));
                }
                continue;
            }

            let (model_slot, mcts) = agent
                .external_spec()
                .ok_or(SessionError::InvalidAgentAction)?;
            if self.search.is_none() {
                self.search =
                    Some(new_arena_search(self.state, mcts, seed).map_err(SessionError::Machine)?);
            }
            match self
                .search
                .as_mut()
                .ok_or(SessionError::InvalidAgentAction)?
                .advance()
                .map_err(SessionError::Machine)?
            {
                SearchAdvance::EvaluationRequired(request) => {
                    self.waiting = Some((model_slot, request));
                    return Ok(None);
                }
                SearchAdvance::Complete(result) => {
                    let action = select_arena_action(&result, seed)
                        .map_err(SessionError::ActionSelection)?;
                    self.search = None;
                    if let Some(completed) = self.apply_action(action)? {
                        return Ok(Some(completed));
                    }
                }
            }
        }
    }

    fn apply_action(&mut self, action: Action) -> Result<Option<CompletedGame>, SessionError> {
        self.state = self
            .state
            .apply(action)
            .map_err(|_| SessionError::InvalidAgentAction)?;
        Ok(self.state.outcome().map(|outcome| CompletedGame {
            assignment: self.assignment,
            outcome,
            terminal_ply: self.state.ply(),
        }))
    }
}

#[derive(Clone, Debug)]
struct OutstandingBatch {
    id: u64,
    rows: Vec<(u64, u64)>,
}

/// Invalid operation or evaluation at the cooperative Arena boundary.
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
    /// A terminal state reached the shared inference-batch boundary.
    InferenceBatch(InferenceBatchError),
    /// A rollout evaluator could not be constructed.
    RolloutConfiguration(RolloutConfigError),
    /// A built-in MCTS search failed.
    Search(SearchError),
    /// An external MCTS state-machine operation failed.
    Machine(SearchMachineError),
    /// A completed search could not choose a maximum-visit action.
    ActionSelection(ActionSelectionError),
    /// A non-terminal state unexpectedly reported no legal action.
    NoLegalActions,
    /// An agent returned an action rejected by the corresponding state.
    InvalidAgentAction,
    /// Summary was requested before every configured game completed.
    NotFinished,
    /// A non-recoverable scheduler or search failure already ended the session.
    SessionFailed,
    /// A session-local identifier or result counter overflowed.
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
            Self::InferenceBatch(error) => write!(formatter, "invalid inference batch: {error}"),
            Self::RolloutConfiguration(error) => {
                write!(formatter, "invalid Arena rollout evaluator: {error}")
            }
            Self::Search(error) => write!(formatter, "Arena search failed: {error}"),
            Self::Machine(error) => write!(formatter, "cooperative Arena search failed: {error}"),
            Self::ActionSelection(error) => {
                write!(formatter, "Arena action selection failed: {error}")
            }
            Self::NoLegalActions => {
                formatter.write_str("non-terminal Arena state has no legal actions")
            }
            Self::InvalidAgentAction => {
                formatter.write_str("Arena agent selected an illegal action")
            }
            Self::NotFinished => formatter.write_str("Arena session is not finished"),
            Self::SessionFailed => formatter.write_str("Arena session has failed"),
            Self::CounterOverflow => formatter.write_str("Arena session counter overflowed"),
        }
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidEvaluation(error) => Some(error),
            Self::InferenceBatch(error) => Some(error),
            Self::RolloutConfiguration(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::Machine(error) => Some(error),
            Self::ActionSelection(error) => Some(error),
            _ => None,
        }
    }
}

/// Single-owner cooperative Arena state machine for one or two external agents.
pub struct ArenaSession {
    config: ArenaConfig,
    agent_a: AgentSpec,
    agent_b: AgentSpec,
    games_started: u64,
    active: Vec<ActiveArenaGame>,
    results: ResultAccumulator,
    next_batch_id: u64,
    outstanding: Option<OutstandingBatch>,
    last_submitted_batch: Option<u64>,
    failed: Option<SessionError>,
}

impl ArenaSession {
    /// Create a session without starting games or invoking external code.
    #[must_use]
    pub fn new(config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> Self {
        Self {
            config,
            agent_a,
            agent_b,
            games_started: 0,
            active: Vec::with_capacity(config.concurrent_games()),
            results: ResultAccumulator::default(),
            next_batch_id: 1,
            outstanding: None,
            last_submitted_batch: None,
            failed: None,
        }
    }

    /// Return whether every configured game reached a terminal state.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.results.games == self.config.games()
            && self.active.is_empty()
            && self.outstanding.is_none()
    }

    /// Advance games and return at most `max_batch_size` non-terminal external leaves.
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
                match self.active[index].advance() {
                    Ok(Some(game)) => {
                        if self.results.record(game).is_err() {
                            return Err(self.fail(SessionError::CounterOverflow));
                        }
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
                game.waiting.map(|(model_slot, request)| {
                    (
                        game.game_id,
                        request.request_id(),
                        request.state(),
                        model_slot,
                    )
                })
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
        self.outstanding = Some(OutstandingBatch {
            id,
            rows: rows.iter().map(|row| (row.0, row.1)).collect(),
        });
        InferenceBatch::from_rows(id, rows.into_iter().map(|row| (row.2, row.3)))
            .map(Some)
            .map_err(SessionError::InferenceBatch)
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
                .ok_or(SessionError::InvalidAgentAction)?;
            let state = game
                .waiting
                .ok_or(SessionError::InvalidAgentAction)?
                .1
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
                .ok_or(SessionError::InvalidAgentAction)?;
            let submitted = game
                .search
                .as_mut()
                .ok_or(SessionError::InvalidAgentAction)?
                .submit_evaluations(request_id, std::slice::from_ref(evaluation))
                .map_err(SessionError::Machine);
            if let Err(error) = submitted {
                return Err(self.fail(error));
            }
            game.waiting = None;
        }
        self.outstanding = None;
        self.last_submitted_batch = Some(batch_id);
        Ok(())
    }

    /// Return final counters after every configured game has completed.
    pub fn finish(&self) -> Result<ArenaResult, SessionError> {
        self.ensure_operational()?;
        if !self.is_finished() {
            return Err(SessionError::NotFinished);
        }
        self.results
            .finish()
            .map_err(|_| SessionError::CounterOverflow)
    }

    fn start_games(&mut self) -> Result<(), SessionError> {
        let schedule = RoleSchedule::new(self.config);
        while self.games_started < self.config.games()
            && self.active.len() < self.config.concurrent_games()
        {
            let game_id = self.games_started;
            let assignment = schedule
                .assignment(game_id)
                .ok_or(SessionError::CounterOverflow)?;
            self.active.push(ActiveArenaGame::new(
                game_id,
                assignment,
                &self.agent_a,
                &self.agent_b,
            )?);
            self.games_started = self
                .games_started
                .checked_add(1)
                .ok_or(SessionError::CounterOverflow)?;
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

/// Run all configured games with built-in Rust agents.
///
/// Games are distributed across at most `concurrent_games` scoped workers. External agents are
/// rejected before any game starts because their evaluations require cooperative session driving.
///
/// # Errors
///
/// Returns [`ArenaError`] when an external agent is supplied, an agent violates the legal-action
/// contract, a worker fails, or result aggregation overflows.
pub fn run_arena(
    config: ArenaConfig,
    agent_a: AgentSpec,
    agent_b: AgentSpec,
) -> Result<ArenaResult, ArenaError> {
    if agent_a.model_slot().is_some() || agent_b.model_slot().is_some() {
        return Err(ArenaError::ExternalAgentRequiresSession);
    }
    let next_game = Arc::new(AtomicU64::new(0));
    let cancelled = Arc::new(AtomicBool::new(false));
    let available_workers = thread::available_parallelism().map_or(1, usize::from);
    let worker_count = config.concurrent_games().min(available_workers);
    let (sender, receiver) = mpsc::sync_channel(worker_count);
    let schedule = RoleSchedule::new(config);
    let mut accumulator = ResultAccumulator::default();

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let next_game = Arc::clone(&next_game);
            let cancelled = Arc::clone(&cancelled);
            let sender = sender.clone();
            let agent_a = agent_a.clone();
            let agent_b = agent_b.clone();
            workers.push(scope.spawn(move || {
                while !cancelled.load(Ordering::Relaxed) {
                    let game_id = next_game.fetch_add(1, Ordering::Relaxed);
                    let Some(assignment) = schedule.assignment(game_id) else {
                        break;
                    };
                    let result = play_builtin_game(&agent_a, &agent_b, assignment);
                    if result.is_err() {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                    if sender.send(result).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(sender);

        let mut receive_result = Ok(());
        for result in receiver {
            match result.and_then(|game| accumulator.record(game)) {
                Ok(()) => {}
                Err(error) => {
                    cancelled.store(true, Ordering::Relaxed);
                    receive_result = Err(error);
                    break;
                }
            }
        }
        let mut panicked = false;
        for worker in workers {
            panicked |= worker.join().is_err();
        }
        if panicked {
            return Err(ArenaError::WorkerPanicked);
        }
        receive_result
    })?;
    accumulator.finish()
}

fn play_builtin_game(
    agent_a: &AgentSpec,
    agent_b: &AgentSpec,
    assignment: GameAssignment,
) -> Result<CompletedGame, ArenaError> {
    let mut state = State::initial(Player::P0);
    let mut random_rng = ChaCha8Rng::seed_from_u64(assignment.seed());
    let mut agent_a = BuiltInAgent::new(agent_a)?;
    let mut agent_b = BuiltInAgent::new(agent_b)?;
    loop {
        let actor = state.actor().ok_or(ArenaError::InvalidAgentAction)?;
        let agent = if actor == assignment.agent_a_role() {
            &mut agent_a
        } else {
            &mut agent_b
        };
        let action = agent.select_action(
            state,
            move_seed(assignment.seed(), state.ply(), actor),
            &mut random_rng,
        )?;
        state = state
            .apply(action)
            .map_err(|_| ArenaError::InvalidAgentAction)?;
        if let Some(outcome) = state.outcome() {
            return Ok(CompletedGame {
                assignment,
                outcome,
                terminal_ply: state.ply(),
            });
        }
    }
}

fn move_seed(game_seed: u64, ply: u8, actor: Player) -> u64 {
    mix_seed(game_seed ^ u64::from(ply).wrapping_mul(2) ^ u64::from(actor as u8))
}

fn select_arena_action(result: &SearchResult, seed: u64) -> Result<Action, ActionSelectionError> {
    result.select_action(0.0, mix_seed(seed ^ 0xa076_1d64_78bd_642f))
}

fn new_arena_search(
    state: State,
    config: MctsConfig,
    seed: u64,
) -> Result<SearchMachine, SearchMachineError> {
    SearchMachine::new(state, config, seed)
}

/// Deterministic agent-role assignment for one scheduled game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameAssignment {
    pair_id: u64,
    agent_a_role: Player,
    seed: u64,
}

impl GameAssignment {
    /// Return the stable pair identifier used to derive this game's seed.
    #[must_use]
    pub const fn pair_id(self) -> u64 {
        self.pair_id
    }

    /// Return the player role assigned to agent A.
    #[must_use]
    pub const fn agent_a_role(self) -> Player {
        self.agent_a_role
    }

    /// Return the pair- and role-specific game seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }
}

/// Deterministic game assignment schedule for one Arena configuration.
#[derive(Clone, Copy, Debug)]
pub struct RoleSchedule {
    config: ArenaConfig,
}

impl RoleSchedule {
    /// Construct a schedule for validated Arena settings.
    #[must_use]
    pub const fn new(config: ArenaConfig) -> Self {
        Self { config }
    }

    /// Return the assignment for `game_id`, or `None` outside the configured range.
    #[must_use]
    pub fn assignment(self, game_id: u64) -> Option<GameAssignment> {
        if game_id >= self.config.games() {
            return None;
        }
        let (pair_id, agent_a_role, role_stream) = if self.config.paired_roles() {
            (
                game_id / 2,
                if game_id.is_multiple_of(2) {
                    Player::P0
                } else {
                    Player::P1
                },
                game_id % 2,
            )
        } else {
            (
                game_id,
                if game_id.is_multiple_of(2) {
                    Player::P0
                } else {
                    Player::P1
                },
                u64::from(!game_id.is_multiple_of(2)),
            )
        };
        Some(GameAssignment {
            pair_id,
            agent_a_role,
            seed: game_seed(self.config.seed(), pair_id, role_stream),
        })
    }
}

fn game_seed(base_seed: u64, pair_id: u64, role_stream: u64) -> u64 {
    mix_seed(
        base_seed
            ^ pair_id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ role_stream.wrapping_mul(0xd1b5_4a32_d192_ed03),
    )
}

fn mix_seed(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use quartors_core::Player;
    use quartors_search::{Evaluation, MctsConfig, SearchAdvance, SearchMachine, SearchResult};

    use super::{
        AgentSpec, ArenaConfig, ConfigError, RoleSchedule, new_arena_search, select_arena_action,
    };

    #[test]
    fn config_agents_and_paired_schedule_validate_the_arena_contract() {
        let mcts = MctsConfig::new(16, 1.25, None).unwrap();
        let config = ArenaConfig::new(6, 3, true).unwrap().with_seed(91);

        assert_eq!(config.games(), 6);
        assert_eq!(config.concurrent_games(), 3);
        assert_eq!(config.seed(), 91);
        assert!(config.paired_roles());
        assert_eq!(ArenaConfig::new(0, 1, true), Err(ConfigError::ZeroGames));
        assert_eq!(
            ArenaConfig::new(2, 0, true),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 0,
            })
        );
        assert_eq!(
            ArenaConfig::new(2, 3, true),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 3,
            })
        );
        assert_eq!(
            ArenaConfig::new(3, 1, true),
            Err(ConfigError::OddPairedGames(3))
        );

        assert_eq!(AgentSpec::random().kind(), "random");
        assert_eq!(
            AgentSpec::rollout_mcts(mcts, 0),
            Err(ConfigError::ZeroRolloutsPerLeaf)
        );
        let rollout = AgentSpec::rollout_mcts(mcts, 2).unwrap();
        assert_eq!(rollout.mcts(), Some(mcts));
        assert_eq!(rollout.rollouts_per_leaf(), Some(2));
        let external = AgentSpec::external_mcts(255, mcts);
        assert_eq!(external.model_slot(), Some(255));

        let schedule = RoleSchedule::new(config);
        let assignments = (0..config.games())
            .map(|game_id| schedule.assignment(game_id).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            assignments
                .iter()
                .filter(|assignment| assignment.agent_a_role() == Player::P0)
                .count(),
            3
        );
        assert_eq!(assignments[0].agent_a_role(), Player::P0);
        assert_eq!(assignments[1].agent_a_role(), Player::P1);
        assert_eq!(assignments[0].pair_id(), assignments[1].pair_id());
        assert_ne!(assignments[0].seed(), assignments[1].seed());
        assert_eq!(assignments[0], schedule.assignment(0).unwrap());
        assert_eq!(schedule.assignment(config.games()), None);
    }

    #[test]
    fn arena_external_search_matches_the_no_noise_machine_and_selects_maximum_visits() {
        let state = quartors_core::State::initial(Player::P0);
        let config = MctsConfig::new(16, 1.5, None).unwrap();
        let seed = 77;

        let arena_result = complete_uniform(new_arena_search(state, config, seed).unwrap());
        let no_noise_result = complete_uniform(SearchMachine::new(state, config, seed).unwrap());

        assert_eq!(arena_result, no_noise_result);
        let action = select_arena_action(&arena_result, seed).unwrap();
        assert_eq!(
            arena_result.visit_counts()[usize::from(action.id())],
            *arena_result.visit_counts().iter().max().unwrap()
        );
    }

    fn complete_uniform(mut machine: SearchMachine) -> SearchResult {
        loop {
            match machine.advance().unwrap() {
                SearchAdvance::EvaluationRequired(request) => machine
                    .submit_evaluations(request.request_id(), &[Evaluation::uniform()])
                    .unwrap(),
                SearchAdvance::Complete(result) => return result,
            }
        }
    }
}
