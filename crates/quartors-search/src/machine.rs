//! Cooperative external-evaluation search state machine.

use std::{error::Error, fmt};

use quartors_core::{MAX_PLIES, State};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::{
    Evaluation, EvaluationError, MctsConfig, RootNoise, SearchError, SearchResult, masked_softmax,
    mcts::{
        node::Node,
        tree::{backup, build_result, expand_node, expand_node_with_priors, select_child},
    },
    selection::apply_root_noise,
};

/// One non-terminal leaf that requires an external evaluation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LeafRequest {
    request_id: u64,
    state: State,
}

impl LeafRequest {
    /// Return the monotonically increasing request identifier.
    #[must_use]
    pub const fn request_id(self) -> u64 {
        self.request_id
    }

    /// Return the non-terminal state to evaluate.
    #[must_use]
    pub const fn state(self) -> State {
        self.state
    }
}

/// The next externally observable state of a cooperative search.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchAdvance {
    /// Evaluation must be submitted before another advance.
    EvaluationRequired(LeafRequest),
    /// All configured simulations completed.
    Complete(Box<SearchResult>),
}

/// Invalid operation or data at the cooperative search boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchMachineError {
    /// A terminal state cannot start a search.
    TerminalRoot,
    /// An evaluation is already outstanding.
    RequestPending {
        /// Outstanding request identifier.
        request_id: u64,
    },
    /// Submitted request ID did not match the outstanding request.
    RequestIdMismatch {
        /// Outstanding request ID.
        expected: u64,
        /// Submitted request ID.
        received: u64,
    },
    /// One evaluation is required for each machine request.
    EvaluationCountMismatch {
        /// Required number of evaluations.
        expected: usize,
        /// Submitted number of evaluations.
        received: usize,
    },
    /// The request was already accepted.
    RequestAlreadySubmitted {
        /// Duplicate request ID.
        request_id: u64,
    },
    /// No outstanding or completed request has this ID.
    UnknownRequest {
        /// Unknown request ID.
        request_id: u64,
    },
    /// Evaluation data violated its numerical contract.
    InvalidEvaluation(EvaluationError),
    /// Tree construction failed.
    Search(SearchError),
    /// Submission was attempted after completion.
    Finished,
    /// An internal bounded counter or path invariant failed.
    MachineInvariant,
}

impl fmt::Display for SearchMachineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TerminalRoot => formatter.write_str("cannot search a terminal root state"),
            Self::RequestPending { request_id } => {
                write!(
                    formatter,
                    "request {request_id} is still awaiting evaluation"
                )
            }
            Self::RequestIdMismatch { expected, received } => write!(
                formatter,
                "request ID mismatch: expected {expected}, received {received}"
            ),
            Self::EvaluationCountMismatch { expected, received } => write!(
                formatter,
                "evaluation count mismatch: expected {expected}, received {received}"
            ),
            Self::RequestAlreadySubmitted { request_id } => {
                write!(formatter, "request {request_id} was already submitted")
            }
            Self::UnknownRequest { request_id } => {
                write!(formatter, "request {request_id} is unknown")
            }
            Self::InvalidEvaluation(error) => write!(formatter, "invalid evaluation: {error}"),
            Self::Search(error) => write!(formatter, "search failed: {error}"),
            Self::Finished => formatter.write_str("search is already complete"),
            Self::MachineInvariant => formatter.write_str("search machine invariant failed"),
        }
    }
}

impl Error for SearchMachineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidEvaluation(error) => Some(error),
            Self::Search(error) => Some(error),
            _ => None,
        }
    }
}

impl From<SearchError> for SearchMachineError {
    fn from(error: SearchError) -> Self {
        Self::Search(error)
    }
}

#[derive(Clone, Debug)]
struct PendingEvaluation {
    request: LeafRequest,
    path: [usize; MAX_PLIES as usize + 1],
    path_len: usize,
    is_root: bool,
}

/// A cooperative single-search state machine for externally batched evaluation.
#[derive(Clone, Debug)]
pub struct SearchMachine {
    config: MctsConfig,
    arena: Vec<Node>,
    rng: ChaCha8Rng,
    root_noise: Option<RootNoise>,
    simulations_done: u32,
    next_request_id: u64,
    last_submitted_id: Option<u64>,
    outstanding: Option<PendingEvaluation>,
}

impl SearchMachine {
    /// Construct a cooperative search without root noise.
    ///
    /// # Errors
    ///
    /// Returns [`SearchMachineError::TerminalRoot`] for a terminal state.
    pub fn new(state: State, config: MctsConfig, seed: u64) -> Result<Self, SearchMachineError> {
        Self::new_internal(state, config, seed, None)
    }

    /// Construct a cooperative search with root Dirichlet noise.
    ///
    /// # Errors
    ///
    /// Returns [`SearchMachineError::TerminalRoot`] for a terminal state.
    pub fn new_with_root_noise(
        state: State,
        config: MctsConfig,
        seed: u64,
        root_noise: RootNoise,
    ) -> Result<Self, SearchMachineError> {
        Self::new_internal(state, config, seed, Some(root_noise))
    }

