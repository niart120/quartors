//! Blocking Arena execution for built-in agents.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::thread;

use quartors_core::{Action, MAX_PLIES, Player, State};
use quartors_search::{Mcts, RolloutEvaluator};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{
    AgentSpec, ArenaConfig, ArenaError, ArenaResult, GameAssignment, RoleSchedule,
    agent::{AgentKind, select_arena_action},
    result::{CompletedGame, ResultAccumulator},
    scheduler::move_seed,
};

enum BuiltInAgent {
    Random,
    Rollout(Box<Mcts<RolloutEvaluator>>),
}

impl BuiltInAgent {
    fn new(spec: &AgentSpec) -> Result<Self, ArenaError> {
        match &spec.kind {
            AgentKind::Random => Ok(Self::Random),
            AgentKind::RolloutMcts {
                mcts,
                rollouts_per_leaf,
            } => Ok(Self::Rollout(Box::new(Mcts::new(
                *mcts,
                RolloutEvaluator::new(*rollouts_per_leaf, MAX_PLIES)
                    .map_err(ArenaError::RolloutConfiguration)?,
            )))),
            AgentKind::ExternalMcts { .. } => Err(ArenaError::ExternalAgentRequiresSession),
        }
    }

    fn select_action(
        &mut self,
        state: State,
        seed: u64,
        random_rng: &mut ChaCha8Rng,
    ) -> Result<Action, ArenaError> {
        match self {
            Self::Random => {
                let legal = state.legal_actions();
                let index = random_rng.random_range(0..legal.len());
                legal
                    .into_iter()
                    .nth(index)
                    .ok_or(ArenaError::NoLegalActions)
            }
            Self::Rollout(mcts) => {
                let result = mcts.search(state, seed).map_err(ArenaError::Search)?;
                select_arena_action(&result, seed).map_err(ArenaError::ActionSelection)
            }
        }
    }
}

/// Run all configured games with built-in Rust agents.
///
/// Games are distributed across at most `concurrent_games` scoped workers. External agents are
/// rejected before any game starts because their evaluations require cooperative session driving.
///
/// # Errors
///
/// Returns [`ArenaError`] when an external agent is supplied, an agent violates the legal-action
/// contract, a worker fails, or result aggregation overflows.
pub fn run_arena(
    config: ArenaConfig,
    agent_a: AgentSpec,
    agent_b: AgentSpec,
) -> Result<ArenaResult, ArenaError> {
    if agent_a.model_slot().is_some() || agent_b.model_slot().is_some() {
        return Err(ArenaError::ExternalAgentRequiresSession);
    }
    let next_game = Arc::new(AtomicU64::new(0));
    let cancelled = Arc::new(AtomicBool::new(false));
    let available_workers = thread::available_parallelism().map_or(1, usize::from);
    let worker_count = config.concurrent_games().min(available_workers);
    let (sender, receiver) = mpsc::sync_channel(worker_count);
    let schedule = RoleSchedule::new(config);
    let mut accumulator = ResultAccumulator::default();

    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let next_game = Arc::clone(&next_game);
            let cancelled = Arc::clone(&cancelled);
            let sender = sender.clone();
            let agent_a = agent_a.clone();
            let agent_b = agent_b.clone();
            workers.push(scope.spawn(move || {
                while !cancelled.load(Ordering::Relaxed) {
                    let game_id = next_game.fetch_add(1, Ordering::Relaxed);
                    let Some(assignment) = schedule.assignment(game_id) else {
                        break;
                    };
                    let result = play_builtin_game(&agent_a, &agent_b, assignment);
                    if result.is_err() {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                    if sender.send(result).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(sender);

        let mut receive_result = Ok(());
        for result in receiver {
            match result.and_then(|game| accumulator.record(game)) {
                Ok(()) => {}
                Err(error) => {
                    cancelled.store(true, Ordering::Relaxed);
                    receive_result = Err(error);
                    break;
                }
            }
        }
        let mut panicked = false;
        for worker in workers {
            panicked |= worker.join().is_err();
        }
        if panicked {
            return Err(ArenaError::WorkerPanicked);
        }
        receive_result
    })?;
    accumulator.finish()
}

fn play_builtin_game(
    agent_a: &AgentSpec,
    agent_b: &AgentSpec,
    assignment: GameAssignment,
) -> Result<CompletedGame, ArenaError> {
    let mut state = State::initial(Player::P0);
    let mut random_rng = ChaCha8Rng::seed_from_u64(assignment.seed());
    let mut agent_a = BuiltInAgent::new(agent_a)?;
    let mut agent_b = BuiltInAgent::new(agent_b)?;
    loop {
        let actor = state.actor().ok_or(ArenaError::InvalidAgentAction)?;
        let agent = if actor == assignment.agent_a_role() {
            &mut agent_a
        } else {
            &mut agent_b
        };
        let action = agent.select_action(
            state,
            move_seed(assignment.seed(), state.ply(), actor),
            &mut random_rng,
        )?;
        state = state
            .apply(action)
            .map_err(|_| ArenaError::InvalidAgentAction)?;
        if let Some(outcome) = state.outcome() {
            return Ok(CompletedGame {
                assignment,
                outcome,
                terminal_ply: state.ply(),
            });
        }
    }
}
