//! Self-play configuration, session, and dataset publication bindings.

use crate::{
    data::{PySampleBatch, dataset_error},
    error::*,
    inference::{PreparedInferenceBatch, PyInferenceBatch, evaluations_from_arrays},
    prelude::*,
    search::{ROLLOUT_EVALUATOR, UNIFORM_EVALUATOR, config_error, rollout_config_error},
};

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
pub(crate) fn validate_selfplay_config(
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
    name = "_SelfPlayProgress",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy)]
pub(crate) struct PySelfPlayProgress {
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
pub(crate) struct PySelfPlaySummary {
    pub(crate) inner: RustSelfPlaySummary,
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
pub(crate) struct PySelfPlaySession {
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
        py: Python<'_>,
        max_batch_size: usize,
    ) -> PyResult<Option<PyInferenceBatch>> {
        let batch = py
            .detach(|| {
                self.inner
                    .next_inference_batch(max_batch_size)
                    .map(|batch| batch.map(PreparedInferenceBatch::try_from))
            })
            .map_err(session_error)?;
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
        policy_logits: PyReadonlyArray3<'_, f32>,
        values: PyReadonlyArray1<'_, f32>,
    ) -> PyResult<()> {
        let evaluations = evaluations_from_arrays(policy_logits, values)?;
        py.detach(|| self.inner.submit_inference(batch_id, &evaluations))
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

#[allow(clippy::too_many_arguments)]
#[pyfunction(name = "selfplay_to_dataset")]
pub(crate) fn py_selfplay_to_dataset(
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
