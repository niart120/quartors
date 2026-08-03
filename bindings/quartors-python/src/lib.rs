//! Private PyO3 extension backing the public `quartors` Python package.

use std::path::PathBuf;

use numpy::{
    IntoPyArray, PyArray1, PyArray2, PyArray3, PyArray4, PyArrayMethods, PyReadonlyArray1,
    PyReadonlyArray2,
};
use pyo3::{
    create_exception,
    exceptions::{PyException, PyValueError},
    prelude::*,
    types::{PyAny, PyBool},
};
use quartors_arena::{
    AgentSpec as RustAgentSpec, ArenaConfig as RustArenaConfig, ArenaError as RustArenaError,
    ArenaResult as RustArenaResult, ArenaSession as RustArenaSession,
    ConfigError as RustArenaConfigError, SessionError as RustArenaSessionError,
    run_arena as rust_run_arena,
};
use quartors_core::{
    ACTION_SIZE, Action, BoardSymmetry, IllegalAction, OBSERVATION_SIZE, Outcome, Phase, Player,
    State, encode_observation_v1, transform_action,
};
use quartors_data::{
    Dataset as RustDataset, DatasetError as RustDatasetError, DatasetWriter as RustDatasetWriter,
    SampleBatch as RustSampleBatch,
};
use quartors_search::{
    ActionSelectionError, ConfigError, Evaluation, InferenceBatch as RustInferenceBatch,
    Mcts as RustMcts, MctsConfig as RustMctsConfig, RolloutConfigError,
    RolloutEvaluator as RustRolloutEvaluator, RootNoise, RootNoiseError, SearchError,
    SearchResult as RustSearchResult, UniformEvaluator as RustUniformEvaluator,
};
use quartors_selfplay::{
    ConfigError as RustSelfPlayConfigError, SelfPlayConfig as RustSelfPlayConfig,
    SelfPlayDatasetError as RustSelfPlayDatasetError, SelfPlayProgress as RustSelfPlayProgress,
    SelfPlaySession as RustSelfPlaySession, SelfPlaySummary as RustSelfPlaySummary,
    SessionError as RustSessionError, selfplay_to_dataset as rust_selfplay_to_dataset,
};

create_exception!(quartors_python, QuartorsError, PyException);
create_exception!(quartors_python, IllegalActionError, QuartorsError);
create_exception!(quartors_python, TerminalStateError, QuartorsError);
create_exception!(quartors_python, InvalidConfigurationError, QuartorsError);
create_exception!(quartors_python, ProtocolError, QuartorsError);
create_exception!(quartors_python, InvalidInferenceError, QuartorsError);
create_exception!(quartors_python, DatasetError, QuartorsError);
create_exception!(quartors_python, VersionMismatchError, DatasetError);
create_exception!(quartors_python, CorruptDatasetError, DatasetError);

type PyEncodedBatch<'py> = (Bound<'py, PyArray4<f32>>, Bound<'py, PyArray2<bool>>);

const UNIFORM_EVALUATOR: u8 = 0;
const ROLLOUT_EVALUATOR: u8 = 1;

#[pyclass(
    name = "_State",
    frozen,
    eq,
    hash,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Eq, Hash, PartialEq)]
struct PyState {
    inner: State,
}

#[pymethods]
impl PyState {
    #[staticmethod]
    fn initial(first_selector: u8) -> PyResult<Self> {
        let first_selector = match first_selector {
            0 => Player::P0,
            1 => Player::P1,
            value => {
                return Err(PyValueError::new_err(format!(
                    "first_selector must be Player.P0 (0) or Player.P1 (1), got {value}"
                )));
            }
        };
        Ok(Self {
            inner: State::initial(first_selector),
        })
    }

    #[getter]
    fn actor(&self) -> Option<u8> {
        self.inner.actor().map(|player| player as u8)
    }

    #[getter]
    fn phase(&self) -> Option<u8> {
        self.inner.phase().map(|phase| phase as u8)
    }

    #[getter]
    fn ply(&self) -> u8 {
        self.inner.ply()
    }

    #[getter]
    fn placement_count(&self) -> u8 {
        self.inner.placement_count()
    }

    #[getter]
    fn board(&self) -> Vec<i8> {
        self.inner
            .board()
            .map(|piece| piece.map_or(-1, |piece| piece.id() as i8))
            .to_vec()
    }

    #[getter]
    fn selected_piece(&self) -> Option<u8> {
        self.inner.selected_piece().map(quartors_core::Piece::id)
    }

    #[getter]
    fn remaining_mask(&self) -> u16 {
        self.inner.remaining_mask()
    }

    #[getter]
    fn legal_mask_bits(&self) -> u16 {
        self.inner.legal_mask_bits()
    }

    #[getter]
    fn is_terminal(&self) -> bool {
        self.inner.is_terminal()
    }

    #[getter]
    fn outcome(&self) -> Option<u8> {
        self.inner.outcome().map(|outcome| match outcome {
            Outcome::Draw => 0,
            Outcome::P0Win => 1,
            Outcome::P1Win => 2,
        })
    }

    #[getter]
    fn returns(&self) -> (f32, f32) {
        let [player_zero, player_one] = self.inner.returns();
        (player_zero, player_one)
    }

