//! PUCT MCTS and batched evaluation state machines for quartors.

use std::error::Error;
use std::fmt;

use quartors_core::{ACTION_SIZE, LegalActions, State};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

mod mcts;

pub use mcts::{
    ActionSelectionError, LeafRequest, Mcts, RootNoise, RootNoiseError, SearchAdvance, SearchError,
    SearchMachine, SearchMachineError, SearchResult,
};

/// One externally evaluated batch of non-terminal search leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct InferenceBatch {
    id: u64,
    states: Vec<State>,
    model_slots: Vec<u8>,
}

impl InferenceBatch {
    /// Construct a batch from state/model-slot row pairs.
    ///
    /// # Errors
    ///
    /// Returns [`InferenceBatchError::TerminalState`] when any row is terminal.
    pub fn from_rows(
        id: u64,
        rows: impl IntoIterator<Item = (State, u8)>,
    ) -> Result<Self, InferenceBatchError> {
        let rows = rows.into_iter().collect::<Vec<_>>();
        if let Some(state_index) = rows.iter().position(|(state, _)| state.is_terminal()) {
            return Err(InferenceBatchError::TerminalState { state_index });
        }
        let mut states = Vec::with_capacity(rows.len());
        let mut model_slots = Vec::with_capacity(rows.len());
        for (state, model_slot) in rows {
            states.push(state);
            model_slots.push(model_slot);
        }
        Ok(Self {
            id,
            states,
            model_slots,
        })
    }

    /// Return the session-local batch identifier.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Return the number of inference rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Return whether this batch contains no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// Borrow non-terminal states in submission order.
    #[must_use]
    pub fn states(&self) -> &[State] {
        &self.states
    }

    /// Borrow model slots in submission order.
    #[must_use]
    pub fn model_slots(&self) -> &[u8] {
        &self.model_slots
    }
}

/// Invalid row supplied to a shared external-inference batch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InferenceBatchError {
    /// Terminal states must be resolved without external inference.
    TerminalState {
        /// Zero-based row containing the terminal state.
        state_index: usize,
    },
}

impl fmt::Display for InferenceBatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TerminalState { state_index } => {
                write!(formatter, "inference row {state_index} is terminal")
            }
        }
    }
}

impl Error for InferenceBatchError {}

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

/// Policy logits and value for one non-terminal state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evaluation {
    /// One policy logit for each action ID.
    pub policy_logits: [f32; ACTION_SIZE],
    /// Expected outcome from the evaluated state's actor perspective.
    pub value_for_actor: f32,
}

impl Evaluation {
    /// Construct zero logits and a zero value.
    #[must_use]
    pub const fn uniform() -> Self {
        Self {
            policy_logits: [0.0; ACTION_SIZE],
            value_for_actor: 0.0,
        }
    }

    /// Validate the evaluation returned for `state`.
    ///
    /// # Errors
    ///
    /// Returns the first invalid field or reports a terminal input state.
    pub fn validate_for(&self, state: &State, state_index: usize) -> Result<(), EvaluationError> {
        if state.is_terminal() {
            return Err(EvaluationError::TerminalState { state_index });
        }
        for (action, logit) in self.policy_logits.iter().enumerate() {
            if !logit.is_finite() {
                return Err(EvaluationError::NonFinitePolicyLogit {
                    state_index,
                    action,
                });
            }
        }
        if !self.value_for_actor.is_finite() {
            return Err(EvaluationError::NonFiniteValue { state_index });
        }
        if !(-1.0..=1.0).contains(&self.value_for_actor) {
            return Err(EvaluationError::ValueOutOfRange { state_index });
        }
        Ok(())
    }
}

impl Default for Evaluation {
    fn default() -> Self {
        Self::uniform()
    }
}

