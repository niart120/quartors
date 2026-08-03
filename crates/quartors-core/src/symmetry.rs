//! Board and action symmetry transforms.

use crate::{ACTION_SIZE, Action, BOARD_SIZE, BoardSymmetry, EMPTY, Phase, Position, State};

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

/// Transform an action according to its phase and a board symmetry.
#[must_use]
pub const fn transform_action(action: Action, phase: Phase, symmetry: BoardSymmetry) -> Action {
    match phase {
        Phase::Select => action,
        Phase::Place => Action(Position(action.id()).transform(symmetry).id()),
    }
}

impl State {
    /// Return a state with its board transformed by `symmetry`.
    #[must_use]
    pub fn transform(&self, symmetry: BoardSymmetry) -> Self {
        let mut transformed = *self;
        transformed.board = [EMPTY; ACTION_SIZE];
        for (position, piece) in self.board.iter().copied().enumerate() {
            let mapped = Position(position as u8).transform(symmetry);
            transformed.board[usize::from(mapped.id())] = piece;
        }
        transformed
    }
}
