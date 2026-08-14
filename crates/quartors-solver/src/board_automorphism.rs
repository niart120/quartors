//! Automorphisms of the Quarto winning-line hypergraph.

use quartors_core::Position;

/// Number of board automorphisms that preserve all ten winning lines.
pub const BOARD_AUTOMORPHISM_COUNT: usize = 32;

const REVERSE: [u8; 4] = [3, 2, 1, 0];

// These are exactly the permutations of 0..4 that commute with REVERSE.
const AXIS_PERMUTATIONS: [[u8; 4]; 8] = [
    [0, 1, 2, 3],
    [0, 2, 1, 3],
    [1, 0, 3, 2],
    [1, 3, 0, 2],
    [2, 0, 3, 1],
    [2, 3, 0, 1],
    [3, 1, 2, 0],
    [3, 2, 1, 0],
];

/// A permutation of the 16 board positions that preserves the winning lines.
///
/// This 32-element group is larger than the eight geometric square symmetries
/// represented by [`quartors_core::BoardSymmetry`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct BoardAutomorphism(u8);

impl BoardAutomorphism {
    /// Every board automorphism, in a stable iteration order.
    pub const ALL: [Self; BOARD_AUTOMORPHISM_COUNT] = all_automorphisms();

    /// The identity automorphism.
    pub const IDENTITY: Self = Self(0);

    /// Transform one board position.
    #[must_use]
    pub fn transform_position(self, position: Position) -> Position {
        Position::try_from(self.transform_id(position.id()))
            .expect("a board automorphism keeps position IDs in range")
    }

    /// Return the inverse automorphism.
    #[must_use]
    pub fn inverse(self) -> Self {
        Self::ALL
            .into_iter()
            .find(|candidate| self.compose(*candidate) == Self::IDENTITY)
            .expect("the fixed automorphism table is a group")
    }

    /// Compose two automorphisms, applying `rhs` before `self`.
    #[must_use]
    pub fn compose(self, rhs: Self) -> Self {
        Self::ALL
            .into_iter()
            .find(|candidate| {
                (0..16)
                    .all(|id| candidate.transform_id(id) == self.transform_id(rhs.transform_id(id)))
            })
            .expect("the fixed automorphism table is closed under composition")
    }

    pub(crate) const fn transform_id(self, position: u8) -> u8 {
        let permutation = AXIS_PERMUTATIONS[(self.0 / 4) as usize];
        let reverse_column = self.0 & 0b10 != 0;
        let transpose = self.0 & 0b01 != 0;
        let row = position / 4;
        let column = position % 4;
        let (source_row, source_column) = if transpose {
            (column, row)
        } else {
            (row, column)
        };
        let target_row = permutation[source_row as usize];
        let permuted_column = permutation[source_column as usize];
        let target_column = if reverse_column {
            REVERSE[permuted_column as usize]
        } else {
            permuted_column
        };
        target_row * 4 + target_column
    }
}

const fn all_automorphisms() -> [BoardAutomorphism; BOARD_AUTOMORPHISM_COUNT] {
    let mut automorphisms = [BoardAutomorphism::IDENTITY; BOARD_AUTOMORPHISM_COUNT];
    let mut index = 0;
    while index < BOARD_AUTOMORPHISM_COUNT {
        automorphisms[index] = BoardAutomorphism(index as u8);
        index += 1;
    }
    automorphisms
}
