//! Winning-line rules.

use crate::{ACTION_SIZE, EMPTY};

const WINNING_LINES: [[usize; 4]; 10] = [
    [0, 1, 2, 3],
    [4, 5, 6, 7],
    [8, 9, 10, 11],
    [12, 13, 14, 15],
    [0, 4, 8, 12],
    [1, 5, 9, 13],
    [2, 6, 10, 14],
    [3, 7, 11, 15],
    [0, 5, 10, 15],
    [3, 6, 9, 12],
];

pub(crate) fn has_winning_line(board: &[u8; ACTION_SIZE]) -> bool {
    WINNING_LINES.iter().any(|line| {
        let pieces = line.map(|position| board[position]);
        if pieces.contains(&EMPTY) {
            return false;
        }
        let all_one = pieces
            .into_iter()
            .fold(0b1111, |common, piece| common & piece);
        let all_zero = pieces
            .into_iter()
            .fold(0b1111, |common, piece| common & !piece)
            & 0b1111;
        all_one | all_zero != 0
    })
}

use crate::{Action, IllegalAction, LegalActions, MAX_PLIES, Outcome, Phase, Player, State};

impl State {
    /// Return all actions legal in the current state.
    #[must_use]
    pub fn legal_actions(&self) -> LegalActions {
        if self.is_terminal() {
            return LegalActions::default();
        }
        match self.phase {
            Phase::Select => LegalActions(self.remaining_mask),
            Phase::Place => {
                let occupied = self
                    .board
                    .iter()
                    .enumerate()
                    .fold(0_u16, |mask, (index, piece)| {
                        mask | u16::from(*piece != EMPTY) << index
                    });
                LegalActions(!occupied)
            }
        }
    }

    /// Apply a legal action and return a new state.
    ///
    /// # Errors
    ///
    /// Returns [`IllegalAction::NotLegal`] when `action` is unavailable in the
    /// current phase, or [`IllegalAction::Terminal`] after game end.
    pub fn apply(&self, action: Action) -> Result<Self, IllegalAction> {
        if self.is_terminal() {
            return Err(IllegalAction::Terminal { action });
        }
        if !self.legal_actions().contains(action) {
            return Err(IllegalAction::NotLegal {
                action,
                phase: self.phase,
            });
        }
        Ok(self.apply_unchecked(action))
    }

    /// Apply an action whose legality has already been checked.
    pub(crate) fn apply_unchecked(&self, action: Action) -> Self {
        let mut next = *self;
        next.ply += 1;
        match self.phase {
            Phase::Select => {
                next.remaining_mask &= !(1_u16 << action.id());
                next.selected_piece = action.id();
                next.actor = self.actor.other();
                next.phase = Phase::Place;
            }
            Phase::Place => {
                next.board[usize::from(action.id())] = self.selected_piece;
                next.selected_piece = EMPTY;
                if has_winning_line(&next.board) {
                    next.outcome = Some(match self.actor {
                        Player::P0 => Outcome::P0Win,
                        Player::P1 => Outcome::P1Win,
                    });
                } else if next.ply == MAX_PLIES {
                    next.outcome = Some(Outcome::Draw);
                } else {
                    next.phase = Phase::Select;
                }
                if next.outcome.is_some() {
                    next.actor = Player::P0;
                    next.phase = Phase::Select;
                }
            }
        }
        next
    }
}
