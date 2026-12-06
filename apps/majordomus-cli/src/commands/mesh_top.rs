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
use ratatui::Terminal;
use tachyonfx::{fx, EffectManager, Interpolation};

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

/// Run `majordomus mesh top`.
pub fn run(args: MeshTopArgs) -> Result<u8> {
    let cfg = top::config(&repository());
    if let Some(file) = &args.record {
        return Ok(record(&cfg, file));
    }
    if args.watch {
        return Ok(watch(cfg, args.interval.max(1)));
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
fn watch(cfg: Config, interval: u64) -> u8 {
    let stop = Arc::new(AtomicBool::new(false));
    let suspend = Arc::new(AtomicBool::new(false));
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        let _ = signal_hook::flag::register(s, Arc::clone(&stop));
    }
    let _ = signal_hook::flag::register(libc::SIGTSTP, Arc::clone(&suspend));
    let control = Arc::new((Mutex::new(Control::default()), Condvar::new()));
    let (tx, rx) = sync_channel::<Collected>(1024);
    {
        let control = Arc::clone(&control);
        let cfg = cfg.clone();
        std::thread::spawn(move || collector(&cfg, &control, &tx, interval));
    }
    {
        let control = Arc::clone(&control);
        std::thread::spawn(move || follow(&cfg, &control));
    }
    let tty = tty::is_tty(libc::STDOUT_FILENO) && tty::is_tty(libc::STDIN_FILENO);
    let code = if tty {
        screen(&rx, &control, &stop, &suspend, interval)
    } else {
        pipe(&rx, &stop, interval)
    };
    let (lock_, cv) = &*control;
    lock(lock_).quit = true;
    cv.notify_all();
    code
}

/// With no terminal: print each changed frame as plain lines until a signal ends it.
fn pipe(rx: &Receiver<Collected>, stop: &AtomicBool, interval: u64) -> u8 {
    let mut shared = Shared::default();
    let ui = Ui::default();
    let mut last = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        shared.drain(rx);
        let lines = plain_frame(&shared, &ui, interval, 160, 45);
        if lines != last {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{}", lines.join("\n"));
            let _ = out.flush();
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

/// The full screen on a terminal.
fn screen(
    rx: &Receiver<Collected>,
    control: &(Mutex<Control>, Condvar),
    stop: &AtomicBool,
    suspend: &AtomicBool,
    interval: u64,
) -> u8 {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        leave();
        hook(info);
    }));
    enter();
    let _guard = Guard;
    let Ok(mut term) = Terminal::new(CrosstermBackend::new(std::io::stdout())) else {
        return 1;
    };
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
                effects.process_effects(elapsed.into(), buf, area);
            });
            let _ = execute!(std::io::stdout(), EndSynchronizedUpdate);
            if theme.depth != Depth::None {
                highlight(&mut effects, &previous, &rows, theme);
            }
            previous = rows;
            dirty = false;
        }
        let wait = if effects.is_running() {
            FRAME
        } else {
            Duration::from_millis(250)
        };
        if !event::poll(wait).unwrap_or(false) {
            continue;
        }
        let Ok(ev) = event::read() else {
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
                if let Ok(size) = term.size() {
                    let body = Rect::new(0, 5, size.width, size.height.saturating_sub(6));
                    if let Some(c) = coloured.colour(Role::Line) {
                        effects.add_effect(
                            fx::fade_from_fg(c, (300, Interpolation::QuadOut)).with_area(body),
                        );
                    }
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

/// A row whose text changed since the last frame is lit in the accent and fades in 600 ms.
fn highlight(effects: &mut EffectManager<u8>, before: &[String], after: &[String], theme: &Theme) {
    if before.len() != after.len() {
        return;
    }
    let Some(accent) = theme.colour(Role::Accent) else {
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
        effects.add_effect(
            fx::fade_from_fg(accent, (600, Interpolation::QuadOut))
                .with_area(Rect::new(0, y as u16, width, 1)),
        );
    }
}

/// Give the terminal back and stop as Ctrl-Z does; take it again when continued.
fn pause_here(term: &mut Terminal<CrosstermBackend<std::io::Stdout>>) {
    leave();
    stop_as_ctrl_z();
    enter();
    let _ = term.clear();
}

/// Stop as SIGTSTP's default action does, until continued. The default action, not SIGSTOP
/// (which `signal_hook::low_level::emulate_default_handler` raises): in an orphaned process
/// group the kernel discards a SIGTSTP and this returns at once, where a SIGSTOP would stop
/// the page with nobody left to continue it.
fn stop_as_ctrl_z() {
    // SAFETY: both sigaction structs are owned by this frame; the handler signal-hook
    // installed is restored exactly as it was, flags included, after the raise returns.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        let mut dfl: libc::sigaction = std::mem::zeroed();
        dfl.sa_sigaction = libc::SIG_DFL;
        if libc::sigaction(libc::SIGTSTP, &dfl, &mut old) == 0 {
            libc::raise(libc::SIGTSTP);
            libc::sigaction(libc::SIGTSTP, &old, std::ptr::null_mut());
        }
    }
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
        while !c.quit && !c.kick && (c.paused || Instant::now() < until) {
            let left = until
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(200));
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
    }
}

/// Follow the mesh's event stream (`majordomus monitor --follow`) and kick the collector
/// when something happens, at most once every [`COALESCE`]: the page is current within
/// seconds of an event rather than within the interval.
fn follow(cfg: &Config, control: &(Mutex<Control>, Condvar)) {
    let mut cmd = std::process::Command::new(&cfg.majordomus);
    cmd.args(["monitor", "--follow"])
        .current_dir(&cfg.repo)
        .env("PATH", &cfg.path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    let Some(out) = child.stdout.take() else {
        return;
    };
    let mut last = Instant::now();
    for line in std::io::BufReader::new(out).lines() {
        if line.is_err() || lock(&control.0).quit {
            break;
        }
        if last.elapsed() >= COALESCE {
            last = Instant::now();
            let mut c = lock(&control.0);
            if !c.paused {
                c.kick = true;
                control.1.notify_all();
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
