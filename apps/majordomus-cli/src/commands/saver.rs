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
use crate::capability::scripted::Scripted;
use crate::cli::{RepoArgs, SaverArgs};
use crate::error::{Error, Result};
use crate::saver::canvas::{Canvas, Rgb};
use crate::saver::derive::{Derivation, SCRIPT};
use crate::saver::flash::Limiter;
use crate::saver::frame;
use crate::saver::hud::{self, Frame};
use crate::saver::model::Model;
use crate::saver::scene::{self, Director, Set};
use crate::saver::sources::{self, Reader, BUS, OVERVIEW};
use crate::saver::x11::{self, Surface};
use crate::saver::xscreensaver;

/// The exit code of a derivation that cannot run.
const EXIT_SCRIPT: u8 = 2;

/// How often the bus is asked again.
const BUS_EVERY: Duration = Duration::from_secs(10);

/// What the footer says the keys do, over `scenes` scenes.
fn keys(scenes: usize) -> String {
    let last = scenes.min(9);
    format!("q quit  n/p scene  1-{last} pick  h sources  space pause")
}

/// Run `majordomus saver`.
pub fn run(args: SaverArgs) -> Result<u8> {
    let (share, scenes) = scenes(&args.repo)?;
    if args.list {
        for s in &scenes {
            println!("{:<12} {}", s.name(), s.definition.description);
            for (key, setting) in &s.definition.config {
                let about = setting["title"].as_str().unwrap_or_default();
                println!("  --set {}.{key}={}  {about}", s.name(), setting["default"]);
            }
        }
        return Ok(0);
    }
    if let Some(dir) = &args.xscreensaver {
        return export(&args, &scenes, dir);
    }
    let scenes = scene::configured(&scenes, &args.set).map_err(protocol)?;
    let script = args.script.clone().unwrap_or_else(|| share.join(SCRIPT));
    let derivation = match Derivation::load(&script) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("saver: {e}");
            return Ok(EXIT_SCRIPT);
        }
    };
    let capabilities = capabilities(&args);
    if args.once || args.model {
        let app = App::load(&args.repo)?;
        let bus = !args.no_bus;
        let read = sources::read_all(&app.context, &capabilities, Reader::Outside, bus);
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
            once(&args, &scenes, &model)?;
        }
        return Ok(0);
    }
    live(&args, &scenes, derivation, capabilities)
}

/// Where the repository is looked for: the directory named, or this one.
fn start(repo: &RepoArgs) -> std::path::PathBuf {
    repo.repo.clone().unwrap_or_else(|| ".".into())
}