/// Evaluation input or output violated the search contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvaluationError {
    /// The evaluator received a different number of output slots than states.
    OutputLengthMismatch {
        /// Number of input states.
        states: usize,
        /// Number of output slots.
        outputs: usize,
    },
    /// A terminal state was sent to an evaluator.
    TerminalState {
        /// Index of the terminal state.
        state_index: usize,
    },
    /// A policy logit was NaN or infinite.
    NonFinitePolicyLogit {
        /// Index of the state in the batch.
        state_index: usize,
        /// Action ID of the invalid logit.
        action: usize,
    },
    /// A value was NaN or infinite.
    NonFiniteValue {
        /// Index of the state in the batch.
        state_index: usize,
    },
    /// A finite value fell outside `[-1, 1]`.
    ValueOutOfRange {
        /// Index of the state in the batch.
        state_index: usize,
    },
    /// A probability distribution was requested for an empty legal-action set.
    NoLegalActions,
    /// A legal-action iterator produced an action rejected by the state.
    InvalidRolloutState,
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputLengthMismatch { states, outputs } => write!(
                formatter,
                "evaluation output length mismatch: {states} states, {outputs} outputs"
            ),
            Self::TerminalState { state_index } => {
                write!(formatter, "state {state_index} is terminal")
            }
            Self::NonFinitePolicyLogit {
                state_index,
                action,
            } => write!(
                formatter,
                "policy logit for state {state_index}, action {action} must be finite"
            ),
            Self::NonFiniteValue { state_index } => {
                write!(formatter, "value for state {state_index} must be finite")
            }
            Self::ValueOutOfRange { state_index } => write!(
                formatter,
                "value for state {state_index} must be within [-1, 1]"
            ),
            Self::NoLegalActions => formatter.write_str("state has no legal actions"),
            Self::InvalidRolloutState => {
                formatter.write_str("rollout state rejected one of its reported legal actions")
            }
        }
    }
}

impl Error for EvaluationError {}

/// Evaluate a batch of non-terminal states without crossing a Python boundary.
pub trait BatchEvaluator {
    /// Reset any evaluator-owned random stream for a new search.
    fn reseed(&mut self, _seed: u64) {}

    /// Fill one evaluation for every input state.
    ///
    /// # Errors
    ///
    /// Returns [`EvaluationError`] when the batch shape or a state is invalid.
    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError>;
}

/// An evaluator that returns zero logits and values.
#[derive(Clone, Copy, Debug, Default)]
pub struct UniformEvaluator;

impl BatchEvaluator for UniformEvaluator {
    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError> {
        validate_batch_shape(states, outputs)?;
        for (state_index, (state, output)) in states.iter().zip(outputs).enumerate() {
            if state.is_terminal() {
                return Err(EvaluationError::TerminalState { state_index });
            }
            *output = Evaluation::uniform();
        }
        Ok(())
    }
}

/// Invalid random-rollout evaluator configuration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RolloutConfigError {
    /// At least one rollout is required for each leaf.
    ZeroRolloutsPerLeaf,
    /// A rollout must be allowed to apply at least one action.
    ZeroRolloutLimit,
}

impl fmt::Display for RolloutConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroRolloutsPerLeaf => {
                formatter.write_str("rollouts_per_leaf must be at least 1")
            }
            Self::ZeroRolloutLimit => formatter.write_str("rollout_limit must be at least 1"),
        }
    }
}

impl Error for RolloutConfigError {}

/// A seeded evaluator that averages uniformly random legal playouts.
#[derive(Clone, Debug)]
pub struct RolloutEvaluator {
    rollouts_per_leaf: u32,
    rollout_limit: u8,
    rng: ChaCha8Rng,
}

impl RolloutEvaluator {
    /// Construct a rollout evaluator.
    ///
    /// # Errors
    ///
    /// Returns [`RolloutConfigError`] when either work limit is zero.
    pub fn new(rollouts_per_leaf: u32, rollout_limit: u8) -> Result<Self, RolloutConfigError> {
        if rollouts_per_leaf == 0 {
            return Err(RolloutConfigError::ZeroRolloutsPerLeaf);
        }
        if rollout_limit == 0 {
            return Err(RolloutConfigError::ZeroRolloutLimit);
        }
        Ok(Self {
            rollouts_per_leaf,
            rollout_limit,
            rng: ChaCha8Rng::seed_from_u64(0),
        })
    }

