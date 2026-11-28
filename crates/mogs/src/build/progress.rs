//! The live progress of `mogs build` on a terminal: a spinner for the running step, then a
//! status line for each step that ends. A terminal that cannot show a spinner (`TERM` unset or
//! `dumb`) gets only the status lines, without color.
//!
//! Status lines go to the process's stderr directly, from the thread the build runs on, and
//! never touch Python. The spinner ticks on indicatif's own thread. The children of the build
//! have their output captured, but Python can print while it reads the notebook, so the build
//! hides the spinner around those calls (`Progress::suspend`). A panic clears the spinner before
//! its message prints.

use std::fmt;
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use indicatif::{ProgressBar, ProgressState, ProgressStyle};
use mogs_build::progress::{Progress, Step};
use mogs_cli::style::{self, ACTIVE, Caps, HINT};

/// The frames of the spinner in Unicode.
const BRAILLE: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// The frames of the spinner in ASCII.
const ASCII: [&str; 4] = ["|", "/", "-", "\\"];

/// How often the spinner moves.
const TICK: Duration = Duration::from_millis(80);

/// A panic hook.
type Hook = Box<dyn Fn(&PanicHookInfo<'_>) + Send + Sync + 'static>;

/// The running step and its spinner, if stderr shows one.
struct Running {
    step: Step,
    started: Instant,
    spinner: Option<ProgressBar>,
}

impl Running {
    /// Clear the spinner, if there is one.
    fn clear(&self) {
        if let Some(spinner) = &self.spinner {
            spinner.finish_and_clear();
        }
    }
}

/// Steps shown as a spinner, then as status lines on stderr.
pub(crate) struct Live {
    /// The label of `Step::Read`: the notebook, as the caller found it.
    notebook: String,
    /// Whether stderr takes color.
    color: bool,
    /// Whether stderr takes the braille frames.
    unicode: bool,
    /// Whether stderr shows a spinner. Without it, only the status lines print.
    spinner: bool,
    /// When the build started.
    started: Instant,
    /// The running step, shared with the panic hook.
    running: Arc<Mutex<Option<Running>>>,
    /// The panic hook from before, which `Drop` puts back. Only a spinner sets a hook.
    previous: Option<Arc<Hook>>,
}

impl Live {
    /// Progress for a build of `notebook`, which starts now, on a terminal stderr that can show
    /// `caps`.
    ///
    /// With a spinner, until it drops, a panic clears the spinner, then goes to the panic hook
    /// from before.
    pub(crate) fn new(notebook: String, caps: Caps) -> Self {
        let running = Arc::new(Mutex::new(None::<Running>));
        let mut live = Self {
            notebook,
            color: caps.color,
            unicode: caps.unicode,
            spinner: caps.spinner,
            started: Instant::now(),
            running: Arc::clone(&running),
            previous: None,
        };

        if !caps.spinner {
            return live;
        }

        let previous: Arc<Hook> = Arc::new(panic::take_hook());

        let shared = Arc::clone(&running);
        let chained = Arc::clone(&previous);
        panic::set_hook(Box::new(move |info| {
            // The panicking thread may hold the lock.
            if let Ok(mut running) = shared.try_lock()
                && let Some(running) = running.take()
            {
                running.clear();
            }

            chained(info);
        }));

        live.previous = Some(previous);

        live
    }

    /// Print `Finished in {seconds}s`, after the last step.
    pub(crate) fn finished(&self) {
        let seconds = self.started.elapsed().as_secs_f64();

        write_line(&style::status(
            "Finished",
            &format!("in {seconds:.1}s"),
            None,
            None,
            false,
            self.color,
        ));
    }

    fn label(&self, step: Step) -> &str {
        step.label().unwrap_or(&self.notebook)
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A spinner for `step`, which started at `started`, if stderr shows one.
    fn spinner(&self, step: Step, started: Instant) -> Option<ProgressBar> {
        if !self.spinner {
            return None;
        }

        let color = self.color;
        let verb = style::verb(ACTIVE, step.verb(), color);
        let frames: &[&str] = if self.unicode { &BRAILLE } else { &ASCII };
        let frames: Vec<String> = frames
            .iter()
            .map(|frame| style::paint(ACTIVE, frame, color))
            .chain([String::new()])
            .collect();
        let frames: Vec<&str> = frames.iter().map(String::as_str).collect();

        let seconds = move |_: &ProgressState, out: &mut dyn fmt::Write| {
            let shown = format!("{:.1}s", started.elapsed().as_secs_f64());
            let _ = out.write_str(&style::paint(HINT, &shown, color));
        };
        let look = ProgressStyle::with_template("{msg} {spinner} {seconds}")
            .expect("the template is valid")
            .tick_strings(&frames)
            .with_key("seconds", seconds);

        let spinner = ProgressBar::new_spinner();
        spinner.set_style(look);
        spinner.set_message(format!("{verb} {}", self.label(step)));
        spinner.enable_steady_tick(TICK);

        Some(spinner)
    }

    /// Clear the spinner of `step` and print its status line.
    fn end(&self, step: Step, note: Option<&str>, failed: bool) {
        let seconds = self.clear().map(|elapsed| elapsed.as_secs_f64());
        let line = style::status(
            step.verb(),
            self.label(step),
            note,
            seconds,
            failed,
            self.color,
        );

        write_line(&line);
    }

    /// Clear the spinner, if one runs; give how long its step ran.
    fn clear(&self) -> Option<Duration> {
        let running = self.running().take()?;
        running.clear();

        Some(running.started.elapsed())
    }
}

impl Progress for Live {
    fn start(&self, step: Step) {
        let started = Instant::now();
        let running = Running {
            step,
            started,
            spinner: self.spinner(step, started),
        };

        let previous = self.running().replace(running);

        if let Some(previous) = previous {
            previous.clear();
        }
    }

    fn finish(&self, step: Step, note: Option<String>) {
        self.end(step, note.as_deref(), false);
    }

    fn fail(&self, step: Step) {
        self.end(step, None, true);
    }

    /// Clear the spinner, run `work`, then draw a new spinner for the same step, with its time
    /// still counting.
    fn suspend(&self, work: &mut dyn FnMut()) {
        let hidden = self.running().take();

        if let Some(running) = &hidden {
            running.clear();
        }

        work();

        if let Some(Running { step, started, .. }) = hidden {
            let spinner = self.spinner(step, started);
            *self.running() = Some(Running {
                step,
                started,
                spinner,
            });
        }
    }
}

impl Drop for Live {
    /// Clear the spinner, so an error, a panic or Ctrl+C prints on a clean line, and put back
    /// the panic hook from before.
    ///
    /// During a panic the hook stays, since `panic::set_hook` panics then. With no spinner left
    /// to clear, it only passes panics on to the hook from before.
    fn drop(&mut self) {
        self.clear();

        if std::thread::panicking() {
            return;
        }

        let Some(previous) = self.previous.take() else {
            return;
        };

        // Dropping this hook drops its share of `previous`.
        drop(panic::take_hook());

        match Arc::try_unwrap(previous) {
            Ok(previous) => panic::set_hook(previous),
            Err(previous) => panic::set_hook(Box::new(move |info| previous(info))),
        }
    }
}

/// Write `line` to stderr. A failed write only loses the line, so it is not an error.
fn write_line(line: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}
