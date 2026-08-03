//! Core domain errors.

use std::{error::Error, fmt};

use crate::{Action, Phase, STATE_ENCODING_SIZE};

/// An action that cannot be applied to a state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IllegalAction {
    /// The action is not legal in the current phase.
    NotLegal {
        /// Rejected action.
        action: Action,
        /// Phase in which the action was rejected.
        phase: Phase,
    },
    /// No action can be applied after the game has ended.
    Terminal {
        /// Rejected action.
        action: Action,
    },
}

impl fmt::Display for IllegalAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLegal { action, phase } => write!(
                formatter,
                "action {} is not legal in the {phase:?} phase",
                action.id()
            ),
            Self::Terminal { action } => {
                write!(
                    formatter,
                    "action {} cannot be applied after game end",
                    action.id()
                )
            }
        }
    }
}

impl Error for IllegalAction {}

/// A terminal state cannot be encoded as an evaluator observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerminalState;

impl fmt::Display for TerminalState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("terminal states do not have evaluator observations")
    }
}

impl Error for TerminalState {}

/// A state violates an invariant from the rules specification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidState(pub(crate) &'static str);

impl fmt::Display for InvalidState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for InvalidState {}

/// State encoding version 1 could not be decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StateDecodeError {
    /// The byte slice does not have the required fixed length.
    InvalidLength {
        /// Actual input length.
        actual: usize,
    },
    /// A field contains an invalid encoded value.
    InvalidField(&'static str),
    /// Decoded fields do not form a valid game state.
    InvalidState(InvalidState),
}

impl fmt::Display for StateDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { actual } => write!(
                formatter,
                "state encoding v1 requires {STATE_ENCODING_SIZE} bytes, got {actual}"
            ),
            Self::InvalidField(field) => write!(formatter, "invalid state encoding field: {field}"),
            Self::InvalidState(error) => write!(formatter, "decoded state is invalid: {error}"),
        }
    }
}

impl Error for StateDecodeError {}
