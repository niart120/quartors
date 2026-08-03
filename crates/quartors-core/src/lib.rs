//! Quarto game rules, state transitions, observations, and symmetries.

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
const EMPTY: u8 = u8::MAX;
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
        pub struct $name(u8);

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

/// A compact set of legal action IDs.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct LegalActions(u16);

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

/// An action that cannot be applied to a state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IllegalAction {
    /// The action is not legal in the current phase.
    NotLegal {
        /// Rejected action.
        action: Action,
        /// Phase in which the action was rejected.
        phase: Phase,
    },
    /// No action can be applied after the game has ended.
    Terminal {
        /// Rejected action.
        action: Action,
    },
}

impl fmt::Display for IllegalAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLegal { action, phase } => write!(
                formatter,
                "action {} is not legal in the {phase:?} phase",
                action.id()
            ),
            Self::Terminal { action } => {
                write!(
                    formatter,
                    "action {} cannot be applied after game end",
                    action.id()
                )
            }
        }
    }
}

impl Error for IllegalAction {}

/// A terminal state cannot be encoded as an evaluator observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerminalState;

impl fmt::Display for TerminalState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("terminal states do not have evaluator observations")
    }
}

impl Error for TerminalState {}

/// A state violates an invariant from the rules specification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidState(&'static str);

impl fmt::Display for InvalidState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for InvalidState {}

/// State encoding version 1 could not be decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StateDecodeError {
    /// The byte slice does not have the required fixed length.
    InvalidLength {
        /// Actual input length.
        actual: usize,
    },
    /// A field contains an invalid encoded value.
    InvalidField(&'static str),
    /// Decoded fields do not form a valid game state.
    InvalidState(InvalidState),
}

impl fmt::Display for StateDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { actual } => write!(
                formatter,
                "state encoding v1 requires {STATE_ENCODING_SIZE} bytes, got {actual}"
            ),
            Self::InvalidField(field) => write!(formatter, "invalid state encoding field: {field}"),
            Self::InvalidState(error) => write!(formatter, "decoded state is invalid: {error}"),
        }
    }
}

impl Error for StateDecodeError {}

/// Fixed-length evaluator observation version 1.
pub type ObservationV1 = [f32; OBSERVATION_SIZE];

/// An immutable Quarto game state.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct State {
    board: [u8; ACTION_SIZE],
    remaining_mask: u16,
    selected_piece: u8,
    actor: Player,
    phase: Phase,
    ply: u8,
    outcome: Option<Outcome>,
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

/// Encode a non-terminal state into observation version 1.
///
/// The caller owns `out`; the function overwrites all 160 values.
///
/// # Errors
///
/// Returns [`TerminalState`] when `state` has already ended.
pub fn encode_observation_v1(state: &State, out: &mut ObservationV1) -> Result<(), TerminalState> {
    if state.is_terminal() {
        return Err(TerminalState);
    }
    out.fill(0.0);
    for (position, piece) in state.board.iter().copied().enumerate() {
        if piece == EMPTY {
            continue;
        }
        out[position] = 1.0;
        for attribute in 0..4 {
            out[(attribute + 1) * ACTION_SIZE + position] = f32::from(piece >> attribute & 1);
        }
    }
    if let Some(selected_piece) = state.selected_piece() {
        for attribute in 0..4 {
            let value = f32::from(selected_piece.id() >> attribute & 1);
            out[(attribute + 5) * ACTION_SIZE..(attribute + 6) * ACTION_SIZE].fill(value);
        }
    }
    if state.phase == Phase::Place {
        out[9 * ACTION_SIZE..10 * ACTION_SIZE].fill(1.0);
    }
    Ok(())
}

fn has_winning_line(board: &[u8; ACTION_SIZE]) -> bool {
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

#[cfg(test)]
mod tests {
    use super::{Action, Player, State};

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

#[cfg(test)]
mod property_tests;
