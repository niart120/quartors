//! Dataset, sample batch, and read-only NumPy bindings.

use crate::{error::*, prelude::*};

#[pyclass(
    name = "_SampleBatch",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
pub(crate) struct PySampleBatch {
    pub(crate) inner: RustSampleBatch,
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
        readonly_array(
            self.inner
                .samples()
                .iter()
                .map(|sample| sample.state().ply())
                .collect::<Vec<_>>()
                .into_pyarray(py),
        )
    }
    #[getter]
    fn game_ids<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u64>>> {
        readonly_array(
            self.inner
                .samples()
                .iter()
                .map(quartors_data::TrainingSample::game_id)
                .collect::<Vec<_>>()
                .into_pyarray(py),
        )
    }
    #[getter]
    fn model_versions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<u64>>> {
        readonly_array(
            self.inner
                .samples()
                .iter()
                .map(quartors_data::TrainingSample::model_version)
                .collect::<Vec<_>>()
                .into_pyarray(py),
        )
    }
}

pub(crate) fn readonly_array<'py, T: numpy::Element>(
    array: Bound<'py, PyArray1<T>>,
) -> PyResult<Bound<'py, PyArray1<T>>> {
    make_readonly(&array)?;
    Ok(array)
}

pub(crate) fn make_readonly(array: &Bound<'_, PyAny>) -> PyResult<()> {
    array.call_method1("setflags", (false,))?;
    Ok(())
}

#[pyclass(
    name = "_DatasetWriter",
    skip_from_py_object,
    module = "quartors._native"
)]
pub(crate) struct PyDatasetWriter {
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
pub(crate) struct PyDataset {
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

pub(crate) fn dataset_error(error: RustDatasetError) -> PyErr {
    match error {
        RustDatasetError::VersionMismatch(_) => VersionMismatchError::new_err(error.to_string()),
        RustDatasetError::Corrupt(_) => CorruptDatasetError::new_err(error.to_string()),
        _ => DatasetError::new_err(error.to_string()),
    }
}
