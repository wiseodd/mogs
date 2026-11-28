//! The colors and the status line shared by every `mogs` output.

use std::ffi::OsStr;

use anstyle::{AnsiColor, Style};

/// The verb of a status line.
pub const VERB: Style = Style::new()
    .bold()
    .fg_color(Some(anstyle::Color::Ansi(AnsiColor::Green)));
/// `error`.
pub const ERROR: Style = Style::new()
    .bold()
    .fg_color(Some(anstyle::Color::Ansi(AnsiColor::Red)));
/// `warning`.
pub const WARNING: Style = Style::new()
    .bold()
    .fg_color(Some(anstyle::Color::Ansi(AnsiColor::Yellow)));
/// Paths and commands.
pub const PATH: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Cyan)));
/// Hints and timings.
pub const HINT: Style = Style::new().dimmed();
/// Headings, and the header and total of a table.
pub const HEADING: Style = Style::new().bold();

/// The verb of the running step.
pub const ACTIVE: Style = PATH.bold();

/// The width the verb of a status line is right-aligned to.
const VERB_WIDTH: usize = 12;

/// What a stream can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// ANSI colors and styles.
    pub color: bool,
    /// A spinner, which redraws its line.
    pub spinner: bool,
    /// Text beyond ASCII, such as braille and box drawing.
    pub unicode: bool,
}

/// What a stream can show, from whether it is a terminal, `TERM`, `NO_COLOR` and whether it
/// takes UTF-8.
///
/// Color and a spinner need a terminal whose `TERM` is set, not empty and not `dumb`. On
/// Windows, where consoles leave `TERM` unset, only `dumb` turns them off. `NO_COLOR` set and
/// not empty turns off color, not the spinner. Text beyond ASCII needs UTF-8 and a `TERM` other
/// than `linux`: the font of the Linux console has no braille. `windows_terminal` is true outside
/// Windows and, on Windows, inside Windows Terminal: the fonts of the legacy console have no
/// braille either, so text beyond ASCII needs it too.
#[must_use]
pub fn caps(
    is_terminal: bool,
    term: Option<&OsStr>,
    no_color: Option<&OsStr>,
    utf8: bool,
    windows_terminal: bool,
) -> Caps {
    let term = term.filter(|term| !term.is_empty());
    let usable = match term {
        Some(term) => term != "dumb",
        None => cfg!(windows),
    };
    let spinner = is_terminal && usable;

    Caps {
        color: spinner && no_color.is_none_or(OsStr::is_empty),
        spinner,
        unicode: utf8 && windows_terminal && term.is_none_or(|term| term != "linux"),
    }
}

/// Whether the console takes ANSI escapes, after Windows is asked to turn them on. Other
/// platforms always take them.
#[must_use]
pub fn ansi() -> bool {
    #[cfg(windows)]
    {
        anstyle_query::windows::enable_ansi_colors() == Some(true)
    }

    #[cfg(not(windows))]
    {
        true
    }
}

/// The escapes that turn `style` on and off, or two empty strings when `color` is false.
#[must_use]
pub fn wrap(style: Style, color: bool) -> (String, String) {
    if color {
        (format!("{style}"), format!("{style:#}"))
    } else {
        (String::new(), String::new())
    }
}

/// `text` in `style`, or as it is when `color` is false.
#[must_use]
pub fn paint(style: Style, text: &str, color: bool) -> String {
    let (on, off) = wrap(style, color);

    format!("{on}{text}{off}")
}

/// `text` right-aligned to the verb of a status line, in `style`.
#[must_use]
pub fn verb(style: Style, text: &str, color: bool) -> String {
    paint(style, &format!("{text:>VERB_WIDTH$}"), color)
}

