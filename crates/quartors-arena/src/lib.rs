//! Paired evaluation matches between quartors agents.

use std::{error::Error, fmt};

use quartors_core::Player;
use quartors_search::MctsConfig;

/// One of the agent implementations supported by Arena.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentSpec {
    /// Uniformly choose one legal action.
    Random,
    /// Run MCTS with a seeded random-rollout evaluator.
    RolloutMcts {
        /// Per-move search settings.
        mcts: MctsConfig,
        /// Number of random playouts averaged for each evaluated leaf.
        rollouts_per_leaf: u32,
    },
    /// Run MCTS through the cooperative external-evaluation protocol.
    ExternalMcts {
        /// Model-routing value copied to every inference row for this agent.
        model_slot: u8,
        /// Per-move search settings.
        mcts: MctsConfig,
    },
}

impl AgentSpec {
    /// Construct a uniformly random legal-action agent.
    #[must_use]
    pub const fn random() -> Self {
        Self::Random
    }

    /// Construct a rollout-evaluated MCTS agent.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::ZeroRolloutsPerLeaf`] when no rollout was requested.
    pub const fn rollout_mcts(
        mcts: MctsConfig,
        rollouts_per_leaf: u32,
    ) -> Result<Self, ConfigError> {
        if rollouts_per_leaf == 0 {
            return Err(ConfigError::ZeroRolloutsPerLeaf);
        }
        Ok(Self::RolloutMcts {
            mcts,
            rollouts_per_leaf,
        })
    }

    /// Construct an externally evaluated MCTS agent.
    #[must_use]
    pub const fn external_mcts(model_slot: u8, mcts: MctsConfig) -> Self {
        Self::ExternalMcts { model_slot, mcts }
    }

    /// Return a stable diagnostic name for the selected implementation.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::RolloutMcts { .. } => "rollout_mcts",
            Self::ExternalMcts { .. } => "external_mcts",
        }
    }

    /// Return the MCTS settings for search-based agents.
    #[must_use]
    pub const fn mcts(&self) -> Option<MctsConfig> {
        match self {
            Self::Random => None,
            Self::RolloutMcts { mcts, .. } | Self::ExternalMcts { mcts, .. } => Some(*mcts),
        }
    }

    /// Return the rollout count for a rollout-evaluated agent.
    #[must_use]
    pub const fn rollouts_per_leaf(&self) -> Option<u32> {
        match self {
            Self::RolloutMcts {
                rollouts_per_leaf, ..
            } => Some(*rollouts_per_leaf),
            Self::Random | Self::ExternalMcts { .. } => None,
        }
    }

    /// Return the model slot for an externally evaluated agent.
    #[must_use]
    pub const fn model_slot(&self) -> Option<u8> {
        match self {
            Self::ExternalMcts { model_slot, .. } => Some(*model_slot),
            Self::Random | Self::RolloutMcts { .. } => None,
        }
    }
}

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

/// Invalid Arena configuration.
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
    /// Paired roles require an even number of games.
    OddPairedGames(u64),
    /// A rollout MCTS evaluator needs at least one rollout per leaf.
    ZeroRolloutsPerLeaf,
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
            Self::OddPairedGames(games) => write!(
                formatter,
                "paired_roles requires an even game count, got {games}"
            ),
            Self::ZeroRolloutsPerLeaf => {
                formatter.write_str("rollouts_per_leaf must be at least 1")
            }
        }
    }
}

impl Error for ConfigError {}

/// Deterministic agent-role assignment for one scheduled game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameAssignment {
    pair_id: u64,
    agent_a_role: Player,
    seed: u64,
}

impl GameAssignment {
    /// Return the stable pair identifier used to derive this game's seed.
    #[must_use]
    pub const fn pair_id(self) -> u64 {
        self.pair_id
    }

    /// Return the player role assigned to agent A.
    #[must_use]
    pub const fn agent_a_role(self) -> Player {
        self.agent_a_role
    }

