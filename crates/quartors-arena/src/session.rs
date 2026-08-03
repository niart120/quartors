//! Cooperative Arena state machine for external inference.

use quartors_core::{Action, MAX_PLIES, Player, State};
use quartors_search::{
    Evaluation, InferenceBatch, LeafRequest, Mcts, MctsConfig, RolloutEvaluator, SearchAdvance,
    SearchMachine,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{
    AgentSpec, ArenaConfig, ArenaResult, RoleSchedule, SessionError,
    agent::{AgentKind, new_arena_search, select_arena_action},
    result::{CompletedGame, ResultAccumulator},
    scheduler::move_seed,
};

enum SessionAgent {
    Random,
    Rollout(Box<Mcts<RolloutEvaluator>>),
    External { model_slot: u8, mcts: MctsConfig },
}

impl SessionAgent {
    fn new(spec: &AgentSpec) -> Result<Self, SessionError> {
        match &spec.kind {
            AgentKind::Random => Ok(Self::Random),
            AgentKind::RolloutMcts {
                mcts,
                rollouts_per_leaf,
            } => Ok(Self::Rollout(Box::new(Mcts::new(
                *mcts,
                RolloutEvaluator::new(*rollouts_per_leaf, MAX_PLIES)
                    .map_err(SessionError::RolloutConfiguration)?,
            )))),
            AgentKind::ExternalMcts { model_slot, mcts } => Ok(Self::External {
                model_slot: *model_slot,
                mcts: *mcts,
            }),
        }
    }

    fn select_builtin_action(
        &mut self,
        state: State,
        seed: u64,
        random_rng: &mut ChaCha8Rng,
    ) -> Result<Option<Action>, SessionError> {
        match self {
            Self::Random => {
                let legal = state.legal_actions();
                let index = random_rng.random_range(0..legal.len());
                legal
                    .into_iter()
                    .nth(index)
                    .map(Some)
                    .ok_or(SessionError::NoLegalActions)
            }
            Self::Rollout(mcts) => {
                let result = mcts.search(state, seed).map_err(SessionError::Search)?;
                select_arena_action(&result, seed)
                    .map(Some)
                    .map_err(SessionError::ActionSelection)
            }
            Self::External { .. } => Ok(None),
        }
    }

    const fn external_spec(&self) -> Option<(u8, MctsConfig)> {
        match self {
            Self::External { model_slot, mcts } => Some((*model_slot, *mcts)),
            Self::Random | Self::Rollout(_) => None,
        }
    }
}

struct ActiveArenaGame {
    game_id: u64,
    assignment: crate::GameAssignment,
    state: State,
    random_rng: ChaCha8Rng,
    agent_a: SessionAgent,
    agent_b: SessionAgent,
    search: Option<SearchMachine>,
    waiting: Option<(u8, LeafRequest)>,
}

impl ActiveArenaGame {
    fn new(
        game_id: u64,
        assignment: crate::GameAssignment,
        agent_a: &AgentSpec,
        agent_b: &AgentSpec,
    ) -> Result<Self, SessionError> {
        Ok(Self {
            game_id,
            assignment,
            state: State::initial(Player::P0),
            random_rng: ChaCha8Rng::seed_from_u64(assignment.seed()),
            agent_a: SessionAgent::new(agent_a)?,
            agent_b: SessionAgent::new(agent_b)?,
            search: None,
            waiting: None,
        })
    }

    fn advance(&mut self) -> Result<Option<CompletedGame>, SessionError> {
        if self.waiting.is_some() {
            return Ok(None);
        }
        loop {
            let actor = self.state.actor().ok_or(SessionError::InvalidAgentAction)?;
            let agent = if actor == self.assignment.agent_a_role() {
                &mut self.agent_a
            } else {
                &mut self.agent_b
            };
            let seed = move_seed(self.assignment.seed(), self.state.ply(), actor);
            if let Some(action) =
                agent.select_builtin_action(self.state, seed, &mut self.random_rng)?
            {
                if let Some(completed) = self.apply_action(action)? {
                    return Ok(Some(completed));
                }
                continue;
            }

            let (model_slot, mcts) = agent
                .external_spec()
                .ok_or(SessionError::InvalidAgentAction)?;
            if self.search.is_none() {
                self.search =
                    Some(new_arena_search(self.state, mcts, seed).map_err(SessionError::Machine)?);
            }
            match self
                .search
                .as_mut()
                .ok_or(SessionError::InvalidAgentAction)?
                .advance()
                .map_err(SessionError::Machine)?
            {
                SearchAdvance::EvaluationRequired(request) => {
                    self.waiting = Some((model_slot, request));
                    return Ok(None);
                }
                SearchAdvance::Complete(result) => {
                    let action = select_arena_action(&result, seed)
                        .map_err(SessionError::ActionSelection)?;
                    self.search = None;
                    if let Some(completed) = self.apply_action(action)? {
                        return Ok(Some(completed));
                    }
                }
            }
        }
    }

    fn apply_action(&mut self, action: Action) -> Result<Option<CompletedGame>, SessionError> {
        self.state = self
            .state
            .apply(action)
            .map_err(|_| SessionError::InvalidAgentAction)?;
        Ok(self.state.outcome().map(|outcome| CompletedGame {
            assignment: self.assignment,
            outcome,
            terminal_ply: self.state.ply(),
        }))
    }
}

#[derive(Clone, Debug)]
struct OutstandingBatch {
    id: u64,
    rows: Vec<(u64, u64)>,
}

/// Single-owner cooperative Arena state machine for one or two external agents.
pub struct ArenaSession {
    config: ArenaConfig,
    agent_a: AgentSpec,
    agent_b: AgentSpec,
    games_started: u64,
    active: Vec<ActiveArenaGame>,
    results: ResultAccumulator,
    next_batch_id: u64,
    outstanding: Option<OutstandingBatch>,
    last_submitted_batch: Option<u64>,
    failed: Option<SessionError>,
}

impl ArenaSession {
    /// Create a session without starting games or invoking external code.
    #[must_use]
    pub fn new(config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> Self {
        Self {
            config,
            agent_a,
            agent_b,
            games_started: 0,
            active: Vec::with_capacity(config.concurrent_games()),
            results: ResultAccumulator::default(),
            next_batch_id: 1,
            outstanding: None,
            last_submitted_batch: None,
            failed: None,
        }
    }

    /// Return whether every configured game reached a terminal state.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.results.games == self.config.games()
            && self.active.is_empty()
            && self.outstanding.is_none()
    }

    /// Advance games and return at most `max_batch_size` non-terminal external leaves.
    pub fn next_inference_batch(
        &mut self,
        max_batch_size: usize,
    ) -> Result<Option<InferenceBatch>, SessionError> {
        self.ensure_operational()?;
        if max_batch_size == 0 {
            return Err(SessionError::ZeroMaxBatchSize);
        }
        if let Some(batch) = &self.outstanding {
            return Err(SessionError::BatchOutstanding { batch_id: batch.id });
        }

        loop {
            if let Err(error) = self.start_games() {
                return Err(self.fail(error));
            }
            let mut completed_any = false;
            let mut index = 0;
            while index < self.active.len() {
                match self.active[index].advance() {
                    Ok(Some(game)) => {
                        if self.results.record(game).is_err() {
                            return Err(self.fail(SessionError::CounterOverflow));
                        }
                        self.active.remove(index);
                        completed_any = true;
                    }
                    Ok(None) => index += 1,
                    Err(error) => return Err(self.fail(error)),
                }
            }
            if completed_any {
                continue;
            }
            break;
        }

        let rows = self
            .active
            .iter()
            .filter_map(|game| {
                game.waiting.map(|(model_slot, request)| {
                    (
                        game.game_id,
                        request.request_id(),
                        request.state(),
                        model_slot,
                    )
                })
            })
            .take(max_batch_size)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Ok(None);
        }
        let id = self.next_batch_id;
        self.next_batch_id = match self.next_batch_id.checked_add(1) {
            Some(next_batch_id) => next_batch_id,
            None => return Err(self.fail(SessionError::CounterOverflow)),
        };
        self.outstanding = Some(OutstandingBatch {
            id,
            rows: rows.iter().map(|row| (row.0, row.1)).collect(),
        });
        match InferenceBatch::from_rows(id, rows.into_iter().map(|row| (row.2, row.3))) {
            Ok(batch) => Ok(Some(batch)),
            Err(error) => Err(self.fail(SessionError::InferenceBatch(error))),
        }
    }

    /// Submit one validated evaluation for every outstanding batch row.
    pub fn submit_inference(
        &mut self,
        batch_id: u64,
        evaluations: &[Evaluation],
    ) -> Result<(), SessionError> {
        self.ensure_operational()?;
        let outstanding = match self.outstanding.as_ref() {
            Some(outstanding) => outstanding,
            None if self.last_submitted_batch == Some(batch_id) => {
                return Err(SessionError::BatchAlreadySubmitted { batch_id });
            }
            None => return Err(SessionError::UnknownBatch { batch_id }),
        };
        if outstanding.id != batch_id {
            return Err(SessionError::BatchIdMismatch {
                expected: outstanding.id,
                received: batch_id,
            });
        }
        if evaluations.len() != outstanding.rows.len() {
            return Err(SessionError::EvaluationCountMismatch {
                expected: outstanding.rows.len(),
                received: evaluations.len(),
            });
        }
        for (index, ((game_id, _), evaluation)) in
            outstanding.rows.iter().zip(evaluations).enumerate()
        {
            let game = self
                .active
                .iter()
                .find(|game| game.game_id == *game_id)
                .ok_or(SessionError::InvalidAgentAction)?;
            let state = game
                .waiting
                .ok_or(SessionError::InvalidAgentAction)?
                .1
                .state();
            evaluation
                .validate_for(&state, index)
                .map_err(SessionError::InvalidEvaluation)?;
        }
        let rows = outstanding.rows.clone();
        for ((game_id, request_id), evaluation) in rows.into_iter().zip(evaluations) {
            let game = self
                .active
                .iter_mut()
                .find(|game| game.game_id == game_id)
                .ok_or(SessionError::InvalidAgentAction)?;
            let submitted = game
                .search
                .as_mut()
                .ok_or(SessionError::InvalidAgentAction)?
                .submit_evaluations(request_id, std::slice::from_ref(evaluation))
                .map_err(SessionError::Machine);
            if let Err(error) = submitted {
                return Err(self.fail(error));
            }
            game.waiting = None;
        }
        self.outstanding = None;
        self.last_submitted_batch = Some(batch_id);
        Ok(())
    }

    /// Return final counters after every configured game has completed.
    pub fn finish(&self) -> Result<ArenaResult, SessionError> {
        self.ensure_operational()?;
        if !self.is_finished() {
            return Err(SessionError::NotFinished);
        }
        self.results
            .finish()
            .map_err(|_| SessionError::CounterOverflow)
    }

    fn start_games(&mut self) -> Result<(), SessionError> {
        let schedule = RoleSchedule::new(self.config);
        while self.games_started < self.config.games()
            && self.active.len() < self.config.concurrent_games()
        {
            let game_id = self.games_started;
            let assignment = schedule
                .assignment(game_id)
                .ok_or(SessionError::CounterOverflow)?;
            self.active.push(ActiveArenaGame::new(
                game_id,
                assignment,
                &self.agent_a,
                &self.agent_b,
            )?);
            self.games_started = self
                .games_started
                .checked_add(1)
                .ok_or(SessionError::CounterOverflow)?;
        }
        Ok(())
    }

    fn ensure_operational(&self) -> Result<(), SessionError> {
        if self.failed.is_some() {
            Err(SessionError::SessionFailed)
        } else {
            Ok(())
        }
    }

    fn fail(&mut self, error: SessionError) -> SessionError {
        self.failed = Some(error);
        error
    }
}
