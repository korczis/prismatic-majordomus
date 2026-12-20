//! The saver as a person and a screensaver daemon run it: the real executable on a terminal of
//! its own, driven by keys, and on a window of an X server of its own (docs/SAVER.md).

mod common;

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use common::Fixture;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt, CreateWindowAux, ImageFormat, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

/// How long anything here may take: an instrumented build on a loaded runner is slow, and a
/// wait ends as soon as what it waits for is there.
const PATIENCE: Duration = Duration::from_secs(180);

fn saver(f: &Fixture, args: &[&str]) -> Command {
    let mut command = common::majordomus();
    command
        .arg("saver")
        .arg("--repo")
        .arg(f.root())
        .args(args)
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .env_remove("NO_COLOR")
        .env_remove("XSCREENSAVER_WINDOW")
        .env("COLORTERM", "truecolor");
    command
}

/// Run to the end with no terminal: the exit code, standard output and standard error.
fn piped(command: &mut Command) -> (i32, String, String) {
    let out = command.stdin(Stdio::null()).output().expect("it runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A program that ends with the test, however the test ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn exit(Running(child): &mut Running) -> ExitStatus {
    let until = Instant::now() + PATIENCE;
    loop {
        if let Some(status) = child.try_wait().expect("a child to wait for") {
            return status;
        }
        if Instant::now() > until {
            panic!("it did not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A terminal with a program on it: what the program wrote, read as the cells it shows.
struct Terminal {
    child: Running,
    master: File,
    pending: Vec<u8>,
    written: Vec<u8>,
    cells: Vec<Vec<char>>,
    at: (usize, usize),
}

impl Terminal {
    fn run(mut command: Command, columns: u16, rows: u16) -> Self {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let (mut master, mut slave) = (-1, -1);
        // SAFETY: openpty fills the two descriptors owned here and reads the size given; the
        // name and the termios are allowed to be null.
        let opened = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &size,
            )
        };
        assert_eq!(opened, 0, "{}", std::io::Error::last_os_error());
        // neither end is the program's to inherit: one that held its own terminal open would
        // never see it go
        for end in [master, slave] {
            // SAFETY: F_SETFD sets a flag of a descriptor opened just above.
            let set = unsafe { libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC) };
            assert_eq!(set, 0);
        }
        // SAFETY: both descriptors were just opened and belong to nothing else.
        let (master, slave) = unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) };
        let child = command
            .stdin(slave.try_clone().expect("a second handle"))
            .stdout(slave)
            .stderr(Stdio::null())
            .spawn()
            .map(Running)
            .expect("the saver starts");
        Terminal {
            child,
            master,
            pending: Vec::new(),
            written: Vec::new(),
            cells: vec![vec![' '; 400]; 200],
            at: (0, 0),
        }
    }

    fn press(&mut self, keys: &[u8]) {
        self.master.write_all(keys).expect("a key is taken");
    }

    fn resize(&self, columns: u16, rows: u16) {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: TIOCSWINSZ reads the winsize owned here, which outlives the call.
        let set = unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &size) };
        assert_eq!(set, 0);
    }

    /// Take in what the program wrote within a moment; false once it has closed the terminal.
    fn read(&mut self) -> bool {
        let mut ready = libc::pollfd {
            fd: self.master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll reads one pollfd owned here, for at most 50 ms.
        if unsafe { libc::poll(&mut ready, 1, 50) } <= 0 {
            return true;
        }
        let mut buffer = [0u8; 64 * 1024];
        match self.master.read(&mut buffer) {
            Ok(n) if n > 0 => {
                self.written.extend_from_slice(&buffer[..n]);
                self.pending.extend_from_slice(&buffer[..n]);
                self.show();
                true
            }
            // the last holder of the other end is gone
            _ => false,
        }
    }

    /// Put what is pending on the cells, leaving a sequence or a glyph that is not whole yet.
    fn show(&mut self) {
        let bytes = std::mem::take(&mut self.pending);
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == 0x1b {
                let Some(end) = bytes[i..]
                    .iter()
                    .skip(2)
                    .position(|b| b.is_ascii_alphabetic())
                else {
                    break;
                };
                let end = i + 2 + end;
                let body = String::from_utf8_lossy(&bytes[i + 2..end]).into_owned();
                match (bytes[end], body.split_once(';')) {
                    (b'H', Some((y, x))) => {
                        let place = |n: &str| n.parse::<usize>().map_or(0, |n| n - 1);
                        self.at = (place(y), place(x));
                    }
                    (b'J', _) => self.cells.iter_mut().for_each(|row| row.fill(' ')),
                    _ => {}
                }
                i = end + 1;
                continue;
            }
            if let b'\r' | b'\n' = bytes[i] {
                let down = usize::from(bytes[i] == b'\n');
                self.at = (self.at.0 + down, 0);
                i += 1;
                continue;
            }
            let long = match bytes[i] {
                b if b < 0x80 => 1,
                b if b < 0xe0 => 2,
                b if b < 0xf0 => 3,
                _ => 4,
            };
            let Some(glyph) = bytes.get(i..i + long) else {
                break;
            };
            let glyph = std::str::from_utf8(glyph)
                .ok()
                .and_then(|g| g.chars().next());
            self.cells[self.at.0][self.at.1] = glyph.unwrap_or('?');
            self.at.1 += 1;
            i += long;
        }
        self.pending = bytes[i..].to_vec();
    }

    fn row(&self, y: usize) -> String {
        self.cells[y]
            .iter()
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    fn until(&mut self, what: &str, seen: impl Fn(&Terminal) -> bool) {
        let until = Instant::now() + PATIENCE;
        while !seen(self) {
            let open = self.read();
            assert!(
                open && Instant::now() < until,
                "{what}; row 0: {}",
                self.row(0)
            );
        }
    }

    /// Everything to the end, and how it ended.
    fn end(mut self) -> (ExitStatus, String) {
        while self.read() {
            if self.child.0.try_wait().expect("a child").is_some() {
                while self.read() && !self.pending.is_empty() {}
                break;
            }
        }
        let status = exit(&mut self.child);
        (status, String::from_utf8_lossy(&self.written).into_owned())
    }
}

