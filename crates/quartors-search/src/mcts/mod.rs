//! Single-owner PUCT search and its contiguous node arena.

pub(crate) mod node;
pub(crate) mod tree;

use std::{error::Error, fmt};

use quartors_core::State;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::{
    BatchEvaluator, EvaluationError, MctsConfig, RootNoise, SearchResult, masked_softmax,
    selection::apply_root_noise,
};
use node::Node;
use tree::{build_result, evaluate_one, expand_node_with_priors, run_simulation};

/// A search could not produce a complete result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchError {
    /// A terminal state has no action to search.
    TerminalRoot,
    /// The configured contiguous arena cannot hold the required expansion.
    NodeLimitExceeded {
        /// Configured arena limit.
        max_nodes: usize,
        /// Nodes needed to preserve a complete expansion.
        required_nodes: usize,
    },
    /// The evaluator returned invalid data.
    Evaluation(EvaluationError),
    /// A state rejected an action from its own legal-action set.
    TreeInvariant,
}

impl fmt::Display for SearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TerminalRoot => formatter.write_str("cannot search a terminal root state"),
            Self::NodeLimitExceeded {
                max_nodes,
                required_nodes,
            } => write!(
                formatter,
                "node limit {max_nodes} cannot hold the required {required_nodes} nodes"
            ),
            Self::Evaluation(error) => write!(formatter, "invalid evaluation: {error}"),
            Self::TreeInvariant => {
                formatter.write_str("search tree action disagreed with the game state")
            }
        }
    }
}

impl Error for SearchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Evaluation(error) => Some(error),
            _ => None,
        }
    }
}

impl From<EvaluationError> for SearchError {
    fn from(error: EvaluationError) -> Self {
        Self::Evaluation(error)
    }
}

fn default_node_capacity(simulations: u32) -> usize {
    capacity_with_root(usize::try_from(simulations).ok())
}

fn capacity_with_root(simulation_capacity: Option<usize>) -> usize {
    simulation_capacity.unwrap_or(usize::MAX).saturating_add(1)
}

/// A single-owner PUCT search using a Rust batch evaluator.
#[derive(Clone, Debug)]
pub struct Mcts<E> {
    config: MctsConfig,
    evaluator: E,
}

impl<E> Mcts<E>
where
    E: BatchEvaluator,
{
    /// Construct a search object with validated configuration and a Rust evaluator.
    #[must_use]
    pub const fn new(config: MctsConfig, evaluator: E) -> Self {
        Self { config, evaluator }
    }

    /// Search one non-terminal state using `seed` for all evaluator and tie-break randomness.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError`] for a terminal root, invalid evaluation, state invariant failure,
    /// or a node-arena capacity overrun.
    pub fn search(&mut self, state: State, seed: u64) -> Result<SearchResult, SearchError> {
        self.search_internal(state, seed, None)
    }

    /// Search with seeded Dirichlet noise mixed into the legal root prior.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::search`].
    pub fn search_with_root_noise(
        &mut self,
        state: State,
        seed: u64,
        root_noise: RootNoise,
    ) -> Result<SearchResult, SearchError> {
        self.search_internal(state, seed, Some(root_noise))
    }

    fn search_internal(
        &mut self,
        state: State,
        seed: u64,
        root_noise: Option<RootNoise>,
    ) -> Result<SearchResult, SearchError> {
        let root_actor = state.actor().ok_or(SearchError::TerminalRoot)?;
        self.evaluator.reseed(seed);
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let root_evaluation = evaluate_one(&mut self.evaluator, state)?;
        let root = Node::new(state, root_actor, None, 1.0);
        let capacity = self
            .config
            .max_nodes()
            .unwrap_or_else(|| default_node_capacity(self.config.simulations()));
        let mut arena = Vec::with_capacity(capacity.min(1024));
        arena.push(root);
        let mut root_priors = masked_softmax(
            &root_evaluation.policy_logits,
            arena[0].state.legal_actions(),
        )?;
        if let Some(noise) = root_noise {
            apply_root_noise(
                &mut root_priors,
                arena[0].state.legal_actions(),
                noise,
                &mut rng,
            );
        }
        expand_node_with_priors(&mut arena, 0, &root_priors, self.config.max_nodes())?;

        for _ in 0..self.config.simulations() {
            run_simulation(&mut arena, &mut self.evaluator, self.config, &mut rng)?;
        }

        Ok(build_result(&arena, self.config.simulations()))
    }
}

#[cfg(test)]
mod tests {
    use super::{capacity_with_root, default_node_capacity};

    #[test]
    fn capacity_with_root_saturates_at_usize_max() {
        assert_eq!(capacity_with_root(Some(41)), 42);
        assert_eq!(capacity_with_root(Some(usize::MAX)), usize::MAX);
        assert_eq!(capacity_with_root(None), usize::MAX);
    }

    #[test]
    fn default_node_capacity_handles_maximum_simulations() {
        let expected = usize::try_from(u32::MAX)
            .ok()
            .map_or(usize::MAX, |capacity| capacity.saturating_add(1));

        assert_eq!(default_node_capacity(u32::MAX), expected);
    }
}
