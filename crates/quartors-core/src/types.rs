//! Core domain types and fixed-size action collections.

use std::{error::Error, fmt};

/// Width and height of the square board.
pub const BOARD_SIZE: usize = 4;
/// Number of cells and pieces in a game.
pub const BOARD_CELLS: usize = BOARD_SIZE * BOARD_SIZE;
/// Number of entries on each action axis, including the `none` entry.
pub const ACTION_AXIS_SIZE: usize = BOARD_CELLS + 1;
/// Axis index used when an action has no placement or no piece to give.
pub const ACTION_NONE_INDEX: usize = BOARD_CELLS;
/// Matrix shape of the compound action encoding.
pub const ACTION_SHAPE: [usize; 2] = [ACTION_AXIS_SIZE, ACTION_AXIS_SIZE];
/// Number of scalar entries in the compound action matrix.
pub const ACTION_SIZE: usize = ACTION_AXIS_SIZE * ACTION_AXIS_SIZE;
/// Number of valid action values; `(none, none)` is not an action.
pub const VALID_ACTION_COUNT: usize = ACTION_SIZE - 1;
/// Number of `u64` words required for the fixed legal-action bitset.
pub const LEGAL_ACTION_WORDS: usize = ACTION_SIZE.div_ceil(u64::BITS as usize);
/// Maximum number of compound actions in one game.
pub const MAX_PLIES: u8 = 17;
/// Number of planes in observation version 2.
pub const OBSERVATION_PLANES: usize = 26;
/// Number of scalar values in observation version 2.
pub const OBSERVATION_SIZE: usize = OBSERVATION_PLANES * BOARD_CELLS;
/// Current observation encoding version.
pub const OBSERVATION_VERSION: u16 = 2;
/// Current action encoding version.
pub const ACTION_ENCODING_VERSION: u16 = 2;
/// Current internal state encoding version.
pub const STATE_ENCODING_VERSION: u16 = 2;
/// Byte length of an encoded state version 2.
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
                if value < BOARD_CELLS as u8 {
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

/// A compound Quarto action with its meaning carried by the variant.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Action {
    /// Give the first piece before any placement has occurred.
    GiveOnly(Piece),
    /// Place the selected piece and end the game.
    PlaceOnly(Position),
    /// Place the selected piece and give the next piece to the other player.
    PlaceAndGive {
        /// Position at which to place the selected piece.
        position: Position,
        /// Piece the other player must place next.
        give_piece: Piece,
    },
}

impl Action {
    /// Construct an initial give-only action.
    #[must_use]
    pub const fn give_only(piece: Piece) -> Self {
        Self::GiveOnly(piece)
    }

    /// Construct a terminal placement action.
    #[must_use]
    pub const fn place_only(position: Position) -> Self {
        Self::PlaceOnly(position)
    }

    /// Construct a non-terminal placement-and-give action.
    #[must_use]
    pub const fn place_and_give(position: Position, give_piece: Piece) -> Self {
        Self::PlaceAndGive {
            position,
            give_piece,
        }
    }

