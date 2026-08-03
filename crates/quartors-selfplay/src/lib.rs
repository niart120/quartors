//! Self-play scheduling and training sample generation for quartors.

use std::{error::Error, fmt};

use quartors_core::MAX_PLIES;
use quartors_search::MctsConfig;

const DEFAULT_MAX_BUFFERED_SAMPLES: usize = 65_536;

/// Validated settings shared by blocking and cooperative self-play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfPlayConfig {
    games: u64,
    concurrent_games: usize,
    mcts: MctsConfig,
    temperature: f32,
    temperature_until_ply: u8,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
    seed: u64,
    model_version: u64,
    max_buffered_samples: usize,
}

impl SelfPlayConfig {
    /// Construct settings with the documented self-play defaults.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when no game can be scheduled, the concurrency is outside
    /// `1..=games`, or the default sample buffer cannot reserve every concurrent game.
    pub fn new(games: u64, concurrent_games: usize, mcts: MctsConfig) -> Result<Self, ConfigError> {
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
        let config = Self {
            games,
            concurrent_games,
            mcts,
            temperature: 1.0,
            temperature_until_ply: 12,
            dirichlet_alpha: 0.3,
            root_noise_fraction: 0.25,
            seed: 0,
            model_version: 0,
            max_buffered_samples: DEFAULT_MAX_BUFFERED_SAMPLES,
        };
        config.validate_sample_buffer(DEFAULT_MAX_BUFFERED_SAMPLES)?;
        Ok(config)
    }

    /// Set the exploratory action-selection temperature and its exclusive ply limit.
    pub fn with_temperature_schedule(
        mut self,
        temperature: f32,
        temperature_until_ply: u8,
    ) -> Result<Self, ConfigError> {
        if !temperature.is_finite() || temperature < 0.0 {
            return Err(ConfigError::InvalidTemperature);
        }
        if temperature_until_ply > MAX_PLIES {
            return Err(ConfigError::InvalidTemperatureUntilPly(
                temperature_until_ply,
            ));
        }
        self.temperature = temperature;
        self.temperature_until_ply = temperature_until_ply;
        Ok(self)
    }

    /// Set Dirichlet root-noise parameters.
    pub fn with_root_noise(
        mut self,
        dirichlet_alpha: f32,
        root_noise_fraction: f32,
    ) -> Result<Self, ConfigError> {
        if !dirichlet_alpha.is_finite() || dirichlet_alpha <= 0.0 {
            return Err(ConfigError::InvalidDirichletAlpha);
        }
        if !root_noise_fraction.is_finite() || !(0.0..=1.0).contains(&root_noise_fraction) {
            return Err(ConfigError::InvalidRootNoiseFraction);
        }
        self.dirichlet_alpha = dirichlet_alpha;
        self.root_noise_fraction = root_noise_fraction;
        Ok(self)
    }

    /// Set the base seed used to derive stable per-game streams.
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Set the model version copied to every generated sample.
    #[must_use]
    pub const fn with_model_version(mut self, model_version: u64) -> Self {
        self.model_version = model_version;
        self
    }

    /// Set the bounded completed-sample capacity.
    pub fn with_max_buffered_samples(
        mut self,
        max_buffered_samples: usize,
    ) -> Result<Self, ConfigError> {
        self.validate_sample_buffer(max_buffered_samples)?;
        self.max_buffered_samples = max_buffered_samples;
        Ok(self)
    }

    fn validate_sample_buffer(&self, provided: usize) -> Result<(), ConfigError> {
        let minimum = self
            .concurrent_games
            .checked_mul(usize::from(MAX_PLIES))
            .ok_or(ConfigError::SampleBufferCapacityOverflow)?;
        if provided < minimum {
            return Err(ConfigError::SampleBufferTooSmall { minimum, provided });
        }
        Ok(())
    }

    /// Return the requested game count.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }

    /// Return the maximum number of active games.
    #[must_use]
    pub const fn concurrent_games(self) -> usize {
        self.concurrent_games
    }

    /// Return the per-move search settings.
    #[must_use]
    pub const fn mcts(self) -> MctsConfig {
        self.mcts
    }

    /// Return the action-selection temperature for `ply`.
    #[must_use]
    pub fn temperature_for_ply(self, ply: u8) -> f32 {
        if ply < self.temperature_until_ply {
            self.temperature
        } else {
            0.0
        }
    }

    /// Return the Dirichlet concentration used at every self-play root.
    #[must_use]
    pub const fn dirichlet_alpha(self) -> f32 {
        self.dirichlet_alpha
    }

    /// Return the fraction of the root prior replaced by noise.
    #[must_use]
    pub const fn root_noise_fraction(self) -> f32 {
        self.root_noise_fraction
    }

