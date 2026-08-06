//! Logical training samples and their semantic validation.

use std::{error::Error, fmt};

use quartors_core::{ACTION_SIZE, Action, Outcome, State};

use crate::format_v2;

/// One training position and its search statistics.
#[derive(Clone, Debug, PartialEq)]
pub struct TrainingSample {
    state: State,
    visit_counts: [u32; ACTION_SIZE],
    game_id: u64,
    model_version: u64,
    final_outcome: Outcome,
}

impl TrainingSample {
    /// Construct a validated sample for a non-terminal search position.
    pub fn new(
        state: State,
        visit_counts: [u32; ACTION_SIZE],
        game_id: u64,
        model_version: u64,
        final_outcome: Outcome,
    ) -> Result<Self, SampleError> {
        let sample = Self {
            state,
            visit_counts,
            game_id,
            model_version,
            final_outcome,
        };
        sample.validate()?;
        Ok(sample)
    }

    pub(crate) const fn from_record_parts(
        state: State,
        visit_counts: [u32; ACTION_SIZE],
        game_id: u64,
        model_version: u64,
        final_outcome: Outcome,
    ) -> Self {
        Self {
            state,
            visit_counts,
            game_id,
            model_version,
            final_outcome,
        }
    }

    /// Return the saved non-terminal game state.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }

    /// Return root visit counts in action-ID order.
    #[must_use]
    pub const fn visit_counts(&self) -> &[u32; ACTION_SIZE] {
        &self.visit_counts
    }

    /// Return the stable source game identifier.
    #[must_use]
    pub const fn game_id(&self) -> u64 {
        self.game_id
    }

    /// Return the model version fixed for the source game.
    #[must_use]
    pub const fn model_version(&self) -> u64 {
        self.model_version
    }

    /// Return the source game's final outcome.
    #[must_use]
    pub const fn final_outcome(&self) -> Outcome {
        self.final_outcome
    }

    /// Return the final outcome from this sample actor's perspective.
    #[must_use]
    pub fn value_target(&self) -> f32 {
        self.final_outcome
            .value_for(self.state.actor().expect("validated sample has an actor"))
    }

    /// Validate state and visit-count invariants required by dataset format v2.
    pub fn validate(&self) -> Result<(), SampleError> {
        if self.state.is_terminal() {
            return Err(SampleError::TerminalState);
        }
        let legal_actions = self.state.legal_actions();
        for (action_index, &count) in self.visit_counts.iter().enumerate() {
            let is_legal =
                Action::from_index(action_index).is_ok_and(|action| legal_actions.contains(action));
            if count != 0 && !is_legal {
                return Err(SampleError::IllegalVisitCount {
                    action: action_index,
                    count,
                });
            }
        }
        Ok(())
    }
}

/// A training sample violates a semantic data invariant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleError {
    /// Training samples must represent positions at which search can run.
    TerminalState,
    /// A non-legal action has a non-zero root visit count.
    IllegalVisitCount {
        /// Rejected action identifier.
        action: usize,
        /// Rejected visit count.
        count: u32,
    },
}

impl fmt::Display for SampleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TerminalState => formatter.write_str("training sample state is terminal"),
            Self::IllegalVisitCount { action, count } => write!(
                formatter,
                "non-legal action {action} has visit count {count}"
            ),
        }
    }
}

impl Error for SampleError {}

pub(crate) const fn encode_outcome(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Draw => 1,
        Outcome::P0Win => 2,
        Outcome::P1Win => 3,
    }
}

pub(crate) fn decode_outcome(value: u8) -> Result<Outcome, format_v2::FormatError> {
    match value {
        1 => Ok(Outcome::Draw),
        2 => Ok(Outcome::P0Win),
        3 => Ok(Outcome::P1Win),
        _ => Err(format_v2::FormatError::InvalidField("final outcome")),
    }
}