/// The share directory and the scenes there are, without reading the repository's index: that
/// takes seconds, and a screensaver draws at once.
fn scenes(repo: &RepoArgs) -> Result<(std::path::PathBuf, Vec<Arc<Scripted>>)> {
    let repository = crate::repository::Repository::discover(&start(repo))?;
    let share = crate::share::Share::locate(repo.share.as_deref(), repository.root())?;
    let modules = crate::capability::builtin::modules();
    let callable = modules.iter().flat_map(|m| &m.capabilities);
    let loaded = crate::capability::scripted::load(
        Some(share.dir()),
        repository.root(),
        callable.map(|e| &e.capability),
        repo.discovery == crate::cli::DiscoveryMode::Filesystem,
    );
    for d in &loaded.diagnostics {
        eprintln!("saver: {}: {}", d.path.as_deref().unwrap_or("-"), d.message);
    }
    let scenes = loaded.scripted.into_iter();
    let scenes = scenes.filter(|s| s.implements() == Some(scene::CONTRACT));
    Ok((share.dir().to_path_buf(), scenes.collect()))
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
fn once(args: &SaverArgs, scenes: &Set, model: &Model) -> Result<()> {
    let (tw, th) = terminal_size().unwrap_or((100, 30));
    let (w, h) = (
        args.width.map(usize::from).unwrap_or(tw),
        args.height.map(usize::from).unwrap_or(th.saturating_sub(1)),
    );
    let scene = args.scene.as_deref();
    let still =
        frame::still(scenes, model, scene, w, h, seed(args), 5.0, unix_now()).map_err(protocol)?;
    let colour = std::io::stdout().is_terminal() && !no_colour();
    let mut text = Vec::new();
    if colour {
        let mode = ColourMode::detect();
        for row in &still.rows {
            for run in row {
                if let Some(rgb) = hex(&run.colour) {
                    mode.fg(&mut text, rgb);
                }
                text.extend_from_slice(run.text.as_bytes());
            }
            text.extend_from_slice(b"\x1b[0m\n");
        }
    } else {
        text = still.text.into_bytes();
    }
    let mut out = std::io::stdout().lock();
    out.write_all(&text).map_err(Error::Transport)
}

/// `#rrggbb` as a colour.
fn hex(text: &str) -> Option<Rgb> {
    let h = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(Rgb(byte(0)?, byte(2)?, byte(4)?))
}

/// Seconds since the Unix epoch, with the fraction: the frame's clock and ticker scroll.
fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The director's frame, composed with the HUD.
fn frame(
    d: &mut Director,
    model: &Model,
    w: usize,
    h: usize,
    panel: bool,
    paused: bool,
    keys: &str,
) -> Canvas {
    let scene_canvas = d.draw();
    let (scene, caption, index, count) = d.showing();
    let f = Frame {
        scene,
        index: (index, count),
        caption,
        now: unix_now(),
        scroll: d.phase,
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
        let stopped = || self.stop.load(Ordering::SeqCst);
        while Instant::now() < until && !stopped() {
            std::thread::sleep(Duration::from_millis(100));
        }
        !stopped()
    }
}

/// Derive a model on a thread of its own whenever a reading changes.
fn derive(shared: &Shared, derivation: Derivation) -> std::sync::mpsc::Receiver<Model> {
    let (send, models) = std::sync::mpsc::channel();
    let shared = shared.clone();
    std::thread::spawn(move || {
        let mut seen = u64::MAX;
        let mut wanted = true;
        while wanted {
            let generation = shared.generation.load(Ordering::SeqCst);
            if generation != seen {
                seen = generation;
                let readings = shared.readings.lock();
                let readings = readings.map(|r| r.clone()).unwrap_or_default();
                let model = derivation.run(&Value::Object(readings), sources::now());
                let failed = |e| Model::waiting(&format!("the derivation failed: {e}"));
                // nobody to tell is the saver ended, which the wait below says too
                let _ = send.send(model.unwrap_or_else(failed));
            }
            wanted = shared.wait(Duration::from_millis(100));
        }
    });
    models
}

/// Do `read` again and again, `every` so often, until the saver stops.
fn again(shared: &Shared, every: Duration, read: &dyn Fn()) {
    let mut wanted = true;
    while wanted {
        read();
        wanted = shared.wait(every);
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
        Ok(app) => again(&s, interval, &|| {
            for id in &capabilities {
                s.set(id, sources::from_outside(&app.context, id));
            }
        }),
    });
    if bus {
        let (s, r) = (shared.clone(), repo.clone());
        std::thread::spawn(move || match App::load(&r) {
            Err(e) => s.set(BUS, sources::failed("error", &e)),
            Ok(app) => again(&s, BUS_EVERY, &|| s.set(BUS, sources::bus(&app.context))),
        });
    }
    shared
}

