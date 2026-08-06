//! In-progress and completed per-game trajectories.

use quartors_core::{ACTION_SIZE, Outcome, State};
use quartors_data::TrainingSample;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingSample {
    pub(crate) state: State,
    pub(crate) visit_counts: [u32; ACTION_SIZE],
}

#[derive(Debug)]
pub(crate) struct GameResult {
    pub(crate) game_id: u64,
    pub(crate) outcome: Outcome,
    pub(crate) terminal_ply: u8,
    pub(crate) samples: Vec<TrainingSample>,
}
