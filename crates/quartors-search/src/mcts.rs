use std::error::Error;
use std::fmt;

use quartors_core::{ACTION_SIZE, Action, MAX_PLIES, Player, State};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{BatchEvaluator, Evaluation, EvaluationError, MctsConfig, masked_softmax};

/// A completed MCTS result in action-ID order.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    visit_counts: [u32; ACTION_SIZE],
    policy: [f32; ACTION_SIZE],
    root_value: f32,
    simulations: u32,
    node_count: usize,
}

impl SearchResult {
    /// Return root visit counts in action-ID order.
    #[must_use]
    pub const fn visit_counts(&self) -> &[u32; ACTION_SIZE] {
        &self.visit_counts
    }

    /// Return visit counts normalized to sum to one.
    #[must_use]
    pub const fn policy(&self) -> &[f32; ACTION_SIZE] {
        &self.policy
    }

    /// Return the mean root value from the root actor's perspective.
    #[must_use]
    pub const fn root_value(&self) -> f32 {
        self.root_value
    }

    /// Return the number of completed simulations.
    #[must_use]
    pub const fn simulations(&self) -> u32 {
        self.simulations
    }

    /// Return the number of nodes retained in the contiguous arena.
    #[must_use]
    pub const fn node_count(&self) -> usize {
        self.node_count
    }

    /// Select an action from root visits using a seeded temperature distribution.
    ///
    /// # Errors
    ///
    /// Returns [`ActionSelectionError`] when temperature is negative or non-finite, or when the
    /// result contains no visited action.
    pub fn select_action(
        &self,
        temperature: f32,
        seed: u64,
    ) -> Result<Action, ActionSelectionError> {
        if !temperature.is_finite() || temperature < 0.0 {
            return Err(ActionSelectionError::InvalidTemperature);
        }
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        if temperature == 0.0 {
            let maximum = self
                .visit_counts
                .iter()
                .copied()
                .max()
                .ok_or(ActionSelectionError::NoVisitedActions)?;
            if maximum == 0 {
                return Err(ActionSelectionError::NoVisitedActions);
            }
            let mut choices = [0_usize; ACTION_SIZE];
            let mut choice_count = 0;
            for (action, visits) in self.visit_counts.iter().copied().enumerate() {
                if visits == maximum {
                    choices[choice_count] = action;
                    choice_count += 1;
                }
            }
            return action_from_index(choices[rng.random_range(0..choice_count)]);
        }

        let inverse_temperature = 1.0 / temperature;
        let maximum_log_weight = self
            .visit_counts
            .iter()
            .copied()
            .filter(|visits| *visits > 0)
            .map(|visits| (visits as f64).ln() * f64::from(inverse_temperature))
            .reduce(f64::max)
            .ok_or(ActionSelectionError::NoVisitedActions)?;
        let mut weights = [0.0_f64; ACTION_SIZE];
        let mut total = 0.0;
        for (weight, visits) in weights.iter_mut().zip(self.visit_counts) {
            if visits > 0 {
                *weight = ((visits as f64).ln() * f64::from(inverse_temperature)
                    - maximum_log_weight)
                    .exp();
                total += *weight;
            }
        }
        let mut target = rng.random::<f64>() * total;
        for (action, weight) in weights.iter().copied().enumerate() {
            target -= weight;
            if target <= 0.0 && weight > 0.0 {
                return action_from_index(action);
            }
        }
        let fallback = weights
            .iter()
            .rposition(|weight| *weight > 0.0)
            .ok_or(ActionSelectionError::NoVisitedActions)?;
        action_from_index(fallback)
    }
}

/// Invalid action-selection input or result state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionSelectionError {
    /// Temperature must be finite and non-negative.
    InvalidTemperature,
    /// No root action has a positive visit count.
    NoVisitedActions,
}

impl fmt::Display for ActionSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTemperature => {
                formatter.write_str("temperature must be finite and non-negative")
            }
            Self::NoVisitedActions => formatter.write_str("search result has no visited action"),
        }
    }
}

