//! Contiguous-arena node representation.

use quartors_core::{Action, Player, State};

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) state: State,
    pub(crate) perspective: Player,
    pub(crate) action_from_parent: Option<Action>,
    pub(crate) prior: f32,
    pub(crate) visit_count: u32,
    pub(crate) value_sum: f32,
    pub(crate) first_child: usize,
    pub(crate) child_count: u8,
    pub(crate) expanded: bool,
}

impl Node {
    pub(crate) const fn new(
        state: State,
        perspective: Player,
        action_from_parent: Option<Action>,
        prior: f32,
    ) -> Self {
        Self {
            state,
            perspective,
            action_from_parent,
            prior,
            visit_count: 0,
            value_sum: 0.0,
            first_child: 0,
            child_count: 0,
            expanded: false,
        }
    }

    pub(crate) fn mean_value(&self) -> f32 {
        if self.visit_count == 0 {
            0.0
        } else {
            self.value_sum / self.visit_count as f32
        }
    }
}
