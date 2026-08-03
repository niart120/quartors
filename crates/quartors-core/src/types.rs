//! Core domain types and fixed-size action collections.

use std::{error::Error, fmt};

/// Number of actions in both the SELECT and PLACE phases.
pub const ACTION_SIZE: usize = 16;
/// Width and height of the square board.
pub const BOARD_SIZE: usize = 4;
/// Maximum number of SELECT and PLACE actions in one game.
pub const MAX_PLIES: u8 = 32;
/// Number of scalar values in observation version 1.
pub const OBSERVATION_SIZE: usize = 10 * ACTION_SIZE;
/// Current observation encoding version.
pub const OBSERVATION_VERSION: u16 = 1;
/// Current action encoding version.
pub const ACTION_ENCODING_VERSION: u16 = 1;
/// Current internal state encoding version.
pub const STATE_ENCODING_VERSION: u16 = 1;
/// Byte length of an encoded state version 1.
pub const STATE_ENCODING_SIZE: usize = 24;
/// Sentinel used for an empty board cell or absent selected piece internally.
pub(crate) const EMPTY: u8 = u8::MAX;
/// One of the two players.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Player {
    /// Player zero.
    P0 = 0,
    /// Player one.
    P1 = 1,
}

impl Player {
    /// Return the other player.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::P0 => Self::P1,
            Self::P1 => Self::P0,
        }
    }
}

/// The meaning of an action in a non-terminal state.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Phase {
    /// Select a piece for the other player.
    Select = 0,
    /// Place the selected piece on the board.
    Place = 1,
}

/// The outcome of a terminal game.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Outcome {
    /// The board filled without a winning line.
    Draw = 0,
    /// Player zero won.
    P0Win = 1,
    /// Player one won.
    P1Win = 2,
}

/// One of the eight symmetries of a square board.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum BoardSymmetry {
    /// Leave coordinates unchanged.
    Identity = 0,
    /// Rotate 90 degrees clockwise.
    Rotate90 = 1,
    /// Rotate 180 degrees.
    Rotate180 = 2,
    /// Rotate 270 degrees clockwise.
    Rotate270 = 3,
    /// Reflect across the horizontal axis.
    FlipHorizontal = 4,
    /// Reflect across the vertical axis.
    FlipVertical = 5,
    /// Reflect across the main diagonal.
    FlipMainDiagonal = 6,
    /// Reflect across the anti-diagonal.
    FlipAntiDiagonal = 7,
}

impl BoardSymmetry {
    /// Return the inverse symmetry.
    #[must_use]
    pub const fn inverse(self) -> Self {
        match self {
            Self::Identity => Self::Identity,
            Self::Rotate90 => Self::Rotate270,
            Self::Rotate180 => Self::Rotate180,
            Self::Rotate270 => Self::Rotate90,
            Self::FlipHorizontal => Self::FlipHorizontal,
            Self::FlipVertical => Self::FlipVertical,
            Self::FlipMainDiagonal => Self::FlipMainDiagonal,
            Self::FlipAntiDiagonal => Self::FlipAntiDiagonal,
        }
    }
}

impl Outcome {
    /// Return this outcome's zero-sum value for `player`.
    #[must_use]
    pub const fn value_for(self, player: Player) -> f32 {
        match (self, player) {
            (Self::Draw, _) => 0.0,
            (Self::P0Win, Player::P0) | (Self::P1Win, Player::P1) => 1.0,
            (Self::P0Win, Player::P1) | (Self::P1Win, Player::P0) => -1.0,
        }
    }
}

/// Error returned when constructing a bounded identifier from an invalid value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ValueOutOfRange {
    kind: &'static str,
    value: u8,
}

impl ValueOutOfRange {
    /// Return the rejected value.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.value
    }
}

impl fmt::Display for ValueOutOfRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} value {} is outside the valid range 0..16",
            self.kind, self.value
        )
    }
}

impl Error for ValueOutOfRange {}

macro_rules! bounded_id {
    ($name:ident, $kind:literal) => {
        #[doc = concat!("A validated ", $kind, " identifier in `0..16`.")]
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        #[repr(transparent)]
        pub struct $name(pub(crate) u8);

        impl $name {
            /// Return the underlying identifier.
            #[must_use]
            pub const fn id(self) -> u8 {
                self.0
            }
        }

        impl TryFrom<u8> for $name {
            type Error = ValueOutOfRange;

            fn try_from(value: u8) -> Result<Self, Self::Error> {
                if value < ACTION_SIZE as u8 {
                    Ok(Self(value))
                } else {
                    Err(ValueOutOfRange { kind: $kind, value })
                }
            }
        }

        impl From<$name> for u8 {
            fn from(value: $name) -> Self {
                value.id()
            }
        }
    };
}

bounded_id!(Piece, "piece");
bounded_id!(Position, "position");
bounded_id!(Action, "action");

/// A compact set of legal action IDs.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct LegalActions(pub(crate) u16);

impl LegalActions {
    /// Construct a legal-action set from its 16-bit mask.
    #[must_use]
    pub const fn from_mask(mask: u16) -> Self {
        Self(mask)
    }

    /// Return the underlying action mask.
    #[must_use]
    pub const fn mask(self) -> u16 {
        self.0
    }

    /// Return the number of legal actions.
    #[must_use]
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Return whether there are no legal actions.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Return whether `action` belongs to this set.
    #[must_use]
    pub const fn contains(self, action: Action) -> bool {
        self.0 & (1_u16 << action.id()) != 0
    }

    /// Iterate over legal actions in ascending ID order without allocation.
    pub const fn iter(self) -> LegalActionsIter {
        LegalActionsIter(self.0)
    }
}

impl IntoIterator for LegalActions {
    type Item = Action;
    type IntoIter = LegalActionsIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An allocation-free iterator over a [`LegalActions`] bit mask.
#[derive(Clone, Debug)]
pub struct LegalActionsIter(u16);

impl Iterator for LegalActionsIter {
    type Item = Action;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let id = self.0.trailing_zeros() as u8;
        self.0 &= self.0 - 1;
        Some(Action(id))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.0.count_ones() as usize;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for LegalActionsIter {}
impl std::iter::FusedIterator for LegalActionsIter {}