impl Error for ActionSelectionError {}

fn action_from_index(index: usize) -> Result<Action, ActionSelectionError> {
    u8::try_from(index)
        .ok()
        .and_then(|raw| Action::try_from(raw).ok())
        .ok_or(ActionSelectionError::NoVisitedActions)
}

/// Validated root Dirichlet-noise parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootNoise {
    alpha: f32,
    fraction: f32,
}

impl RootNoise {
    /// Construct root-noise parameters.
    ///
    /// # Errors
    ///
    /// Returns [`RootNoiseError`] when alpha is not finite and positive, or fraction is not
    /// finite and within `[0, 1]`.
    pub fn new(alpha: f32, fraction: f32) -> Result<Self, RootNoiseError> {
        if !alpha.is_finite() || alpha <= 0.0 {
            return Err(RootNoiseError::InvalidAlpha);
        }
        if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
            return Err(RootNoiseError::InvalidFraction);
        }
        Ok(Self { alpha, fraction })
    }

    /// Return the symmetric Dirichlet concentration.
    #[must_use]
    pub const fn alpha(self) -> f32 {
        self.alpha
    }

    /// Return the fraction of root prior replaced by noise.
    #[must_use]
    pub const fn fraction(self) -> f32 {
        self.fraction
    }
}

/// Invalid root-noise parameters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootNoiseError {
    /// Alpha must be finite and positive.
    InvalidAlpha,
    /// Fraction must be finite and within `[0, 1]`.
    InvalidFraction,
}

impl fmt::Display for RootNoiseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAlpha => {
                formatter.write_str("dirichlet alpha must be finite and greater than 0")
            }
            Self::InvalidFraction => {
                formatter.write_str("root noise fraction must be finite and within [0, 1]")
            }
        }
    }
}

impl Error for RootNoiseError {}

/// A search could not produce a complete result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchError {
    /// A terminal state has no action to search.
    TerminalRoot,
    /// The configured contiguous arena cannot hold the required expansion.
    NodeLimitExceeded {
        /// Configured arena limit.
        max_nodes: usize,
        /// Nodes needed to preserve a complete expansion.
        required_nodes: usize,
    },
    /// The evaluator returned invalid data.
    Evaluation(EvaluationError),
    /// A state rejected an action from its own legal-action set.
    TreeInvariant,
}

impl fmt::Display for SearchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TerminalRoot => formatter.write_str("cannot search a terminal root state"),
            Self::NodeLimitExceeded {
                max_nodes,
                required_nodes,
            } => write!(
                formatter,
                "node limit {max_nodes} cannot hold the required {required_nodes} nodes"
            ),
            Self::Evaluation(error) => write!(formatter, "invalid evaluation: {error}"),
            Self::TreeInvariant => {
                formatter.write_str("search tree action disagreed with the game state")
            }
        }
    }
}

impl Error for SearchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Evaluation(error) => Some(error),
            _ => None,
        }
    }
}

impl From<EvaluationError> for SearchError {
    fn from(error: EvaluationError) -> Self {
        Self::Evaluation(error)
    }
}

/// A single-owner PUCT search using a Rust batch evaluator.
#[derive(Clone, Debug)]
pub struct Mcts<E> {
    config: MctsConfig,
    evaluator: E,
}