    fn legal_actions(&self) -> Vec<u8> {
        self.inner
            .legal_actions()
            .into_iter()
            .map(Action::id)
            .collect()
    }

    fn action_mask<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray1<bool>> {
        self.inner.action_mask().to_vec().into_pyarray(py)
    }

    fn apply(&self, action: &Bound<'_, PyAny>) -> PyResult<Self> {
        let action = extract_action(action)?;
        self.inner
            .apply(action)
            .map(|inner| Self { inner })
            .map_err(illegal_action_error)
    }

    fn observation<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<f32>>> {
        let mut observation = [0.0; OBSERVATION_SIZE];
        self.inner
            .observation_v1(&mut observation)
            .map_err(|error| TerminalStateError::new_err(error.to_string()))?;
        observation.to_vec().into_pyarray(py).reshape([10, 4, 4])
    }

    fn transform(&self, symmetry: u8) -> PyResult<Self> {
        Ok(Self {
            inner: self.inner.transform(extract_symmetry(symmetry)?),
        })
    }

    fn render(&self) -> String {
        self.inner.render()
    }
}

fn extract_action(value: &Bound<'_, PyAny>) -> PyResult<Action> {
    let display = value.str()?.to_string();
    if value.is_instance_of::<PyBool>() {
        return Err(IllegalActionError::new_err(format!(
            "action must be an integer in 0..15, got {display}"
        )));
    }
    let raw = value.extract::<i64>().map_err(|_| {
        IllegalActionError::new_err(format!("action must be an integer in 0..15, got {display}"))
    })?;
    let raw = u8::try_from(raw).map_err(|_| {
        IllegalActionError::new_err(format!("action {display} is outside the valid range 0..16"))
    })?;
    Action::try_from(raw).map_err(|error| IllegalActionError::new_err(error.to_string()))
}

fn illegal_action_error(error: IllegalAction) -> PyErr {
    IllegalActionError::new_err(error.to_string())
}

fn extract_phase(value: u8) -> PyResult<Phase> {
    match value {
        0 => Ok(Phase::Select),
        1 => Ok(Phase::Place),
        _ => Err(PyValueError::new_err(format!(
            "phase must be Phase.SELECT (0) or Phase.PLACE (1), got {value}"
        ))),
    }
}

fn extract_symmetry(value: u8) -> PyResult<BoardSymmetry> {
    match value {
        0 => Ok(BoardSymmetry::Identity),
        1 => Ok(BoardSymmetry::Rotate90),
        2 => Ok(BoardSymmetry::Rotate180),
        3 => Ok(BoardSymmetry::Rotate270),
        4 => Ok(BoardSymmetry::FlipHorizontal),
        5 => Ok(BoardSymmetry::FlipVertical),
        6 => Ok(BoardSymmetry::FlipMainDiagonal),
        7 => Ok(BoardSymmetry::FlipAntiDiagonal),
        _ => Err(PyValueError::new_err(format!(
            "board symmetry must be in 0..8, got {value}"
        ))),
    }
}

#[pyfunction(name = "transform_action")]
fn py_transform_action(action: &Bound<'_, PyAny>, phase: u8, symmetry: u8) -> PyResult<u8> {
    Ok(transform_action(
        extract_action(action)?,
        extract_phase(phase)?,
        extract_symmetry(symmetry)?,
    )
    .id())
}

#[pyfunction]
fn encode_states<'py>(
    py: Python<'py>,
    states: Vec<PyRef<'_, PyState>>,
) -> PyResult<PyEncodedBatch<'py>> {
    let mut observations = Vec::with_capacity(states.len() * OBSERVATION_SIZE);
    let mut masks = Vec::with_capacity(states.len() * ACTION_SIZE);
    for state in &states {
        let mut observation = [0.0; OBSERVATION_SIZE];
        encode_observation_v1(&state.inner, &mut observation)
            .map_err(|error| TerminalStateError::new_err(error.to_string()))?;
        observations.extend_from_slice(&observation);
        masks.extend_from_slice(&state.inner.action_mask());
    }
    let count = states.len();
    let observations = observations.into_pyarray(py).reshape([count, 10, 4, 4])?;
    let masks = masks.into_pyarray(py).reshape([count, ACTION_SIZE])?;
    Ok((observations, masks))
}

#[pyfunction]
fn validate_mcts_config(simulations: u32, c_puct: f32, max_nodes: Option<usize>) -> PyResult<()> {
    RustMctsConfig::new(simulations, c_puct, max_nodes)
        .map(|_| ())
        .map_err(config_error)
}

#[pyfunction]
fn validate_rollout_config(rollouts_per_leaf: u32, rollout_limit: u8) -> PyResult<()> {
    RustRolloutEvaluator::new(rollouts_per_leaf, rollout_limit)
        .map(|_| ())
        .map_err(rollout_config_error)
}

#[pyclass(
    name = "_SearchResult",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
struct PySearchResult {
    inner: RustSearchResult,
}

#[pymethods]
impl PySearchResult {
    #[getter]
    fn visit_counts<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray1<u32>> {
        self.inner.visit_counts().to_vec().into_pyarray(py)
    }

    #[getter]
    fn policy<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray1<f32>> {
        self.inner.policy().to_vec().into_pyarray(py)
    }

    #[getter]
    fn root_value(&self) -> f32 {
        self.inner.root_value()
    }

