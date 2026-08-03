//! Typed failures at Arena configuration, runner, and session boundaries.

use std::{error::Error, fmt};

use quartors_search::{
    ActionSelectionError, EvaluationError, InferenceBatchError, RolloutConfigError, SearchError,
    SearchMachineError,
};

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

/// A blocking Arena run could not complete without violating a contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArenaError {
    /// Cooperative external evaluation must use [`crate::ArenaSession`].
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
