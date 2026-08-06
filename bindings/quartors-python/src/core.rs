//! Core action, game-state, and array conversion bindings.

use crate::{error::*, prelude::*};

pub(crate) type PyEncodedBatch<'py> = (Bound<'py, PyArray4<f32>>, Bound<'py, PyArray3<bool>>);

#[pyclass(
    name = "_Action",
    frozen,
    eq,
    hash,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(crate) struct PyAction {
    pub(crate) inner: Action,
}

impl From<Action> for PyAction {
    fn from(inner: Action) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyAction {
    #[staticmethod]
    fn give_only(piece: u8) -> PyResult<Self> {
        Ok(Action::give_only(extract_piece(piece)?).into())
    }

    #[staticmethod]
    fn place_only(position: u8) -> PyResult<Self> {
        Ok(Action::place_only(extract_position(position)?).into())
    }

    #[staticmethod]
    fn place_and_give(position: u8, give_piece: u8) -> PyResult<Self> {
        Ok(Action::place_and_give(extract_position(position)?, extract_piece(give_piece)?).into())
    }

    #[staticmethod]
    fn from_index(index: usize) -> PyResult<Self> {
        Action::from_index(index)
            .map(Into::into)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    #[getter]
    fn kind(&self) -> &'static str {
        match self.inner {
            Action::GiveOnly(_) => "give_only",
            Action::PlaceOnly(_) => "place_only",
            Action::PlaceAndGive { .. } => "place_and_give",
        }
    }

    #[getter]
    fn position(&self) -> Option<u8> {
        self.inner.position().map(Position::id)
    }

    #[getter]
    fn give_piece(&self) -> Option<u8> {
        self.inner.give_piece().map(Piece::id)
    }

    #[getter]
    fn index(&self) -> usize {
        self.inner.index()
    }
}

#[pyclass(
    name = "_State",
    frozen,
    eq,
    hash,
    skip_from_py_object,
    module = "quartors._native"
)]
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct PyState {
    pub(crate) inner: State,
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
        self.inner.selected_piece().map(Piece::id)
    }
    #[getter]
    fn remaining_mask(&self) -> u16 {
        self.inner.remaining_mask()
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
    fn legal_actions(&self) -> Vec<PyAction> {
        self.inner
            .legal_actions()
            .into_iter()
            .map(Into::into)
            .collect()
    }
    fn action_mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<bool>>> {
        self.inner
            .action_mask()
            .to_vec()
            .into_pyarray(py)
            .reshape([ACTION_AXIS_SIZE, ACTION_AXIS_SIZE])
    }
    fn apply(&self, action: PyRef<'_, PyAction>) -> PyResult<Self> {
        self.inner
            .apply(action.inner)
            .map(|inner| Self { inner })
            .map_err(illegal_action_error)
    }
    fn observation<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<f32>>> {
        let mut observation = [0.0; OBSERVATION_SIZE];
        self.inner
            .observation_v2(&mut observation)
            .map_err(|error| TerminalStateError::new_err(error.to_string()))?;
        observation
            .to_vec()
            .into_pyarray(py)
            .reshape([OBSERVATION_PLANES, 4, 4])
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

fn extract_piece(value: u8) -> PyResult<Piece> {
    Piece::try_from(value).map_err(|error| PyValueError::new_err(error.to_string()))
}

fn extract_position(value: u8) -> PyResult<Position> {
    Position::try_from(value).map_err(|error| PyValueError::new_err(error.to_string()))
}

fn illegal_action_error(error: IllegalAction) -> PyErr {
    IllegalActionError::new_err(error.to_string())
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
pub(crate) fn py_transform_action(action: PyRef<'_, PyAction>, symmetry: u8) -> PyResult<PyAction> {
    Ok(transform_action(action.inner, extract_symmetry(symmetry)?).into())
}

#[pyfunction]
pub(crate) fn encode_states<'py>(
    py: Python<'py>,
    states: Vec<PyRef<'_, PyState>>,
) -> PyResult<PyEncodedBatch<'py>> {
    let mut observations = Vec::with_capacity(states.len() * OBSERVATION_SIZE);
    let mut masks = Vec::with_capacity(states.len() * ACTION_SIZE);
    for state in &states {
        let mut observation = [0.0; OBSERVATION_SIZE];
        encode_observation_v2(&state.inner, &mut observation)
            .map_err(|error| TerminalStateError::new_err(error.to_string()))?;
        observations.extend_from_slice(&observation);
        masks.extend_from_slice(&state.inner.action_mask());
    }
    let count = states.len();
    let observations = observations
        .into_pyarray(py)
        .reshape([count, OBSERVATION_PLANES, 4, 4])?;
    let masks = masks
        .into_pyarray(py)
        .reshape([count, ACTION_AXIS_SIZE, ACTION_AXIS_SIZE])?;
    Ok((observations, masks))
}