    #[getter]
    fn simulations(&self) -> u32 {
        self.inner.simulations()
    }

    fn select_action(&self, temperature: f32, seed: u64) -> PyResult<u8> {
        self.inner
            .select_action(temperature, seed)
            .map(Action::id)
            .map_err(action_selection_error)
    }
}

#[allow(clippy::too_many_arguments)]
#[pyfunction(signature = (
    state,
    simulations,
    c_puct,
    max_nodes,
    evaluator_kind,
    rollouts_per_leaf,
    rollout_limit,
    seed,
    add_root_noise=false,
    dirichlet_alpha=0.3,
    root_noise_fraction=0.25,
))]
fn search(
    py: Python<'_>,
    state: PyRef<'_, PyState>,
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
    evaluator_kind: u8,
    rollouts_per_leaf: u32,
    rollout_limit: u8,
    seed: u64,
    add_root_noise: bool,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
) -> PyResult<PySearchResult> {
    let state = state.inner;
    let config = RustMctsConfig::new(simulations, c_puct, max_nodes).map_err(config_error)?;
    let root_noise = add_root_noise
        .then(|| RootNoise::new(dirichlet_alpha, root_noise_fraction))
        .transpose()
        .map_err(root_noise_error)?;

    let result = py.detach(move || match evaluator_kind {
        UNIFORM_EVALUATOR => {
            let mut mcts = RustMcts::new(config, RustUniformEvaluator);
            run_search(&mut mcts, state, seed, root_noise)
        }
        ROLLOUT_EVALUATOR => {
            let evaluator = RustRolloutEvaluator::new(rollouts_per_leaf, rollout_limit)
                .map_err(SearchCallError::RolloutConfig)?;
            let mut mcts = RustMcts::new(config, evaluator);
            run_search(&mut mcts, state, seed, root_noise)
        }
        _ => Err(SearchCallError::InvalidEvaluatorKind(evaluator_kind)),
    });
    result
        .map(|inner| PySearchResult { inner })
        .map_err(search_call_error)
}

fn run_search<E: quartors_search::BatchEvaluator>(
    mcts: &mut RustMcts<E>,
    state: State,
    seed: u64,
    root_noise: Option<RootNoise>,
) -> Result<RustSearchResult, SearchCallError> {
    match root_noise {
        Some(noise) => mcts.search_with_root_noise(state, seed, noise),
        None => mcts.search(state, seed),
    }
    .map_err(SearchCallError::Search)
}

#[derive(Clone, Copy, Debug)]
enum SearchCallError {
    Search(SearchError),
    RolloutConfig(RolloutConfigError),
    InvalidEvaluatorKind(u8),
}