    /// Return the base seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }

    /// Return the fixed model version.
    #[must_use]
    pub const fn model_version(self) -> u64 {
        self.model_version
    }

    /// Return the maximum number of completed samples retained in memory.
    #[must_use]
    pub const fn max_buffered_samples(self) -> usize {
        self.max_buffered_samples
    }
}

/// Invalid self-play settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// At least one game is required.
    ZeroGames,
    /// Concurrency must be within `1..=games`.
    InvalidConcurrentGames {
        /// Requested total games.
        games: u64,
        /// Requested concurrent games.
        concurrent_games: usize,
    },
    /// Temperature must be finite and non-negative.
    InvalidTemperature,
    /// Temperature scheduling cannot extend beyond the maximum game length.
    InvalidTemperatureUntilPly(u8),
    /// Dirichlet alpha must be finite and positive.
    InvalidDirichletAlpha,
    /// Root-noise fraction must be finite and within `[0, 1]`.
    InvalidRootNoiseFraction,
    /// The reservation calculation overflowed the platform capacity.
    SampleBufferCapacityOverflow,
    /// The sample buffer cannot reserve every active game to its maximum length.
    SampleBufferTooSmall {
        /// Required minimum capacity.
        minimum: usize,
        /// Rejected capacity.
        provided: usize,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroGames => formatter.write_str("games must be at least 1"),
            Self::InvalidConcurrentGames {
                games,
                concurrent_games,
            } => write!(
                formatter,
                "concurrent_games must be within 1..={games}, got {concurrent_games}"
            ),
            Self::InvalidTemperature => {
                formatter.write_str("temperature must be finite and at least 0")
            }
            Self::InvalidTemperatureUntilPly(value) => write!(
                formatter,
                "temperature_until_ply must be within 0..={MAX_PLIES}, got {value}"
            ),
            Self::InvalidDirichletAlpha => {
                formatter.write_str("dirichlet_alpha must be finite and greater than 0")
            }
            Self::InvalidRootNoiseFraction => {
                formatter.write_str("root_noise_fraction must be finite and within [0, 1]")
            }
            Self::SampleBufferCapacityOverflow => {
                formatter.write_str("sample buffer reservation exceeds platform capacity")
            }
            Self::SampleBufferTooSmall { minimum, provided } => write!(
                formatter,
                "max_buffered_samples must be at least {minimum}, got {provided}"
            ),
        }
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use quartors_search::MctsConfig;

    use super::{ConfigError, SelfPlayConfig};

    #[test]
    fn config_validates_boundaries_and_applies_the_temperature_schedule() {
        let mcts = MctsConfig::new(8, 1.25, None).unwrap();
        let config = SelfPlayConfig::new(4, 2, mcts)
            .unwrap()
            .with_temperature_schedule(0.75, 12)
            .unwrap()
            .with_root_noise(0.4, 0.2)
            .unwrap()
            .with_seed(91)
            .with_model_version(7)
            .with_max_buffered_samples(64)
            .unwrap();

        assert_eq!(config.games(), 4);
        assert_eq!(config.concurrent_games(), 2);
        assert_eq!(config.mcts(), mcts);
        assert_eq!(config.temperature_for_ply(11), 0.75);
        assert_eq!(config.temperature_for_ply(12), 0.0);
        assert_eq!(config.dirichlet_alpha(), 0.4);
        assert_eq!(config.root_noise_fraction(), 0.2);
        assert_eq!(config.seed(), 91);
        assert_eq!(config.model_version(), 7);
        assert_eq!(config.max_buffered_samples(), 64);

        assert_eq!(SelfPlayConfig::new(0, 1, mcts), Err(ConfigError::ZeroGames));
        assert_eq!(
            SelfPlayConfig::new(2, 0, mcts),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 0,
            })
        );
        assert_eq!(
            SelfPlayConfig::new(2, 3, mcts),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 3,
            })
        );
        assert_eq!(
            config.with_temperature_schedule(f32::NAN, 12),
            Err(ConfigError::InvalidTemperature)
        );
        assert_eq!(
            config.with_temperature_schedule(1.0, 33),
            Err(ConfigError::InvalidTemperatureUntilPly(33))
        );
        assert_eq!(
            config.with_root_noise(0.0, 0.25),
            Err(ConfigError::InvalidDirichletAlpha)
        );
        assert_eq!(
            config.with_root_noise(0.3, 1.01),
            Err(ConfigError::InvalidRootNoiseFraction)
        );
        assert_eq!(
            config.with_max_buffered_samples(63),
            Err(ConfigError::SampleBufferTooSmall {
                minimum: 64,
                provided: 63,
            })
        );
    }
}
