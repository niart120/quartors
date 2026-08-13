//! Actor-relative canonical keys for non-terminal positions.

use std::{error::Error, fmt};

use quartors_core::State;

use crate::{
    BoardAutomorphism,
    piece_automorphism::{ATTRIBUTE_PERMUTATIONS, permute_attributes},
};

const EMPTY: u8 = 16;

/// An opaque actor-relative key for one board-and-selected-piece orbit.
///
/// Player names, ply, and the derived remaining-piece mask are not separate
/// parts of this key. Its representation is not a persistence format.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CanonicalPositionKey(u128);

impl TryFrom<&State> for CanonicalPositionKey {
    type Error = CanonicalPositionError;

    fn try_from(state: &State) -> Result<Self, Self::Error> {
        if state.is_terminal() {
            return Err(CanonicalPositionError::TerminalState);
        }
        let selected_piece = state
            .selected_piece()
            .ok_or(CanonicalPositionError::InitialState)?
            .id();
        let board = state
            .board()
            .map(|piece| piece.map_or(EMPTY, quartors_core::Piece::id));
        Ok(Self(canonicalize(&board, selected_piece)))
    }
}

/// A state cannot be represented by [`CanonicalPositionKey`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum CanonicalPositionError {
    /// The initial state has no piece waiting to be placed.
    InitialState,
    /// A terminal state has no actor-relative continuation position.
    TerminalState,
}

impl fmt::Display for CanonicalPositionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InitialState => {
                formatter.write_str("the initial state has no selected piece to canonicalize")
            }
            Self::TerminalState => {
                formatter.write_str("terminal states have no continuation position to canonicalize")
            }
        }
    }
}

impl Error for CanonicalPositionError {}

fn canonicalize(board: &[u8; 16], selected_piece: u8) -> u128 {
    let minimum_occupancy = BoardAutomorphism::ALL
        .into_iter()
        .map(|automorphism| occupancy_key(&transform_board(board, automorphism)))
        .min()
        .expect("the board automorphism group is non-empty");

    let mut minimum = u128::MAX;
    for automorphism in BoardAutomorphism::ALL {
        let transformed_board = transform_board(board, automorphism);
        if occupancy_key(&transformed_board) != minimum_occupancy {
            continue;
        }
        let anchor = transformed_board
            .iter()
            .copied()
            .find(|piece| *piece != EMPTY)
            .unwrap_or(selected_piece);
        for permutation in ATTRIBUTE_PERMUTATIONS {
            let normalized_board = transformed_board.map(|piece| {
                if piece == EMPTY {
                    EMPTY
                } else {
                    permute_attributes(piece ^ anchor, permutation)
                }
            });
            let normalized_selected = permute_attributes(selected_piece ^ anchor, permutation);
            minimum = minimum.min(pack(&normalized_board, normalized_selected));
        }
    }
    minimum
}

fn transform_board(board: &[u8; 16], automorphism: BoardAutomorphism) -> [u8; 16] {
    let mut transformed = [EMPTY; 16];
    for (source, piece) in board.iter().copied().enumerate() {
        transformed[usize::from(automorphism.transform_id(source as u8))] = piece;
    }
    transformed
}

fn occupancy_key(board: &[u8; 16]) -> u16 {
    board
        .iter()
        .fold(0, |key, piece| (key << 1) | u16::from(*piece == EMPTY))
}

fn pack(board: &[u8; 16], selected_piece: u8) -> u128 {
    let board_key = board
        .iter()
        .fold(0_u128, |key, piece| (key << 5) | u128::from(*piece));
    (board_key << 4) | u128::from(selected_piece)
}

#[cfg(test)]
mod tests {
    use super::{EMPTY, canonicalize, pack, transform_board};
    use crate::{
        BoardAutomorphism,
        piece_automorphism::{ATTRIBUTE_PERMUTATIONS, PieceAutomorphism},
    };

    fn naive_canonicalize(board: &[u8; 16], selected_piece: u8) -> u128 {
        let mut minimum = u128::MAX;
        for board_automorphism in BoardAutomorphism::ALL {
            let transformed_board = transform_board(board, board_automorphism);
            for piece_automorphism in PieceAutomorphism::ALL {
                let candidate_board = transformed_board.map(|piece| {
                    if piece == EMPTY {
                        EMPTY
                    } else {
                        piece_automorphism.transform_id(piece)
                    }
                });
                minimum = minimum.min(pack(
                    &candidate_board,
                    piece_automorphism.transform_id(selected_piece),
                ));
            }
        }
        minimum
    }

    fn transformed_position(
        board: &[u8; 16],
        selected_piece: u8,
        board_automorphism: BoardAutomorphism,
        piece_automorphism: PieceAutomorphism,
    ) -> ([u8; 16], u8) {
        let board = transform_board(board, board_automorphism).map(|piece| {
            if piece == EMPTY {
                EMPTY
            } else {
                piece_automorphism.transform_id(piece)
            }
        });
        (board, piece_automorphism.transform_id(selected_piece))
    }

    #[test]
    fn optimized_key_matches_naive_full_group_minimum() {
        let cases = [
            ([EMPTY; 16], 7),
            (
                [
                    5, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
                    EMPTY, EMPTY, EMPTY, EMPTY,
                ],
                9,
            ),
            (
                [
                    0, 1, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
                    EMPTY, EMPTY, EMPTY, EMPTY,
                ],
                2,
            ),
            (
                [
                    0, EMPTY, EMPTY, EMPTY, EMPTY, 3, EMPTY, EMPTY, EMPTY, EMPTY, 12, EMPTY, EMPTY,
                    EMPTY, EMPTY, EMPTY,
                ],
                5,
            ),
        ];
        for (board, selected_piece) in cases {
            assert_eq!(
                canonicalize(&board, selected_piece),
                naive_canonicalize(&board, selected_piece)
            );
        }
    }

    #[test]
    fn all_full_group_transforms_have_the_same_optimized_key() {
        let board = [
            0, EMPTY, EMPTY, EMPTY, EMPTY, 1, EMPTY, EMPTY, EMPTY, EMPTY, 2, EMPTY, EMPTY, EMPTY,
            EMPTY, EMPTY,
        ];
        let selected_piece = 4;
        let expected = canonicalize(&board, selected_piece);
        for board_automorphism in BoardAutomorphism::ALL {
            for piece_automorphism in PieceAutomorphism::ALL {
                let (transformed_board, transformed_selected) = transformed_position(
                    &board,
                    selected_piece,
                    board_automorphism,
                    piece_automorphism,
                );
                assert_eq!(
                    canonicalize(&transformed_board, transformed_selected),
                    expected
                );
            }
        }
    }

    #[test]
    fn attribute_permutation_table_covers_the_naive_piece_group_factor() {
        assert_eq!(ATTRIBUTE_PERMUTATIONS.len(), 24);
    }
}
