//! Typed failures at self-play configuration, runner, dataset, and session boundaries.

use std::{error::Error, fmt};

use quartors_core::MAX_PLIES;
use quartors_data::{DatasetError, SampleError};
use quartors_search::{
    ActionSelectionError, EvaluationError, InferenceBatchError, RootNoiseError, SearchError,
    SearchMachineError,
};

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
    /// A terminal state reached the shared external-inference batch boundary.
    InferenceBatch(InferenceBatchError),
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
            Self::InferenceBatch(error) => write!(formatter, "invalid inference batch: {error}"),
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
            Self::InferenceBatch(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::RootNoise(error) => Some(error),
            Self::ActionSelection(error) => Some(error),
            Self::Sample(error) => Some(error),
            _ => None,
        }
    }
}