/// Write what a screensaver must be told about the saver into `dir`: the executable under the
/// name the mode has, the settings dialog's description and the desktop entry, all derived
/// from this command, and say where each goes. Nothing outside `dir` is touched.
fn export(args: &SaverArgs, scenes: &[Arc<Scripted>], dir: &std::path::Path) -> Result<u8> {
    use clap::CommandFactory;
    let command = crate::cli::Cli::command();
    let command = command.find_subcommand("saver").unwrap_or(&command);
    let start = start(&args.repo);
    let repo = std::fs::canonicalize(&start).unwrap_or(start);
    let repo = repo.display().to_string();
    let placed = std::fs::create_dir_all(dir).and_then(|()| std::fs::canonicalize(dir));
    let dir = placed.map_err(|e| protocol(format!("{}: {e}", dir.display())))?;
    let program = dir.join(xscreensaver::PROGRAM);
    let name = program.display().to_string();
    let xml = dir.join(format!("{}.xml", xscreensaver::PROGRAM));
    let entry = dir.join(format!("{}.desktop", xscreensaver::PROGRAM));
    // an earlier export's link is replaced; a file of somebody else's under that name is not
    let cleared = if program.is_symlink() {
        std::fs::remove_file(&program)
    } else {
        Ok(())
    };
    cleared
        .and_then(|()| std::env::current_exe())
        .and_then(|executable| std::os::unix::fs::symlink(executable, &program))
        .and_then(|()| std::fs::write(&xml, xscreensaver::xml(command, scenes, &repo)))
        .and_then(|()| std::fs::write(&entry, xscreensaver::desktop_entry(command, &name, &repo)))
        .map_err(|e| protocol(format!("{name}: {e}")))?;
    println!("{name}\n  the program; keep it where it is, or on PATH");
    println!(
        "{}\n  the settings dialog's description; XScreenSaver reads it from its config directory (/usr/share/xscreensaver/config on Debian)",
        xml.display()
    );
    println!(
        "{}\n  for MATE and Xfce: ~/.local/share/applications/screensavers/",
        entry.display()
    );
    println!("\nthe line for the programs list of ~/.xscreensaver:");
    println!("  {}", xscreensaver::program_line(&name, &repo));
    Ok(0)
}

fn protocol(reason: impl Into<String>) -> Error {
    Error::Protocol {
        reason: reason.into(),
    }
}

/// The X11 window asked for: `Some(None)` is the root window, `None` the terminal.
fn window(args: &SaverArgs) -> Result<Option<Option<u32>>> {
    if args.window_id.is_some() {
        return Ok(Some(args.window_id));
    }
    if !args.root {
        return Ok(None);
    }
    match std::env::var(x11::VARIABLE) {
        Ok(id) => x11::window_id(&id)
            .map(|id| Some(Some(id)))
            .map_err(|e| protocol(format!("{}: {e}", x11::VARIABLE))),
        Err(_) => Ok(Some(None)),
    }
}

/// Where the frames go: one loop draws them, whichever it is.
enum Display {
    Terminal {
        screen: Screen,
        _raw: Raw,
        gone: bool,
    },
    Window(Box<Surface>),
}

impl Display {
    fn open(args: &SaverArgs) -> Result<Self> {
        if let Some(id) = window(args)? {
            return Surface::open(id)
                .map(|s| Display::Window(Box::new(s)))
                .map_err(protocol);
        }
        if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
            return Err(protocol(
                "the saver animates a terminal; with no terminal, use --once or --model",
            ));
        }
        let (w, h) = terminal_size().unwrap_or((80, 24));
        let raw = Raw::enter().map(|raw| Display::Terminal {
            _raw: raw,
            screen: Screen::new(w, h, ColourMode::detect()),
            gone: false,
        });
        raw.map_err(Error::Transport)
    }

    /// The grid now, when it can be told.
    fn size(&self) -> Option<(usize, usize)> {
        match self {
            Display::Terminal { .. } => terminal_size(),
            Display::Window(surface) => Some(surface.size()),
        }
    }

    /// Take in what happened to the display; false once there is nothing left to draw on.
    fn alive(&mut self) -> bool {
        match self {
            Display::Terminal { gone, .. } => !*gone,
            Display::Window(surface) => {
                surface.poll();
                !surface.gone()
            }
        }
    }

    /// The grid changed: everything is to be drawn again.
    fn resized(&mut self, w: usize, h: usize) {
        if let Display::Terminal { screen, .. } = self {
            *screen = Screen::new(w, h, screen.mode);
        }
    }

    /// Draw the frame; a terminal that does not take it has gone.
    fn paint(&mut self, canvas: &Canvas) {
        match self {
            Display::Terminal { screen, gone, .. } => *gone = screen.paint(canvas).is_err(),
            Display::Window(surface) => surface.paint(canvas),
        }
    }

    /// The keys pressed within `wait`. A window is another program's, and so is its input.
    fn pressed(&self, wait: Duration) -> Vec<Key> {
        match self {
            Display::Terminal { .. } => pressed(wait),
            Display::Window(_) => {
                std::thread::sleep(wait);
                Vec::new()
            }
        }
    }

    /// What the footer says the keys do, where there are any.
    fn keys(&self, scenes: usize) -> String {
        match self {
            Display::Terminal { .. } => keys(scenes),
            Display::Window(_) => String::new(),
        }
    }
}