/// Every key does what the footer says, a resized terminal is drawn again at its size, and the
/// terminal is given back as it was found.
#[test]
fn the_keys_drive_the_saver_on_a_terminal() {
    let f = Fixture::new();
    let args = [
        "--cycle",
        "0",
        "--seed",
        "1",
        "--fps",
        "30",
        "--interval",
        "5",
    ];
    let mut t = Terminal::run(saver(&f, &args), 120, 40);
    t.until("the first scene", |t| t.row(0).contains("[1/"));
    t.until("the footer", |t| t.row(39).contains("q quit"));
    t.until("the sources are read", |t| {
        !t.row(0).contains("mood unknown") || t.row(39).contains("dashboard.overview")
    });
    t.press(b"n");
    t.until("the next scene", |t| t.row(0).contains("[2/"));
    t.press(b"p");
    t.until("the scene before", |t| t.row(0).contains("[1/"));
    t.press(b"3");
    t.until("the third scene", |t| t.row(0).contains("[3/"));
    // an arrow whose bytes arrive apart is an arrow, not the quit key
    t.press(b"\x1b");
    t.press(b"[D");
    t.until("the arrow", |t| t.row(0).contains("[2/"));
    t.press(b"h");
    t.until("the panel", |t| {
        (0..40).any(|y| t.row(y).contains(" sources "))
    });
    // a key that means nothing does nothing, and the one that arrives with it is not lost
    t.press(b"z ");
    t.until("the pause", |t| t.row(0).contains("PAUSED"));
    t.resize(100, 30);
    t.until("the new size", |t| t.row(29).contains("q quit"));
    t.press(b"q");
    let (status, written) = t.end();
    assert_eq!(status.code(), Some(0));
    assert!(
        written.contains("\x1b[38;2;"),
        "24-bit colour where it is said"
    );
    assert!(written.contains("\x1b[?1049h"), "a screen of its own");
    assert!(written.ends_with("\x1b[?25h\x1b[?1049l"), "given back");
}

/// A terminal that goes away takes the saver with it: nothing is left running for nobody.
#[test]
fn a_terminal_that_goes_away_ends_the_saver() {
    let f = Fixture::new();
    let mut t = Terminal::run(saver(&f, &["--no-bus", "--fps", "30"]), 100, 30);
    t.until("a frame", |t| t.row(0).contains("[1/"));
    let Terminal {
        mut child, master, ..
    } = t;
    drop(master);
    assert_eq!(exit(&mut child).code(), Some(0));
}

