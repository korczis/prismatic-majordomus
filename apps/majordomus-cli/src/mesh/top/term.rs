//! The terminal of `mesh top`: its size, the alternate screen with the cursor hidden, keys
//! read one at a time without echo (libc termios), and the signals that end, suspend or
//! resize it.
//!
//! The terminal is given back as it was found on every way out: [`Screen`] restores the
//! saved termios and leaves the alternate screen when it is dropped, which a return, an
//! error and a panic all do; SIGINT, SIGTERM and SIGHUP only set a flag the loop reads, so
//! the loop returns and the drop runs; SIGTSTP (Ctrl-Z) gives the shell its screen back
//! before the process stops, and the screen is taken again when it continues.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static STOP: AtomicBool = AtomicBool::new(false);
static SUSPEND: AtomicBool = AtomicBool::new(false);
static RESIZED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

extern "C" fn on_suspend(_: libc::c_int) {
    SUSPEND.store(true, Ordering::SeqCst);
}

extern "C" fn on_resize(_: libc::c_int) {
    RESIZED.store(true, Ordering::SeqCst);
}

fn handle(signal: libc::c_int, handler: extern "C" fn(libc::c_int)) {
    // SAFETY: each handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(signal, handler as libc::sighandler_t);
    }
}

/// Catch the signals the watching page answers: SIGINT, SIGTERM and SIGHUP end it, SIGTSTP
/// suspends it, SIGWINCH redraws it.
pub fn catch_signals() {
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        handle(s, on_stop);
    }
    handle(libc::SIGTSTP, on_suspend);
    handle(libc::SIGWINCH, on_resize);
}

/// Whether a signal asked the page to end.
pub fn stopping() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Whether the terminal changed size since this was last asked.
pub fn resized() -> bool {
    RESIZED.swap(false, Ordering::SeqCst)
}

/// Whether Ctrl-Z asked the page to suspend, since this was last asked.
pub fn suspending() -> bool {
    SUSPEND.swap(false, Ordering::SeqCst)
}

/// Stop this process as Ctrl-Z would have, and return when it is continued.
pub fn stop_here() {
    // SAFETY: the default disposition is restored, the process stops itself, and the handler
    // is put back once SIGCONT has let raise return.
    unsafe {
        libc::signal(libc::SIGTSTP, libc::SIG_DFL);
        libc::raise(libc::SIGTSTP);
    }
    handle(libc::SIGTSTP, on_suspend);
}

/// The columns and rows of the terminal behind `fd`.
pub fn fd_size(fd: libc::c_int) -> Option<(usize, usize)> {
    // SAFETY: TIOCGWINSZ writes a winsize into the struct this frame owns.
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    (ok && ws.ws_col > 0 && ws.ws_row > 0).then(|| (usize::from(ws.ws_col), usize::from(ws.ws_row)))
}

/// The size of the terminal this process writes to, or of the one the session that started
/// it runs in: stdout, stderr and stdin first, then the terminal of the nearest ancestor that
/// has one (a chat's tool runs with its output in a pipe, under a terminal it can still
/// measure).
pub fn size() -> Option<(usize, usize)> {
    [libc::STDOUT_FILENO, libc::STDERR_FILENO, libc::STDIN_FILENO]
        .into_iter()
        .find_map(fd_size)
        .or_else(ancestor_size)
}

/// The size of the nearest ancestor's terminal, read through `ps`.
fn ancestor_size() -> Option<(usize, usize)> {
    ancestor_size_with(std::process::id(), &ps_line, &tty_size)
}