    fn new_internal(
        state: State,
        config: MctsConfig,
        seed: u64,
        root_noise: Option<RootNoise>,
    ) -> Result<Self, SearchMachineError> {
        let root_actor = state.actor().ok_or(SearchMachineError::TerminalRoot)?;
        let capacity = config
            .max_nodes()
            .unwrap_or_else(|| usize::try_from(config.simulations()).unwrap_or(usize::MAX) + 1);
        let mut arena = Vec::with_capacity(capacity.min(1024));
        arena.push(Node::new(state, root_actor, None, 1.0));
        Ok(Self {
            config,
            arena,
            rng: ChaCha8Rng::seed_from_u64(seed),
            root_noise,
            simulations_done: 0,
            next_request_id: 1,
            last_submitted_id: None,
            outstanding: None,
        })
    }

    /// Advance until one external evaluation is required or the search completes.
    ///
    /// # Errors
    ///
    /// Returns a protocol error when a request is already outstanding, or a search error when the
    /// tree cannot continue.
    pub fn advance(&mut self) -> Result<SearchAdvance, SearchMachineError> {
        if let Some(pending) = &self.outstanding {
            return Err(SearchMachineError::RequestPending {
                request_id: pending.request.request_id,
            });
        }
        if !self.arena[0].expanded {
            return self.issue_request(0, &[0], true);
        }

        loop {
            if self.simulations_done == self.config.simulations() {
                return Ok(SearchAdvance::Complete(Box::new(build_result(
                    &self.arena,
                    self.simulations_done,
                ))));
            }
            let mut path = [0; MAX_PLIES as usize + 1];
            let mut path_len = 1;
            let mut node_index = 0;
            loop {
                let child_index =
                    select_child(&self.arena, node_index, self.config.c_puct(), &mut self.rng)?;
                if path_len == path.len() {
                    return Err(SearchMachineError::MachineInvariant);
                }
                path[path_len] = child_index;
                path_len += 1;
                let child_outcome = self.arena[child_index].state.outcome();
                let child_perspective = self.arena[child_index].perspective;
                let child_expanded = self.arena[child_index].expanded;
                if let Some(outcome) = child_outcome {
                    backup(
                        &mut self.arena,
                        &path[..path_len],
                        outcome.value_for(child_perspective),
                        child_perspective,
                    );
                    self.simulations_done += 1;
                    break;
                }
                if !child_expanded {
                    return self.issue_request(child_index, &path[..path_len], false);
                }
                node_index = child_index;
            }
        }
    }

    /// Submit exactly one evaluation for the outstanding request.
    ///
    /// Invalid IDs, counts, or evaluation values leave the request outstanding so the caller can
    /// correct and retry.
    ///
    /// # Errors
    ///
    /// Returns [`SearchMachineError`] for protocol, numerical, capacity, or tree failures.
    pub fn submit_evaluations(
        &mut self,
        request_id: u64,
        evaluations: &[Evaluation],
    ) -> Result<(), SearchMachineError> {
        let pending = match &self.outstanding {
            Some(pending) => pending,
            None if self.last_submitted_id == Some(request_id) => {
                return Err(SearchMachineError::RequestAlreadySubmitted { request_id });
            }
            None if self.simulations_done == self.config.simulations() => {
                return Err(SearchMachineError::Finished);
            }
            None => return Err(SearchMachineError::UnknownRequest { request_id }),
        };
        if request_id != pending.request.request_id {
            return Err(SearchMachineError::RequestIdMismatch {
                expected: pending.request.request_id,
                received: request_id,
            });
        }
        if evaluations.len() != 1 {
            return Err(SearchMachineError::EvaluationCountMismatch {
                expected: 1,
                received: evaluations.len(),
            });
        }
        evaluations[0]
            .validate_for(&pending.request.state, 0)
            .map_err(SearchMachineError::InvalidEvaluation)?;

        if pending.is_root {
            let mut priors = masked_softmax(
                &evaluations[0].policy_logits,
                pending.request.state.legal_actions(),
            )
            .map_err(SearchMachineError::InvalidEvaluation)?;
            if let Some(noise) = self.root_noise {
                apply_root_noise(
                    &mut priors,
                    pending.request.state.legal_actions(),
                    noise,
                    &mut self.rng,
                );
            }
            expand_node_with_priors(&mut self.arena, 0, &priors, self.config.max_nodes())?;
        } else {
            let node_index = pending.path[pending.path_len - 1];
            expand_node(
                &mut self.arena,
                node_index,
                &evaluations[0],
                self.config.max_nodes(),
            )?;
            let perspective = pending
                .request
                .state
                .actor()
                .ok_or(SearchMachineError::MachineInvariant)?;
            backup(
                &mut self.arena,
                &pending.path[..pending.path_len],
                evaluations[0].value_for_actor,
                perspective,
            );
            self.simulations_done += 1;
        }
        self.last_submitted_id = Some(request_id);
        self.outstanding = None;
        Ok(())
    }

    fn issue_request(
        &mut self,
        node_index: usize,
        path: &[usize],
        is_root: bool,
    ) -> Result<SearchAdvance, SearchMachineError> {
        let request_id = self.next_request_id;
        self.next_request_id = self
            .next_request_id
            .checked_add(1)
            .ok_or(SearchMachineError::MachineInvariant)?;
        let mut stored_path = [0; MAX_PLIES as usize + 1];
        stored_path[..path.len()].copy_from_slice(path);
        let request = LeafRequest {
            request_id,
            state: self.arena[node_index].state,
        };
        self.outstanding = Some(PendingEvaluation {
            request,
            path: stored_path,
            path_len: path.len(),
            is_root,
        });
        Ok(SearchAdvance::EvaluationRequired(request))
    }
}