impl<E> Mcts<E>
where
    E: BatchEvaluator,
{
    /// Construct a search object with validated configuration and a Rust evaluator.
    #[must_use]
    pub const fn new(config: MctsConfig, evaluator: E) -> Self {
        Self { config, evaluator }
    }

    /// Search one non-terminal state using `seed` for all evaluator and tie-break randomness.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError`] for a terminal root, invalid evaluation, state invariant failure,
    /// or a node-arena capacity overrun.
    pub fn search(&mut self, state: State, seed: u64) -> Result<SearchResult, SearchError> {
        self.search_internal(state, seed, None)
    }

    /// Search with seeded Dirichlet noise mixed into the legal root prior.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::search`].
    pub fn search_with_root_noise(
        &mut self,
        state: State,
        seed: u64,
        root_noise: RootNoise,
    ) -> Result<SearchResult, SearchError> {
        self.search_internal(state, seed, Some(root_noise))
    }

    fn search_internal(
        &mut self,
        state: State,
        seed: u64,
        root_noise: Option<RootNoise>,
    ) -> Result<SearchResult, SearchError> {
        let root_actor = state.actor().ok_or(SearchError::TerminalRoot)?;
        self.evaluator.reseed(seed);
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let root_evaluation = evaluate_one(&mut self.evaluator, state)?;
        let root = Node::new(state, root_actor, None, 1.0);
        let capacity = self.config.max_nodes().unwrap_or_else(|| {
            usize::try_from(self.config.simulations()).unwrap_or(usize::MAX) + 1
        });
        let mut arena = Vec::with_capacity(capacity.min(1024));
        arena.push(root);
        let mut root_priors = masked_softmax(
            &root_evaluation.policy_logits,
            arena[0].state.legal_actions(),
        )?;
        if let Some(noise) = root_noise {
            apply_root_noise(
                &mut root_priors,
                arena[0].state.legal_actions(),
                noise,
                &mut rng,
            );
        }
        expand_node_with_priors(&mut arena, 0, &root_priors, self.config.max_nodes())?;

        for _ in 0..self.config.simulations() {
            run_simulation(&mut arena, &mut self.evaluator, self.config, &mut rng)?;
        }

        Ok(build_result(&arena, self.config.simulations()))
    }
}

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
    Complete(SearchResult),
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
                return Ok(SearchAdvance::Complete(build_result(
                    &self.arena,
                    self.simulations_done,
                )));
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

#[derive(Clone, Debug)]
struct Node {
    state: State,
    perspective: Player,
    action_from_parent: Option<Action>,
    prior: f32,
    visit_count: u32,
    value_sum: f32,
    first_child: usize,
    child_count: u8,
    expanded: bool,
}

