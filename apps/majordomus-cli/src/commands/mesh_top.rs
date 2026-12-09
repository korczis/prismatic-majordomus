//! `majordomus mesh top`: the whole mesh on the terminal (I4993, I5042, ADR 0245).
//!
//! It draws the model of the capability `mesh.overview` ([`crate::mesh::top`]) through one
//! ratatui renderer ([`crate::mesh::top::render`]): every machine with its load, memory and
//! disk, every runtime, session and claim, the pull requests and CI runs, the findings ranked
//! by severity, trends a minute apart and the log of what changed. Read-only.
//!
//! - `mesh top` prints one page sized to the calling terminal, less the margins a chat
//!   transcript needs; `--width` and `--height` set it exactly, `--zoom K` shows one panel,
//!   `--colour` adds ANSI colour and `--diff-colour` marks each line for a ```` ```diff ````
//!   block (`-` red, `+` green, only on lines one box wide).
//! - `mesh top --watch` takes the full screen: tabs for its screens, every frame drawn inside
//!   a synchronized update and only when something changed, a collection every `--interval`
//!   seconds and at once when the mesh's event stream says something happened. Its keys are
//!   [`crate::mesh::top::app`]'s.
//! - `mesh top --record FILE` writes one collection as JSON, which `MESHMON_REPLAY=FILE`
//!   draws again.
//!
//! Exit codes: 0 drawn; 1 the page could not be drawn (a replay that cannot be read) or the
//! recording could not be written, said on stderr in one line.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, BeginSynchronizedUpdate, EndSynchronizedUpdate,
    EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::crossterm::{cursor, execute};
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Terminal;
use tachyonfx::{fx, ColorSpace, EffectManager, Interpolation};

use crate::cli::MeshTopArgs;
use crate::error::Result;
use crate::mesh::top::app::{step, Effect, Ui};
use crate::mesh::top::collect::{self, Config};
use crate::mesh::top::draw::{ago, clip};
use crate::mesh::top::model::Overview;
use crate::mesh::top::render::{self, diff_mark, plain, Page, MIN};
use crate::mesh::top::theme::{Depth, Role, Theme};
use crate::mesh::top::{self, tty};

/// The page size when neither the caller nor any terminal says one.
const FALLBACK: (usize, usize) = (187, 53);

/// The frame interval while an effect moves: 60 frames a second.
const FRAME: Duration = Duration::from_millis(16);

/// The fewest milliseconds between two collections the event stream asks for.
const COALESCE: Duration = Duration::from_secs(5);

/// How long a follower that ended is left before it is started again.
const RETRY: Duration = Duration::from_secs(30);

/// How long the page is given to end by itself after a signal.
const LAST_CALL: Duration = Duration::from_secs(1);

/// Run `majordomus mesh top`.
pub fn run(args: MeshTopArgs) -> Result<u8> {
    if args.watch && args.record.is_none() {
        return Ok(watch(args.interval.max(1)));
    }
    let cfg = top::config(&repository());
    if let Some(file) = &args.record {
        return Ok(record(&cfg, file));
    }
    let size = tty::size().unwrap_or(FALLBACK);
    let w = if args.width > 0 {
        args.width
    } else {
        size.0.saturating_sub(5).max(100)
    } - usize::from(args.diff_colour);
    let h = if args.height > 0 {
        args.height
    } else {
        size.1.saturating_sub(10).max(30)
    };
    let page = Page {
        zoom: args.zoom.map(crate::cli::MeshTopPanel::key),
        ..Page::default()
    };
    match top::overview(&cfg, true) {
        Ok(m) => {
            let depth = if args.colour {
                Depth::from_env(
                    std::env::var("COLORTERM").ok().as_deref(),
                    std::env::var_os("NO_COLOR").is_some(),
                )
            } else {
                Depth::None
            };
            let theme = Theme::new(depth);
            let buf = render::page(&m, &page, &theme, clamp(w), clamp(h));
            let mut lines = if args.colour {
                render::ansi(&buf)
            } else {
                plain(&buf)
            };
            if args.diff_colour {
                let marks: Vec<char> = plain(&buf).iter().map(|l| diff_mark(l)).collect();
                lines = lines
                    .iter()
                    .zip(marks)
                    .map(|(l, mark)| format!("{mark}{l}"))
                    .collect();
            }
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{}", lines.join("\n"));
            Ok(0)
        }
        Err(e) => {
            eprintln!("mesh top: the page could not be drawn: {e}");
            Ok(1)
        }
    }
}