/// As a screensaver any key ends it, and no colour is written where none is wanted.
#[test]
fn any_key_ends_the_screensaver_and_no_colour_is_none() {
    let f = Fixture::new();
    let mut command = saver(&f, &["--screensaver", "--no-bus", "--scene", "rain"]);
    command.env("NO_COLOR", "1");
    let mut t = Terminal::run(command, 100, 30);
    t.until("a frame", |t| t.row(0).contains("rain"));
    t.press(b"x");
    let (status, written) = t.end();
    assert_eq!(status.code(), Some(0));
    assert!(!written.contains("\x1b[38;"), "no colour was asked for");
}

/// A derivation that fails while it runs says so on the screen instead of ending it.
#[test]
fn a_derivation_that_fails_is_shown_and_the_saver_lives() {
    let f = Fixture::new();
    f.write(
        "broken.rhai",
        "fn derive(sources, now) { throw \"no such reading\"; }\n",
    );
    let script = f.path("broken.rhai").display().to_string();
    let mut t = Terminal::run(saver(&f, &["--script", &script, "--no-bus"]), 140, 30);
    t.until("the failure", |t| {
        t.row(29).contains("the derivation failed")
    });
    t.press(&[3]);
    assert_eq!(t.end().0.code(), Some(0));

    // asked for one answer, the same failure is the answer
    for what in ["--model", "--once"] {
        let (code, out, err) = piped(&mut saver(&f, &[what, "--script", &script, "--no-bus"]));
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("no such reading"), "{err}");
    }
    let (code, _, err) = piped(&mut saver(&f, &["--model", "--script", "nowhere.rhai"]));
    assert_eq!(code, 2);
    assert!(err.contains("nowhere.rhai"), "{err}");
}

/// What it draws and derives is there to be read with no terminal, and what it cannot do is
/// refused by name.
#[test]
fn one_frame_the_model_and_the_refusals_need_no_terminal() {
    let f = Fixture::new();
    let (code, out, err) = piped(&mut saver(&f, &["--list"]));
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("rain ") && out.contains("--set rain."),
        "{out}"
    );

    // the repository is the one it is started in, when none is named
    let mut here = common::majordomus();
    here.args(["saver", "--list"]).current_dir(f.root());
    here.env("MAJORDOMUS_SHARE", common::dist_share());
    assert_eq!(piped(&mut here).1, out);

    let frame = ["--once", "--width", "90", "--height", "24", "--seed", "7"];
    let (code, out, err) = piped(&mut saver(&f, &frame));
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.lines().count(), 24);
    assert!(out.contains("majordomus::saver") && !out.contains('\x1b'));

    let sources = ["--source", "repository.info", "--source", "repository.info"];
    let (code, out, err) = piped(saver(&f, &sources).arg("--model"));
    assert_eq!(code, 0, "{err}");
    let model: serde_json::Value = serde_json::from_str(&out).expect("the model is JSON");
    assert!(model["strands"].as_array().is_some_and(|s| !s.is_empty()));

    for (args, why) in [
        (vec![], "use --once or --model"),
        (vec!["--once", "--scene", "nothing"], "nothing"),
        (vec!["--once", "--set", "nothing"], "nothing"),
        (vec!["--once", "--repo", "/nowhere"], "/nowhere"),
        (vec!["--once", "--share", "/no-share"], "/no-share"),
    ] {
        let mut command = match args.contains(&"--repo") {
            false => saver(&f, &args),
            true => {
                let mut elsewhere = common::majordomus();
                elsewhere.arg("saver").args(&args);
                elsewhere
            }
        };
        let (code, out, err) = piped(&mut command);
        assert_ne!(code, 0, "{args:?}: {out}");
        assert!(err.contains(why), "{args:?}: {err}");
    }
}

/// The escape key alone is the quit key: once nothing follows it, it is no arrow cut short.
#[test]
fn escape_alone_ends_the_saver() {
    let f = Fixture::new();
    let mut t = Terminal::run(saver(&f, &["--no-bus", "--cycle", "0"]), 100, 30);
    t.until("a frame", |t| t.row(0).contains("[1/"));
    t.press(b"\x1b");
    let (status, written) = t.end();
    assert_eq!(status.code(), Some(0));
    assert!(written.ends_with("\x1b[?25h\x1b[?1049l"), "given back");
}

