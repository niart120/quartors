//! Board automorphisms, canonical positions, and solver foundations for Quarto.

mod board_automorphism;
mod canonical;
mod piece_automorphism;
mod representative;

pub use board_automorphism::{BOARD_AUTOMORPHISM_COUNT, BoardAutomorphism};
pub use canonical::{CanonicalPositionError, CanonicalPositionKey};
pub use representative::{
    RepresentativeEnumerationError, RepresentativeLayer, RepresentativeLayers, RepresentativeState,
};
