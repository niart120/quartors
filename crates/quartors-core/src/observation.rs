//! Observation encoding version 2.

use crate::{BOARD_CELLS, EMPTY, OBSERVATION_SIZE, State, TerminalState};

/// Fixed-length evaluator observation version 2.
pub type ObservationV2 = [f32; OBSERVATION_SIZE];

/// Encode a non-terminal state into observation version 2.
///
/// The caller owns `out`; the function overwrites all 416 values.
///
/// # Errors
///
/// Returns [`TerminalState`] when `state` has already ended.
pub fn encode_observation_v2(state: &State, out: &mut ObservationV2) -> Result<(), TerminalState> {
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
            out[(attribute + 1) * BOARD_CELLS + position] = f32::from(piece >> attribute & 1);
        }
    }

    if let Some(selected_piece) = state.selected_piece() {
        for attribute in 0..4 {
            let value = f32::from(selected_piece.id() >> attribute & 1);
            out[(attribute + 5) * BOARD_CELLS..(attribute + 6) * BOARD_CELLS].fill(value);
        }
        out[9 * BOARD_CELLS..10 * BOARD_CELLS].fill(1.0);
    }

    for piece_id in 0..BOARD_CELLS {
        if state.remaining_mask & (1_u16 << piece_id) != 0 {
            let plane = 10 + piece_id;
            out[plane * BOARD_CELLS..(plane + 1) * BOARD_CELLS].fill(1.0);
        }
    }
    Ok(())
}