/// A size in cells as the buffer takes it.
fn clamp(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// The repository watched: the checkout the command runs in, or the directory itself.
fn repository() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut cmd = std::process::Command::new("git");
    cmd.args(["rev-parse", "--show-toplevel"]).current_dir(&cwd);
    crate::process::run_bounded(&mut cmd, Duration::from_secs(10), Duration::from_millis(10))
        .ok()
        .filter(|o| o.status.is_some_and(|s| s.success()))
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or(cwd)
}

/// Write one collection to `file`.
fn record(cfg: &Config, file: &Path) -> u8 {
    let written = collect::collect(cfg).and_then(|c| {
        // a collection is plain data and always serialises
        let text = serde_json::to_string_pretty(&c).unwrap_or_default();
        std::fs::write(file, text + "\n").map_err(|e| format!("{}: {e}", file.display()))
    });
    match written {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("mesh top: the collection could not be recorded: {e}");
            1
        }
    }
}

/// What the collector is asked to do.
#[derive(Default)]
struct Control {
    kick: bool,
    paused: bool,
    quit: bool,
    /// When the collection an event asked for is due.
    due: Option<Instant>,
    /// When the last one an event asked for was.
    asked: Option<Instant>,
}

impl Control {
    /// Something happened on the mesh: a collection is due now, or [`COALESCE`] after the last
    /// one an event asked for. One already due answers this event too.
    fn event(&mut self, now: Instant) {
        if !self.paused && self.due.is_none() {
            self.due = Some(self.asked.map_or(now, |a| now.max(a + COALESCE)));
            self.asked = self.due;
        }
    }

    /// How long the collector waits before it looks again; nothing when a collection is due:
    /// at once when kicked, never while paused, else at `until` or when an event asked for it.
    fn wait(&self, now: Instant, until: Instant) -> Duration {
        if self.kick {
            Duration::ZERO
        } else if self.paused {
            Duration::from_secs(1)
        } else {
            self.due
                .map_or(until, |d| d.min(until))
                .saturating_duration_since(now)
        }
    }
}

/// What the collector hands the screen: one collection made into the model, or why not.
type Collected = std::result::Result<Overview, String>;

/// What the screen knows of the model.
#[derive(Default)]
struct Shared {
    model: Option<Overview>,
    at: Option<Instant>,
    error: Option<String>,
}

impl Shared {
    /// Take what the channel holds, at most 256 messages: the newest model wins.
    fn drain(&mut self, rx: &Receiver<Collected>) -> bool {
        let mut changed = false;
        for got in rx.try_iter().take(256) {
            changed = true;
            match got {
                Ok(m) => {
                    self.model = Some(m);
                    self.at = Some(Instant::now());
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            }
        }
        changed
    }

    /// The header's words: the countdown or PAUSED, a stale model, the collector's error and
    /// the filter.
    fn tags(&self, ui: &Ui, interval: u64) -> Vec<String> {
        let mut tags = Vec::new();
        let age = self.at.map_or(0, |a| a.elapsed().as_secs());
        if ui.paused {
            tags.push("PAUSED".into());
        } else {
            tags.push(format!("next {:>2}s", interval.saturating_sub(age)));
        }
        if self.model.is_some() && age > 2 * interval {
            tags.push(format!("STALE {}", ago(age as f64 * 1000.0)));
        }
        if let Some(e) = &self.error {
            tags.push(format!("collector {}", clip(e, 60)));
        }
        if let Some(host) = &ui.view.host {
            tags.push(format!("host={host}"));
        }
        tags
    }

    /// The machines WORK can be filtered by.
    fn hosts(&self) -> Vec<String> {
        let mut h: Vec<String> = self.model.as_ref().map_or_else(Vec::new, |m| {
            m.sessions.iter().map(|x| x.host.clone()).collect()
        });
        crate::order::canonical_strings(&mut h);
        h.dedup();
        h
    }
}

/// One frame of the watching page into `area` of `buf`.
fn frame(
    shared: &Shared,
    ui: &Ui,
    theme: &Theme,
    interval: u64,
    area: Rect,
    buf: &mut ratatui::buffer::Buffer,
) {
    if area.width < MIN.0 || area.height < MIN.1 {
        let small = render::too_small(theme, area.width, area.height);
        buf.merge(&small);
        return;
    }
    let tags = shared.tags(ui, interval);
    match &shared.model {
        Some(m) => render::render(m, &ui.page(tags), theme, area, buf),
        None => {
            let mut lines =
                vec![" collecting from the mesh, GitHub and every machine…".to_string()];
            lines.extend(tags.iter().skip(1).map(|t| format!(" {t}")));
            for (i, l) in lines.iter().enumerate() {
                buf.set_string(
                    area.x,
                    area.y + i as u16,
                    l,
                    theme.style(Role::Muted, false),
                );
            }
        }
    }
}

/// The plain lines of one frame, for a screen that is no terminal.
fn plain_frame(shared: &Shared, ui: &Ui, interval: u64, w: u16, h: u16) -> Vec<String> {
    let theme = Theme::new(Depth::None);
    let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, w, h));
    frame(shared, ui, &theme, interval, buf.area, &mut buf);
    plain(&buf)
}

