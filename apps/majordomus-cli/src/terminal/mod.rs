//! The terminal a command draws in: how large it is, whether it takes colour, and a table
//! whose columns are allotted from the width it measured.
//!
//! One place answers these questions for every command that draws for a person. Before it,
//! the banner read `COLUMNS` and standard error, the plan tables padded to fixed widths, and a
//! milestone id longer than its column pushed every column after it out of line.
//!
//! # Where a size comes from
//!
//! Each dimension separately, the first that answers winning:
//!
//! 1. a flag the person typed (`--width`, `--height`): a request for a rendering, not a
//!    reading of the terminal;
//! 2. `COLUMNS` and `LINES`, when a shell exported them as positive numbers;
//! 3. the device: `TIOCGWINSZ` on standard output, else standard error, else the
//!    controlling terminal `/dev/tty`, so that a command whose output is piped still draws
//!    for the window it was typed in;
//! 4. [`FALLBACK`], the 80 by 24 of a VT100, said as such in [`Measured`].
//!
//! Nothing here fails: a device that does not answer is a source that did not answer.
//!
//! ```
//! use majordomus_cli::terminal::{resolve, table::{Column, Table}, Size, Source};
//! // a flag for the width, the device for the height
//! let m = resolve((Some(60), None), (None, None), Some((200, 50, Source::Stdout)));
//! assert_eq!(m.size, Size { width: 60, height: 50 });
//! // a table fitted to that width
//! let mut t = Table::new(vec![Column::new("ID"), Column::new("TITLE").flex()]);
//! t.push(vec!["I0001".into(), "a title as long as a sentence that does not fit".repeat(2)]);
//! assert!(t.lines(Some(m.size.width), "…").iter().all(|l| l.chars().count() <= 60));
//! ```

pub mod screen;
pub mod table;

use std::io::IsTerminal;

/// The size used when nothing else answers: a VT100's 80 columns by 24 rows.
pub const FALLBACK: Size = Size {
    width: 80,
    height: 24,
};

/// A terminal's size in character cells: columns across, rows down.
///
/// ```
/// use majordomus_cli::terminal::{Size, FALLBACK};
/// assert_eq!(FALLBACK, Size { width: 80, height: 24 });
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Columns.
    pub width: usize,
    /// Rows.
    pub height: usize,
}

/// Where one dimension of a [`Measured`] size came from. A height read from the terminal
/// leaves its last row to the prompt; one asked for by a flag is drawn whole.
///
/// ```
/// use majordomus_cli::terminal::{resolve, Source};
/// let m = resolve((None, None), (Some(100), None), None);
/// assert_eq!((m.width_from, m.height_from), (Source::Environment, Source::Fallback));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A flag on the command line.
    Flag,
    /// `COLUMNS` or `LINES`.
    Environment,
    /// `TIOCGWINSZ` on standard output.
    Stdout,
    /// `TIOCGWINSZ` on standard error.
    Stderr,
    /// `TIOCGWINSZ` on the controlling terminal, `/dev/tty`.
    Tty,
    /// Nothing answered: [`FALLBACK`].
    Fallback,
}

impl Source {
    /// The word a report prints for where a dimension came from.
    ///
    /// ```
    /// use majordomus_cli::terminal::Source;
    /// assert_eq!(Source::Tty.as_str(), "tty");
    /// assert_eq!(Source::Fallback.as_str(), "fallback");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Environment => "environment",
            Source::Stdout => "stdout",
            Source::Stderr => "stderr",
            Source::Tty => "tty",
            Source::Fallback => "fallback",
        }
    }

    /// Whether the dimension was read from the terminal itself (or the environment a shell
    /// set for it) rather than asked for or assumed.
    ///
    /// ```
    /// use majordomus_cli::terminal::Source;
    /// assert!(Source::Stdout.is_measured() && Source::Environment.is_measured());
    /// assert!(!Source::Flag.is_measured() && !Source::Fallback.is_measured());
    /// ```
    pub fn is_measured(self) -> bool {
        !matches!(self, Source::Flag | Source::Fallback)
    }
}

/// A size and where each of its dimensions came from, so that a caller can say whether it
/// drew for the terminal or for a size it was asked.
///
/// ```
/// use majordomus_cli::terminal::{resolve, Measured, Size, Source};
/// let m: Measured = resolve((Some(238), Some(59)), (Some(80), Some(24)), None);
/// assert_eq!(m.size, Size { width: 238, height: 59 });
/// assert!(!m.height_from.is_measured(), "a flag is drawn whole");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    /// The size.
    pub size: Size,
    /// Where the width came from.
    pub width_from: Source,
    /// Where the height came from.
    pub height_from: Source,
}

