//! Deterministic incremental enumeration of representative continuation states.

use std::{collections::BTreeMap, error::Error, fmt};

use quartors_core::{Action, IllegalAction, Piece, Player, State};

use crate::{CanonicalPositionError, CanonicalPositionKey};

const MAX_PLACEMENTS_WITH_SELECTED_PIECE: u8 = 15;

/// One canonical key and a legal reachable state witnessing that orbit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RepresentativeState {
    key: CanonicalPositionKey,
    state: State,
}

impl RepresentativeState {
    /// Return the canonical actor-relative key.
    #[must_use]
    pub const fn key(&self) -> CanonicalPositionKey {
        self.key
    }

    /// Return a legal reachable state in this orbit.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }
}

/// All representative continuation states with one placement count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepresentativeLayer {
    placement_count: u8,
    representatives: Vec<RepresentativeState>,
}

impl RepresentativeLayer {
    /// Return the number of pieces placed in every state in this layer.
    #[must_use]
    pub const fn placement_count(&self) -> u8 {
        self.placement_count
    }

    /// Return the number of distinct actor-relative orbits in this layer.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.representatives.len()
    }

    /// Return whether this layer contains no continuation states.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.representatives.is_empty()
    }

    /// Return representatives in ascending canonical-key order.
    #[must_use]
    pub fn representatives(&self) -> &[RepresentativeState] {
        &self.representatives
    }
}

/// An iterator over representative layers from `0+1` through a requested layer.
#[derive(Debug)]
pub struct RepresentativeLayers {
    maximum: u8,
    next_placement_count: u8,
    frontier: Vec<RepresentativeState>,
    pending_error: Option<RepresentativeEnumerationError>,
    finished: bool,
}

impl RepresentativeLayers {
    /// Construct an iterator from `0+1` through `max_placements+1`.
    ///
    /// The count must be in `0..=15`; after 16 placements a legal game is
    /// terminal and has no selected piece.
    ///
    /// Representative counts and resource use are currently verified only
    /// through four placements. Larger accepted inputs have no performance or
    /// completion-time guarantee.
    ///
    /// # Errors
    ///
    /// Returns [`RepresentativeEnumerationError::MaximumPlacementsOutOfRange`]
    /// when `max_placements` is greater than 15. Internal core transition or
    /// canonicalization failures are returned by the iterator.
    pub fn through(max_placements: u8) -> Result<Self, RepresentativeEnumerationError> {
        if max_placements > MAX_PLACEMENTS_WITH_SELECTED_PIECE {
            return Err(
                RepresentativeEnumerationError::MaximumPlacementsOutOfRange {
                    requested: max_placements,
                    maximum: MAX_PLACEMENTS_WITH_SELECTED_PIECE,
                },
            );
        }

        let first_piece = Piece::try_from(0).expect("piece zero is in range");
        let state = State::initial(Player::P0)
            .apply(Action::give_only(first_piece))
            .map_err(RepresentativeEnumerationError::UnexpectedIllegalAction)?;
        let key = CanonicalPositionKey::try_from(&state)
            .map_err(RepresentativeEnumerationError::CanonicalPosition)?;
        Ok(Self {
            maximum: max_placements,
            next_placement_count: 0,
            frontier: vec![RepresentativeState { key, state }],
            pending_error: None,
            finished: false,
        })
    }
}

impl Iterator for RepresentativeLayers {
    type Item = Result<RepresentativeLayer, RepresentativeEnumerationError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        if let Some(error) = self.pending_error.take() {
            self.finished = true;
            return Some(Err(error));
        }
        if self.next_placement_count > self.maximum {
            self.finished = true;
            return None;
        }

        let placement_count = self.next_placement_count;
        let representatives = std::mem::take(&mut self.frontier);
        if placement_count < self.maximum {
            match next_layer(&representatives) {
                Ok(frontier) => self.frontier = frontier,
                Err(error) => self.pending_error = Some(error),
            }
        }
        self.next_placement_count += 1;
        Some(Ok(RepresentativeLayer {
            placement_count,
            representatives,
        }))
    }
}

/// Representative-state enumeration failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RepresentativeEnumerationError {
    /// A continuation layer cannot exist after the board has filled.
    MaximumPlacementsOutOfRange {
        /// Rejected placement count.
        requested: u8,
        /// Largest supported placement count with a selected piece.
        maximum: u8,
    },
    /// An action returned by the core legal-action iterator was rejected.
    UnexpectedIllegalAction(IllegalAction),
    /// A generated continuation state could not be canonicalized.
    CanonicalPosition(CanonicalPositionError),
}

impl fmt::Display for RepresentativeEnumerationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaximumPlacementsOutOfRange { requested, maximum } => write!(
                formatter,
                "representative layers require max placements in 0..={maximum}, got {requested}"
            ),
            Self::UnexpectedIllegalAction(error) => {
                write!(
                    formatter,
                    "core rejected an enumerated legal action: {error}"
                )
            }
            Self::CanonicalPosition(error) => {
                write!(
                    formatter,
                    "generated state could not be canonicalized: {error}"
                )
            }
        }
    }
}

impl Error for RepresentativeEnumerationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::MaximumPlacementsOutOfRange { .. } => None,
            Self::UnexpectedIllegalAction(error) => Some(error),
            Self::CanonicalPosition(error) => Some(error),
        }
    }
}

fn next_layer(
    representatives: &[RepresentativeState],
) -> Result<Vec<RepresentativeState>, RepresentativeEnumerationError> {
    let mut next = BTreeMap::new();
    for representative in representatives {
        let state = representative.state;
        for action in state.legal_actions() {
            if !matches!(action, Action::PlaceAndGive { .. }) {
                continue;
            }
            let child = state
                .apply(action)
                .map_err(RepresentativeEnumerationError::UnexpectedIllegalAction)?;
            let key = CanonicalPositionKey::try_from(&child)
                .map_err(RepresentativeEnumerationError::CanonicalPosition)?;
            next.entry(key).or_insert(child);
        }
    }
    Ok(next
        .into_iter()
        .map(|(key, state)| RepresentativeState { key, state })
        .collect())
}