/// The full screen, redrawn when something changed, until `q`, Ctrl-C or a signal ends it.
fn watch(interval: u64) -> u8 {
    let stop = Arc::new(AtomicBool::new(false));
    let suspend = Arc::new(AtomicBool::new(false));
    // before the first child is started: `process` takes a signal nobody has taken yet with a
    // handler that ends the process, and signal-hook would run that handler first
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        let _ = signal_hook::flag::register(s, Arc::clone(&stop));
    }
    let _ = signal_hook::flag::register(libc::SIGTSTP, Arc::clone(&suspend));
    let tty = tty::is_tty(libc::STDOUT_FILENO) && tty::is_tty(libc::STDIN_FILENO);
    {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || last_call(&stop, tty));
    }
    let cfg = top::config(&repository());
    let control = Arc::new((Mutex::new(Control::default()), Condvar::new()));
    let (tx, rx) = sync_channel::<Collected>(1024);
    {
        let control = Arc::clone(&control);
        let cfg = cfg.clone();
        std::thread::spawn(move || collector(&cfg, &control, &tx, interval));
    }
    // a recorded collection has no events to follow
    if cfg.replay.is_none() {
        let control = Arc::clone(&control);
        std::thread::spawn(move || follow(&cfg, &control, COALESCE, RETRY));
    }
    let code = if tty {
        screen(&rx, &control, &stop, &suspend, interval)
    } else {
        pipe(&rx, &stop, interval)
    };
    let (lock_, cv) = &*control;
    lock(lock_).quit = true;
    cv.notify_all();
    // the follower and a collection under way end with the page
    crate::process::kill_registered_groups();
    code
}

/// After a signal, end the process when the page has not: crossterm's reader never returns
/// once its terminal is gone, and a write nobody reads never does either.
fn last_call(stop: &AtomicBool, tty: bool) {
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(LAST_CALL);
    crate::process::kill_registered_groups();
    if tty {
        // on a thread of its own: the page may hold standard output in a write that blocks
        std::thread::spawn(leave);
        std::thread::sleep(Duration::from_millis(250));
    }
    std::process::exit(0);
}

/// With no terminal: print each changed frame as plain lines until a signal ends it or
/// nobody reads them any more (`| head`).
fn pipe(rx: &Receiver<Collected>, stop: &AtomicBool, interval: u64) -> u8 {
    let mut shared = Shared::default();
    let ui = Ui::default();
    let mut last = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        shared.drain(rx);
        let lines = plain_frame(&shared, &ui, interval, 160, 45);
        if lines != last {
            let mut out = std::io::stdout().lock();
            let written = writeln!(out, "{}", lines.join("\n"));
            if written.and_then(|()| out.flush()).is_err() {
                break;
            }
            last = lines;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    0
}

/// Take the terminal: raw mode, the alternate screen, no cursor, the mouse.
fn enter() {
    let _ = enable_raw_mode();
    let _ = execute!(
        std::io::stdout(),
        EnterAlternateScreen,
        cursor::Hide,
        EnableMouseCapture
    );
}

/// Give the terminal back as it was found.
fn leave() {
    let _ = execute!(
        std::io::stdout(),
        DisableMouseCapture,
        cursor::Show,
        LeaveAlternateScreen
    );
    let _ = disable_raw_mode();
}

/// The terminal is given back on every way out, a panic included.
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        leave();
    }
}

/// Give the terminal back before a panic is reported.
fn leave_on_panic() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        leave();
        hook(info);
    }));
}

