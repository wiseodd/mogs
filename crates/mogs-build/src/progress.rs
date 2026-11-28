//! The steps of a build, as it reports them while it runs.

/// One step of a build, in the order the build runs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Read and check the source notebook.
    Read,
    /// Sync the environment of the solved copy's header.
    Resolve,
    /// Run `marimo check` on the student and the solved copy.
    Check,
    /// Run every test on the solved copy.
    TestSolved,
    /// Run every test on the blank student copy.
    TestBlank,
    /// Write the zips.
    Pack,
}

impl Step {
    /// The verb of the step's status line.
    #[must_use]
    pub fn verb(self) -> &'static str {
        match self {
            Self::Read => "Reading",
            Self::Resolve => "Resolving",
            Self::Check => "Checking",
            Self::TestSolved | Self::TestBlank => "Testing",
            Self::Pack => "Packing",
        }
    }

    /// What the step works on, after the verb. `Read` has none: it is the notebook, which only
    /// the caller knows before the build reads it.
    #[must_use]
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Read => None,
            Self::Resolve => Some("notebook environment"),
            Self::Check => Some("notebooks with marimo"),
            Self::TestSolved => Some("solved notebook"),
            Self::TestBlank => Some("blank notebook"),
            Self::Pack => Some("student zip, autograder zip"),
        }
    }
}

/// What a build tells while it runs.
///
/// Each step starts, then finishes or fails. Nothing follows a failed step. The build calls it
/// from the thread it runs on, without Python.
pub trait Progress: Sync {
    /// `step` started.
    fn start(&self, step: Step);
    /// `step` finished, with a short `note` on its result.
    fn finish(&self, step: Step, note: Option<String>);
    /// `step` failed.
    fn fail(&self, step: Step);
    /// Run `work`, once, with the progress hidden, so that what it prints lands on lines of its
    /// own.
    fn suspend(&self, work: &mut dyn FnMut()) {
        work();
    }
}

/// Tells nothing.
pub struct Silent;

impl Progress for Silent {
    fn start(&self, _step: Step) {}

    fn finish(&self, _step: Step, _note: Option<String>) {}

    fn fail(&self, _step: Step) {}
}

/// Run `work` with `progress` hidden; give its result.
pub(crate) fn hidden<T>(progress: &dyn Progress, work: impl FnOnce() -> T) -> T {
    let mut work = Some(work);
    let mut done = None;

    progress.suspend(&mut || {
        if let Some(work) = work.take() {
            done = Some(work());
        }
    });

    done.expect("`suspend` runs its work")
}

/// Run `work` as `step`: start it, then finish it with the note `note` gives of the result, or
/// fail it.
///
/// # Errors
///
/// The error of `work`.
pub(crate) fn run<T, E>(
    progress: &dyn Progress,
    step: Step,
    work: impl FnOnce() -> Result<T, E>,
    note: impl FnOnce(&T) -> Option<String>,
) -> Result<T, E> {
    progress.start(step);

    match work() {
        Ok(done) => {
            progress.finish(step, note(&done));
            Ok(done)
        }
        Err(error) => {
            progress.fail(step);
            Err(error)
        }
    }
}