fn config_error(error: ConfigError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn rollout_config_error(error: RolloutConfigError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn root_noise_error(error: RootNoiseError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn action_selection_error(error: ActionSelectionError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn search_call_error(error: SearchCallError) -> PyErr {
    match error {
        SearchCallError::Search(SearchError::TerminalRoot) => {
            TerminalStateError::new_err("cannot search a terminal state")
        }
        SearchCallError::Search(search @ SearchError::NodeLimitExceeded { .. }) => {
            InvalidConfigurationError::new_err(search.to_string())
        }
        SearchCallError::RolloutConfig(config) => {
            InvalidConfigurationError::new_err(config.to_string())
        }
        SearchCallError::Search(search) => QuartorsError::new_err(search.to_string()),
        SearchCallError::InvalidEvaluatorKind(kind) => {
            InvalidConfigurationError::new_err(format!("unknown evaluator kind {kind}"))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_selfplay_config(
    games: u64,
    concurrent_games: usize,
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
    temperature: f32,
    temperature_until_ply: u8,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
    seed: u64,
    model_version: u64,
    max_buffered_samples: usize,
) -> PyResult<RustSelfPlayConfig> {
    let mcts = RustMctsConfig::new(simulations, c_puct, max_nodes).map_err(config_error)?;
    RustSelfPlayConfig::new(games, concurrent_games, mcts)
        .map_err(selfplay_config_error)?
        .with_temperature_schedule(temperature, temperature_until_ply)
        .map_err(selfplay_config_error)?
        .with_root_noise(dirichlet_alpha, root_noise_fraction)
        .map_err(selfplay_config_error)?
        .with_seed(seed)
        .with_model_version(model_version)
        .with_max_buffered_samples(max_buffered_samples)
        .map_err(selfplay_config_error)
}

#[allow(clippy::too_many_arguments)]
#[pyfunction]
fn validate_selfplay_config(
    games: u64,
    concurrent_games: usize,
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
    temperature: f32,
    temperature_until_ply: u8,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
    seed: u64,
    model_version: u64,
    max_buffered_samples: usize,
) -> PyResult<()> {
    build_selfplay_config(
        games,
        concurrent_games,
        simulations,
        c_puct,
        max_nodes,
        temperature,
        temperature_until_ply,
        dirichlet_alpha,
        root_noise_fraction,
        seed,
        model_version,
        max_buffered_samples,
    )
    .map(|_| ())
}

#[pyclass(
    name = "_InferenceBatch",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
struct PyInferenceBatch {
    inner: RustInferenceBatch,
}

#[pymethods]
impl PyInferenceBatch {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[getter]
    fn id(&self) -> u64 {
        self.inner.id()
    }

    #[getter]
    fn observations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray4<f32>>> {
        let mut values = Vec::with_capacity(self.inner.len() * OBSERVATION_SIZE);
        for state in self.inner.states() {
            let mut observation = [0.0; OBSERVATION_SIZE];
            state
                .observation_v1(&mut observation)
                .map_err(|error| QuartorsError::new_err(error.to_string()))?;
            values.extend_from_slice(&observation);
        }
        let array = values
            .into_pyarray(py)
            .reshape([self.inner.len(), 10, 4, 4])?;
        make_readonly(&array)?;
        Ok(array)
    }

    #[getter]
    fn action_masks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<bool>>> {
        let mut values = Vec::with_capacity(self.inner.len() * ACTION_SIZE);
        for state in self.inner.states() {
            values.extend_from_slice(&state.action_mask());
        }
        let array = values
            .into_pyarray(py)
            .reshape([self.inner.len(), ACTION_SIZE])?;
        make_readonly(&array)?;
        Ok(array)
    }

    #[getter]
    fn model_slots<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u8>>> {
        readonly_array(self.inner.model_slots().to_vec().into_pyarray(py))
    }
}

#[pyclass(
    name = "_SelfPlayProgress",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy)]
struct PySelfPlayProgress {
    inner: RustSelfPlayProgress,
}

#[pymethods]
impl PySelfPlayProgress {
    #[getter]
    fn games_started(&self) -> u64 {
        self.inner.games_started()
    }

    #[getter]
    fn games_completed(&self) -> u64 {
        self.inner.games_completed()
    }

    #[getter]
    fn active_games(&self) -> usize {
        self.inner.active_games()
    }

    #[getter]
    fn buffered_samples(&self) -> usize {
        self.inner.buffered_samples()
    }

    #[getter]
    fn waiting_for_inference(&self) -> usize {
        self.inner.waiting_for_inference()
    }

    #[getter]
    fn has_outstanding_batch(&self) -> bool {
        self.inner.has_outstanding_batch()
    }
}

#[pyclass(
    name = "_SelfPlaySummary",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy)]
struct PySelfPlaySummary {
    inner: RustSelfPlaySummary,
}

#[pymethods]
impl PySelfPlaySummary {
    #[getter]
    fn games_completed(&self) -> u64 {
        self.inner.games_completed()
    }

    #[getter]
    fn samples_generated(&self) -> usize {
        self.inner.samples_generated()
    }

    #[getter]
    fn p0_wins(&self) -> u64 {
        self.inner.p0_wins()
    }

    #[getter]
    fn p1_wins(&self) -> u64 {
        self.inner.p1_wins()
    }

    #[getter]
    fn draws(&self) -> u64 {
        self.inner.draws()
    }

    #[getter]
    fn average_plies(&self) -> f32 {
        self.inner.average_plies()
    }
}

#[pyclass(
    name = "_SelfPlaySession",
    skip_from_py_object,
    module = "quartors._native"
)]
struct PySelfPlaySession {
    inner: RustSelfPlaySession,
}

#[pymethods]
impl PySelfPlaySession {
    #[new]
    #[allow(clippy::too_many_arguments)]
    fn new(
        games: u64,
        concurrent_games: usize,
        simulations: u32,
        c_puct: f32,
        max_nodes: Option<usize>,
        temperature: f32,
        temperature_until_ply: u8,
        dirichlet_alpha: f32,
        root_noise_fraction: f32,
        seed: u64,
        model_version: u64,
        max_buffered_samples: usize,
    ) -> PyResult<Self> {
        let config = build_selfplay_config(
            games,
            concurrent_games,
            simulations,
            c_puct,
            max_nodes,
            temperature,
            temperature_until_ply,
            dirichlet_alpha,
            root_noise_fraction,
            seed,
            model_version,
            max_buffered_samples,
        )?;
        Ok(Self {
            inner: RustSelfPlaySession::new(config),
        })
    }

    #[getter]
    fn is_finished(&self) -> bool {
        self.inner.is_finished()
    }

    #[getter]
    fn progress(&self) -> PySelfPlayProgress {
        PySelfPlayProgress {
            inner: self.inner.progress(),
        }
    }

    fn next_inference_batch(
        &mut self,
        max_batch_size: usize,
    ) -> PyResult<Option<PyInferenceBatch>> {
        self.inner
            .next_inference_batch(max_batch_size)
            .map(|batch| batch.map(|inner| PyInferenceBatch { inner }))
            .map_err(session_error)
    }

    fn submit_inference(
        &mut self,
        batch_id: u64,
        policy_logits: PyReadonlyArray2<'_, f32>,
        values: PyReadonlyArray1<'_, f32>,
    ) -> PyResult<()> {
        let evaluations = evaluations_from_arrays(policy_logits, values)?;
        self.inner
            .submit_inference(batch_id, &evaluations)
            .map_err(session_error)
    }

    fn drain_samples(&mut self, max_samples: Option<usize>) -> PyResult<Option<PySampleBatch>> {
        self.inner
            .drain_samples(max_samples)
            .map(|batch| batch.map(|inner| PySampleBatch { inner }))
            .map_err(session_error)
    }

    fn finish(&self) -> PyResult<PySelfPlaySummary> {
        self.inner
            .finish()
            .map(|inner| PySelfPlaySummary { inner })
            .map_err(session_error)
    }
}

fn evaluations_from_arrays(
    policy_logits: PyReadonlyArray2<'_, f32>,
    values: PyReadonlyArray1<'_, f32>,
) -> PyResult<Vec<Evaluation>> {
    let policy = policy_logits.as_array();
    let values = values.as_array();
    let expected = policy.nrows();
    if policy.ncols() != ACTION_SIZE {
        return Err(InvalidInferenceError::new_err(format!(
            "policy_logits shape must be ({expected}, {ACTION_SIZE}), got {:?}",
            policy.shape()
        )));
    }
    if values.len() != expected {
        return Err(InvalidInferenceError::new_err(format!(
            "values shape must be ({expected},), got {:?}",
            values.shape()
        )));
    }
    Ok(policy
        .outer_iter()
        .zip(values)
        .map(|(row, &value_for_actor)| {
            let mut policy_logits = [0.0; ACTION_SIZE];
            for (target, &value) in policy_logits.iter_mut().zip(row) {
                *target = value;
            }
            Evaluation {
                policy_logits,
                value_for_actor,
            }
        })
        .collect())
}

fn selfplay_config_error(error: RustSelfPlayConfigError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn session_error(error: RustSessionError) -> PyErr {
    match error {
        RustSessionError::InvalidEvaluation(_) => InvalidInferenceError::new_err(error.to_string()),
        RustSessionError::ZeroMaxBatchSize
        | RustSessionError::BatchOutstanding { .. }
        | RustSessionError::BatchIdMismatch { .. }
        | RustSessionError::BatchAlreadySubmitted { .. }
        | RustSessionError::UnknownBatch { .. }
        | RustSessionError::EvaluationCountMismatch { .. }
        | RustSessionError::NotFinished
        | RustSessionError::SessionFailed => ProtocolError::new_err(error.to_string()),
        RustSessionError::RootNoise(_) | RustSessionError::ActionSelection(_) => {
            InvalidConfigurationError::new_err(error.to_string())
        }
        RustSessionError::Search(_)
        | RustSessionError::InferenceBatch(_)
        | RustSessionError::Sample(_)
        | RustSessionError::InvalidSearchAction
        | RustSessionError::CounterOverflow => QuartorsError::new_err(error.to_string()),
    }
}

#[pyclass(
    name = "_AgentSpec",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
struct PyAgentSpec {
    inner: RustAgentSpec,
}

#[pymethods]
impl PyAgentSpec {
    #[staticmethod]
    fn random() -> Self {
        Self {
            inner: RustAgentSpec::random(),
        }
    }

    #[staticmethod]
    fn rollout_mcts(
        simulations: u32,
        c_puct: f32,
        max_nodes: Option<usize>,
        rollouts_per_leaf: u32,
    ) -> PyResult<Self> {
        let mcts = RustMctsConfig::new(simulations, c_puct, max_nodes).map_err(config_error)?;
        RustAgentSpec::rollout_mcts(mcts, rollouts_per_leaf)
            .map(|inner| Self { inner })
            .map_err(arena_config_error)
    }

    #[staticmethod]
    fn external_mcts(
        model_slot: u8,
        simulations: u32,
        c_puct: f32,
        max_nodes: Option<usize>,
    ) -> PyResult<Self> {
        let mcts = RustMctsConfig::new(simulations, c_puct, max_nodes).map_err(config_error)?;
        Ok(Self {
            inner: RustAgentSpec::external_mcts(model_slot, mcts),
        })
    }
}

#[pyclass(
    name = "_ArenaConfig",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy)]
