//! Quarto game rules, state transitions, observations, and symmetries.

mod encoding;
mod error;
mod observation;
mod rules;
mod state;
mod symmetry;
mod types;

pub use error::{IllegalAction, InvalidState, StateDecodeError, TerminalState};
pub use observation::{ObservationV2, encode_observation_v2};
pub use state::State;
pub use symmetry::transform_action;
pub(crate) use types::EMPTY;
pub use types::{
    ACTION_AXIS_SIZE, ACTION_ENCODING_VERSION, ACTION_NONE_INDEX, ACTION_SHAPE, ACTION_SIZE,
    Action, BOARD_CELLS, BOARD_SIZE, BoardSymmetry, InvalidActionIndex, LEGAL_ACTION_WORDS,
    LegalActions, LegalActionsIter, MAX_PLIES, OBSERVATION_PLANES, OBSERVATION_SIZE,
    OBSERVATION_VERSION, Outcome, Piece, Player, Position, STATE_ENCODING_SIZE,
    STATE_ENCODING_VERSION, VALID_ACTION_COUNT, ValueOutOfRange,
};

#[cfg(test)]
mod property_tests;
