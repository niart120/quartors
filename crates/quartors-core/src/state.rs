//! Immutable game state and state operations.

use crate::rules::has_winning_line;
use crate::{
    ACTION_SIZE, BOARD_SIZE, EMPTY, InvalidState, ObservationV1, Outcome, Phase, Piece, Player,
    TerminalState, encode_observation_v1,
};

/// An immutable Quarto game state.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct State {
    pub(crate) board: [u8; ACTION_SIZE],
    pub(crate) remaining_mask: u16,
    pub(crate) selected_piece: u8,
    pub(crate) actor: Player,
    pub(crate) phase: Phase,
    pub(crate) ply: u8,
    pub(crate) outcome: Option<Outcome>,
}

const _: () = assert!(std::mem::size_of::<State>() <= 32);

impl State {
    /// Construct the empty board with `first_selector` acting in SELECT.
    #[must_use]
    pub const fn initial(first_selector: Player) -> Self {
        Self {
            board: [EMPTY; ACTION_SIZE],
            remaining_mask: u16::MAX,
            selected_piece: EMPTY,
            actor: first_selector,
            phase: Phase::Select,
            ply: 0,
            outcome: None,
        }
    }

    /// Return the acting player, or `None` in a terminal state.
    #[must_use]
    pub const fn actor(&self) -> Option<Player> {
        if self.outcome.is_some() {
            None
        } else {
            Some(self.actor)
        }
    }

    /// Return the current phase, or `None` in a terminal state.
    #[must_use]
    pub const fn phase(&self) -> Option<Phase> {
        if self.outcome.is_some() {
            None
        } else {
            Some(self.phase)
        }
    }

    /// Return the number of actions already applied.
    #[must_use]
    pub const fn ply(&self) -> u8 {
        self.ply
    }

    /// Return the number of pieces placed on the board.
    #[must_use]
    pub const fn placement_count(&self) -> u8 {
        self.ply / 2
    }

    /// Return a copy of the board in row-major order.
    #[must_use]
    pub fn board(&self) -> [Option<Piece>; ACTION_SIZE] {
        self.board.map(|id| (id != EMPTY).then_some(Piece(id)))
    }

    /// Return the piece waiting to be placed.
    #[must_use]
    pub const fn selected_piece(&self) -> Option<Piece> {
        if self.selected_piece == EMPTY {
            None
        } else {
            Some(Piece(self.selected_piece))
        }
    }

    /// Return the mask of pieces that have not been selected yet.
    #[must_use]
    pub const fn remaining_mask(&self) -> u16 {
        self.remaining_mask
    }

    /// Return the terminal outcome, if any.
    #[must_use]
    pub const fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// Return zero-sum values in `[P0, P1]` order.
    #[must_use]
    pub const fn returns(&self) -> [f32; 2] {
        match self.outcome {
            Some(outcome) => [outcome.value_for(Player::P0), outcome.value_for(Player::P1)],
            None => [0.0, 0.0],
        }
    }

