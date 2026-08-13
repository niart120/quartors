//! Board automorphisms, canonical positions, and solver foundations for Quarto.
//!
//! ```
//! use quartors_solver::RepresentativeLayers;
//!
//! let layers = RepresentativeLayers::through(2)?
//!     .collect::<Result<Vec<_>, _>>()?;
//! let counts = layers.iter().map(|layer| layer.len()).collect::<Vec<_>>();
//! assert_eq!(counts, [1, 8, 148]);
//! # Ok::<(), quartors_solver::RepresentativeEnumerationError>(())
//! ```

mod board_automorphism;
mod canonical;
mod piece_automorphism;
mod representative;

pub use board_automorphism::{BOARD_AUTOMORPHISM_COUNT, BoardAutomorphism};
pub use canonical::{CanonicalPositionError, CanonicalPositionKey};
pub use representative::{
    RepresentativeEnumerationError, RepresentativeLayer, RepresentativeLayers, RepresentativeState,
};
