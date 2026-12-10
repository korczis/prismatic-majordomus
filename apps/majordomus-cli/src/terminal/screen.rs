//! Redrawing in place: a frame drawn on the alternate screen at the size the terminal has at
//! each redraw, until Ctrl-C (or a `TERM` or a `HUP`) asks it to stop, and the screen the
//! person had restored whatever ended it.
//!
//! The loop itself ([`watch`]) is given the clock's tick, the stop, the size and the frame,
//! so that it is held by tests without a terminal and without a signal. What a signal does is
//! [`Interrupts`]: its handler records the request and nothing else, which is all a handler
//! may do, and the loop reads it between ticks.
//!
//! ```
//! use std::time::Duration;
//! use majordomus_cli::terminal::{screen, Size};
//! let interrupts = screen::Interrupts::install();
//! let mut out = Vec::new();
//! // stopped at once: one frame, and the screen is left as it was found
//! let frames = screen::watch(&mut out, Duration::from_secs(30), Duration::from_millis(1),
//!     &|| true, &mut || Size { width: 80, height: 24 }, &mut |_| Ok("frame".into())).unwrap();
//! drop(interrupts);
//! assert_eq!(frames, 1);
//! assert!(String::from_utf8(out).unwrap().ends_with(screen::LEAVE));
//! ```

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::Size;

/// Switch to the alternate screen and hide the cursor.
pub const ENTER: &str = "\u{1b}[?1049h\u{1b}[?25l";
/// Show the cursor and switch back to the screen the person had.
pub const LEAVE: &str = "\u{1b}[?25h\u{1b}[?1049l";
/// Move to the top left corner and clear the screen: the start of every frame.
pub const HOME: &str = "\u{1b}[H\u{1b}[2J";

/// Whether a stop was asked for since [`Interrupts::install`].
static STOP: AtomicBool = AtomicBool::new(false);

/// The handlers of `SIGINT`, `SIGTERM` and `SIGHUP` for as long as a watch runs; the ones
/// they replaced are put back when it is dropped.
///
/// ```
/// let interrupts = majordomus_cli::terminal::screen::Interrupts::install();
/// assert!(!interrupts.requested());
/// drop(interrupts); // the previous handlers are back
/// ```
#[derive(Debug)]
pub struct Interrupts {
    previous: Vec<(libc::c_int, libc::sighandler_t)>,
}

impl Interrupts {
    /// Install the handlers. Each one only sets a flag the loop reads; dropping the value
    /// puts the previous handlers back.
    ///
    /// ```
    /// use majordomus_cli::terminal::screen::Interrupts;
    /// let interrupts = Interrupts::install();
    /// assert!(!interrupts.requested(), "nothing asked to stop yet");
    /// drop(interrupts);
    /// ```
    pub fn install() -> Interrupts {
        STOP.store(false, Ordering::SeqCst);
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        let previous = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP]
            .into_iter()
            // SAFETY: the handler only stores to a lock-free atomic, which is async-signal-safe
            .map(|signal| (signal, unsafe { libc::signal(signal, handler) }))
            .collect();
        Interrupts { previous }
    }

    /// Whether a stop was asked for since [`Interrupts::install`].
    ///
    /// ```
    /// let interrupts = majordomus_cli::terminal::screen::Interrupts::install();
    /// assert!(!interrupts.requested());
    /// ```
    pub fn requested(&self) -> bool {
        requested()
    }
}

impl Drop for Interrupts {
    fn drop(&mut self) {
        for (signal, previous) in &self.previous {
            // SAFETY: putting back the disposition `signal(2)` returned for this signal
            unsafe { libc::signal(*signal, *previous) };
        }
    }
}