    /// Return whether this state is terminal.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.outcome.is_some()
    }

    /// Return the legal-action bit mask.
    #[must_use]
    pub fn legal_mask_bits(&self) -> u16 {
        self.legal_actions().mask()
    }

    /// Return the legal action mask as fixed booleans.
    #[must_use]
    pub fn action_mask(&self) -> [bool; ACTION_SIZE] {
        let mask = self.legal_mask_bits();
        std::array::from_fn(|index| mask & (1_u16 << index) != 0)
    }

    /// Encode observation version 1 into a caller-owned fixed-length buffer.
    ///
    /// # Errors
    ///
    /// Returns [`TerminalState`] when this state has already ended.
    pub fn observation_v1(&self, out: &mut ObservationV1) -> Result<(), TerminalState> {
        encode_observation_v1(self, out)
    }

    /// Validate every state invariant fixed by the rules specification.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidState`] with the first violated invariant.
    pub fn validate(&self) -> Result<(), InvalidState> {
        let mut unavailable = 0_u16;
        let mut placement_count = 0_u8;
        for piece in self.board {
            if piece == EMPTY {
                continue;
            }
            if piece >= ACTION_SIZE as u8 {
                return Err(InvalidState("board contains an invalid piece ID"));
            }
            let bit = 1_u16 << piece;
            if unavailable & bit != 0 {
                return Err(InvalidState("board contains a duplicate piece"));
            }
            unavailable |= bit;
            placement_count += 1;
        }

        if self.selected_piece != EMPTY {
            if self.selected_piece >= ACTION_SIZE as u8 {
                return Err(InvalidState("selected piece ID is invalid"));
            }
            let bit = 1_u16 << self.selected_piece;
            if unavailable & bit != 0 {
                return Err(InvalidState("selected piece is already on the board"));
            }
            unavailable |= bit;
        }
        if self.remaining_mask != !unavailable {
            return Err(InvalidState(
                "remaining piece mask does not match the state",
            ));
        }

        let winning = has_winning_line(&self.board);
        match self.outcome {
            None => {
                if winning || placement_count == ACTION_SIZE as u8 {
                    return Err(InvalidState("non-terminal state has a terminal board"));
                }
                match self.phase {
                    Phase::Select if self.selected_piece != EMPTY => {
                        return Err(InvalidState("SELECT state has a selected piece"));
                    }
                    Phase::Place if self.selected_piece == EMPTY => {
                        return Err(InvalidState("PLACE state has no selected piece"));
                    }
                    _ => {}
                }
                let expected_ply = 2 * placement_count + u8::from(self.phase == Phase::Place);
                if self.ply != expected_ply {
                    return Err(InvalidState("ply does not match board and phase"));
                }
            }
            Some(Outcome::Draw) => {
                if winning || placement_count != ACTION_SIZE as u8 {
                    return Err(InvalidState("draw does not have a full non-winning board"));
                }
                self.validate_terminal_fields(placement_count)?;
            }
            Some(Outcome::P0Win | Outcome::P1Win) => {
                if !winning {
                    return Err(InvalidState("win outcome has no winning line"));
                }
                self.validate_terminal_fields(placement_count)?;
            }
        }
        Ok(())
    }

    fn validate_terminal_fields(&self, placement_count: u8) -> Result<(), InvalidState> {
        if self.selected_piece != EMPTY {
            return Err(InvalidState("terminal state has a selected piece"));
        }
        if self.ply != 2 * placement_count {
            return Err(InvalidState("terminal ply does not match the board"));
        }
        if self.actor != Player::P0 || self.phase != Phase::Select {
            return Err(InvalidState("terminal internal fields are not canonical"));
        }
        Ok(())
    }

    /// Render the board and current turn context for diagnostics.
    #[must_use]
    pub fn render(&self) -> String {
        use std::fmt::Write as _;

        let mut rendered = String::new();
        for row in self.board.chunks_exact(BOARD_SIZE) {
            for (column, piece) in row.iter().enumerate() {
                if column != 0 {
                    rendered.push(' ');
                }
                if *piece == EMPTY {
                    rendered.push_str("..");
                } else {
                    write!(rendered, "{piece:02}").expect("writing to a String cannot fail");
                }
            }
            rendered.push('\n');
        }
        write!(
            rendered,
            "actor={} phase={} selected={} ply={} outcome={:?}",
            match self.actor() {
                Some(Player::P0) => "P0",
                Some(Player::P1) => "P1",
                None => "none",
            },
            match self.phase() {
                Some(Phase::Select) => "Select",
                Some(Phase::Place) => "Place",
                None => "none",
            },
            self.selected_piece()
                .map_or_else(|| "none".to_owned(), |piece| piece.id().to_string()),
            self.ply,
            self.outcome
        )
        .expect("writing to a String cannot fail");
        rendered
    }
}

#[cfg(test)]
mod tests {
    use crate::{Action, Player, State};

    #[test]
    fn checked_and_prevalidated_transitions_match() {
        let state = State::initial(Player::P0);
        for action in state.legal_actions() {
            assert_eq!(state.apply(action).unwrap(), state.apply_unchecked(action));
        }

        let placing = state.apply(Action::try_from(0).unwrap()).unwrap();
        for action in placing.legal_actions() {
            assert_eq!(
                placing.apply(action).unwrap(),
                placing.apply_unchecked(action)
            );
        }
    }
}
