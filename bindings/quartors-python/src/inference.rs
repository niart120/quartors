//! Shared inference batch and evaluation array conversion.

use numpy::{Element, PyArray, ndarray::Dimension};

use crate::{error::*, prelude::*};

#[pyclass(
    name = "_InferenceBatch",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
pub(crate) struct PyInferenceBatch {
    id: u64,
    len: usize,
    observations: Py<PyArray4<f32>>,
    action_masks: Py<PyArray3<bool>>,
    model_slots: Py<PyArray1<u8>>,
}

#[pymethods]
impl PyInferenceBatch {
    fn __len__(&self) -> usize {
        self.len
    }
    #[getter]
    fn id(&self) -> u64 {
        self.id
    }
    #[getter]
    fn observations(&self, py: Python<'_>) -> Py<PyArray4<f32>> {
        self.observations.clone_ref(py)
    }
    #[getter]
    fn action_masks(&self, py: Python<'_>) -> Py<PyArray3<bool>> {
        self.action_masks.clone_ref(py)
    }
    #[getter]
    fn model_slots(&self, py: Python<'_>) -> Py<PyArray1<u8>> {
        self.model_slots.clone_ref(py)
    }
}

pub(crate) struct PreparedInferenceBatch {
    id: u64,
    len: usize,
    observations: Vec<f32>,
    action_masks: Vec<bool>,
    model_slots: Vec<u8>,
}

impl TryFrom<RustInferenceBatch> for PreparedInferenceBatch {
    type Error = String;

    fn try_from(batch: RustInferenceBatch) -> Result<Self, Self::Error> {
        let len = batch.len();
        let mut observations = Vec::with_capacity(len * OBSERVATION_SIZE);
        let mut action_masks = Vec::with_capacity(len * ACTION_SIZE);
        for state in batch.states() {
            let mut observation = [0.0; OBSERVATION_SIZE];
            state
                .observation_v2(&mut observation)
                .map_err(|error| error.to_string())?;
            observations.extend_from_slice(&observation);
            action_masks.extend_from_slice(&state.action_mask());
        }
        Ok(Self {
            id: batch.id(),
            len,
            observations,
            action_masks,
            model_slots: batch.model_slots().to_vec(),
        })
    }
}

impl PreparedInferenceBatch {
    pub(crate) fn into_python(self, py: Python<'_>) -> PyResult<PyInferenceBatch> {
        let observations =
            self.observations
                .into_pyarray(py)
                .reshape([self.len, OBSERVATION_PLANES, 4, 4])?;
        let action_masks = self.action_masks.into_pyarray(py).reshape([
            self.len,
            ACTION_AXIS_SIZE,
            ACTION_AXIS_SIZE,
        ])?;
        Ok(PyInferenceBatch {
            id: self.id,
            len: self.len,
            observations: into_readonly_owned(observations)?,
            action_masks: into_readonly_owned(action_masks)?,
            model_slots: into_readonly_owned(self.model_slots.into_pyarray(py))?,
        })
    }
}

fn into_readonly_owned<T, D>(array: Bound<'_, PyArray<T, D>>) -> PyResult<Py<PyArray<T, D>>>
where
    T: Element,
    D: Dimension,
{
    let readonly = array
        .try_into_readwrite()
        .map_err(|error| QuartorsError::new_err(error.to_string()))?
        .make_nonwriteable();
    Ok((*readonly).clone().unbind())
}

pub(crate) fn evaluations_from_arrays(
    policy_logits: PyReadonlyArray3<'_, f32>,
    values: PyReadonlyArray1<'_, f32>,
) -> PyResult<Vec<Evaluation>> {
    let policy = policy_logits.as_array();
    let values = values.as_array();
    let expected = policy.shape()[0];
    if policy.shape()[1..] != [ACTION_AXIS_SIZE, ACTION_AXIS_SIZE] {
        return Err(InvalidInferenceError::new_err(format!(
            "policy_logits shape must be ({expected}, {ACTION_AXIS_SIZE}, {ACTION_AXIS_SIZE}), got {:?}",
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
            for (target, &value) in policy_logits.iter_mut().zip(row.iter()) {
                *target = value;
            }
            Evaluation {
                policy_logits,
                value_for_actor,
            }
        })
        .collect())
}