impl Node {
    const fn new(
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

    fn mean_value(&self) -> f32 {
        if self.visit_count == 0 {
            0.0
        } else {
            self.value_sum / self.visit_count as f32
        }
    }
}

fn evaluate_one<E: BatchEvaluator>(
    evaluator: &mut E,
    state: State,
) -> Result<Evaluation, SearchError> {
    let mut output = [Evaluation::uniform()];
    evaluator.evaluate_batch(&[state], &mut output)?;
    output[0].validate_for(&state, 0)?;
    Ok(output[0])
}

fn expand_node(
    arena: &mut Vec<Node>,
    node_index: usize,
    evaluation: &Evaluation,
    max_nodes: Option<usize>,
) -> Result<(), SearchError> {
    let state = arena[node_index].state;
    let legal_actions = state.legal_actions();
    let probabilities = masked_softmax(&evaluation.policy_logits, legal_actions)?;
    expand_node_with_priors(arena, node_index, &probabilities, max_nodes)
}

fn expand_node_with_priors(
    arena: &mut Vec<Node>,
    node_index: usize,
    probabilities: &[f32; ACTION_SIZE],
    max_nodes: Option<usize>,
) -> Result<(), SearchError> {
    let state = arena[node_index].state;
    let parent_perspective = arena[node_index].perspective;
    let legal_actions = state.legal_actions();
    let required_nodes = arena.len() + legal_actions.len();
    if let Some(max_nodes) = max_nodes {
        if required_nodes > max_nodes {
            return Err(SearchError::NodeLimitExceeded {
                max_nodes,
                required_nodes,
            });
        }
    }

    let first_child = arena.len();
    for action in legal_actions {
        let child_state = state
            .apply(action)
            .map_err(|_| SearchError::TreeInvariant)?;
        let child_perspective = child_state.actor().unwrap_or(parent_perspective);
        arena.push(Node::new(
            child_state,
            child_perspective,
            Some(action),
            probabilities[usize::from(action.id())],
        ));
    }
    let node = &mut arena[node_index];
    node.first_child = first_child;
    node.child_count = u8::try_from(legal_actions.len()).map_err(|_| SearchError::TreeInvariant)?;
    node.expanded = true;
    Ok(())
}

fn apply_root_noise(
    priors: &mut [f32; ACTION_SIZE],
    legal_actions: quartors_core::LegalActions,
    noise: RootNoise,
    rng: &mut ChaCha8Rng,
) {
    if noise.fraction == 0.0 {
        return;
    }
    let mut log_samples = [f64::NEG_INFINITY; ACTION_SIZE];
    let mut maximum = f64::NEG_INFINITY;
    for action in legal_actions {
        let log_sample = sample_log_gamma(f64::from(noise.alpha), rng);
        log_samples[usize::from(action.id())] = log_sample;
        maximum = maximum.max(log_sample);
    }
    let mut samples = [0.0_f64; ACTION_SIZE];
    let mut total = 0.0;
    for action in legal_actions {
        let sample = (log_samples[usize::from(action.id())] - maximum).exp();
        samples[usize::from(action.id())] = sample;
        total += sample;
    }
    for action in legal_actions {
        let action = usize::from(action.id());
        let dirichlet = (samples[action] / total) as f32;
        priors[action] = (1.0 - noise.fraction) * priors[action] + noise.fraction * dirichlet;
    }
}

fn sample_log_gamma(alpha: f64, rng: &mut ChaCha8Rng) -> f64 {
    if alpha < 1.0 {
        let unit = rng.random::<f64>().max(f64::MIN_POSITIVE);
        return sample_log_gamma(alpha + 1.0, rng) + unit.ln() / alpha;
    }
    let d = alpha - 1.0 / 3.0;
    let c = (9.0 * d).sqrt().recip();
    loop {
        let normal = sample_standard_normal(rng);
        let base = 1.0 + c * normal;
        if base <= 0.0 {
            continue;
        }
        let candidate = base * base * base;
        let unit = rng.random::<f64>();
        if unit < 1.0 - 0.0331 * normal.powi(4)
            || unit.ln() < 0.5 * normal * normal + d * (1.0 - candidate + candidate.ln())
        {
            return d.ln() + candidate.ln();
        }
    }
}

fn sample_standard_normal(rng: &mut ChaCha8Rng) -> f64 {
    let first = rng.random::<f64>().max(f64::MIN_POSITIVE);
    let second = rng.random::<f64>();
    (-2.0 * first.ln()).sqrt() * (std::f64::consts::TAU * second).cos()
}

fn run_simulation<E: BatchEvaluator>(
    arena: &mut Vec<Node>,
    evaluator: &mut E,
    config: MctsConfig,
    rng: &mut ChaCha8Rng,
) -> Result<(), SearchError> {
    let mut path = [0; MAX_PLIES as usize + 1];
    let mut path_len = 1;
    let mut node_index = 0;
    let (leaf_value, leaf_perspective) = loop {
        let child_index = select_child(arena, node_index, config.c_puct(), rng)?;
        if path_len == path.len() {
            return Err(SearchError::TreeInvariant);
        }
        path[path_len] = child_index;
        path_len += 1;
        let child = &arena[child_index];
        if let Some(outcome) = child.state.outcome() {
            break (outcome.value_for(child.perspective), child.perspective);
        }
        if !child.expanded {
            let state = child.state;
            let perspective = child.perspective;
            let evaluation = evaluate_one(evaluator, state)?;
            expand_node(arena, child_index, &evaluation, config.max_nodes())?;
            break (evaluation.value_for_actor, perspective);
        }
        node_index = child_index;
    };
    backup(arena, &path[..path_len], leaf_value, leaf_perspective);
    Ok(())
}

fn select_child(
    arena: &[Node],
    parent_index: usize,
    c_puct: f32,
    rng: &mut ChaCha8Rng,
) -> Result<usize, SearchError> {
    let parent = &arena[parent_index];
    if parent.child_count == 0 {
        return Err(SearchError::TreeInvariant);
    }
    let exploration_scale = (parent.visit_count as f32).sqrt();
    let mut best_score = f32::NEG_INFINITY;
    let mut best_children = [0_usize; ACTION_SIZE];
    let mut best_count = 0;
    let children = &arena[parent.first_child..parent.first_child + usize::from(parent.child_count)];
    for (offset, child) in children.iter().enumerate() {
        let child_index = parent.first_child + offset;
        let value_for_parent =
            value_for_perspective(child.mean_value(), child.perspective, parent.perspective);
        let score = value_for_parent
            + c_puct * child.prior * exploration_scale / (1.0 + child.visit_count as f32);
        match score.total_cmp(&best_score) {
            std::cmp::Ordering::Greater => {
                best_score = score;
                best_children[0] = child_index;
                best_count = 1;
            }
            std::cmp::Ordering::Equal => {
                best_children[best_count] = child_index;
                best_count += 1;
            }
            std::cmp::Ordering::Less => {}
        }
    }
    let selected = rng.random_range(0..best_count);
    Ok(best_children[selected])
}

fn backup(arena: &mut [Node], path: &[usize], leaf_value: f32, leaf_perspective: Player) {
    let mut value = leaf_value;
    let mut perspective = leaf_perspective;
    for node_index in path.iter().rev().copied() {
        let node = &mut arena[node_index];
        value = value_for_perspective(value, perspective, node.perspective);
        node.visit_count += 1;
        node.value_sum += value;
        perspective = node.perspective;
    }
}

fn value_for_perspective(value: f32, source: Player, target: Player) -> f32 {
    if source == target { value } else { -value }
}

fn build_result(arena: &[Node], simulations: u32) -> SearchResult {
    let root = &arena[0];
    let mut visit_counts = [0; ACTION_SIZE];
    for child in &arena[root.first_child..root.first_child + usize::from(root.child_count)] {
        if let Some(action) = child.action_from_parent {
            visit_counts[usize::from(action.id())] = child.visit_count;
        }
    }
    let mut policy = [0.0; ACTION_SIZE];
    for (probability, visits) in policy.iter_mut().zip(visit_counts) {
        *probability = visits as f32 / simulations as f32;
    }
    SearchResult {
        visit_counts,
        policy,
        root_value: root.mean_value(),
        simulations,
        node_count: arena.len(),
    }
}

#[cfg(test)]
mod tests {
    use quartors_core::{Action, Player, State};