/// The animated saver, until a key ends it or its window goes.
fn live(
    args: &SaverArgs,
    scenes: &Set,
    derivation: Derivation,
    capabilities: Vec<String>,
) -> Result<u8> {
    let mut display = Display::open(args)?;
    let shared = readers(
        &args.repo,
        capabilities,
        Duration::from_secs(args.interval.max(5)),
        !args.no_bus,
    );
    let derived = derive(&shared, derivation);
    let (mut w, mut h) = display.size().unwrap_or((80, 24));
    let mut director = Director::new(
        scenes,
        args.scene.as_deref(),
        args.cycle as f32,
        (w, h.saturating_sub(hud::ROWS)),
        seed(args),
    )
    .map_err(protocol)?;
    let mut model = Model::waiting("reading the sources");
    director.model(&model);
    let (mut panel, mut paused) = (false, false);
    let keys = display.keys(scenes.len());
    let started = Instant::now();
    let (mut limiter, mut shown) = (Limiter::default(), Canvas::new(w, h));
    let frame_time = Duration::from_secs_f32(1.0 / args.fps.clamp(1, 60) as f32);
    let mut last = Instant::now();
    let mut wanted = true;
    while wanted && display.alive() {
        // the newest model, if there is one: deriving it took as long as it took, elsewhere
        if let Some(newest) = derived.try_iter().last() {
            model = newest;
            director.model(&model);
        }
        if let Some((nw, nh)) = display.size().filter(|s| *s != (w, h)) {
            (w, h) = (nw, nh);
            director.resize(w, h.saturating_sub(hud::ROWS));
            display.resized(w, h);
        }
        let dt = last.elapsed().as_secs_f32().min(0.25);
        last = Instant::now();
        if !paused {
            director.step(dt);
        }
        let mut canvas = frame(&mut director, &model, w, h, panel, paused, &keys);
        limiter.hold(&mut canvas, &shown, started.elapsed().as_secs_f64());
        display.paint(&canvas);
        shown = canvas;
        let budget = frame_time.saturating_sub(last.elapsed());
        for key in display.pressed(budget) {
            match key {
                _ if args.screensaver => wanted = false,
                Key::Quit => wanted = false,
                Key::Next => director.turn(1),
                Key::Prev => director.turn(-1),
                Key::Pick(i) => director.go(i),
                Key::Panel => panel = !panel,
                Key::Pause => paused = !paused,
                Key::Other => {}
            }
        }
    }
    shared.stop.store(true, Ordering::SeqCst);
    Ok(0)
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
        let read = unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut t) } == 0;
        let saved = t;
        t.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN);
        t.c_iflag &= !(libc::IXON | libc::ICRNL);
        t.c_cc[libc::VMIN] = 0;
        t.c_cc[libc::VTIME] = 0;
        // SAFETY: tcsetattr reads the termios given; it lives through the call.
        let set = read && unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &t) } == 0;
        let refused = std::io::Error::last_os_error();
        let raw = set.then(|| {
            // a terminal that does not take this does not take the first frame either
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[48;5;16m\x1b[2J");
            let _ = out.flush();
            Raw { saved }
        });
        raw.ok_or(refused)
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

/// How long the rest of an escape sequence may lag behind its first byte.
const ESCAPE: Duration = Duration::from_millis(25);

/// The keys pressed within `wait`: all of them, since a slow frame finds several waiting. An
/// arrow whose bytes arrive apart is still an arrow: an escape that ends what was read is the
/// quit key only once nothing follows it.
fn pressed(wait: Duration) -> Vec<Key> {
    let mut bytes = read_within(wait).unwrap_or_default();
    if bytes.last() == Some(&0x1b) {
        bytes.extend(read_within(ESCAPE).unwrap_or_default());
    }
    parse_keys(&bytes)
}

/// The bytes standard input has within `wait`, if any.
fn read_within(wait: Duration) -> Option<Vec<u8>> {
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
    let mut buf = [0u8; 64];
    // SAFETY: read writes at most buf.len() bytes into the buffer owned here.
    let n = unsafe { libc::read(libc::STDIN_FILENO, buf.as_mut_ptr().cast(), buf.len()) };
    (n > 0).then(|| buf[..n as usize].to_vec())
}

/// Each key of what was read, in order: one byte, or an escape sequence to its final byte.
fn parse_keys(bytes: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let long = match rest {
            [0x1b, b'[', tail @ ..] => {
                let last = tail.iter().position(|b| (0x40..=0x7e).contains(b));
                last.map_or(rest.len(), |at| at + 3)
            }
            _ => 1,
        };
        let (key, after) = rest.split_at(long);
        keys.push(parse_key(key));
        rest = after;
    }
    keys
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

/// Whether the person asked for no colour: `NO_COLOR` set to anything but the empty string.
fn no_colour() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty())
}