    /// Return the number of playouts averaged for each leaf.
    #[must_use]
    pub const fn rollouts_per_leaf(&self) -> u32 {
        self.rollouts_per_leaf
    }

    /// Return the maximum actions applied by one playout.
    #[must_use]
    pub const fn rollout_limit(&self) -> u8 {
        self.rollout_limit
    }

    fn rollout_value(&mut self, leaf: State) -> Result<f32, EvaluationError> {
        let leaf_actor = leaf
            .actor()
            .ok_or(EvaluationError::TerminalState { state_index: 0 })?;
        let mut state = leaf;
        for _ in 0..self.rollout_limit {
            if let Some(outcome) = state.outcome() {
                return Ok(outcome.value_for(leaf_actor));
            }
            let legal_actions = state.legal_actions();
            if legal_actions.is_empty() {
                return Err(EvaluationError::NoLegalActions);
            }
            let selected = self.rng.random_range(0..legal_actions.len());
            let action = legal_actions
                .into_iter()
                .nth(selected)
                .ok_or(EvaluationError::NoLegalActions)?;
            state = state
                .apply(action)
                .map_err(|_| EvaluationError::InvalidRolloutState)?;
        }
        Ok(state
            .outcome()
            .map_or(0.0, |outcome| outcome.value_for(leaf_actor)))
    }
}

impl Default for RolloutEvaluator {
    fn default() -> Self {
        Self {
            rollouts_per_leaf: 1,
            rollout_limit: 32,
            rng: ChaCha8Rng::seed_from_u64(0),
        }
    }
}

impl BatchEvaluator for RolloutEvaluator {
    fn reseed(&mut self, seed: u64) {
        self.rng = ChaCha8Rng::seed_from_u64(seed);
    }

    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError> {
        validate_batch_shape(states, outputs)?;
        for (state_index, (state, output)) in states.iter().zip(outputs).enumerate() {
            if state.is_terminal() {
                return Err(EvaluationError::TerminalState { state_index });
            }
            let mut value_sum = 0.0;
            for _ in 0..self.rollouts_per_leaf {
                value_sum += self.rollout_value(*state)?;
            }
            *output = Evaluation {
                policy_logits: [0.0; ACTION_SIZE],
                value_for_actor: value_sum / self.rollouts_per_leaf as f32,
            };
        }
        Ok(())
    }
}

fn validate_batch_shape(states: &[State], outputs: &[Evaluation]) -> Result<(), EvaluationError> {
    if states.len() != outputs.len() {
        return Err(EvaluationError::OutputLengthMismatch {
            states: states.len(),
            outputs: outputs.len(),
        });
    }
    Ok(())
}

/// Convert logits into probabilities over legal actions only.
///
/// # Errors
///
/// Returns [`EvaluationError::NoLegalActions`] for an empty mask or reports the first non-finite
/// legal logit.
pub fn masked_softmax(
    logits: &[f32; ACTION_SIZE],
    legal_actions: LegalActions,
) -> Result<[f32; ACTION_SIZE], EvaluationError> {
    if legal_actions.is_empty() {
        return Err(EvaluationError::NoLegalActions);
    }

    let mut maximum = f32::NEG_INFINITY;
    for action in legal_actions {
        let action = usize::from(action.id());
        let logit = logits[action];
        if !logit.is_finite() {
            return Err(EvaluationError::NonFinitePolicyLogit {
                state_index: 0,
                action,
            });
        }
        maximum = maximum.max(logit);
    }

    let mut probabilities = [0.0; ACTION_SIZE];
    let mut total = 0.0;
    for action in legal_actions {
        let action = usize::from(action.id());
        let weight = (logits[action] - maximum).exp();
        probabilities[action] = weight;
        total += weight;
    }
    for probability in &mut probabilities {
        *probability /= total;
    }
    Ok(probabilities)
}
