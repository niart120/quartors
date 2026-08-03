//! Shared inference batch and evaluation array conversion.

use crate::{data::make_readonly, error::*, prelude::*};

#[pyclass(
    name = "_InferenceBatch",
    frozen,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone)]
pub(crate) struct PyInferenceBatch {
    pub(crate) inner: RustInferenceBatch,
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
        crate::data::readonly_array(self.inner.model_slots().to_vec().into_pyarray(py))
    }
}

pub(crate) fn evaluations_from_arrays(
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