/// A positive dimension out of an environment variable's value; `None` for anything else.
///
/// ```
/// use majordomus_cli::terminal::dimension;
/// assert_eq!(dimension(Some(" 132 ")), Some(132));
/// assert_eq!(dimension(Some("0")), None);
/// assert_eq!(dimension(Some("wide")), None);
/// assert_eq!(dimension(None), None);
/// ```
pub fn dimension(raw: Option<&str>) -> Option<usize> {
    raw.and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
}

/// The size from what each source answered: the pure half of [`measure`].
///
/// `device` is the device's `(columns, rows, source)`; a zero in it is a dimension the
/// device did not report.
///
/// ```
/// use majordomus_cli::terminal::{resolve, Size, Source};
/// let m = resolve((Some(120), None), (None, Some(50)), Some((238, 59, Source::Stdout)));
/// assert_eq!(m.size, Size { width: 120, height: 50 });
/// assert_eq!((m.width_from, m.height_from), (Source::Flag, Source::Environment));
/// let m = resolve((None, None), (None, None), None);
/// assert_eq!((m.size.width, m.size.height, m.width_from), (80, 24, Source::Fallback));
/// ```
pub fn resolve(
    flag: (Option<usize>, Option<usize>),
    environment: (Option<usize>, Option<usize>),
    device: Option<(usize, usize, Source)>,
) -> Measured {
    let pick = |flag: Option<usize>, env: Option<usize>, dev: Option<usize>, fallback| {
        let device_source = device.map_or(Source::Fallback, |d| d.2);
        match (flag.filter(|n| *n > 0), env, dev.filter(|n| *n > 0)) {
            (Some(n), _, _) => (n, Source::Flag),
            (None, Some(n), _) => (n, Source::Environment),
            (None, None, Some(n)) => (n, device_source),
            (None, None, None) => (fallback, Source::Fallback),
        }
    };
    let (width, width_from) = pick(flag.0, environment.0, device.map(|d| d.0), FALLBACK.width);
    let (height, height_from) = pick(flag.1, environment.1, device.map(|d| d.1), FALLBACK.height);
    Measured {
        size: Size { width, height },
        width_from,
        height_from,
    }
}

/// The size this process draws at: the flags given, then `COLUMNS` and `LINES`, then the
/// device (standard output, standard error, `/dev/tty`), then [`FALLBACK`].
///
/// ```
/// use majordomus_cli::terminal::{measure, Source};
/// let m = measure(Some(238), Some(59));
/// assert_eq!((m.size.width, m.size.height), (238, 59));
/// assert_eq!((m.width_from, m.height_from), (Source::Flag, Source::Flag));
/// ```
pub fn measure(width: Option<usize>, height: Option<usize>) -> Measured {
    let columns = std::env::var("COLUMNS").ok();
    let lines = std::env::var("LINES").ok();
    resolve(
        (width, height),
        (dimension(columns.as_deref()), dimension(lines.as_deref())),
        device(&[libc::STDOUT_FILENO, libc::STDERR_FILENO], true),
    )
}

/// What the first of `fds` that is a terminal reports as `(columns, rows, source)`, then,
/// when `tty` is set, the controlling terminal. `None` when nothing reports a width.
///
/// ```
/// // a descriptor that is not open is no terminal, and nothing else is asked
/// assert_eq!(majordomus_cli::terminal::device(&[-1], false), None);
/// ```
pub fn device(fds: &[i32], tty: bool) -> Option<(usize, usize, Source)> {
    for fd in fds {
        if let Some((w, h)) = winsize(*fd) {
            let source = if *fd == libc::STDOUT_FILENO {
                Source::Stdout
            } else {
                Source::Stderr
            };
            return Some((w, h, source));
        }
    }
    if !tty {
        return None;
    }
    let file = std::fs::File::open("/dev/tty").ok()?;
    let fd = std::os::unix::io::AsRawFd::as_raw_fd(&file);
    winsize(fd).map(|(w, h)| (w, h, Source::Tty))
}

/// `TIOCGWINSZ` on one descriptor: `(columns, rows)` when it is a terminal that reports a
/// width.
fn winsize(fd: i32) -> Option<(usize, usize)> {
    // SAFETY: a zeroed winsize is a valid value of a plain C struct of integers
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ writes a winsize into the pointer given, which is owned here and
    // correctly sized; on a descriptor that is not a terminal it returns -1 and writes nothing
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) } == 0;
    (ok && size.ws_col > 0).then_some((usize::from(size.ws_col), usize::from(size.ws_row)))
}

/// Whether escape sequences may be written to standard output: it is a terminal and
/// `NO_COLOR` is unset (set to anything, the empty string included, it turns colour off).
///
/// ```
/// // a doctest's standard output is captured, never a terminal
/// assert!(!majordomus_cli::terminal::colour_on_stdout());
/// ```
pub fn colour_on_stdout() -> bool {
    colour(
        std::io::stdout().is_terminal(),
        std::env::var_os("NO_COLOR").is_some(),
    )
}