struct PyArenaConfig {
    inner: RustArenaConfig,
}

#[pymethods]
impl PyArenaConfig {
    #[new]
    fn new(games: u64, concurrent_games: usize, seed: u64, paired_roles: bool) -> PyResult<Self> {
        RustArenaConfig::new(games, concurrent_games, paired_roles)
            .map(|config| Self {
                inner: config.with_seed(seed),
            })
            .map_err(arena_config_error)
    }
}

#[pyclass(
    name = "_ArenaResult",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy)]
struct PyArenaResult {
    inner: RustArenaResult,
}

#[pymethods]
impl PyArenaResult {
    #[getter]
    fn games(&self) -> u64 {
        self.inner.games()
    }

    #[getter]
    fn agent_a_wins(&self) -> u64 {
        self.inner.agent_a_wins()
    }

    #[getter]
    fn agent_b_wins(&self) -> u64 {
        self.inner.agent_b_wins()
    }

    #[getter]
    fn draws(&self) -> u64 {
        self.inner.draws()
    }

    #[getter]
    fn agent_a_as_p0_wins(&self) -> u64 {
        self.inner.agent_a_as_p0_wins()
    }

    #[getter]
    fn agent_a_as_p1_wins(&self) -> u64 {
        self.inner.agent_a_as_p1_wins()
    }

    #[getter]
    fn agent_b_as_p0_wins(&self) -> u64 {
        self.inner.agent_b_as_p0_wins()
    }

    #[getter]
    fn agent_b_as_p1_wins(&self) -> u64 {
        self.inner.agent_b_as_p1_wins()
    }

    #[getter]
    fn average_plies(&self) -> f64 {
        self.inner.average_plies()
    }
}

