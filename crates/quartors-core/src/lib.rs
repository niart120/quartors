//! Quarto game rules, state transitions, observations, and symmetries.

mod encoding;
mod error;
mod observation;
mod rules;
mod state;
mod symmetry;
mod types;

pub use error::{IllegalAction, InvalidState, StateDecodeError, TerminalState};
pub use observation::{ObservationV1, encode_observation_v1};
pub use state::State;
pub use symmetry::transform_action;
pub(crate) use types::EMPTY;
pub use types::{
    ACTION_ENCODING_VERSION, ACTION_SIZE, Action, BOARD_SIZE, BoardSymmetry, LegalActions,
    LegalActionsIter, MAX_PLIES, OBSERVATION_SIZE, OBSERVATION_VERSION, Outcome, Phase, Piece,
    Player, Position, STATE_ENCODING_SIZE, STATE_ENCODING_VERSION, ValueOutOfRange,
};

#[cfg(test)]
mod property_tests;