/// A capability file of the repository that does not hold is named on standard error and the
/// scenes are still listed; a layer that cannot be loaded refuses the frame, by its file.
#[test]
fn a_broken_capability_is_named_and_a_layer_that_cannot_load_refuses_the_frame() {
    let f = Fixture::new();
    f.write(
        ".ai/repo/capabilities/broken.yaml",
        "schema: capability/v1\nid: broken\n",
    );
    let (code, out, err) = piped(&mut saver(&f, &["--list"]));
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("rain "), "{out}");
    assert!(
        err.contains("saver: .ai/repo/capabilities/broken.yaml: "),
        "{err}"
    );

    f.remove(".ai/repo/knowledge/sources.yaml");
    for what in ["--once", "--model"] {
        let (code, out, err) = piped(&mut saver(&f, &[what, "--no-bus"]));
        assert_ne!(code, 0, "{what}: {out}");
        assert!(out.is_empty(), "{what}: {out}");
        assert!(err.contains("sources.yaml"), "{what}: {err}");
    }
}

/// A scene there is not is refused on a terminal too, and the terminal is given back.
#[test]
fn a_scene_there_is_not_leaves_the_terminal_as_it_was() {
    let f = Fixture::new();
    let nothing = saver(&f, &["--scene", "nothing", "--no-bus"]);
    let (status, written) = Terminal::run(nothing, 100, 30).end();
    assert!(!status.success());
    assert!(written.ends_with("\x1b[?25h\x1b[?1049l"), "given back");
}

/// On a terminal one frame is drawn at its size, in the colours it has.
#[test]
fn one_frame_on_a_terminal_is_in_its_size_and_colours() {
    let f = Fixture::new();
    let mut command = saver(&f, &["--once", "--no-bus", "--seed", "7"]);
    command.env("COLORTERM", "");
    let (status, written) = Terminal::run(command, 100, 31).end();
    assert_eq!(status.code(), Some(0));
    assert_eq!(written.matches('\n').count(), 30);
    assert!(written.contains("\x1b[38;5;"), "the 256 colours");
}

/// What a screensaver must be told is written again over itself, and nowhere it cannot be.
#[test]
fn the_export_is_repeatable_and_a_place_it_cannot_write_is_named() {
    let f = Fixture::new();
    let dir = f.path("xss").display().to_string();
    for _ in 0..2 {
        let (code, out, err) = piped(&mut saver(&f, &["--xscreensaver", &dir]));
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("~/.xscreensaver"), "{out}");
    }
    let program = f.path("xss/majordomus-saver");
    assert!(program.is_symlink() && program.exists());
    for written in ["majordomus-saver.xml", "majordomus-saver.desktop"] {
        assert!(f.path("xss").join(written).is_file(), "{written}");
    }
    // a directory that cannot be one
    let (code, _, err) = piped(&mut saver(
        &f,
        &[
            "--xscreensaver",
            &format!("{}/x", f.path("README.md").display()),
        ],
    ));
    assert_ne!(code, 0);
    assert!(err.contains("README.md/x"), "{err}");
    // a program of somebody else's under that name is not replaced
    std::fs::remove_file(&program).unwrap();
    f.write("xss/majordomus-saver", "mine");
    let (code, _, err) = piped(&mut saver(&f, &["--xscreensaver", &dir]));
    assert_ne!(code, 0);
    assert!(err.contains("majordomus-saver"), "{err}");
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "mine");
}

/// An X server of this test's own, ended with it.
struct Server {
    // held so that the server ends with the test
    _child: Running,
    display: String,
}