#[pyclass(
    name = "_ArenaSession",
    skip_from_py_object,
    module = "quartors._native"
)]
struct PyArenaSession {
    inner: RustArenaSession,
}

#[pymethods]
impl PyArenaSession {
    #[new]
    fn new(
        config: PyRef<'_, PyArenaConfig>,
        agent_a: PyRef<'_, PyAgentSpec>,
        agent_b: PyRef<'_, PyAgentSpec>,
    ) -> Self {
        Self {
            inner: RustArenaSession::new(
                config.inner,
                agent_a.inner.clone(),
                agent_b.inner.clone(),
            ),
        }
    }

    #[getter]
    fn is_finished(&self) -> bool {
        self.inner.is_finished()
    }

    fn next_inference_batch(
        &mut self,
        py: Python<'_>,
        max_batch_size: usize,
    ) -> PyResult<Option<PyInferenceBatch>> {
        py.detach(|| self.inner.next_inference_batch(max_batch_size))
            .map(|batch| batch.map(|inner| PyInferenceBatch { inner }))
            .map_err(arena_session_error)
    }

    fn submit_inference(
        &mut self,
        batch_id: u64,
        policy_logits: PyReadonlyArray2<'_, f32>,
        values: PyReadonlyArray1<'_, f32>,
    ) -> PyResult<()> {
        let evaluations = evaluations_from_arrays(policy_logits, values)?;
        self.inner
            .submit_inference(batch_id, &evaluations)
            .map_err(arena_session_error)
    }

    fn finish(&self) -> PyResult<PyArenaResult> {
        self.inner
            .finish()
            .map(|inner| PyArenaResult { inner })
            .map_err(arena_session_error)
    }
}

#[pyfunction(name = "run_arena")]
fn py_run_arena(
    py: Python<'_>,
    config: PyRef<'_, PyArenaConfig>,
    agent_a: PyRef<'_, PyAgentSpec>,
    agent_b: PyRef<'_, PyAgentSpec>,
) -> PyResult<PyArenaResult> {
    let config = config.inner;
    let agent_a = agent_a.inner.clone();
    let agent_b = agent_b.inner.clone();
    py.detach(|| rust_run_arena(config, agent_a, agent_b))
        .map(|inner| PyArenaResult { inner })
        .map_err(arena_error)
}

