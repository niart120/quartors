//! Private PyO3 extension backing the public `quartors` Python package.

use pyo3::prelude::*;

/// Initialize the private `quartors._native` module.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}

