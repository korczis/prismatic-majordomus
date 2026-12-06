//! The size of the terminal a page of `mesh top` is printed for: the process's own terminal,
//! or that of the nearest ancestor that has one (a chat's tool runs with its output in a
//! pipe, under a terminal it can still measure). The watching screen's terminal itself is
//! crossterm's, through ratatui (ADR 0245); this is only the measuring a transcript needs.

use std::time::Duration;

/// The columns and rows of the terminal behind `fd`.
pub fn fd_size(fd: libc::c_int) -> Option<(usize, usize)> {
    // SAFETY: TIOCGWINSZ writes a winsize into the struct this frame owns.
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    (ok && ws.ws_col > 0 && ws.ws_row > 0).then(|| (usize::from(ws.ws_col), usize::from(ws.ws_row)))
}

/// The size of the terminal this process writes to, or of the one the session that started
/// it runs in: stdout, stderr and stdin first, then the terminal of the nearest ancestor.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_terminal_has_no_size() {
        assert_eq!(fd_size(-1), None);
        assert!(!is_tty(-1));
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