fn arena_config_error(error: RustArenaConfigError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

fn arena_error(error: RustArenaError) -> PyErr {
    match error {
        RustArenaError::ExternalAgentRequiresSession
        | RustArenaError::RolloutConfiguration(_)
        | RustArenaError::ActionSelection(_) => {
            InvalidConfigurationError::new_err(error.to_string())
        }
        RustArenaError::NoLegalActions
        | RustArenaError::InvalidAgentAction
        | RustArenaError::Search(_)
        | RustArenaError::WorkerPanicked
        | RustArenaError::CounterOverflow => QuartorsError::new_err(error.to_string()),
    }
}

fn arena_session_error(error: RustArenaSessionError) -> PyErr {
    match error {
        RustArenaSessionError::InvalidEvaluation(_) => {
            InvalidInferenceError::new_err(error.to_string())
        }
        RustArenaSessionError::ZeroMaxBatchSize
        | RustArenaSessionError::BatchOutstanding { .. }
        | RustArenaSessionError::BatchIdMismatch { .. }
        | RustArenaSessionError::BatchAlreadySubmitted { .. }
        | RustArenaSessionError::UnknownBatch { .. }
        | RustArenaSessionError::EvaluationCountMismatch { .. }
        | RustArenaSessionError::NotFinished
        | RustArenaSessionError::SessionFailed => ProtocolError::new_err(error.to_string()),
        RustArenaSessionError::RolloutConfiguration(_)
        | RustArenaSessionError::ActionSelection(_) => {
            InvalidConfigurationError::new_err(error.to_string())
        }
        RustArenaSessionError::InferenceBatch(_)
        | RustArenaSessionError::Search(_)
        | RustArenaSessionError::Machine(_)
        | RustArenaSessionError::NoLegalActions
        | RustArenaSessionError::InvalidAgentAction
        | RustArenaSessionError::CounterOverflow => QuartorsError::new_err(error.to_string()),
    }
}

#[allow(clippy::too_many_arguments)]
#[pyfunction(name = "selfplay_to_dataset")]
fn py_selfplay_to_dataset(
    py: Python<'_>,
    output_path: PathBuf,
    games: u64,
    concurrent_games: usize,
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
    temperature: f32,
    temperature_until_ply: u8,
    dirichlet_alpha: f32,
    root_noise_fraction: f32,
    seed: u64,
    model_version: u64,
    max_buffered_samples: usize,
    evaluator_kind: u8,
    rollouts_per_leaf: u32,
    rollout_limit: u8,
    shard_samples: usize,
    metadata_json: String,
) -> PyResult<PySelfPlaySummary> {
    let config = build_selfplay_config(
        games,
        concurrent_games,
        simulations,
        c_puct,
        max_nodes,
        temperature,
        temperature_until_ply,
        dirichlet_alpha,
        root_noise_fraction,
        seed,
        model_version,
        max_buffered_samples,
    )?;
    let metadata = serde_json::from_str(&metadata_json)
        .map_err(|error| DatasetError::new_err(error.to_string()))?;
    let result = match evaluator_kind {
        UNIFORM_EVALUATOR => py.detach(move || {
            rust_selfplay_to_dataset(
                output_path,
                config,
                RustUniformEvaluator,
                shard_samples,
                metadata,
            )
        }),
        ROLLOUT_EVALUATOR => {
            let evaluator = RustRolloutEvaluator::new(rollouts_per_leaf, rollout_limit)
                .map_err(rollout_config_error)?;
            py.detach(move || {
                rust_selfplay_to_dataset(output_path, config, evaluator, shard_samples, metadata)
            })
        }
        _ => {
            return Err(InvalidConfigurationError::new_err(format!(
                "unknown evaluator kind {evaluator_kind}"
            )));
        }
    };
    result
        .map(|inner| PySelfPlaySummary { inner })
        .map_err(selfplay_dataset_error)
}

fn selfplay_dataset_error(error: RustSelfPlayDatasetError) -> PyErr {
    match error {
        RustSelfPlayDatasetError::Dataset(error) => dataset_error(error),
        RustSelfPlayDatasetError::SelfPlay(error) => QuartorsError::new_err(error.to_string()),
    }
}

#[pyclass(
    name = "_SampleBatch",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
struct PySampleBatch {
    inner: RustSampleBatch,
}

#[pymethods]
impl PySampleBatch {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[getter]
    fn observations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray4<f32>>> {
        let mut values = Vec::with_capacity(self.inner.len() * OBSERVATION_SIZE);
        for sample in self.inner.samples() {
            let mut observation = [0.0; OBSERVATION_SIZE];
            sample
                .state()
                .observation_v1(&mut observation)
                .map_err(|error| CorruptDatasetError::new_err(error.to_string()))?;
            values.extend_from_slice(&observation);
        }
        let array = values
            .into_pyarray(py)
            .reshape([self.inner.len(), 10, 4, 4])?;
        make_readonly(&array)?;
        Ok(array)
    }

    #[getter]
    fn action_masks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<bool>>> {
        let mut values = Vec::with_capacity(self.inner.len() * ACTION_SIZE);
        for sample in self.inner.samples() {
            values.extend_from_slice(&sample.state().action_mask());
        }
        let array = values
            .into_pyarray(py)
            .reshape([self.inner.len(), ACTION_SIZE])?;
        make_readonly(&array)?;
        Ok(array)
    }

    #[getter]
    fn visit_counts<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<u32>>> {
        let mut values = Vec::with_capacity(self.inner.len() * ACTION_SIZE);
        for sample in self.inner.samples() {
            values.extend_from_slice(sample.visit_counts());
        }
        let array = values
            .into_pyarray(py)
            .reshape([self.inner.len(), ACTION_SIZE])?;
        make_readonly(&array)?;
        Ok(array)
    }

    #[getter]
    fn value_targets<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<f32>>> {
        let values: Vec<_> = self
            .inner
            .samples()
            .iter()
            .map(quartors_data::TrainingSample::value_target)
            .collect();
        readonly_array(values.into_pyarray(py))
    }

    #[getter]
    fn actors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u8>>> {
        let values = self
            .inner
            .samples()
            .iter()
            .map(|sample| {
                sample
                    .state()
                    .actor()
                    .map(|actor| actor as u8)
                    .ok_or_else(|| {
                        CorruptDatasetError::new_err("training sample state is terminal")
                    })
            })
            .collect::<PyResult<Vec<_>>>()?;
        readonly_array(values.into_pyarray(py))
    }

    #[getter]
    fn phases<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u8>>> {
        let values = self
            .inner
            .samples()
            .iter()
            .map(|sample| {
                sample
                    .state()
                    .phase()
                    .map(|phase| phase as u8)
                    .ok_or_else(|| {
                        CorruptDatasetError::new_err("training sample state is terminal")
                    })
            })
            .collect::<PyResult<Vec<_>>>()?;
        readonly_array(values.into_pyarray(py))
    }

    #[getter]
    fn plies<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u8>>> {
        let values = self
            .inner
            .samples()
            .iter()
            .map(|sample| sample.state().ply())
            .collect::<Vec<_>>();
        readonly_array(values.into_pyarray(py))
    }

    #[getter]
    fn game_ids<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u64>>> {
        let values = self
            .inner
            .samples()
            .iter()
            .map(quartors_data::TrainingSample::game_id)
            .collect::<Vec<_>>();
        readonly_array(values.into_pyarray(py))
    }

    #[getter]
    fn model_versions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u64>>> {
        let values = self
            .inner
            .samples()
            .iter()
            .map(quartors_data::TrainingSample::model_version)
            .collect::<Vec<_>>();
        readonly_array(values.into_pyarray(py))
    }
}

fn readonly_array<'py, T: numpy::Element>(
    array: Bound<'py, PyArray1<T>>,
) -> PyResult<Bound<'py, PyArray1<T>>> {
    make_readonly(&array)?;
    Ok(array)
}

fn make_readonly(array: &Bound<'_, PyAny>) -> PyResult<()> {
    array.call_method1("setflags", (false,))?;
    Ok(())
}

#[pyclass(
    name = "_DatasetWriter",
    skip_from_py_object,
    module = "quartors._native"
)]
struct PyDatasetWriter {
    inner: Option<RustDatasetWriter>,
}

