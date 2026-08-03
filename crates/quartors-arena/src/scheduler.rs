//! Deterministic role assignment and Arena search seeds.

use quartors_core::Player;

use crate::ArenaConfig;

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

pub(crate) fn move_seed(game_seed: u64, ply: u8, actor: Player) -> u64 {
    mix_seed(game_seed ^ u64::from(ply).wrapping_mul(2) ^ u64::from(actor as u8))
}

fn game_seed(base_seed: u64, pair_id: u64, role_stream: u64) -> u64 {
    mix_seed(
        base_seed
            ^ pair_id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ role_stream.wrapping_mul(0xd1b5_4a32_d192_ed03),
    )
}

pub(crate) fn mix_seed(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use quartors_core::{Player, State};
    use quartors_search::{Evaluation, MctsConfig, SearchAdvance, SearchMachine, SearchResult};

    use crate::{
        AgentSpec, ArenaConfig, ConfigError, RoleSchedule,
        agent::{new_arena_search, select_arena_action},
    };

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
                concurrent_games: 0
            })
        );
        assert_eq!(
            ArenaConfig::new(2, 3, true),
            Err(ConfigError::InvalidConcurrentGames {
                games: 2,
                concurrent_games: 3
            })
        );
        assert_eq!(
            ArenaConfig::new(3, 1, true),
            Err(ConfigError::OddPairedGames(3))
        );

        assert_eq!(AgentSpec::random().mcts(), None);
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

    #[test]
    fn arena_external_search_matches_the_no_noise_machine_and_selects_maximum_visits() {
        let state = State::initial(Player::P0);
        let config = MctsConfig::new(16, 1.5, None).unwrap();
        let seed = 77;

        let arena_result = complete_uniform(new_arena_search(state, config, seed).unwrap());
        let no_noise_result = complete_uniform(SearchMachine::new(state, config, seed).unwrap());

        assert_eq!(arena_result, no_noise_result);
        let action = select_arena_action(&arena_result, seed).unwrap();
        assert_eq!(
            arena_result.visit_counts()[usize::from(action.id())],
            *arena_result.visit_counts().iter().max().unwrap()
        );
    }

    fn complete_uniform(mut machine: SearchMachine) -> SearchResult {
        loop {
            match machine.advance().unwrap() {
                SearchAdvance::EvaluationRequired(request) => machine
                    .submit_evaluations(request.request_id(), &[Evaluation::uniform()])
                    .unwrap(),
                SearchAdvance::Complete(result) => return result,
            }
        }
    }
}