impl Server {
    /// None where the machine has no Xvfb: there is then no window to draw on.
    fn start(screen: &str) -> Option<Self> {
        let started = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", screen])
            .args(["-nolisten", "tcp", "-noreset"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = started.map(Running) else {
            eprintln!("skipped: this machine has no Xvfb");
            return None;
        };
        let mut number = String::new();
        let out = child.0.stdout.take().expect("its output is piped");
        BufReader::new(out)
            .read_line(&mut number)
            .expect("a display number");
        assert!(!number.trim().is_empty(), "Xvfb named no display");
        let display = format!(":{}", number.trim());
        Some(Server {
            _child: child,
            display,
        })
    }

    fn window(&self, width: u16, height: u16) -> (RustConnection, Window) {
        let (x, screen) = x11rb::connect(Some(&self.display)).expect("a connection");
        let root = x.setup().roots[screen].root;
        let window = x.generate_id().expect("an id");
        let class = WindowClass::INPUT_OUTPUT;
        let black = CreateWindowAux::new().background_pixel(0);
        x.create_window(0, window, root, 0, 0, width, height, 0, class, 0, &black)
            .expect("sent")
            .check()
            .expect("a window");
        x.map_window(window).expect("sent").check().expect("shown");
        (x, window)
    }
}

/// Wait until something is drawn in the top left width by height pixels of the window.
fn lit(x: &RustConnection, window: Window, width: u16, height: u16, Running(child): &mut Running) {
    let until = Instant::now() + PATIENCE;
    loop {
        let format = ImageFormat::Z_PIXMAP;
        let image = x
            .get_image(format, window, 0, 0, width, height, !0)
            .expect("sent");
        let image = image.reply().expect("the window's pixels");
        if image.data.iter().any(|b| *b != 0) {
            return;
        }
        let ended = child.try_wait().expect("a child");
        assert!(ended.is_none(), "it ended by itself: {ended:?}");
        assert!(Instant::now() < until, "nothing was drawn");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// On a window it draws, follows the window's size down to a preview's, draws again what was
/// wiped, and ends in order when the window goes.
#[test]
fn a_window_is_drawn_on_until_it_is_destroyed() {
    let Some(server) = Server::start("1280x800x24") else {
        return;
    };
    let f = Fixture::new();
    let (x, window) = server.window(1280, 800);
    let id = format!("0x{window:x}");
    let mut child = saver(&f, &["--window-id", &id, "--no-bus", "--cycle", "0"])
        .env("DISPLAY", &server.display)
        .stdin(Stdio::null())
        .spawn()
        .map(Running)
        .expect("the saver starts");
    lit(&x, window, 1280, 800, &mut child);
    for (width, height) in [(320u16, 200u16), (640, 480)] {
        let size = ConfigureWindowAux::new()
            .width(u32::from(width))
            .height(u32::from(height));
        x.configure_window(window, &size)
            .expect("sent")
            .check()
            .expect("resized");
        x.clear_area(true, window, 0, 0, width, height)
            .expect("sent")
            .check()
            .expect("wiped");
        lit(&x, window, width, height, &mut child);
    }
    // what else happens to a window is nothing to the saver
    x.unmap_window(window)
        .expect("sent")
        .check()
        .expect("hidden");
    x.map_window(window).expect("sent").check().expect("shown");
    lit(&x, window, 640, 480, &mut child);
    x.destroy_window(window)
        .expect("sent")
        .check()
        .expect("destroyed");
    assert_eq!(exit(&mut child).code(), Some(0));
}

/// The daemon names the window in the environment; with none named it is the root window, and
/// a name that is no window, a window that is not there, a display that is not there and one
/// without true colour are each refused.
#[test]
fn the_window_is_the_one_named_or_the_root_and_never_another() {
    let f = Fixture::new();
    let refused = |variables: &[(&str, &str)], args: &[&str], why: &str| {
        let mut command = saver(&f, args);
        command.envs(variables.iter().copied());
        let (code, _, err) = piped(&mut command);
        assert_ne!(code, 0, "{why}");
        assert!(err.contains(why), "{err}");
    };
    let named = "XSCREENSAVER_WINDOW";
    refused(&[(named, "0xnone")], &["--root"], named);
    refused(&[("DISPLAY", "nowhere:1:2")], &["--root"], "no X server");

    let Some(server) = Server::start("800x600x24") else {
        return;
    };
    let display = ("DISPLAY", server.display.as_str());
    refused(&[display], &["--window-id", "0x7fffff1"], "0x7fffff1");
    if let Some(grey) = Server::start("320x200x8") {
        refused(&[("DISPLAY", &grey.display)], &["--root"], "true colour");
    }

    let start = |variable: Option<String>| {
        let mut command = saver(&f, &["--root", "--no-bus"]);
        command.env("DISPLAY", &server.display).stdin(Stdio::null());
        command.envs(variable.map(|id| (named, id)));
        command.spawn().map(Running).expect("the saver starts")
    };
    let (x, window) = server.window(400, 300);
    let mut child = start(Some(window.to_string()));
    lit(&x, window, 400, 300, &mut child);
    x.destroy_window(window)
        .expect("sent")
        .check()
        .expect("destroyed");
    assert_eq!(exit(&mut child).code(), Some(0));

    // the root window goes only with its server
    let root = x.setup().roots[0].root;
    let mut child = start(None);
    lit(&x, root, 800, 600, &mut child);
    drop(server);
    assert_eq!(exit(&mut child).code(), Some(0));
}