fn requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Draw `frame` at `size()` on the alternate screen, then again every `every` — or as soon as
/// the size changes — until `stop()` holds; checked every `tick`. The screen is left however
/// the loop ends, a write that fails included. Answers how many frames were drawn.
///
/// A frame that cannot be drawn is not the end of the watch: what went wrong is drawn in its
/// place, and the next redraw tries again.
///
/// ```
/// use std::cell::Cell;
/// use std::time::Duration;
/// use majordomus_cli::terminal::{screen, Size};
/// let drawn = Cell::new(0);
/// let mut out = Vec::new();
/// let frames = screen::watch(
///     &mut out,
///     Duration::from_secs(3600),
///     Duration::from_millis(1),
///     &|| drawn.get() >= 1,
///     &mut || Size { width: 80, height: 24 },
///     &mut |s| { drawn.set(drawn.get() + 1); Ok(format!("{}x{}", s.width, s.height)) },
/// )
/// .unwrap();
/// assert_eq!(frames, 1);
/// let out = String::from_utf8(out).unwrap();
/// assert!(out.starts_with(screen::ENTER) && out.ends_with(screen::LEAVE));
/// assert!(out.contains("80x24"));
/// ```
pub fn watch<W: Write>(
    out: &mut W,
    every: Duration,
    tick: Duration,
    stop: &dyn Fn() -> bool,
    size: &mut dyn FnMut() -> Size,
    frame: &mut dyn FnMut(Size) -> Result<String, String>,
) -> std::io::Result<usize> {
    out.write_all(ENTER.as_bytes())?;
    let drawn = frames(out, every, tick, stop, size, frame);
    let left = out.write_all(LEAVE.as_bytes()).and_then(|()| out.flush());
    let drawn = drawn?;
    left.map(|()| drawn)
}

fn frames<W: Write>(
    out: &mut W,
    every: Duration,
    tick: Duration,
    stop: &dyn Fn() -> bool,
    size: &mut dyn FnMut() -> Size,
    frame: &mut dyn FnMut(Size) -> Result<String, String>,
) -> std::io::Result<usize> {
    let mut drawn = 0;
    loop {
        let at = size();
        let text = frame(at).unwrap_or_else(|e| format!("the frame could not be drawn: {e}"));
        out.write_all(HOME.as_bytes())?;
        out.write_all(text.as_bytes())?;
        out.flush()?;
        drawn += 1;
        let mut waited = Duration::ZERO;
        loop {
            if stop() {
                return Ok(drawn);
            }
            if waited >= every {
                break;
            }
            std::thread::sleep(tick);
            waited += tick;
            if size() != at {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_resize_redraws_at_once_and_a_failed_frame_is_drawn_as_what_went_wrong() {
        let calls = Cell::new(0usize);
        let drawn = Cell::new(0usize);
        let mut out = Vec::new();
        let frames = watch(
            &mut out,
            Duration::from_secs(3600),
            Duration::from_millis(1),
            &|| drawn.get() >= 3,
            &mut || {
                calls.set(calls.get() + 1);
                Size {
                    width: 80 + calls.get(),
                    height: 24,
                }
            },
            &mut |s| {
                drawn.set(drawn.get() + 1);
                if drawn.get() == 2 {
                    Err("no answer".into())
                } else {
                    Ok(format!("w{}", s.width))
                }
            },
        )
        .unwrap();
        assert_eq!(frames, 3, "every resize redrew before the hour was up");
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.matches(HOME).count(), 3);
        assert!(
            out.contains("the frame could not be drawn: no answer"),
            "{out}"
        );
        assert!(out.ends_with(LEAVE));
    }

    #[test]
    fn the_interval_redraws_an_unchanged_terminal() {
        let drawn = Cell::new(0usize);
        let mut out = Vec::new();
        let frames = watch(
            &mut out,
            Duration::from_millis(3),
            Duration::from_millis(1),
            &|| drawn.get() >= 2,
            &mut || Size {
                width: 80,
                height: 24,
            },
            &mut |_| {
                drawn.set(drawn.get() + 1);
                Ok(String::new())
            },
        )
        .unwrap();
        assert_eq!(frames, 2);
    }

    /// A writer that refuses after `left` bytes.
    struct Refusing {
        left: usize,
    }

    impl Write for Refusing {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if buf.len() > self.left {
                return Err(std::io::Error::other("refused"));
            }
            self.left -= buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_write_that_fails_ends_the_watch_with_its_error() {
        let size = || Size {
            width: 1,
            height: 1,
        };
        for left in [0, ENTER.len(), ENTER.len() + HOME.len() + 2] {
            let r = watch(
                &mut Refusing { left },
                Duration::ZERO,
                Duration::ZERO,
                &|| false,
                &mut { size },
                &mut |_| Ok("xy".into()),
            );
            assert!(r.is_err(), "refused after {left} bytes");
        }
    }

    /// The handler is called here directly: raising a real signal in a test process would
    /// race the lease's own handlers, which other tests raise.
    #[test]
    fn the_handler_records_a_stop_and_nothing_else() {
        STOP.store(false, Ordering::SeqCst);
        assert!(!requested());
        on_signal(libc::SIGINT);
        assert!(requested());
        STOP.store(false, Ordering::SeqCst);
    }
}
