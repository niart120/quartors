//! State encoding version 2.

use crate::{BOARD_CELLS, EMPTY, Outcome, Player, STATE_ENCODING_SIZE, State, StateDecodeError};

impl State {
    /// Encode this state using the fixed 24-byte state encoding version 2.
    #[must_use]
    pub fn encode_v2(&self) -> [u8; STATE_ENCODING_SIZE] {
        let mut encoded = [0_u8; STATE_ENCODING_SIZE];
        encoded[..BOARD_CELLS].copy_from_slice(&self.board);
        encoded[16..18].copy_from_slice(&self.remaining_mask.to_le_bytes());
        encoded[18] = self.selected_piece;
        encoded[19] = if self.is_terminal() {
            EMPTY
        } else {
            self.actor as u8
        };
        encoded[20] = 0;
        encoded[21] = self.ply;
        encoded[22] = match self.outcome {
            None => 0,
            Some(Outcome::Draw) => 1,
            Some(Outcome::P0Win) => 2,
            Some(Outcome::P1Win) => 3,
        };
        encoded[23] = 0;
        encoded
    }

    /// Decode and validate a state encoding version 2.
    ///
    /// # Errors
    ///
    /// Returns [`StateDecodeError`] for a wrong byte length, an invalid field,
    /// or fields that violate a state invariant.
    pub fn decode_v2(encoded: &[u8]) -> Result<Self, StateDecodeError> {
        let encoded: &[u8; STATE_ENCODING_SIZE] =
            encoded
                .try_into()
                .map_err(|_| StateDecodeError::InvalidLength {
                    actual: encoded.len(),
                })?;
        if encoded[20] != 0 || encoded[23] != 0 {
            return Err(StateDecodeError::InvalidField("reserved byte"));
        }
        let outcome = match encoded[22] {
            0 => None,
            1 => Some(Outcome::Draw),
            2 => Some(Outcome::P0Win),
            3 => Some(Outcome::P1Win),
            _ => return Err(StateDecodeError::InvalidField("outcome")),
        };
        let actor = if outcome.is_some() {
            if encoded[19] != EMPTY {
                return Err(StateDecodeError::InvalidField("terminal actor"));
            }
            Player::P0
        } else {
            match encoded[19] {
                0 => Player::P0,
                1 => Player::P1,
                _ => return Err(StateDecodeError::InvalidField("actor")),
            }
        };
        let mut board = [EMPTY; BOARD_CELLS];
        board.copy_from_slice(&encoded[..BOARD_CELLS]);
        let state = Self {
            board,
            remaining_mask: u16::from_le_bytes([encoded[16], encoded[17]]),
            selected_piece: encoded[18],
            actor,
            ply: encoded[21],
            outcome,
        };
        state.validate().map_err(StateDecodeError::InvalidState)?;
        Ok(state)
    }
}
