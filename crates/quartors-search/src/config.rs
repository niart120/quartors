//! Validated MCTS configuration.

use std::{error::Error, fmt};

/// A validated configuration for one MCTS search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MctsConfig {
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
}

impl MctsConfig {
    /// Construct a search configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when simulations is zero, `c_puct` is not finite and positive,
    /// or the node limit cannot hold a root and one child.
    pub fn new(
        simulations: u32,
        c_puct: f32,
        max_nodes: Option<usize>,
    ) -> Result<Self, ConfigError> {
        if simulations == 0 {
            return Err(ConfigError::ZeroSimulations);
        }
        if !c_puct.is_finite() || c_puct <= 0.0 {
            return Err(ConfigError::InvalidCPuct);
        }
        if let Some(provided @ 0..=1) = max_nodes {
            return Err(ConfigError::MaxNodesTooSmall { provided });
        }
        Ok(Self {
            simulations,
            c_puct,
            max_nodes,
        })
    }

    /// Return the number of simulations.
    #[must_use]
    pub const fn simulations(self) -> u32 {
        self.simulations
    }

    /// Return the PUCT exploration coefficient.
    #[must_use]
    pub const fn c_puct(self) -> f32 {
        self.c_puct
    }

    /// Return the optional node-arena capacity limit.
    #[must_use]
    pub const fn max_nodes(self) -> Option<usize> {
        self.max_nodes
    }
}

impl Default for MctsConfig {
    fn default() -> Self {
        Self {
            simulations: 800,
            c_puct: 1.5,
            max_nodes: None,
        }
    }
}

/// Invalid MCTS configuration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// At least one simulation is required.
    ZeroSimulations,
    /// The PUCT coefficient must be finite and positive.
    InvalidCPuct,
    /// The node arena must hold at least a root and one child.
    MaxNodesTooSmall {
        /// The rejected capacity.
        provided: usize,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroSimulations => formatter.write_str("simulations must be at least 1"),
            Self::InvalidCPuct => formatter.write_str("c_puct must be finite and greater than 0"),
            Self::MaxNodesTooSmall { provided } => {
                write!(formatter, "max_nodes must be at least 2, got {provided}")
            }
        }
    }
}

impl Error for ConfigError {}
