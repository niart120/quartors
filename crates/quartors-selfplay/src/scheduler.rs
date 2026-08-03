//! Active game state and deterministic per-game random streams.

use quartors_core::{MAX_PLIES, Player, State};
use quartors_data::TrainingSample;
use quartors_search::{LeafRequest, RootNoise, SearchAdvance, SearchMachine};

use crate::{
    SelfPlayConfig, SessionError,
    trajectory::{GameResult, PendingSample},
};

pub(crate) struct ActiveGame {
    pub(crate) game_id: u64,
    seed: u64,
    state: State,
    pending: Vec<PendingSample>,
    pub(crate) search: Option<SearchMachine>,
    pub(crate) waiting: Option<LeafRequest>,
}

impl ActiveGame {
    pub(crate) fn new(config: SelfPlayConfig, game_id: u64) -> Self {
        Self {
            game_id,
            seed: game_seed(config.seed(), game_id),
            state: State::initial(Player::P0),
            pending: Vec::with_capacity(usize::from(MAX_PLIES)),
            search: None,
            waiting: None,
        }
    }

    pub(crate) fn advance(
        &mut self,
        config: SelfPlayConfig,
    ) -> Result<Option<GameResult>, SessionError> {
        if self.waiting.is_some() {
            return Ok(None);
        }
        loop {
            if self.search.is_none() {
                let noise = RootNoise::new(config.dirichlet_alpha(), config.root_noise_fraction())
                    .map_err(SessionError::RootNoise)?;
                self.search = Some(
                    SearchMachine::new_with_root_noise(
                        self.state,
                        config.mcts(),
                        stream_seed(self.seed, self.state.ply(), 0),
                        noise,
                    )
                    .map_err(SessionError::Search)?,
                );
            }
            match self
                .search
                .as_mut()
                .ok_or(SessionError::InvalidSearchAction)?
                .advance()
                .map_err(SessionError::Search)?
            {
                SearchAdvance::EvaluationRequired(request) => {
                    self.waiting = Some(request);
                    return Ok(None);
                }
                SearchAdvance::Complete(result) => {
                    let ply = self.state.ply();
                    self.pending.push(PendingSample {
                        state: self.state,
                        visit_counts: *result.visit_counts(),
                    });
                    let action = result
                        .select_action(
                            config.temperature_for_ply(ply),
                            stream_seed(self.seed, ply, 1),
                        )
                        .map_err(SessionError::ActionSelection)?;
                    self.state = self
                        .state
                        .apply(action)
                        .map_err(|_| SessionError::InvalidSearchAction)?;
                    self.search = None;
                    if let Some(outcome) = self.state.outcome() {
                        let samples = std::mem::take(&mut self.pending)
                            .into_iter()
                            .map(|sample| {
                                TrainingSample::new(
                                    sample.state,
                                    sample.visit_counts,
                                    self.game_id,
                                    config.model_version(),
                                    outcome,
                                )
                                .map_err(SessionError::Sample)
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        return Ok(Some(GameResult {
                            game_id: self.game_id,
                            outcome,
                            terminal_ply: self.state.ply(),
                            samples,
                        }));
                    }
                }
            }
        }
    }
}

pub(crate) fn game_seed(base_seed: u64, game_id: u64) -> u64 {
    mix_seed(base_seed ^ game_id.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

pub(crate) fn stream_seed(game_seed: u64, ply: u8, stream: u64) -> u64 {
    mix_seed(game_seed ^ u64::from(ply).wrapping_mul(2) ^ stream)
}

fn mix_seed(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
