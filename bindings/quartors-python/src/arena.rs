//! Arena agent, configuration, result, and session bindings.

use crate::{
    error::*,
    inference::{PreparedInferenceBatch, PyInferenceBatch, evaluations_from_arrays},
    prelude::*,
    search::config_error,
};

#[pyclass(
    name = "_AgentSpec",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
pub(crate) struct PyAgentSpec {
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
pub(crate) struct PyArenaConfig {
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
pub(crate) struct PyArenaResult {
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
pub(crate) struct PyArenaSession {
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
        let batch = py
            .detach(|| {
                self.inner
                    .next_inference_batch(max_batch_size)
                    .map(|batch| batch.map(PreparedInferenceBatch::try_from))
            })
            .map_err(arena_session_error)?;
        batch
            .transpose()
            .map_err(QuartorsError::new_err)?
            .map(|batch| batch.into_python(py))
            .transpose()
    }
    fn submit_inference(
        &mut self,
        py: Python<'_>,
        batch_id: u64,
        policy_logits: PyReadonlyArray2<'_, f32>,
        values: PyReadonlyArray1<'_, f32>,
    ) -> PyResult<()> {
        let evaluations = evaluations_from_arrays(policy_logits, values)?;
        py.detach(|| self.inner.submit_inference(batch_id, &evaluations))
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
pub(crate) fn py_run_arena(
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
