//! Private PyO3 extension backing the public `quartors` Python package.

use pyo3::{
    create_exception,
    exceptions::{PyException, PyValueError},
    prelude::*,
    types::{PyAny, PyBool},
};
use quartors_core::{Action, IllegalAction, Outcome, Player, State};

create_exception!(quartors_python, QuartorsError, PyException);
create_exception!(quartors_python, IllegalActionError, QuartorsError);
create_exception!(quartors_python, TerminalStateError, QuartorsError);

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

    fn apply(&self, action: &Bound<'_, PyAny>) -> PyResult<Self> {
        let action = extract_action(action)?;
        self.inner
            .apply(action)
            .map(|inner| Self { inner })
            .map_err(illegal_action_error)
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

/// Initialize the private `quartors._native` module.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    module.add_class::<PyState>()?;
    module.add("QuartorsError", module.py().get_type::<QuartorsError>())?;
    module.add(
        "IllegalActionError",
        module.py().get_type::<IllegalActionError>(),
    )?;
    module.add(
        "TerminalStateError",
        module.py().get_type::<TerminalStateError>(),
    )?;
    Ok(())
}