/// The full screen on a terminal.
fn screen(
    rx: &Receiver<Collected>,
    control: &(Mutex<Control>, Condvar),
    stop: &AtomicBool,
    suspend: &AtomicBool,
    interval: u64,
) -> u8 {
    leave_on_panic();
    enter();
    let _guard = Guard;
    Terminal::new(CrosstermBackend::new(std::io::stdout())).map_or(1, |term| {
        page_loop(term, rx, control, stop, suspend, interval)
    })
}

/// The next terminal event within `wait`.
fn next_event(wait: Duration) -> Option<event::Event> {
    event::poll(wait)
        .unwrap_or(false)
        .then(event::read)
        .and_then(std::io::Result::ok)
}

/// Draw and answer events until `q`, Ctrl-C or a signal.
fn page_loop(
    mut term: Terminal<CrosstermBackend<std::io::Stdout>>,
    rx: &Receiver<Collected>,
    control: &(Mutex<Control>, Condvar),
    stop: &AtomicBool,
    suspend: &AtomicBool,
    interval: u64,
) -> u8 {
    let depth = Depth::detect();
    let (coloured, plain_theme) = (Theme::new(depth), Theme::new(Depth::None));
    let mut shared = Shared::default();
    let mut ui = Ui::default();
    let mut effects: EffectManager<u8> = EffectManager::default();
    let mut dirty = true;
    let mut last_second = u64::MAX;
    let mut last_frame = Instant::now();
    let mut previous: Vec<String> = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        if suspend.swap(false, Ordering::SeqCst) {
            pause_here(&mut term);
            dirty = true;
        }
        if shared.drain(rx) {
            dirty = true;
        }
        let second = shared.at.map_or(0, |a| a.elapsed().as_secs());
        if second != last_second {
            last_second = second;
            dirty = true;
        }
        let moving = effects.is_running();
        if dirty || moving {
            let theme = if ui.colour { &coloured } else { &plain_theme };
            let elapsed = last_frame.elapsed();
            last_frame = Instant::now();
            let mut rows: Vec<String> = Vec::new();
            let _ = execute!(std::io::stdout(), BeginSynchronizedUpdate);
            let _ = term.draw(|f| {
                let area = f.area();
                let buf = f.buffer_mut();
                frame(&shared, &ui, theme, interval, area, buf);
                rows = plain(buf);
                effects.process_effects(elapsed, buf, area);
            });
            let _ = execute!(std::io::stdout(), EndSynchronizedUpdate);
            highlight(&mut effects, &previous, &rows, theme);
            previous = rows;
            dirty = false;
        }
        let wait = if effects.is_running() {
            FRAME
        } else {
            Duration::from_millis(250)
        };
        let Some(ev) = next_event(wait) else {
            continue;
        };
        let hosts = shared.hosts();
        match step(&mut ui, &ev, &hosts, shared.model.as_ref()) {
            Effect::Quit => break,
            Effect::Suspend => suspend.store(true, Ordering::SeqCst),
            Effect::Refresh => {
                let (l, cv) = control;
                let mut c = lock(l);
                c.paused = ui.paused;
                c.kick = true;
                cv.notify_all();
            }
            Effect::Switch => {
                let size = term.get_frame().area();
                let body = Rect::new(0, 5, size.width, size.height.saturating_sub(6));
                let theme = if ui.colour { &coloured } else { &plain_theme };
                if let Some(c) = effect_colour(theme, Role::Line) {
                    effects.add_effect(lit(c, 300, body));
                }
            }
            Effect::Redraw | Effect::Ignore => {}
        }
        if matches!(ev, event::Event::Resize(..)) {
            let _ = term.clear();
        }
        dirty = true;
    }
    0
}

/// The colour of `role` for an effect: only a terminal that shows any RGB colour can show the
/// steps of a fade.
fn effect_colour(theme: &Theme, role: Role) -> Option<Color> {
    theme.colour(role).filter(|_| theme.depth == Depth::True)
}

/// `area` lit in `from` and fading to its own colours in `ms`. Text in the terminal's default
/// colour has no RGB value to fade to (tachyonfx would take it for black), so it stays lit
/// until the end.
fn lit(from: Color, ms: u32, area: Rect) -> tachyonfx::Effect {
    fx::effect_fn((), (ms, Interpolation::QuadOut), move |_, ctx, cells| {
        let alpha = ctx.alpha();
        cells.for_each_cell(|_, cell| {
            if cell.fg != Color::Reset {
                cell.fg = ColorSpace::Rgb.lerp(&from, &cell.fg, alpha);
            } else if alpha < 1.0 {
                cell.fg = from;
            }
        });
    })
    .with_area(area)
}