/// `ps -o ppid=,tty= -p PID`: the parent and the terminal of one process.
fn ps_line(pid: u32) -> Option<String> {
    let mut cmd = std::process::Command::new("ps");
    cmd.args(["-o", "ppid=,tty=", "-p", &pid.to_string()]);
    let out =
        crate::process::run_bounded(&mut cmd, Duration::from_secs(5), Duration::from_millis(10));
    out.ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The size of the terminal `/dev/<tty>`.
fn tty_size(tty: &str) -> Option<(usize, usize)> {
    use std::os::fd::AsRawFd;
    let dev = std::fs::File::open(format!("/dev/{tty}")).ok()?;
    fd_size(dev.as_raw_fd())
}

/// Walk from `pid` up its ancestors to the first with a terminal (macOS says `??` and Linux
/// `?` for none) and measure it.
fn ancestor_size_with(
    mut pid: u32,
    ps: &dyn Fn(u32) -> Option<String>,
    tty: &dyn Fn(&str) -> Option<(usize, usize)>,
) -> Option<(usize, usize)> {
    while pid > 1 {
        let line = ps(pid)?;
        let mut f = line.split_whitespace();
        let (ppid, name) = (f.next()?, f.next()?);
        if !name.trim_matches(['?', '-']).is_empty() {
            return tty(name);
        }
        pid = ppid.parse().ok()?;
    }
    None
}

/// Whether `fd` is a terminal.
pub fn is_tty(fd: libc::c_int) -> bool {
    // SAFETY: isatty only reads the descriptor's state.
    unsafe { libc::isatty(fd) == 1 }
}

/// Wait up to `timeout` for input on `fd` and read what is there.
pub fn read_key(fd: libc::c_int, timeout: Duration) -> Option<Vec<u8>> {
    let mut p = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = libc::c_int::try_from(timeout.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: poll reads and writes the one pollfd this frame owns.
    if unsafe { libc::poll(&mut p, 1, ms) } <= 0 || p.revents & libc::POLLIN == 0 {
        return None;
    }
    let mut buf = [0u8; 16];
    // SAFETY: read writes at most the buffer's length into the buffer this frame owns.
    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    (n > 0).then(|| buf[..n as usize].to_vec())
}

/// The full screen: the alternate screen, the cursor hidden and, when `fd` is a terminal,
/// keys read one at a time without echo. Dropping it gives everything back.
pub struct Screen<W: Write> {
    out: W,
    fd: libc::c_int,
    saved: Option<libc::termios>,
    on: bool,
}

impl<W: Write> Screen<W> {
    /// Take the screen of `out`, reading keys from `fd`.
    pub fn take(out: W, fd: libc::c_int) -> Screen<W> {
        let saved = is_tty(fd).then(|| {
            // SAFETY: tcgetattr writes the termios this frame owns.
            let mut t: libc::termios = unsafe { std::mem::zeroed() };
            unsafe { libc::tcgetattr(fd, &mut t) };
            t
        });
        let mut s = Screen {
            out,
            fd,
            saved,
            on: false,
        };
        s.enter();
        s
    }

    /// Enter: no echo, no line buffering, the alternate screen, no cursor.
    pub fn enter(&mut self) {
        if let Some(saved) = self.saved {
            let mut raw = saved;
            raw.c_lflag &= !(libc::ICANON | libc::ECHO);
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            // SAFETY: tcsetattr reads the termios this frame owns.
            unsafe { libc::tcsetattr(self.fd, libc::TCSADRAIN, &raw) };
        }
        let _ = self.out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J");
        let _ = self.out.flush();
        self.on = true;
    }

    /// Leave: the terminal as it was found.
    pub fn leave(&mut self) {
        if !self.on {
            return;
        }
        if let Some(saved) = &self.saved {
            // SAFETY: tcsetattr reads the saved termios.
            unsafe { libc::tcsetattr(self.fd, libc::TCSADRAIN, saved) };
        }
        let _ = self.out.write_all(b"\x1b[?25h\x1b[?1049l");
        let _ = self.out.flush();
        self.on = false;
    }

    /// Draw `lines` from the top left, each cleared to its end, and clear what is below.
    pub fn draw(&mut self, lines: &[String]) {
        let mut frame = String::from("\x1b[H");
        let body: Vec<String> = lines.iter().map(|l| format!(" {l}\x1b[K")).collect();
        frame.push_str(&body.join("\n"));
        frame.push_str("\x1b[J");
        let _ = self.out.write_all(frame.as_bytes());
        let _ = self.out.flush();
    }

    /// Whether keys can be read.
    pub fn keys(&self) -> bool {
        self.saved.is_some()
    }
}

impl<W: Write> Drop for Screen<W> {
    fn drop(&mut self) {
        self.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_taken_and_given_back_once() {
        let mut out = Vec::new();
        {
            let mut s = Screen::take(&mut out, -1);
            assert!(!s.keys(), "no terminal: no keys");
            s.draw(&["a".into(), "b".into()]);
            s.leave();
            s.leave();
        }
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "\x1b[?1049h\x1b[?25l\x1b[2J\x1b[H a\x1b[K\n b\x1b[K\x1b[J\x1b[?25h\x1b[?1049l"
        );
    }

    #[test]
    fn no_terminal_has_no_size_and_no_key() {
        assert_eq!(fd_size(-1), None);
        assert!(!is_tty(-1));
        assert_eq!(read_key(-1, Duration::from_millis(1)), None);
        let (r, w) = {
            let mut fds = [0; 2];
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            (fds[0], fds[1])
        };
        assert_eq!(unsafe { libc::write(w, b"q".as_ptr().cast(), 1) }, 1);
        assert_eq!(read_key(r, Duration::from_millis(100)), Some(b"q".to_vec()));
        unsafe {
            libc::close(r);
            libc::close(w);
        }
        assert!(!resized());
        assert!(!suspending());
    }

    #[test]
    fn the_nearest_ancestor_with_a_terminal_is_measured() {
        let ps = |pid: u32| -> Option<String> {
            match pid {
                10 => Some(" 9 ?\n".into()),
                9 => Some(" 8 ??\n".into()),
                8 => Some(" 1 pts/3\n".into()),
                7 => Some("".into()),
                6 => Some(" 5\n".into()),
                5 => Some(" x ?\n".into()),
                4 => Some(" 1 -\n".into()),
                _ => None,
            }
        };
        let tty = |name: &str| (name == "pts/3").then_some((120, 40));
        assert_eq!(ancestor_size_with(10, &ps, &tty), Some((120, 40)));
        assert_eq!(ancestor_size_with(7, &ps, &tty), None, "no answer from ps");
        assert_eq!(ancestor_size_with(6, &ps, &tty), None, "no terminal column");
        assert_eq!(
            ancestor_size_with(5, &ps, &tty),
            None,
            "an unreadable parent"
        );
        assert_eq!(
            ancestor_size_with(4, &ps, &tty),
            None,
            "init has no terminal"
        );
        assert_eq!(ancestor_size_with(3, &ps, &tty), None, "a process gone");
        assert_eq!(ancestor_size_with(1, &ps, &tty), None);
        assert!(ps_line(std::process::id()).is_some());
        assert_eq!(tty_size("no-such-terminal"), None);
        assert_eq!(tty_size("null"), None, "a device that is no terminal");
    }
}
