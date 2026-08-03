//! Validated Arena scheduling settings.

use crate::ConfigError;

/// Validated scheduling settings shared by blocking and cooperative Arena runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArenaConfig {
    games: u64,
    concurrent_games: usize,
    seed: u64,
    paired_roles: bool,
}

impl ArenaConfig {
    /// Construct Arena scheduling settings.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when no game can be scheduled, concurrency is outside
    /// `1..=games`, or paired roles were requested with an odd game count.
    pub fn new(
        games: u64,
        concurrent_games: usize,
        paired_roles: bool,
    ) -> Result<Self, ConfigError> {
        if games == 0 {
            return Err(ConfigError::ZeroGames);
        }
        if concurrent_games == 0
            || u64::try_from(concurrent_games).map_or(true, |value| value > games)
        {
            return Err(ConfigError::InvalidConcurrentGames {
                games,
                concurrent_games,
            });
        }
        if paired_roles && !games.is_multiple_of(2) {
            return Err(ConfigError::OddPairedGames(games));
        }
        Ok(Self {
            games,
            concurrent_games,
            seed: 0,
            paired_roles,
        })
    }

    /// Set the base seed used for pair- and role-specific game streams.
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Return the requested number of games.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }

    /// Return the maximum number of active games.
    #[must_use]
    pub const fn concurrent_games(self) -> usize {
        self.concurrent_games
    }

    /// Return the base seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }

    /// Return whether adjacent games form role-swapped pairs.
    #[must_use]
    pub const fn paired_roles(self) -> bool {
        self.paired_roles
    }
}