/// A row whose text changed since the last frame is lit in the accent and fades in 600 ms.
fn highlight(effects: &mut EffectManager<u8>, before: &[String], after: &[String], theme: &Theme) {
    if before.len() != after.len() {
        return;
    }
    let Some(accent) = effect_colour(theme, Role::Accent) else {
        return;
    };
    let changed = before
        .iter()
        .zip(after)
        .enumerate()
        // the header's clock changes every second and is not news
        .filter(|(y, (a, b))| *y > 4 && a != b)
        .take(32);
    for (y, (_, row)) in changed {
        let width = crate::environment::text::width(row) as u16;
        effects.add_effect(lit(accent, 600, Rect::new(0, y as u16, width, 1)));
    }
}

/// Give the terminal back and stop as Ctrl-Z does; take it again when continued.
fn pause_here(term: &mut Terminal<CrosstermBackend<std::io::Stdout>>) {
    leave();
    stop_as_ctrl_z();
    enter();
    let _ = term.clear();
}

/// Stop as SIGTSTP's default action does, until continued, and the whole process group with
/// this process, as the terminal's own Ctrl-Z would: the shell waits for the group's leader,
/// which is `just` under `just mesh-monitor`. The default action, not SIGSTOP
/// (which `signal_hook::low_level::emulate_default_handler` raises): in an orphaned process
/// group the kernel discards a SIGTSTP and this returns at once, where a SIGSTOP would stop
/// the page with nobody left to continue it.
fn stop_as_ctrl_z() {
    raise_by_default(libc::SIGTSTP);
}

