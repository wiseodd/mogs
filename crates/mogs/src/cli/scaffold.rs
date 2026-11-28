//! `mogs init`.

use std::path::Path;

use mogs_cli::scaffold::{Created, InitError};
use pyo3::prelude::*;
use pyo3::types::PyString;

use super::interpreter::PyInterpreter;
use mogs_cli::style;

use super::{caps_for, fail, failed, print};

/// Create the assignment `folder` and say what to do next.
///
/// A refused folder, a `UsageError` (here a `ConfigError`) or an `OSError` fails the command
/// with exit code 1. Other Python exceptions propagate.
pub(super) fn init(py: Python<'_>, folder: &Path) -> PyResult<i64> {
    match mogs_cli::scaffold::init(folder, &PyInterpreter { py }) {
        Ok(created) => next_steps(py, &created).map(|()| 0),
        Err(InitError::Refused(refusal)) => {
            let message = refusal
                .folder()
                .into_pyobject(py)?
                .str()?
                .add(refusal.reason())?
                .cast_into::<PyString>()?;
            fail(py, "Init", message)
        }
        Err(InitError::Python(error)) => failed(py, "Init", error),
    }
}

/// Print the notebook and the commands to edit and build it.
///
/// The paths stay Python strings until printed, so bytes that are not UTF-8 show as in v0.7.
fn next_steps(py: Python<'_>, created: &Created) -> PyResult<()> {
    let color = caps_for(py, false)?.color;
    let notebook = created.notebook.as_path().into_pyobject(py)?.str()?;
    let quoted: Bound<'_, PyString> = py
        .import("shlex")?
        .call_method1("quote", (created.folder.as_os_str(),))?
        .cast_into()?;

    let verb = style::verb(style::VERB, "Created", color);
    let line = PyString::new(py, &format!("{verb} "))
        .add(notebook)?
        .cast_into()?;
    print(py, line, false, "\n")?;
    print(py, PyString::new(py, ""), false, "\n")?;
    print(
        py,
        PyString::new(py, &style::paint(style::HEADING, "Next steps", color)),
        false,
        "\n",
    )?;

    // Columns align on the longer command, `mogs build`, plus three spaces.
    let (on, off) = style::wrap(style::PATH, color);

    for (command, note) in [
        ("mogs edit", "write the questions, tests and solutions"),
        ("mogs build", "make the student zip and the autograder zip"),
    ] {
        let gap = " ".repeat("mogs build".len() + 3 - command.len());
        let line = PyString::new(py, &format!("  {on}{command} "))
            .add(&quoted)?
            .add(format!(
                "{off}{gap}{}",
                style::paint(style::HINT, note, color)
            ))?
            .cast_into()?;
        print(py, line, false, "\n")?;
    }

    Ok(())
}