    use super::{Node, backup, value_for_perspective};

    fn action(raw: u8) -> Action {
        raw.try_into().expect("action ID in range")
    }

    #[test]
    fn actor_change_negates_and_same_actor_preserves_value() {
        assert_eq!(value_for_perspective(0.75, Player::P0, Player::P1), -0.75);
        assert_eq!(value_for_perspective(0.75, Player::P0, Player::P0), 0.75);
    }

    #[test]
    fn select_to_place_backup_flips_sign_in_an_artificial_tree() {
        let root_state = State::initial(Player::P0);
        let child_state = root_state.apply(action(0)).expect("select");
        let mut arena = [
            Node::new(root_state, Player::P0, None, 1.0),
            Node::new(child_state, Player::P1, Some(action(0)), 1.0),
        ];

        backup(&mut arena, &[0, 1], 1.0, Player::P1);

        assert_eq!(arena[1].mean_value(), 1.0);
        assert_eq!(arena[0].mean_value(), -1.0);
    }

    #[test]
    fn place_to_select_backup_preserves_sign_in_an_artificial_tree() {
        let root_state = State::initial(Player::P0).apply(action(0)).expect("select");
        let child_state = root_state.apply(action(0)).expect("place");
        let mut arena = [
            Node::new(root_state, Player::P1, None, 1.0),
            Node::new(child_state, Player::P1, Some(action(0)), 1.0),
        ];

        backup(&mut arena, &[0, 1], 1.0, Player::P1);

        assert_eq!(arena[1].mean_value(), 1.0);
        assert_eq!(arena[0].mean_value(), 1.0);
    }
}