/// Send `sig` to this process group under its default action, and restore the handler that
/// was installed once that returns. False, and nothing sent, when no default action can be
/// installed for `sig`.
fn raise_by_default(sig: libc::c_int) -> bool {
    // SAFETY: both sigaction structs are owned by this frame; the handler signal-hook
    // installed is restored exactly as it was, flags included, once the group continues.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        let mut dfl: libc::sigaction = std::mem::zeroed();
        dfl.sa_sigaction = libc::SIG_DFL;
        if libc::sigaction(sig, &dfl, &mut old) != 0 {
            return false;
        }
        libc::kill(0, sig);
        libc::sigaction(sig, &old, std::ptr::null_mut());
    }
    true
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Collect every `interval` seconds, at once when kicked, never while paused.
fn collector(
    cfg: &Config,
    control: &(Mutex<Control>, Condvar),
    tx: &SyncSender<Collected>,
    interval: u64,
) {
    loop {
        let got = top::overview(cfg, true);
        match tx.try_send(got) {
            // a full channel means the screen is behind: it takes the newest next time
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => return,
        }
        let mut c = lock(&control.0);
        let until = Instant::now() + Duration::from_secs(interval);
        while !c.quit {
            let left = c.wait(Instant::now(), until);
            if left.is_zero() {
                break;
            }
            c = control
                .1
                .wait_timeout(c, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        if c.quit {
            return;
        }
        c.kick = false;
        c.due = None;
    }
}

/// Follow the mesh's event stream (`majordomus monitor --follow`) and ask the collector for a
/// collection when something happens ([`Control::event`]): the page is current within seconds
/// of an event rather than within the interval. What a follower prints in its first `backlog`
/// is what happened before it started. One that ends is started again after `retry`. It leads
/// a process group of its own, which [`watch`] ends with the page.
fn follow(cfg: &Config, control: &(Mutex<Control>, Condvar), backlog: Duration, retry: Duration) {
    while !lock(&control.0).quit {
        let mut cmd = std::process::Command::new(&cfg.majordomus);
        cmd.args(["monitor", "--follow"])
            .current_dir(&cfg.repo)
            .env("PATH", &cfg.path)
            .env_remove("MAJORDOMUS_SHARE")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        let started = Instant::now();
        if let Ok((mut child, _group)) = crate::process::spawn_group(&mut cmd) {
            let out = child.stdout.take().into_iter();
            let lines = out.flat_map(|o| std::io::BufReader::new(o).split(b'\n'));
            for _ in lines.map_while(std::io::Result::ok) {
                if started.elapsed() >= backlog {
                    lock(&control.0).event(Instant::now());
                    control.1.notify_all();
                }
            }
            crate::process::kill_group(&mut child);
        }
        let c = lock(&control.0);
        drop(control.1.wait_timeout_while(c, retry, |c| !c.quit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_without_a_default_action_is_never_sent() {
        // 0 is no signal: sigaction refuses it, so nothing is sent to the group
        assert!(!raise_by_default(0));
    }

    #[test]
    fn a_frame_is_its_size_before_and_after_the_first_collection() {
        let ui = Ui::default();
        let mut s = Shared {
            error: Some("cannot read x".into()),
            ..Shared::default()
        };
        let f = plain_frame(&s, &ui, 60, 120, 40);
        assert_eq!(f.len(), 40);
        assert!(f[0].contains("collecting from the mesh"));
        assert!(f[1].contains("collector cannot read x"), "{}", f[1]);
        s.model = Some(Overview::default());
        s.at = Some(Instant::now());
        let help = Ui {
            help: true,
            paused: true,
            view: crate::mesh::top::panels::View {
                host: Some("alpha".into()),
                ..Default::default()
            },
            ..Ui::default()
        };
        let f = plain_frame(&s, &help, 60, 160, 45);
        assert_eq!(f.len(), 45);
        assert!(f.iter().all(|l| crate::mesh::top::draw::cells(l) == 160));
        assert!(
            f[1].contains("PAUSED") && f[1].contains("host=alpha"),
            "{}",
            f[1]
        );
        assert!(f.iter().any(|l| l.contains("[?] HELP")));
        assert!(f[44].starts_with("1-9/0"));
        s.at = Instant::now().checked_sub(Duration::from_secs(200));
        let f = plain_frame(&s, &ui, 60, 160, 45);
        assert!(
            f[1].contains("STALE 3m") && f[1].contains("next  0s"),
            "{}",
            f[1]
        );
        let small = plain_frame(&s, &ui, 60, 50, 12);
        assert!(small.join(" ").contains("needs 60×20"), "{small:?}");
    }

    #[test]
    fn the_newest_collection_wins_and_hosts_are_listed_once() {
        let (tx, rx) = sync_channel::<Collected>(4);
        let mut s = Shared::default();
        assert!(!s.drain(&rx));
        tx.send(Err("boom".into())).unwrap();
        let mut m = Overview::default();
        for host in ["bravo", "alpha", "bravo"] {
            m.sessions.push(crate::mesh::top::model::Session {
                host: host.into(),
                ..Default::default()
            });
        }
        tx.send(Ok(m)).unwrap();
        assert!(s.drain(&rx));
        assert!(s.error.is_none() && s.model.is_some());
        assert_eq!(s.hosts(), vec!["alpha".to_string(), "bravo".to_string()]);
    }

    #[test]
    fn a_changed_row_is_lit_and_the_clock_is_not() {
        let theme = Theme::new(Depth::True);
        let mut effects: EffectManager<u8> = EffectManager::default();
        let a: Vec<String> = (0..8).map(|i| format!("row {i}")).collect();
        let mut b = a.clone();
        b[1] = "clock".into();
        b[6] = "news".into();
        highlight(&mut effects, &a, &b, &theme);
        assert!(effects.is_running(), "the changed row fades");
        let mut quiet: EffectManager<u8> = EffectManager::default();
        highlight(&mut quiet, &a, &a[..3], &theme);
        highlight(&mut quiet, &a, &b, &Theme::new(Depth::None));
        let mut only_clock = a.clone();
        only_clock[1] = "clock".into();
        highlight(&mut quiet, &a, &only_clock, &theme);
        assert!(!quiet.is_running());
    }

    #[test]
    fn default_text_stays_lit_and_then_returns_and_only_truecolor_fades() {
        let area = Rect::new(0, 0, 2, 1);
        let (from, own) = (Color::Rgb(96, 165, 250), Color::Rgb(200, 100, 0));
        let mut effects: EffectManager<u8> = EffectManager::default();
        effects.add_effect(lit(from, 600, area));
        let mut after = |ms: u64| {
            let mut buf = ratatui::buffer::Buffer::empty(area);
            buf[(1, 0)].fg = own;
            effects.process_effects(Duration::from_millis(ms), &mut buf, area);
            (buf[(0, 0)].fg, buf[(1, 0)].fg)
        };
        let (default_text, coloured) = after(300);
        assert_eq!(default_text, from, "never a step towards black");
        assert!(coloured != from && coloured != own, "{coloured:?}");
        assert_eq!(after(300), (Color::Reset, own));
        for depth in [Depth::Ansi256, Depth::Ansi16, Depth::None] {
            assert_eq!(effect_colour(&Theme::new(depth), Role::Line), None);
        }
        assert!(effect_colour(&Theme::new(Depth::True), Role::Line).is_some());
    }

    #[test]
    fn an_event_is_answered_once_every_five_seconds_and_none_is_lost() {
        let t = Instant::now();
        let until = t + Duration::from_secs(60);
        let s = Duration::from_secs;
        let mut c = Control::default();
        assert_eq!(c.wait(t, until), s(60));
        c.event(t);
        assert_eq!(c.wait(t, until), Duration::ZERO, "the first is due at once");
        c.due = None;
        c.event(t + s(1));
        c.event(t + s(2));
        assert_eq!(
            c.wait(t + s(2), until),
            s(3),
            "the next is deferred, not lost"
        );
        c.paused = true;
        assert!(!c.wait(t + s(9), until).is_zero(), "never while paused");
        c.kick = true;
        assert!(c.wait(t, until).is_zero(), "at once when kicked");
        c.due = None;
        c.event(t + s(20));
        assert_eq!(c.due, None, "a paused page is asked for nothing");
    }

    /// A configuration of `majordomus`, whose collections fail at once.
    fn config(majordomus: &Path) -> Config {
        let program = majordomus.display().to_string();
        let env = move |k: &str| match k {
            "MESHMON_MAJORDOMUS" => Some(program.clone()),
            "MESHMON_REPLAY" => Some("/no/such/replay.json".to_string()),
            "PATH" => Some("/usr/bin:/bin".to_string()),
            _ => None,
        };
        Config::from_env(&env, Path::new("/"))
    }

    #[test]
    fn the_collector_ends_with_the_page() {
        let cfg = config(Path::new("/no/such/majordomus"));
        let control = (Mutex::new(Control::default()), Condvar::new());
        let (tx, rx) = sync_channel::<Collected>(4);
        lock(&control.0).quit = true;
        collector(&cfg, &control, &tx, 60);
        assert!(rx.try_recv().unwrap().is_err(), "one collection, then quit");
        drop(rx);
        lock(&control.0).quit = false;
        collector(&cfg, &control, &tx, 60);
    }

    #[test]
    fn a_follower_that_ends_is_started_again_and_its_lines_ask_for_a_collection() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("majordomus");
        let runs = dir.path().join("runs");
        let body = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\necho news\n",
            runs.display()
        );
        std::fs::write(&stub, body).unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (news, missing) = (config(&stub), config(Path::new("/no/such/majordomus")));
        let retry = Duration::from_millis(20);
        let control = (Mutex::new(Control::default()), Condvar::new());
        let backlog_only = (Mutex::new(Control::default()), Condvar::new());
        let started = || std::fs::read_to_string(&runs).map_or(0, |r| r.lines().count());
        let mut started_again = false;
        std::thread::scope(|s| {
            s.spawn(|| follow(&news, &control, Duration::ZERO, retry));
            s.spawn(|| follow(&news, &backlog_only, Duration::from_secs(600), retry));
            s.spawn(|| follow(&missing, &backlog_only, Duration::ZERO, retry));
            let end = Instant::now() + Duration::from_secs(60);
            while !started_again && Instant::now() < end {
                std::thread::sleep(retry);
                started_again = started() >= 6 && lock(&control.0).due.is_some();
            }
            for c in [&control, &backlog_only] {
                lock(&c.0).quit = true;
                c.1.notify_all();
            }
        });
        assert!(started_again, "started {} times", started());
        let asked = std::fs::read_to_string(&runs).unwrap();
        assert!(asked.lines().all(|l| l == "monitor --follow"), "{asked}");
        assert_eq!(lock(&backlog_only.0).due, None, "a backlog is not news");
    }

    #[test]
    fn a_panic_gives_the_terminal_back_and_is_still_reported() {
        static REPORTED: AtomicBool = AtomicBool::new(false);
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| REPORTED.store(true, Ordering::SeqCst)));
        leave_on_panic();
        let caught = std::panic::catch_unwind(|| panic!("on purpose"));
        drop(std::panic::take_hook());
        std::panic::set_hook(before);
        assert!(caught.is_err() && REPORTED.load(Ordering::SeqCst));
    }
}
