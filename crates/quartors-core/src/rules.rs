//! Winning-line and compound-action rules.

use crate::{
    Action, BOARD_CELLS, EMPTY, IllegalAction, LegalActions, Outcome, Piece, Player, Position,
    State,
};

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

pub(crate) fn has_winning_line(board: &[u8; BOARD_CELLS]) -> bool {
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

impl State {
    fn placement_ends_game(&self, position: Position, selected_piece: Piece) -> bool {
        let mut placed = self.board;
        placed[usize::from(position.id())] = selected_piece.id();
        has_winning_line(&placed) || placed.iter().all(|piece| *piece != EMPTY)
    }

    fn is_action_legal(&self, action: Action) -> bool {
        match (self.selected_piece(), action) {
            (None, Action::GiveOnly(piece)) => self.remaining_mask & (1_u16 << piece.id()) != 0,
            (Some(selected_piece), Action::PlaceOnly(position)) => {
                self.board[usize::from(position.id())] == EMPTY
                    && self.placement_ends_game(position, selected_piece)
            }
            (
                Some(selected_piece),
                Action::PlaceAndGive {
                    position,
                    give_piece,
                },
            ) => {
                self.board[usize::from(position.id())] == EMPTY
                    && self.remaining_mask & (1_u16 << give_piece.id()) != 0
                    && !self.placement_ends_game(position, selected_piece)
            }
            (None, Action::PlaceOnly(_) | Action::PlaceAndGive { .. })
            | (Some(_), Action::GiveOnly(_)) => false,
        }
    }

    /// Return all actions legal in the current state.
    #[must_use]
    pub fn legal_actions(&self) -> LegalActions {
        if self.is_terminal() {
            return LegalActions::empty();
        }

        let Some(selected_piece) = self.selected_piece() else {
            let mut legal = LegalActions::empty();
            for piece_id in 0..BOARD_CELLS as u8 {
                if self.remaining_mask & (1_u16 << piece_id) != 0 {
                    legal.insert(Action::GiveOnly(Piece(piece_id)));
                }
            }
            return legal;
        };

        let mut legal = LegalActions::empty();
        for position_id in 0..BOARD_CELLS as u8 {
            if self.board[usize::from(position_id)] != EMPTY {
                continue;
            }
            let position = Position(position_id);
            if self.placement_ends_game(position, selected_piece) {
                legal.insert(Action::PlaceOnly(position));
                continue;
            }
            for piece_id in 0..BOARD_CELLS as u8 {
                if self.remaining_mask & (1_u16 << piece_id) != 0 {
                    legal.insert(Action::PlaceAndGive {
                        position,
                        give_piece: Piece(piece_id),
                    });
                }
            }
        }
        legal
    }

    /// Apply a legal action and return a new state.
    ///
    /// # Errors
    ///
    /// Returns [`IllegalAction::NotLegal`] when `action` is unavailable in the
    /// current state, or [`IllegalAction::Terminal`] after game end.
    pub fn apply(&self, action: Action) -> Result<Self, IllegalAction> {
        if self.is_terminal() {
            return Err(IllegalAction::Terminal { action });
        }
        if !self.is_action_legal(action) {
            return Err(IllegalAction::NotLegal { action });
        }
        Ok(self.apply_unchecked(action))
    }

    /// Apply an action whose legality has already been checked.
    pub(crate) fn apply_unchecked(&self, action: Action) -> Self {
        let mut next = *self;
        next.ply += 1;
        match action {
            Action::GiveOnly(piece) => {
                next.remaining_mask &= !(1_u16 << piece.id());
                next.selected_piece = piece.id();
                next.actor = self.actor.other();
            }
            Action::PlaceAndGive {
                position,
                give_piece,
            } => {
                next.board[usize::from(position.id())] = self.selected_piece;
                next.remaining_mask &= !(1_u16 << give_piece.id());
                next.selected_piece = give_piece.id();
                next.actor = self.actor.other();
            }
            Action::PlaceOnly(position) => {
                next.board[usize::from(position.id())] = self.selected_piece;
                next.selected_piece = EMPTY;
                next.outcome = Some(if has_winning_line(&next.board) {
                    match self.actor {
                        Player::P0 => Outcome::P0Win,
                        Player::P1 => Outcome::P1Win,
                    }
                } else {
                    debug_assert!(next.board.iter().all(|piece| *piece != EMPTY));
                    Outcome::Draw
                });
                next.actor = Player::P0;
            }
        }
        next
    }
}
