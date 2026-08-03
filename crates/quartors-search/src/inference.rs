//! Shared external-inference batch boundary.

use std::{error::Error, fmt};

use quartors_core::State;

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
