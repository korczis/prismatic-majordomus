//! `majordomus saver`: the terminal adapter of the saver (docs/SAVER.md).
//!
//! Everything the screen shows is composed by [`crate::saver`]; this file only reads the
//! sources on background threads, runs the derivation when they change, paces the frames,
//! reads keys, and writes the cells that changed. `--once` draws one frame to standard output
//! and `--model` prints the derived model as JSON, so the art and its data can both be
//! inspected without a terminal.
//!
//! Exit codes: 0 when it ended by a key or drew its frame; 2 when the derivation script could
//! not be compiled or run.

use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::app::App;
use crate::cli::{RepoArgs, SaverArgs};
use crate::error::{Error, Result};
use crate::saver::canvas::{Canvas, Rgb};
use crate::saver::derive::{Derivation, SCRIPT};
use crate::saver::hud::{self, Frame};
use crate::saver::model::Model;
use crate::saver::rng::Rng;
use crate::saver::scene::{self, Director};
use crate::saver::sources::{self, BUS, OVERVIEW};

/// The exit code of a derivation that cannot run.
const EXIT_SCRIPT: u8 = 2;

/// How often the bus is asked again.
const BUS_EVERY: Duration = Duration::from_secs(10);

/// What the footer says the keys do.
const KEYS: &str = "q quit  n/p scene  1-4 pick  h panel  space pause";

/// Run `majordomus saver`.
pub fn run(args: SaverArgs) -> Result<u8> {
    if args.list {
        for name in scene::names() {
            println!("{name}");
        }
        return Ok(0);
    }
    let app = App::load(&args.repo)?;
    let script = args
        .script
        .clone()
        .unwrap_or_else(|| app.share.dir().join(SCRIPT));
    let derivation = match Derivation::load(&script) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("saver: {e}");
            return Ok(EXIT_SCRIPT);
        }
    };
    let capabilities = capabilities(&args);
    if args.once || args.model {
        let read = sources::read_all(&app, &capabilities, !args.no_bus);
        let model = match derivation.run(&Value::Object(read), sources::now()) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("saver: {e}");
                return Ok(EXIT_SCRIPT);
            }
        };
        if args.model {
            println!(
                "{}",
                serde_json::to_string_pretty(&model).unwrap_or_default()
            );
        } else {
            once(&args, &model)?;
        }
        return Ok(0);
    }
    drop(app);
    live(&args, &derivation, capabilities)
}

/// The capabilities read: the overview, then each `--source`, each once.
fn capabilities(args: &SaverArgs) -> Vec<String> {
    let mut ids = vec![OVERVIEW.to_string()];
    for id in &args.sources {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// The seed: `--seed`, or the clock.
fn seed(args: &SaverArgs) -> u64 {
    args.seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    })
}

/// One frame to standard output: the scene run for a few seconds of its time, framed.
fn once(args: &SaverArgs, model: &Model) -> Result<()> {
    let (tw, th) = terminal_size().unwrap_or((100, 30));
    let (w, h) = (
        args.width.map(usize::from).unwrap_or(tw),
        args.height.map(usize::from).unwrap_or(th.saturating_sub(1)),
    );
    let mut rng = Rng::new(seed(args));
    let mut director = Director::new(&args.scene, 0.0, w, h.saturating_sub(hud::ROWS));
    director.model(model, &mut rng);
    for _ in 0..150 {
        director.step(model, 1.0 / 30.0, &mut rng);
    }
    let screen = frame(&director, model, w, h, true, false, "");
    let colour = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let mut out = std::io::stdout().lock();
    if colour {
        let mode = ColourMode::detect();
        for y in 0..screen.h {
            let mut line = Vec::new();
            for x in 0..screen.w {
                let c = screen.get(x, y);
                if c.lit() {
                    mode.fg(&mut line, c.colour());
                    push_char(&mut line, c.ch);
                } else {
                    line.push(b' ');
                }
            }
            line.extend_from_slice(b"\x1b[0m\n");
            out.write_all(&line).map_err(Error::Transport)?;
        }
    } else {
        out.write_all(screen.plain().as_bytes())
            .map_err(Error::Transport)?;
    }
    Ok(())
}

