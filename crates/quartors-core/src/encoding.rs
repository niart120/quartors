//! State encoding version 1.

use crate::{
    ACTION_SIZE, EMPTY, Outcome, Phase, Player, STATE_ENCODING_SIZE, State, StateDecodeError,
};

impl State {
    /// Encode this state using the fixed 24-byte state encoding version 1.
    #[must_use]
    pub fn encode_v1(&self) -> [u8; STATE_ENCODING_SIZE] {
        let mut encoded = [0_u8; STATE_ENCODING_SIZE];
        encoded[..ACTION_SIZE].copy_from_slice(&self.board);
        encoded[16..18].copy_from_slice(&self.remaining_mask.to_le_bytes());
        encoded[18] = self.selected_piece;
        if self.is_terminal() {
            encoded[19] = EMPTY;
            encoded[20] = EMPTY;
        } else {
            encoded[19] = self.actor as u8;
            encoded[20] = self.phase as u8;
        }
        encoded[21] = self.ply;
        encoded[22] = match self.outcome {
            None => 0,
            Some(Outcome::Draw) => 1,
            Some(Outcome::P0Win) => 2,
            Some(Outcome::P1Win) => 3,
        };
        encoded
    }

    /// Decode and validate a state encoding version 1.
    ///
    /// # Errors
    ///
    /// Returns [`StateDecodeError`] for a wrong byte length, an invalid field,
    /// or fields that violate a state invariant.
    pub fn decode_v1(encoded: &[u8]) -> Result<Self, StateDecodeError> {
        let encoded: &[u8; STATE_ENCODING_SIZE] =
            encoded
                .try_into()
                .map_err(|_| StateDecodeError::InvalidLength {
                    actual: encoded.len(),
                })?;
        if encoded[23] != 0 {
            return Err(StateDecodeError::InvalidField("reserved byte"));
        }
        let outcome = match encoded[22] {
            0 => None,
            1 => Some(Outcome::Draw),
            2 => Some(Outcome::P0Win),
            3 => Some(Outcome::P1Win),
            _ => return Err(StateDecodeError::InvalidField("outcome")),
        };
        let (actor, phase) = if outcome.is_some() {
            if encoded[19] != EMPTY || encoded[20] != EMPTY {
                return Err(StateDecodeError::InvalidField("terminal actor or phase"));
            }
            (Player::P0, Phase::Select)
        } else {
            let actor = match encoded[19] {
                0 => Player::P0,
                1 => Player::P1,
                _ => return Err(StateDecodeError::InvalidField("actor")),
            };
            let phase = match encoded[20] {
                0 => Phase::Select,
                1 => Phase::Place,
                _ => return Err(StateDecodeError::InvalidField("phase")),
            };
            (actor, phase)
        };
        let mut board = [EMPTY; ACTION_SIZE];
        board.copy_from_slice(&encoded[..ACTION_SIZE]);
        let state = Self {
            board,
            remaining_mask: u16::from_le_bytes([encoded[16], encoded[17]]),
            selected_piece: encoded[18],
            actor,
            phase,
            ply: encoded[21],
            outcome,
        };
        state.validate().map_err(StateDecodeError::InvalidState)?;
        Ok(state)
    }
}
