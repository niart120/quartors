//! Search configuration, execution, and result bindings.

use crate::{
    core::{PyAction, PyState},
    error::*,
    prelude::*,
};

pub(crate) const UNIFORM_EVALUATOR: u8 = 0;
pub(crate) const ROLLOUT_EVALUATOR: u8 = 1;

#[pyfunction]
pub(crate) fn validate_mcts_config(
    simulations: u32,
    c_puct: f32,
    max_nodes: Option<usize>,
) -> PyResult<()> {
    RustMctsConfig::new(simulations, c_puct, max_nodes)
        .map(|_| ())
        .map_err(config_error)
}

#[pyfunction]
pub(crate) fn validate_rollout_config(rollouts_per_leaf: u32, rollout_limit: u8) -> PyResult<()> {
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
pub(crate) struct PySearchResult {
    inner: RustSearchResult,
}

#[pymethods]
impl PySearchResult {
    #[getter]
    fn visit_counts<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<u32>>> {
        self.inner
            .visit_counts()
            .to_vec()
            .into_pyarray(py)
            .reshape([ACTION_AXIS_SIZE, ACTION_AXIS_SIZE])
    }
    #[getter]
    fn policy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f32>>> {
        self.inner
            .policy()
            .to_vec()
            .into_pyarray(py)
            .reshape([ACTION_AXIS_SIZE, ACTION_AXIS_SIZE])
    }
    #[getter]
    fn root_value(&self) -> f32 {
        self.inner.root_value()
    }
    #[getter]
    fn simulations(&self) -> u32 {
        self.inner.simulations()
    }
    fn select_action(&self, temperature: f32, seed: u64) -> PyResult<PyAction> {
        self.inner
            .select_action(temperature, seed)
            .map(Into::into)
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
pub(crate) fn search(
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

pub(crate) fn config_error(error: ConfigError) -> PyErr {
    InvalidConfigurationError::new_err(error.to_string())
}

pub(crate) fn rollout_config_error(error: RolloutConfigError) -> PyErr {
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