    /// Return the pair- and role-specific game seed.
    #[must_use]
    pub const fn seed(self) -> u64 {
        self.seed
    }
}

/// Deterministic game assignment schedule for one Arena configuration.
#[derive(Clone, Copy, Debug)]
pub struct RoleSchedule {
    config: ArenaConfig,
}

impl RoleSchedule {
    /// Construct a schedule for validated Arena settings.
    #[must_use]
    pub const fn new(config: ArenaConfig) -> Self {
        Self { config }
    }

    /// Return the assignment for `game_id`, or `None` outside the configured range.
    #[must_use]
    pub fn assignment(self, game_id: u64) -> Option<GameAssignment> {
        if game_id >= self.config.games() {
            return None;
        }
        let (pair_id, agent_a_role, role_stream) = if self.config.paired_roles() {
            (
                game_id / 2,
                if game_id.is_multiple_of(2) {
                    Player::P0
                } else {
                    Player::P1
                },
                game_id % 2,
            )
        } else {
            (
                game_id,
                if game_id.is_multiple_of(2) {
                    Player::P0
                } else {
                    Player::P1
                },
                u64::from(!game_id.is_multiple_of(2)),
            )
        };
        Some(GameAssignment {
            pair_id,
            agent_a_role,
            seed: game_seed(self.config.seed(), pair_id, role_stream),
        })
    }
}

fn game_seed(base_seed: u64, pair_id: u64, role_stream: u64) -> u64 {
    mix_seed(
        base_seed
            ^ pair_id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ role_stream.wrapping_mul(0xd1b5_4a32_d192_ed03),
    )
}

fn mix_seed(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use quartors_core::Player;
    use quartors_search::MctsConfig;

    use super::{AgentSpec, ArenaConfig, ConfigError, RoleSchedule};

    #[test]
    fn config_agents_and_paired_schedule_validate_the_arena_contract() {
        let mcts = MctsConfig::new(16, 1.25, None).unwrap();
        let config = ArenaConfig::new(6, 3, true).unwrap().with_seed(91);

        assert_eq!(config.games(), 6);
        assert_eq!(config.concurrent_games(), 3);
        assert_eq!(config.seed(), 91);
        assert!(config.paired_roles());
        assert_eq!(ArenaConfig::new(0, 1, true), Err(ConfigError::ZeroGames));
        assert_eq!(
            ArenaConfig::new(2, 0, true),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 0,
            })
        );
        assert_eq!(
            ArenaConfig::new(2, 3, true),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 3,
            })
        );
        assert_eq!(
            ArenaConfig::new(3, 1, true),
            Err(ConfigError::OddPairedGames(3))
        );

        assert_eq!(AgentSpec::random().kind(), "random");
        assert_eq!(
            AgentSpec::rollout_mcts(mcts, 0),
            Err(ConfigError::ZeroRolloutsPerLeaf)
        );
        let rollout = AgentSpec::rollout_mcts(mcts, 2).unwrap();
        assert_eq!(rollout.mcts(), Some(mcts));
        assert_eq!(rollout.rollouts_per_leaf(), Some(2));
        let external = AgentSpec::external_mcts(255, mcts);
        assert_eq!(external.model_slot(), Some(255));

        let schedule = RoleSchedule::new(config);
        let assignments = (0..config.games())
            .map(|game_id| schedule.assignment(game_id).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            assignments
                .iter()
                .filter(|assignment| assignment.agent_a_role() == Player::P0)
                .count(),
            3
        );
        assert_eq!(assignments[0].agent_a_role(), Player::P0);
        assert_eq!(assignments[1].agent_a_role(), Player::P1);
        assert_eq!(assignments[0].pair_id(), assignments[1].pair_id());
        assert_ne!(assignments[0].seed(), assignments[1].seed());
        assert_eq!(assignments[0], schedule.assignment(0).unwrap());
        assert_eq!(schedule.assignment(config.games()), None);
    }
}