    /// Return the row-major index in the 17 by 17 action matrix.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::GiveOnly(piece) => ACTION_NONE_INDEX * ACTION_AXIS_SIZE + piece.id() as usize,
            Self::PlaceOnly(position) => {
                position.id() as usize * ACTION_AXIS_SIZE + ACTION_NONE_INDEX
            }
            Self::PlaceAndGive {
                position,
                give_piece,
            } => position.id() as usize * ACTION_AXIS_SIZE + give_piece.id() as usize,
        }
    }

    /// Decode a valid action matrix index.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidActionIndex`] for an out-of-range index or the invalid
    /// `(none, none)` entry.
    pub fn from_index(index: usize) -> Result<Self, InvalidActionIndex> {
        if index >= ACTION_SIZE {
            return Err(InvalidActionIndex { index });
        }
        let place = index / ACTION_AXIS_SIZE;
        let give = index % ACTION_AXIS_SIZE;
        match (place, give) {
            (ACTION_NONE_INDEX, ACTION_NONE_INDEX) => Err(InvalidActionIndex { index }),
            (ACTION_NONE_INDEX, give) => Ok(Self::GiveOnly(Piece(give as u8))),
            (place, ACTION_NONE_INDEX) => Ok(Self::PlaceOnly(Position(place as u8))),
            (place, give) => Ok(Self::PlaceAndGive {
                position: Position(place as u8),
                give_piece: Piece(give as u8),
            }),
        }
    }

    /// Return the placement position, if this action places a piece.
    #[must_use]
    pub const fn position(self) -> Option<Position> {
        match self {
            Self::GiveOnly(_) => None,
            Self::PlaceOnly(position) | Self::PlaceAndGive { position, .. } => Some(position),
        }
    }

    /// Return the piece given by this action, if any.
    #[must_use]
    pub const fn give_piece(self) -> Option<Piece> {
        match self {
            Self::GiveOnly(piece)
            | Self::PlaceAndGive {
                give_piece: piece, ..
            } => Some(piece),
            Self::PlaceOnly(_) => None,
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GiveOnly(piece) => write!(formatter, "GiveOnly({})", piece.id()),
            Self::PlaceOnly(position) => write!(formatter, "PlaceOnly({})", position.id()),
            Self::PlaceAndGive {
                position,
                give_piece,
            } => write!(
                formatter,
                "PlaceAndGive({}, {})",
                position.id(),
                give_piece.id()
            ),
        }
    }
}

/// An action-matrix index that does not identify one of the 288 actions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidActionIndex {
    index: usize,
}

impl InvalidActionIndex {
    /// Return the rejected index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.index
    }
}

impl fmt::Display for InvalidActionIndex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "action index {} does not identify a valid compound action",
            self.index
        )
    }
}

impl Error for InvalidActionIndex {}

impl TryFrom<usize> for Action {
    type Error = InvalidActionIndex;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        Self::from_index(value)
    }
}

/// A fixed-size set of legal compound actions.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct LegalActions(pub(crate) [u64; LEGAL_ACTION_WORDS]);

impl LegalActions {
    /// Return an empty legal-action set.
    #[must_use]
    pub const fn empty() -> Self {
        Self([0; LEGAL_ACTION_WORDS])
    }

    pub(crate) fn insert(&mut self, action: Action) {
        let index = action.index();
        self.0[index / u64::BITS as usize] |= 1_u64 << (index % u64::BITS as usize);
    }

    /// Return the fixed words used by the bitset.
    #[must_use]
    pub const fn words(self) -> [u64; LEGAL_ACTION_WORDS] {
        self.0
    }

    /// Return the number of legal actions.
    #[must_use]
    pub fn len(self) -> usize {
        self.0.iter().map(|word| word.count_ones() as usize).sum()
    }

    /// Return whether there are no legal actions.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    /// Return whether `action` belongs to this set.
    #[must_use]
    pub const fn contains(self, action: Action) -> bool {
        let index = action.index();
        self.0[index / u64::BITS as usize] & (1_u64 << (index % u64::BITS as usize)) != 0
    }

    /// Iterate over legal actions in ascending matrix-index order without allocation.
    pub const fn iter(self) -> LegalActionsIter {
        LegalActionsIter {
            words: self.0,
            word_index: 0,
        }
    }
}

impl IntoIterator for LegalActions {
    type Item = Action;
    type IntoIter = LegalActionsIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An allocation-free iterator over a [`LegalActions`] bitset.
#[derive(Clone, Debug)]
pub struct LegalActionsIter {
    words: [u64; LEGAL_ACTION_WORDS],
    word_index: usize,
}

impl Iterator for LegalActionsIter {
    type Item = Action;

    fn next(&mut self) -> Option<Self::Item> {
        while self.word_index < LEGAL_ACTION_WORDS {
            let word = &mut self.words[self.word_index];
            if *word == 0 {
                self.word_index += 1;
                continue;
            }
            let bit = word.trailing_zeros() as usize;
            *word &= *word - 1;
            let index = self.word_index * u64::BITS as usize + bit;
            if let Ok(action) = Action::from_index(index) {
                return Some(action);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.words[self.word_index.min(LEGAL_ACTION_WORDS)..]
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum();
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for LegalActionsIter {}
impl std::iter::FusedIterator for LegalActionsIter {}
