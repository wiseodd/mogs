//! `mogs build`, and `mogs autograde`, which needs Linux or macOS.
//!
//! Only glue: `build` runs `mogs-build` with the GIL released, with the notebook's analysis in
//! Python, and prints v0.7's text. Its errors are Python exceptions; a
//! `UsageError` or an `OSError` fails the command with exit code 1. A panic reaches the PyO3
//! boundary, which raises it as `PanicException`: the command fails with a traceback, as for
//! a bug. `autograde` catches its own (see `crate::grader::autograde`). On other platforms,
//! `platform` refuses it.

mod interpreter;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use mogs_cli::style::Caps;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

pub(crate) use self::platform::autograde;
use crate::cli::{caps_for, failed, print};
use crate::host::PyHost;
use crate::python::pathlib;

/// Run `mogs build folder`: build, then print the report; give the exit code.
///
/// A failed build removes `dist/student/` and `dist/autograder/`.
pub(crate) fn build(py: Python<'_>, folder: &Path) -> PyResult<i64> {
    let folder: PathBuf = pathlib(py, folder)?.extract()?;

    let caps = caps_for(py, false)?;

    match built(py, &folder, caps) {
        Ok(report) => {
            print(py, report.into_pyobject(py)?, false, "\n")?;
            Ok(0)
        }
        Err(error) => {
            if error.is_instance_of::<PyException>(py) {
                mogs_build::remove_output(&folder);
            }

            failed(py, "Build", error)
        }
    }
}

/// The report of a build of `folder` for a stdout that can show `caps`, with the GIL released.
/// An error the host kept comes first.
fn built(py: Python<'_>, folder: &Path, caps: Caps) -> PyResult<OsString> {
    let host = PyHost::default();
    let result = py.detach(|| {
        let built = mogs_build::build::build(&host, folder)?;
        mogs_build::report::report(&host, &built, caps)
    });

    host.finish(result, |error| error)
}

#[cfg(unix)]
mod platform {
    use std::path::PathBuf;

    use pyo3::prelude::*;
    use pyo3::types::{PyDict, PyString};

    use crate::cli::fail;
    use crate::python::pathlib;

    /// Grade the submission and write `results.json`, whatever happens, with logs on stderr.
    ///
    /// Exit code 0, since Gradescope treats any other as a crash and shows no results.
    /// A missing `source` folder fails with exit code 1 and one plain error: Gradescope
    /// always has it, so this only happens off Gradescope.
    pub(crate) fn autograde(py: Python<'_>, paths: [PathBuf; 4]) -> PyResult<i64> {
        let [source, submission, results, workdir] = paths;

        if !source.is_dir() {
            let shown = pathlib(py, &source)?.str()?;
            let message = format!("mogs autograde runs only on Gradescope: {shown} not found.");

            return fail(py, "Grading", PyString::new(py, &message));
        }

        let logging = py.import("logging")?;
        let kwargs = PyDict::new(py);
        kwargs.set_item("level", logging.getattr("INFO")?)?;
        kwargs.set_item("stream", py.import("sys")?.getattr("stderr")?)?;
        logging.call_method("basicConfig", (), Some(&kwargs))?;

        crate::grader::autograde::autograde(py, source, submission, results, workdir)?;

        Ok(0)
    }
}

#[cfg(not(unix))]
mod platform {
    use std::path::PathBuf;

    use pyo3::prelude::*;
    use pyo3::types::PyString;

    use crate::cli::fail;
    use crate::python::REFUSAL;

    pub(crate) fn autograde(py: Python<'_>, _paths: [PathBuf; 4]) -> PyResult<i64> {
        fail(py, "Grading", PyString::new(py, REFUSAL))
    }
}
