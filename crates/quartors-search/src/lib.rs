//! PUCT MCTS and batched evaluation state machines for quartors.

use std::error::Error;
use std::fmt;

use quartors_core::{ACTION_SIZE, LegalActions, State};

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
        }
    }
}

impl Error for EvaluationError {}

/// Evaluate a batch of non-terminal states without crossing a Python boundary.
pub trait BatchEvaluator {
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