/// The director's frame, composed with the HUD.
fn frame(
    d: &Director,
    model: &Model,
    w: usize,
    h: usize,
    panel: bool,
    paused: bool,
    keys: &str,
) -> Canvas {
    let scene_canvas = d.draw(model);
    let (shown, index, count) = d.showing();
    let f = Frame {
        scene: shown.name(),
        index: (index, count),
        caption: shown.caption(model),
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0),
        panel,
        paused,
        keys,
    };
    hud::compose(w, h, &scene_canvas, model, &f)
}

/// The readings the threads share, and a counter that moves when any of them changes.
#[derive(Clone)]
struct Shared {
    readings: Arc<Mutex<Map<String, Value>>>,
    generation: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Shared {
    fn set(&self, name: &str, value: Value) {
        if let Ok(mut r) = self.readings.lock() {
            r.insert(name.to_string(), value);
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Sleep `for_` in short steps, ending early when the saver stops.
    fn wait(&self, for_: Duration) -> bool {
        let until = Instant::now() + for_;
        while Instant::now() < until {
            if self.stop.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        !self.stop.load(Ordering::SeqCst)
    }
}

/// Read the capabilities every `interval`, and the bus every [`BUS_EVERY`], each on its own
/// thread with its own [`App`], so a slow answer never stalls a frame.
fn readers(repo: &RepoArgs, capabilities: Vec<String>, interval: Duration, bus: bool) -> Shared {
    let shared = Shared {
        readings: Arc::new(Mutex::new(Map::new())),
        generation: Arc::new(AtomicU64::new(0)),
        stop: Arc::new(AtomicBool::new(false)),
    };
    for id in &capabilities {
        shared.set(id, sources::pending());
    }
    if bus {
        shared.set(BUS, sources::pending());
    }
    let (s, r) = (shared.clone(), repo.clone());
    std::thread::spawn(move || match App::load(&r) {
        Err(e) => {
            for id in &capabilities {
                s.set(id, sources::failed("error", &e));
            }
        }
        Ok(app) => loop {
            for id in &capabilities {
                s.set(id, sources::capability(&app, id));
            }
            if !s.wait(interval) {
                return;
            }
        },
    });
    if bus {
        let (s, r) = (shared.clone(), repo.clone());
        std::thread::spawn(move || match App::load(&r) {
            Err(e) => s.set(BUS, sources::failed("error", &e)),
            Ok(app) => loop {
                s.set(BUS, sources::bus(&app));
                if !s.wait(BUS_EVERY) {
                    return;
                }
            },
        });
    }
    shared
}

/// The animated saver, until a key ends it.
fn live(args: &SaverArgs, derivation: &Derivation, capabilities: Vec<String>) -> Result<u8> {
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        return Err(Error::Protocol {
            reason: "the saver animates a terminal; with no terminal, use --once or --model".into(),
        });
    }
    let shared = readers(
        &args.repo,
        capabilities,
        Duration::from_secs(args.interval.max(5)),
        !args.no_bus,
    );
    let mut rng = Rng::new(seed(args));
    let (mut w, mut h) = terminal_size().unwrap_or((80, 24));
    let mut director = Director::new(
        &args.scene,
        args.cycle as f32,
        w,
        h.saturating_sub(hud::ROWS),
    );
    let mut model = Model::waiting("reading the sources");
    director.model(&model, &mut rng);
    let mut seen = u64::MAX;
    let (mut panel, mut paused) = (true, false);
    let frame_time = Duration::from_secs_f32(1.0 / args.fps.clamp(1, 60) as f32);
    let mode = ColourMode::detect();
    let _raw = Raw::enter().map_err(Error::Transport)?;
    let mut screen = Screen::new(w, h, mode);
    let mut last = Instant::now();
    let ended = loop {
        let generation = shared.generation.load(Ordering::SeqCst);
        if generation != seen {
            seen = generation;
            let readings = shared
                .readings
                .lock()
                .map(|r| r.clone())
                .unwrap_or_default();
            model = match derivation.run(&Value::Object(readings), sources::now()) {
                Ok(m) => m,
                Err(e) => Model::waiting(&format!("the derivation failed: {e}")),
            };
            director.model(&model, &mut rng);
        }
        if let Some((nw, nh)) = terminal_size().filter(|s| *s != (w, h)) {
            (w, h) = (nw, nh);
            director.resize(w, h.saturating_sub(hud::ROWS));
            director.model(&model, &mut rng);
            screen = Screen::new(w, h, mode);
        }
        let dt = last.elapsed().as_secs_f32().min(0.25);
        last = Instant::now();
        if !paused {
            director.step(&model, dt, &mut rng);
        }
        let canvas = frame(&director, &model, w, h, panel, paused, KEYS);
        screen.paint(&canvas).map_err(Error::Transport)?;
        let budget = frame_time.saturating_sub(last.elapsed());
        match key(budget) {
            None => {}
            Some(_) if args.screensaver => break 0,
            Some(Key::Quit) => break 0,
            Some(Key::Next) => director.turn(1),
            Some(Key::Prev) => director.turn(-1),
            Some(Key::Pick(i)) => director.go(i),
            Some(Key::Panel) => panel = !panel,
            Some(Key::Pause) => paused = !paused,
            Some(Key::Other) => {}
        }
    };
    shared.stop.store(true, Ordering::SeqCst);
    Ok(ended)
}

// ------------------------------------------------------------------------ the terminal

/// The terminal's size in cells, when standard output is one.
fn terminal_size() -> Option<(usize, usize)> {
    // SAFETY: an all-zero winsize is a valid value of the plain C struct.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ writes a winsize into the pointer given; the struct is owned here
    // and outlives the call.
    let ok = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) } == 0;
    (ok && size.ws_col > 0 && size.ws_row > 0)
        .then_some((size.ws_col as usize, size.ws_row as usize))
}

/// The terminal in raw mode on the alternate screen, restored when dropped — on a key, an
/// error or a panic alike.
struct Raw {
    saved: libc::termios,
}

impl Raw {
    fn enter() -> std::io::Result<Raw> {
        // SAFETY: an all-zero termios is a valid value of the plain C struct.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr fills the termios it is given from standard input.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut t) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let saved = t;
        t.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN);
        t.c_iflag &= !(libc::IXON | libc::ICRNL);
        t.c_cc[libc::VMIN] = 0;
        t.c_cc[libc::VTIME] = 0;
        // SAFETY: tcsetattr reads the termios given; it lives through the call.
        if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &t) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut out = std::io::stdout().lock();
        out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[48;5;16m\x1b[2J")?;
        out.flush()?;
        Ok(Raw { saved })
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"\x1b[0m\x1b[2J\x1b[?25h\x1b[?1049l");
        let _ = out.flush();
        // SAFETY: restores the termios saved on entry, which this guard owns.
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.saved) };
    }
}

