//! Private PyO3 extension backing the public `quartors` Python package.

mod arena;
mod core;
mod data;
mod error;
mod inference;
mod prelude;
mod search;
mod selfplay;

use pyo3::{prelude::*, wrap_pyfunction};

use arena::{PyAgentSpec, PyArenaConfig, PyArenaResult, PyArenaSession, py_run_arena};
use core::{PyAction, PyState, encode_states, py_transform_action};
use data::{PyDataset, PyDatasetWriter, PySampleBatch};
use inference::PyInferenceBatch;
use search::{PySearchResult, search as py_search, validate_mcts_config, validate_rollout_config};
use selfplay::{
    PySelfPlayProgress, PySelfPlaySession, PySelfPlaySummary, py_selfplay_to_dataset,
    validate_selfplay_config,
};

/// Initialize the private `quartors._native` module.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    module.add("_BUILD_TARGET_ARCH", std::env::consts::ARCH)?;
    module.add("_BUILD_TARGET_OS", std::env::consts::OS)?;
    module.add_class::<PyAction>()?;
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
    module.add_function(wrap_pyfunction!(py_search, module)?)?;
    module.add_function(wrap_pyfunction!(py_selfplay_to_dataset, module)?)?;
    module.add_function(wrap_pyfunction!(py_run_arena, module)?)?;
    error::register(module)
}

#[cfg(test)]
mod tests {
    use pyo3::{prelude::*, types::PyDict, wrap_pyfunction};

    #[pyfunction]
    fn panic_for_test() {
        panic!("binding panic containment test");
    }

    #[test]
    fn pyo3_contains_rust_panics_at_the_python_boundary() {
        Python::initialize();
        Python::attach(|py| {
            let module = PyModule::new(py, "panic_boundary").expect("test module creation");
            module
                .add_function(wrap_pyfunction!(panic_for_test, &module).expect("test function"))
                .expect("add test function");
            let locals = PyDict::new(py);
            locals
                .set_item(
                    "panic_for_test",
                    module
                        .getattr("panic_for_test")
                        .expect("test function lookup"),
                )
                .expect("set test function");
            py.run(
                c"caught = False\ntry:\n    panic_for_test()\nexcept BaseException as error:\n    caught = type(error).__name__ == 'PanicException'",
                None,
                Some(&locals),
            )
            .expect("Python must catch the contained panic");

            let caught = locals
                .get_item("caught")
                .expect("caught lookup")
                .expect("caught value")
                .extract::<bool>()
                .expect("caught bool");
            assert!(caught);
        });
    }
}
