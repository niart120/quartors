//! Validated Arena agent specifications.

use quartors_core::{Action, State};
use quartors_search::{
    ActionSelectionError, MctsConfig, SearchMachine, SearchMachineError, SearchResult,
};

use crate::{ConfigError, scheduler::mix_seed};

/// One of the agent implementations supported by Arena.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentSpec {
    pub(crate) kind: AgentKind,
}

pub(crate) fn select_arena_action(
    result: &SearchResult,
    seed: u64,
) -> Result<Action, ActionSelectionError> {
    result.select_action(0.0, mix_seed(seed ^ 0xa076_1d64_78bd_642f))
}

pub(crate) fn new_arena_search(
    state: State,
    config: MctsConfig,
    seed: u64,
) -> Result<SearchMachine, SearchMachineError> {
    SearchMachine::new(state, config, seed)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AgentKind {
    Random,
    RolloutMcts {
        mcts: MctsConfig,
        rollouts_per_leaf: u32,
    },
    ExternalMcts {
        model_slot: u8,
        mcts: MctsConfig,
    },
}

impl AgentSpec {
    /// Construct a uniformly random legal-action agent.
    #[must_use]
    pub const fn random() -> Self {
        Self {
            kind: AgentKind::Random,
        }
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
        Ok(Self {
            kind: AgentKind::RolloutMcts {
                mcts,
                rollouts_per_leaf,
            },
        })
    }

    /// Construct an externally evaluated MCTS agent.
    #[must_use]
    pub const fn external_mcts(model_slot: u8, mcts: MctsConfig) -> Self {
        Self {
            kind: AgentKind::ExternalMcts { model_slot, mcts },
        }
    }

    /// Return the MCTS settings for search-based agents.
    #[must_use]
    pub const fn mcts(&self) -> Option<MctsConfig> {
        match &self.kind {
            AgentKind::Random => None,
            AgentKind::RolloutMcts { mcts, .. } | AgentKind::ExternalMcts { mcts, .. } => {
                Some(*mcts)
            }
        }
    }

    /// Return the rollout count for a rollout-evaluated agent.
    #[must_use]
    pub const fn rollouts_per_leaf(&self) -> Option<u32> {
        match &self.kind {
            AgentKind::RolloutMcts {
                rollouts_per_leaf, ..
            } => Some(*rollouts_per_leaf),
            AgentKind::Random | AgentKind::ExternalMcts { .. } => None,
        }
    }

    /// Return the model slot for an externally evaluated agent.
    #[must_use]
    pub const fn model_slot(&self) -> Option<u8> {
        match &self.kind {
            AgentKind::ExternalMcts { model_slot, .. } => Some(*model_slot),
            AgentKind::Random | AgentKind::RolloutMcts { .. } => None,
        }
    }
}
