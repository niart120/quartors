//! Board automorphisms, canonical positions, and solver foundations for Quarto.

mod board_automorphism;
#[cfg(test)]
mod piece_automorphism;

pub use board_automorphism::{BOARD_AUTOMORPHISM_COUNT, BoardAutomorphism};