/// The pure half of [`colour_on_stdout`]: colour needs a terminal, and `NO_COLOR` refuses it
/// even there.
///
/// ```
/// use majordomus_cli::terminal::colour;
/// assert!(colour(true, false));
/// assert!(!colour(true, true), "NO_COLOR wins");
/// assert!(!colour(false, false), "a pipe gets no escape sequence");
/// ```
pub fn colour(is_terminal: bool, no_colour: bool) -> bool {
    is_terminal && !no_colour
}

/// The width a table written to standard output is fitted to: the measured width when
/// standard output is a terminal, and none at all in a pipe, where a reader (or `awk`) wants
/// every value whole.
///
/// ```
/// // captured output is a pipe: every value whole
/// assert_eq!(majordomus_cli::terminal::table_budget(), None);
/// ```
pub fn table_budget() -> Option<usize> {
    std::io::stdout()
        .is_terminal()
        .then(|| measure(None, None).size.width)
}

/// Does the locale say this terminal can render characters outside ASCII?
///
/// No locale at all is taken as yes: a terminal that says nothing is assumed modern, and
/// being wrong costs a few mojibake characters where the other way costs every reader a
/// legible box.
///
/// ```
/// use majordomus_cli::terminal::{unicode_locale, unicode_of};
/// // the same answer as the pure half over the variable that is set first
/// let set = ["LC_ALL", "LC_CTYPE", "LANG"]
///     .iter()
///     .filter_map(|k| std::env::var(k).ok())
///     .find(|v| !v.is_empty());
/// assert_eq!(unicode_locale(), unicode_of(set.as_deref()));
/// ```
pub fn unicode_locale() -> bool {
    unicode_of(
        ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.is_empty())
            .as_deref(),
    )
}

/// The pure half of [`unicode_locale`]: a locale naming UTF-8 in any spelling, or no locale
/// at all, may be drawn outside ASCII.
///
/// ```
/// use majordomus_cli::terminal::unicode_of;
/// assert!(unicode_of(Some("en_US.UTF-8")) && unicode_of(Some("C.utf8")));
/// assert!(!unicode_of(Some("C")));
/// assert!(unicode_of(None));
/// ```
pub fn unicode_of(locale: Option<&str>) -> bool {
    locale.is_none_or(|v| {
        let v = v.to_ascii_uppercase();
        v.contains("UTF-8") || v.contains("UTF8")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_dimension_takes_the_first_source_that_answers() {
        let dev = Some((200, 50, Source::Stderr));
        let m = resolve((None, None), (None, None), dev);
        assert_eq!(
            m.size,
            Size {
                width: 200,
                height: 50
            }
        );
        assert_eq!(
            (m.width_from, m.height_from),
            (Source::Stderr, Source::Stderr)
        );
        let m = resolve((None, Some(10)), (Some(90), Some(30)), dev);
        assert_eq!(
            m.size,
            Size {
                width: 90,
                height: 10
            }
        );
        assert_eq!(
            (m.width_from, m.height_from),
            (Source::Environment, Source::Flag)
        );
        // a device that reports a width and no height lends only the width
        let m = resolve((None, None), (None, None), Some((132, 0, Source::Tty)));
        assert_eq!(
            m.size,
            Size {
                width: 132,
                height: 24
            }
        );
        assert_eq!(
            (m.width_from, m.height_from),
            (Source::Tty, Source::Fallback)
        );
        // a zero flag is no flag
        let m = resolve((Some(0), None), (None, None), None);
        assert_eq!(m.width_from, Source::Fallback);
    }

    #[test]
    fn a_descriptor_that_is_not_a_terminal_reports_nothing() {
        let file = tempfile::tempfile().unwrap();
        let fd = std::os::unix::io::AsRawFd::as_raw_fd(&file);
        assert_eq!(winsize(fd), None);
        assert_eq!(device(&[fd], false), None);
        assert_eq!(winsize(-1), None, "an invalid descriptor is not a terminal");
    }

    #[test]
    fn a_measure_always_answers_a_positive_size() {
        // under a test harness standard output is captured; whatever answers, the size is
        // positive and the flags win
        let m = measure(Some(238), Some(59));
        assert_eq!(
            m.size,
            Size {
                width: 238,
                height: 59
            }
        );
        assert_eq!((m.width_from, m.height_from), (Source::Flag, Source::Flag));
        let m = measure(None, None);
        assert!(m.size.width > 0 && m.size.height > 0);
        let _ = device(&[libc::STDOUT_FILENO], true);
        let _ = (colour_on_stdout(), table_budget(), unicode_locale());
    }
}
