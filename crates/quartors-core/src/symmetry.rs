//! Board and action symmetry transforms.

use crate::{Action, BOARD_CELLS, BOARD_SIZE, BoardSymmetry, EMPTY, Position, State};

impl Position {
    /// Transform this position using a board symmetry.
    #[must_use]
    pub const fn transform(self, symmetry: BoardSymmetry) -> Self {
        let row = self.id() / BOARD_SIZE as u8;
        let column = self.id() % BOARD_SIZE as u8;
        let (new_row, new_column) = match symmetry {
            BoardSymmetry::Identity => (row, column),
            BoardSymmetry::Rotate90 => (column, 3 - row),
            BoardSymmetry::Rotate180 => (3 - row, 3 - column),
            BoardSymmetry::Rotate270 => (3 - column, row),
            BoardSymmetry::FlipHorizontal => (3 - row, column),
            BoardSymmetry::FlipVertical => (row, 3 - column),
            BoardSymmetry::FlipMainDiagonal => (column, row),
            BoardSymmetry::FlipAntiDiagonal => (3 - column, 3 - row),
        };
        Self(new_row * BOARD_SIZE as u8 + new_column)
    }
}

/// Transform only the placement axis of an action using a board symmetry.
#[must_use]
pub const fn transform_action(action: Action, symmetry: BoardSymmetry) -> Action {
    match action {
        Action::GiveOnly(piece) => Action::GiveOnly(piece),
        Action::PlaceOnly(position) => Action::PlaceOnly(position.transform(symmetry)),
        Action::PlaceAndGive {
            position,
            give_piece,
        } => Action::PlaceAndGive {
            position: position.transform(symmetry),
            give_piece,
        },
    }
}

impl State {
    /// Return a state with its board transformed by `symmetry`.
    #[must_use]
    pub fn transform(&self, symmetry: BoardSymmetry) -> Self {
        let mut transformed = *self;
        transformed.board = [EMPTY; BOARD_CELLS];
        for (position, piece) in self.board.iter().copied().enumerate() {
            let mapped = Position(position as u8).transform(symmetry);
            transformed.board[usize::from(mapped.id())] = piece;
        }
        transformed
    }
}