/// A status line: the verb right-aligned to 12 columns, the label, an optional `  note` and an
/// optional dim `  {seconds:.1}s`. The verb is red when `failed`, green otherwise.
#[must_use]
pub fn status(
    verb: &str,
    label: &str,
    note: Option<&str>,
    seconds: Option<f64>,
    failed: bool,
    color: bool,
) -> String {
    let style = if failed { ERROR } else { VERB };
    let mut line = format!("{} {label}", self::verb(style, verb, color));

    if let Some(note) = note {
        line.push_str("  ");
        line.push_str(note);
    }
    if let Some(seconds) = seconds {
        line.push_str("  ");
        line.push_str(&paint(HINT, &format!("{seconds:.1}s"), color));
    }

    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(is_terminal: bool, term: Option<&str>, no_color: Option<&str>, utf8: bool) -> Caps {
        caps(
            is_terminal,
            term.map(OsStr::new),
            no_color.map(OsStr::new),
            utf8,
            true,
        )
    }

    const ALL: Caps = Caps {
        color: true,
        spinner: true,
        unicode: true,
    };

    #[test]
    fn a_terminal_shows_everything() {
        assert_eq!(on(true, Some("xterm-256color"), None, true), ALL);
        assert_eq!(on(true, Some("xterm-256color"), Some(""), true), ALL);
    }

    #[test]
    fn a_dumb_terminal_shows_neither_color_nor_spinner() {
        let plain = Caps {
            color: false,
            spinner: false,
            unicode: true,
        };

        assert_eq!(on(true, Some("dumb"), None, true), plain);
    }

    #[cfg(not(windows))]
    #[test]
    fn a_terminal_without_term_shows_neither_color_nor_spinner() {
        let plain = Caps {
            color: false,
            spinner: false,
            unicode: true,
        };

        assert_eq!(on(true, None, None, true), plain);
        assert_eq!(on(true, Some(""), None, true), plain);
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_console_needs_no_term() {
        assert_eq!(on(true, None, None, true), ALL);
        assert_eq!(on(true, Some(""), None, true), ALL);
    }

    #[test]
    fn the_linux_console_shows_only_ascii() {
        let ascii = Caps {
            unicode: false,
            ..ALL
        };

        assert_eq!(on(true, Some("linux"), None, true), ascii);
    }

    #[test]
    fn windows_outside_windows_terminal_shows_only_ascii() {
        let ascii = Caps {
            unicode: false,
            ..ALL
        };

        assert_eq!(caps(true, Some("xterm".as_ref()), None, true, false), ascii);
    }

    #[test]
    fn windows_terminal_shows_unicode() {
        assert_eq!(caps(true, Some("xterm".as_ref()), None, true, true), ALL);
    }

    #[test]
    fn no_color_keeps_the_spinner() {
        let uncolored = Caps {
            color: false,
            ..ALL
        };

        assert_eq!(on(true, Some("xterm"), Some("1"), true), uncolored);
    }

    #[test]
    fn a_pipe_shows_neither_color_nor_spinner() {
        let piped = Caps {
            color: false,
            spinner: false,
            unicode: true,
        };

        assert_eq!(on(false, Some("xterm"), None, true), piped);
    }

    #[test]
    fn a_stream_that_is_not_utf8_shows_only_ascii() {
        let ascii = Caps {
            unicode: false,
            ..ALL
        };

        assert_eq!(on(true, Some("xterm"), None, false), ascii);
        assert!(!on(false, None, None, false).unicode);
    }

    #[test]
    fn verb_is_right_aligned() {
        assert_eq!(verb(VERB, "Opening", false), "     Opening");
        assert_eq!(
            verb(VERB, "Opening", true),
            paint(VERB, "     Opening", true)
        );
    }

    #[test]
    fn wrap_is_empty_without_color() {
        assert_eq!(wrap(PATH, false), (String::new(), String::new()));

        let (on, off) = wrap(PATH, true);
        assert_eq!(format!("{on}x{off}"), paint(PATH, "x", true));
    }

    #[test]
    fn paint_is_plain_without_color() {
        assert_eq!(paint(ERROR, "x", false), "x");
        assert!(paint(ERROR, "x", true).contains('\u{1b}'));
    }

    #[test]
    fn status_aligns_the_verb() {
        assert_eq!(
            status("Created", "hw/hw.py", None, None, false, false),
            "     Created hw/hw.py"
        );
        assert_eq!(
            status(
                "Testing",
                "solved notebook",
                Some("9 of 9 passed"),
                Some(2.14),
                false,
                false
            ),
            "     Testing solved notebook  9 of 9 passed  2.1s"
        );
    }

    #[test]
    fn failed_status_keeps_the_text() {
        assert_eq!(
            status("Failed", "x", None, None, true, false),
            "      Failed x"
        );
    }
}
