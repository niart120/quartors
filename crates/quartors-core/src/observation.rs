//! Observation encoding version 1.

use crate::TerminalState;
use crate::{ACTION_SIZE, EMPTY, OBSERVATION_SIZE, Phase, State};

/// Fixed-length evaluator observation version 1.
pub type ObservationV1 = [f32; OBSERVATION_SIZE];

/// Encode a non-terminal state into observation version 1.
///
/// The caller owns `out`; the function overwrites all 160 values.
///
/// # Errors
///
/// Returns [`TerminalState`] when `state` has already ended.
pub fn encode_observation_v1(state: &State, out: &mut ObservationV1) -> Result<(), TerminalState> {
    if state.is_terminal() {
        return Err(TerminalState);
    }
    out.fill(0.0);
    for (position, piece) in state.board.iter().copied().enumerate() {
        if piece == EMPTY {
            continue;
        }
        out[position] = 1.0;
        for attribute in 0..4 {
            out[(attribute + 1) * ACTION_SIZE + position] = f32::from(piece >> attribute & 1);
        }
    }
    if let Some(selected_piece) = state.selected_piece() {
        for attribute in 0..4 {
            let value = f32::from(selected_piece.id() >> attribute & 1);
            out[(attribute + 5) * ACTION_SIZE..(attribute + 6) * ACTION_SIZE].fill(value);
        }
    }
    if state.phase == Phase::Place {
        out[9 * ACTION_SIZE..10 * ACTION_SIZE].fill(1.0);
    }
    Ok(())
}