/// How colour is written: 24-bit where the terminal says it has it, else the 256 cube; none
/// where `NO_COLOR` asks for none.
#[derive(Debug, Clone, Copy)]
enum ColourMode {
    None,
    True,
    Cube,
}

impl ColourMode {
    fn detect() -> Self {
        if no_colour() {
            return ColourMode::None;
        }
        match std::env::var("COLORTERM") {
            Ok(v) if v.contains("truecolor") || v.contains("24bit") => ColourMode::True,
            _ => ColourMode::Cube,
        }
    }

    /// The colour the terminal will show for `c`: two that show alike are one, so a frame
    /// does not rewrite a cell nobody could see change.
    fn shown(self, c: Rgb) -> Rgb {
        let q = |v: u8| ((v as u16 * 5 + 127) / 255 * 51) as u8;
        match self {
            ColourMode::None => Rgb(0, 0, 0),
            ColourMode::True => c,
            ColourMode::Cube => Rgb(q(c.0), q(c.1), q(c.2)),
        }
    }

    fn fg(self, out: &mut Vec<u8>, c: Rgb) {
        match self {
            ColourMode::None => {}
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
        let frame = self.changes(canvas);
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(&frame).and_then(|()| stdout.flush())
    }

    /// What is to be written for the terminal to show `canvas`: the cells that changed, as one
    /// update, and nothing at all when none did.
    fn changes(&mut self, canvas: &Canvas) -> Vec<u8> {
        // one synchronized update (DEC private mode 2026): a terminal that knows it shows the
        // frame whole, and one that does not ignores the mode
        let mut out = Vec::with_capacity(64 * 1024);
        out.extend_from_slice(b"\x1b[?2026h");
        let mut pen: Option<Rgb> = None;
        let mut cursor: Option<(usize, usize)> = None;
        for y in 0..canvas.h {
            for x in 0..canvas.w.min(self.w) {
                let c = canvas.get(x, y);
                let want = if c.lit() {
                    (c.ch, self.mode.shown(c.colour()))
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
        out.extend_from_slice(b"\x1b[?2026l");
        // a frame that changed nothing is not written
        if cursor.is_none() {
            out.clear();
        }
        out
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

    /// Keys that arrive together are each the key they are; nothing typed on a slow frame is lost.
    #[test]
    fn keys_that_arrive_together_are_all_read() {
        assert_eq!(parse_keys(b""), []);
        assert_eq!(
            parse_keys(b"z \x1b[Dn\x1b[1;5C3"),
            [
                Key::Other,
                Key::Pause,
                Key::Prev,
                Key::Next,
                Key::Other,
                Key::Pick(2)
            ]
        );
        assert_eq!(parse_keys(b"n\x1b"), [Key::Next, Key::Quit]);
        assert_eq!(parse_keys(b"\x1b[1;"), [Key::Other], "cut short");
    }

    #[test]
    fn the_cube_quantises_and_truecolour_is_exact() {
        let mut out = Vec::new();
        ColourMode::Cube.fg(&mut out, Rgb(255, 0, 0));
        assert_eq!(out, b"\x1b[38;5;196m");
        out.clear();
        ColourMode::True.fg(&mut out, Rgb(1, 2, 3));
        assert_eq!(out, b"\x1b[38;2;1;2;3m");
        out.clear();
        ColourMode::None.fg(&mut out, Rgb(1, 2, 3));
        assert!(out.is_empty(), "no colour is no escape");
        // what is shown quantises to itself, and to the same cube entry as the colour it is of
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let c = Rgb(130, 7, 200);
        ColourMode::Cube.fg(&mut a, c);
        ColourMode::Cube.fg(&mut b, ColourMode::Cube.shown(c));
        assert_eq!(a, b);
    }

    /// Only `#rrggbb` is a colour: a colour the design gives the saver reads back as itself,
    /// and each of the three bytes that is no hexadecimal pair, and a text of any other shape,
    /// is none.
    #[test]
    fn only_six_hexadecimal_digits_are_a_colour() {
        let c = crate::saver::model::Verdict::Signal.colour();
        assert_eq!(hex(&format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)), Some(c));
        for text in ["#zz0000", "#00zz00", "#0000zz", "0a10ff", "#0a10f", ""] {
            assert_eq!(hex(text), None, "{text}");
        }
    }

    fn shared() -> Shared {
        Shared {
            readings: Arc::new(Mutex::new(Map::new())),
            generation: Arc::new(AtomicU64::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A reading that cannot be stored, because a thread died holding the readings, still
    /// moves the counter, so the derivation runs again over what there is.
    #[test]
    fn a_reading_the_readings_cannot_take_still_moves_the_counter() {
        let s = shared();
        let held = s.clone();
        let died = std::thread::spawn(move || {
            let _guard = held.readings.lock().unwrap();
            panic!("a reader died holding the readings");
        });
        assert!(died.join().is_err());
        s.set("x", Value::Null);
        assert_eq!(s.generation.load(Ordering::SeqCst), 1);
    }

    /// A read is done again until the saver stops, and not once more after.
    #[test]
    fn a_read_is_done_again_until_the_saver_stops() {
        let s = shared();
        let reads = AtomicU64::new(0);
        let read = || {
            if reads.fetch_add(1, Ordering::SeqCst) == 1 {
                s.stop.store(true, Ordering::SeqCst);
            }
        };
        again(&s, Duration::from_millis(1), &read);
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        assert!(
            !s.wait(Duration::from_secs(60)),
            "a stopped saver does not wait"
        );
    }

    /// A repository that cannot be loaded is a failed reading of every source and of the bus,
    /// never a reading left pending.
    #[test]
    fn a_repository_that_cannot_be_loaded_fails_every_reading() {
        let repo = RepoArgs {
            repo: Some("/nonexistent/majordomus-saver".into()),
            ..RepoArgs::default()
        };
        let ids = vec![OVERVIEW.to_string()];
        let s = readers(&repo, ids, Duration::from_secs(5), true);
        let until = Instant::now() + Duration::from_secs(60);
        let failed = |r: &Map<String, Value>| {
            [OVERVIEW, BUS]
                .iter()
                .all(|id| r.get(*id).is_some_and(|v| v["state"] == "error"))
        };
        loop {
            let readings = s.readings.lock().unwrap().clone();
            if failed(&readings) {
                break;
            }
            assert!(Instant::now() < until, "{readings:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
        s.stop.store(true, Ordering::SeqCst);
    }

    /// A frame writes the cells that changed, in their colour, and a frame that changes nothing
    /// writes nothing at all.
    #[test]
    fn a_frame_that_changes_nothing_writes_nothing() {
        let mut screen = Screen::new(4, 2, ColourMode::True);
        let mut canvas = Canvas::new(4, 2);
        canvas.put(1, 1, 'x', Rgb::white(), 1.0);
        let first = String::from_utf8(screen.changes(&canvas)).unwrap();
        assert!(first.starts_with("\x1b[?2026h") && first.ends_with("\x1b[?2026l"));
        assert!(
            first.contains('x') && first.contains("\x1b[38;2;"),
            "{first:?}"
        );
        assert!(screen.changes(&canvas).is_empty(), "nothing changed");
        assert!(Screen::new(0, 0, ColourMode::None)
            .changes(&canvas)
            .is_empty());
    }
}
