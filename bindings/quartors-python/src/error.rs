//! Python exception hierarchy shared by native binding modules.

use pyo3::{create_exception, exceptions::PyException, prelude::*};

create_exception!(quartors_python, QuartorsError, PyException);
create_exception!(quartors_python, IllegalActionError, QuartorsError);
create_exception!(quartors_python, TerminalStateError, QuartorsError);
create_exception!(quartors_python, InvalidConfigurationError, QuartorsError);
create_exception!(quartors_python, ProtocolError, QuartorsError);
create_exception!(quartors_python, InvalidInferenceError, QuartorsError);
create_exception!(quartors_python, DatasetError, QuartorsError);
create_exception!(quartors_python, VersionMismatchError, DatasetError);
create_exception!(quartors_python, CorruptDatasetError, DatasetError);

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("QuartorsError", module.py().get_type::<QuartorsError>())?;
    module.add(
        "IllegalActionError",
        module.py().get_type::<IllegalActionError>(),
    )?;
    module.add(
        "TerminalStateError",
        module.py().get_type::<TerminalStateError>(),
    )?;
    module.add(
        "InvalidConfigurationError",
        module.py().get_type::<InvalidConfigurationError>(),
    )?;
    module.add("ProtocolError", module.py().get_type::<ProtocolError>())?;
    module.add(
        "InvalidInferenceError",
        module.py().get_type::<InvalidInferenceError>(),
    )?;
    module.add("DatasetError", module.py().get_type::<DatasetError>())?;
    module.add(
        "VersionMismatchError",
        module.py().get_type::<VersionMismatchError>(),
    )?;
    module.add(
        "CorruptDatasetError",
        module.py().get_type::<CorruptDatasetError>(),
    )?;
    Ok(())
}