/// What a key asks.
#[derive(Debug, PartialEq, Eq)]
enum Key {
    Quit,
    Next,
    Prev,
    Pick(usize),
    Panel,
    Pause,
    Other,
}

/// The key pressed within `wait`, if any.
fn key(wait: Duration) -> Option<Key> {
    let mut fd = libc::pollfd {
        fd: libc::STDIN_FILENO,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll reads one pollfd owned here, for at most `wait`.
    let ready = unsafe { libc::poll(&mut fd, 1, wait.as_millis() as libc::c_int) };
    if ready <= 0 {
        return None;
    }
    let mut buf = [0u8; 16];
    // SAFETY: read writes at most buf.len() bytes into the buffer owned here.
    let n = unsafe { libc::read(libc::STDIN_FILENO, buf.as_mut_ptr().cast(), buf.len()) };
    (n > 0).then(|| parse_key(&buf[..n as usize]))
}

/// The key a run of bytes is.
fn parse_key(bytes: &[u8]) -> Key {
    match bytes {
        [b'q'] | [b'Q'] | [3] | [4] | [0x1b] => Key::Quit,
        [b'n'] | [0x1b, b'[', b'C', ..] => Key::Next,
        [b'p'] | [0x1b, b'[', b'D', ..] => Key::Prev,
        [b' '] => Key::Pause,
        [b'h'] | [b'H'] => Key::Panel,
        [d @ b'1'..=b'9'] => Key::Pick((d - b'1') as usize),
        _ => Key::Other,
    }
}

/// How colour is written: 24-bit where the terminal says it has it, else the 256 cube.
#[derive(Debug, Clone, Copy)]
enum ColourMode {
    True,
    Cube,
}

impl ColourMode {
    fn detect() -> Self {
        match std::env::var("COLORTERM") {
            Ok(v) if v.contains("truecolor") || v.contains("24bit") => ColourMode::True,
            _ => ColourMode::Cube,
        }
    }

    fn fg(self, out: &mut Vec<u8>, c: Rgb) {
        match self {
            ColourMode::True => {
                let _ = write!(out, "\x1b[38;2;{};{};{}m", c.0, c.1, c.2);
            }
            ColourMode::Cube => {
                let q = |v: u8| (v as u16 * 5 + 127) / 255;
                let _ = write!(out, "\x1b[38;5;{}m", 16 + 36 * q(c.0) + 6 * q(c.1) + q(c.2));
            }
        }
    }
}

fn push_char(out: &mut Vec<u8>, ch: char) {
    let mut buf = [0u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
}

/// What is on the terminal now, so a frame writes only the cells that changed.
struct Screen {
    shown: Vec<Option<(char, Rgb)>>,
    w: usize,
    mode: ColourMode,
}

impl Screen {
    fn new(w: usize, h: usize, mode: ColourMode) -> Self {
        Screen {
            shown: vec![None; w * h],
            w,
            mode,
        }
    }

    fn paint(&mut self, canvas: &Canvas) -> std::io::Result<()> {
        let mut out = Vec::with_capacity(64 * 1024);
        let mut pen: Option<Rgb> = None;
        let mut cursor: Option<(usize, usize)> = None;
        for y in 0..canvas.h {
            for x in 0..canvas.w.min(self.w) {
                let c = canvas.get(x, y);
                let want = if c.lit() {
                    (c.ch, c.colour())
                } else {
                    (' ', Rgb(0, 0, 0))
                };
                let i = y * self.w + x;
                if i >= self.shown.len() || self.shown[i] == Some(want) {
                    continue;
                }
                self.shown[i] = Some(want);
                if cursor != Some((x, y)) {
                    let _ = write!(out, "\x1b[{};{}H", y + 1, x + 1);
                }
                if want.0 != ' ' && pen != Some(want.1) {
                    self.mode.fg(&mut out, want.1);
                    pen = Some(want.1);
                }
                push_char(&mut out, want.0);
                cursor = Some((x + 1, y));
            }
        }
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(&out)?;
        stdout.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_as_a_person_means_them() {
        assert_eq!(parse_key(b"q"), Key::Quit);
        assert_eq!(parse_key(&[3]), Key::Quit, "ctrl-c ends it in raw mode");
        assert_eq!(parse_key(b"n"), Key::Next);
        assert_eq!(parse_key(b"\x1b[C"), Key::Next);
        assert_eq!(parse_key(b"\x1b[D"), Key::Prev);
        assert_eq!(parse_key(b"p"), Key::Prev);
        assert_eq!(parse_key(b" "), Key::Pause);
        assert_eq!(parse_key(b"h"), Key::Panel);
        assert_eq!(parse_key(b"3"), Key::Pick(2));
        assert_eq!(parse_key(b"z"), Key::Other);
    }

    #[test]
    fn the_cube_quantises_and_truecolour_is_exact() {
        let mut out = Vec::new();
        ColourMode::Cube.fg(&mut out, Rgb(255, 0, 0));
        assert_eq!(out, b"\x1b[38;5;196m");
        out.clear();
        ColourMode::True.fg(&mut out, Rgb(1, 2, 3));
        assert_eq!(out, b"\x1b[38;2;1;2;3m");
    }
}