#[pymethods]
impl PyDatasetWriter {
    #[staticmethod]
    fn create(
        py: Python<'_>,
        path: PathBuf,
        shard_samples: usize,
        metadata_json: String,
    ) -> PyResult<Self> {
        let metadata = serde_json::from_str(&metadata_json)
            .map_err(|error| DatasetError::new_err(error.to_string()))?;
        py.detach(move || RustDatasetWriter::create(path, shard_samples, metadata))
            .map(|inner| Self { inner: Some(inner) })
            .map_err(dataset_error)
    }

    fn append(&mut self, py: Python<'_>, batch: PyRef<'_, PySampleBatch>) -> PyResult<()> {
        let samples = batch.inner.samples().to_vec();
        let writer = self
            .inner
            .as_mut()
            .ok_or_else(|| DatasetError::new_err("dataset writer is already closed"))?;
        py.detach(|| {
            for sample in samples {
                writer.append(sample)?;
            }
            Ok::<(), RustDatasetError>(())
        })
        .map_err(dataset_error)
    }

    fn close(&mut self, py: Python<'_>) -> PyResult<()> {
        let writer = self
            .inner
            .take()
            .ok_or_else(|| DatasetError::new_err("dataset writer is already closed"))?;
        py.detach(move || writer.close()).map_err(dataset_error)
    }
}

#[pyclass(
    name = "_Dataset",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
struct PyDataset {
    inner: RustDataset,
}

#[pymethods]
impl PyDataset {
    #[staticmethod]
    fn open(py: Python<'_>, path: PathBuf) -> PyResult<Self> {
        py.detach(move || RustDataset::open(path))
            .map(|inner| Self { inner })
            .map_err(dataset_error)
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    #[getter]
    fn metadata_json(&self) -> PyResult<String> {
        serde_json::to_string(self.inner.metadata())
            .map_err(|error| CorruptDatasetError::new_err(error.to_string()))
    }

    fn read_batches(&self, py: Python<'_>, batch_size: usize) -> PyResult<Vec<PySampleBatch>> {
        py.detach(|| {
            self.inner
                .iter_batches(batch_size)?
                .collect::<Result<Vec<_>, RustDatasetError>>()
        })
        .map(|batches| {
            batches
                .into_iter()
                .map(|inner| PySampleBatch { inner })
                .collect()
        })
        .map_err(dataset_error)
    }

    #[pyo3(signature = (*, deep=false))]
    fn validate(&self, py: Python<'_>, deep: bool) -> PyResult<()> {
        py.detach(|| self.inner.validate(deep))
            .map_err(dataset_error)
    }
}

fn dataset_error(error: RustDatasetError) -> PyErr {
    match error {
        RustDatasetError::VersionMismatch(_) => VersionMismatchError::new_err(error.to_string()),
        RustDatasetError::Corrupt(_) => CorruptDatasetError::new_err(error.to_string()),
        _ => DatasetError::new_err(error.to_string()),
    }
}

/// Initialize the private `quartors._native` module.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    module.add_class::<PyState>()?;
    module.add_class::<PySearchResult>()?;
    module.add_class::<PyInferenceBatch>()?;
    module.add_class::<PySelfPlayProgress>()?;
    module.add_class::<PySelfPlaySummary>()?;
    module.add_class::<PySelfPlaySession>()?;
    module.add_class::<PyAgentSpec>()?;
    module.add_class::<PyArenaConfig>()?;
    module.add_class::<PyArenaResult>()?;
    module.add_class::<PyArenaSession>()?;
    module.add_class::<PySampleBatch>()?;
    module.add_class::<PyDatasetWriter>()?;
    module.add_class::<PyDataset>()?;
    module.add_function(wrap_pyfunction!(py_transform_action, module)?)?;
    module.add_function(wrap_pyfunction!(encode_states, module)?)?;
    module.add_function(wrap_pyfunction!(validate_mcts_config, module)?)?;
    module.add_function(wrap_pyfunction!(validate_rollout_config, module)?)?;
    module.add_function(wrap_pyfunction!(validate_selfplay_config, module)?)?;
    module.add_function(wrap_pyfunction!(search, module)?)?;
    module.add_function(wrap_pyfunction!(py_selfplay_to_dataset, module)?)?;
    module.add_function(wrap_pyfunction!(py_run_arena, module)?)?;
    module.add("QuartorsError", module.py().get_type::<QuartorsError>())?;
    module.add(
        "IllegalActionError",
        module.py().get_type::<IllegalActionError>(),
    )?;
    module.add(
        "TerminalStateError",
        module.py().get_type::<TerminalStateError>(),
    )?;
    module.add(
        "InvalidConfigurationError",
        module.py().get_type::<InvalidConfigurationError>(),
    )?;
    module.add("ProtocolError", module.py().get_type::<ProtocolError>())?;
    module.add(
        "InvalidInferenceError",
        module.py().get_type::<InvalidInferenceError>(),
    )?;
    module.add("DatasetError", module.py().get_type::<DatasetError>())?;
    module.add(
        "VersionMismatchError",
        module.py().get_type::<VersionMismatchError>(),
    )?;
    module.add(
        "CorruptDatasetError",
        module.py().get_type::<CorruptDatasetError>(),
    )?;
    Ok(())
}
