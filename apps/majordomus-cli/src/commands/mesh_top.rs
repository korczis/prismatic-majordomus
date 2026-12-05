//! `majordomus mesh top`: the whole mesh on one page of the terminal (I4993).
//!
//! It draws the model of the capability `mesh.overview` ([`crate::mesh::top`]): every
//! machine with its load, memory and disk, every runtime, session and claim, the pull
//! requests and CI runs, the findings ranked by severity, trends a minute apart and the log
//! of what changed. Read-only.
//!
//! - `mesh top` prints one plain page sized to the calling terminal, less the margins a chat
//!   transcript needs; `--width` and `--height` set it exactly, `--zoom K` shows one panel,
//!   `--colour` adds ANSI colour and `--diff-colour` marks each line for a ```` ```diff ````
//!   block (`-` red, `+` green, only on lines one box wide).
//! - `mesh top --watch` takes the full screen and redraws in place every second, collecting
//!   every `--interval` seconds on a thread of its own; its keys are in
//!   [`crate::mesh::top::keys`] and its terminal handling in [`crate::mesh::top::term`].
//! - `mesh top --record FILE` writes one collection as JSON, which `MESHMON_REPLAY=FILE`
//!   draws again.
//!
//! Exit codes: 0 drawn; 1 the page could not be drawn (a replay that cannot be read) or the
//! recording could not be written, said on stderr in one line.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::cli::MeshTopArgs;
use crate::error::Result;
use crate::mesh::top::collect::{self, Config};
use crate::mesh::top::colour::{colourise, diff_mark, Depth};
use crate::mesh::top::draw::{ago, clip, fit};
use crate::mesh::top::keys::{key, Effect, Ui, FOOTER};
use crate::mesh::top::layout::{boxed, page};
use crate::mesh::top::model::Overview;
use crate::mesh::top::panels::{header, View, HELP};
use crate::mesh::top::{self, term};

/// The page size when neither the caller nor any terminal says one.
const FALLBACK: (usize, usize) = (187, 53);

/// Run `majordomus mesh top`.
pub fn run(args: MeshTopArgs) -> Result<u8> {
    let cfg = top::config(&repository());
    let depth = Depth::from_colorterm(std::env::var("COLORTERM").ok().as_deref());
    if let Some(file) = &args.record {
        return Ok(record(&cfg, file));
    }
    if args.watch {
        return Ok(watch(cfg, args.interval.max(1), depth));
    }
    let size = term::size().unwrap_or(FALLBACK);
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
    let zoom = args.zoom.map(crate::cli::MeshTopPanel::key);
    match top::overview(&cfg, true) {
        Ok(m) => {
            let mut lines = page(&m, &View::default(), w, h, zoom, &[], None);
            if args.colour {
                lines = colourise(&lines, false, depth);
            }
            if args.diff_colour {
                lines = lines
                    .iter()
                    .map(|l| format!("{}{l}", diff_mark(&strip_or(l))))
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

/// A line as it reads without its colour.
fn strip_or(line: &str) -> String {
    crate::mesh::top::colour::strip(line)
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

/// What the collector thread hands the screen.
#[derive(Default)]
struct Shared {
    model: Option<Overview>,
    at: Option<Instant>,
    error: Option<String>,
    kick: bool,
    paused: bool,
    quit: bool,
}

/// One frame of the watching page, `w` × `h` cells, plain.
fn frame(ui: &Ui, shared: &Shared, w: usize, h: usize, interval: u64) -> Vec<String> {
    let mut tags = Vec::new();
    if let Some(e) = &shared.error {
        tags.push(format!("collector {}", clip(e, 60)));
    }
    let Some(m) = &shared.model else {
        let mut body = vec![clip(
            " collecting from the mesh, GitHub and every machine…",
            w,
        )];
        body.extend(tags.iter().map(|t| clip(&format!(" {t}"), w)));
        body.resize(h, String::new());
        return body.iter().map(|l| fit(l, w)).collect();
    };
    let age = shared.at.map_or(0, |a| a.elapsed().as_secs());
    if shared.paused {
        tags.insert(0, "PAUSED".into());
    } else {
        tags.insert(0, format!("next {:>2}s", interval.saturating_sub(age)));
    }
    if age > 2 * interval {
        tags.push(format!("STALE {}", ago(age as f64 * 1000.0)));
    }
    if let Some(host) = &ui.view.host {
        tags.push(format!("host={host}"));
    }
    let lines = if ui.help {
        let mut body = header(m, w, &tags);
        let help: Vec<String> = HELP.iter().map(|l| l.to_string()).collect();
        body.extend(boxed("[?] HELP", &help, w));
        body.resize(h.saturating_sub(1), " ".repeat(w));
        body.truncate(h.saturating_sub(1));
        body.push(fit(FOOTER, w));
        body
    } else {
        page(m, &ui.view, w, h, ui.zoom, &tags, Some(FOOTER))
    };
    lines.iter().map(|l| fit(l, w)).collect()
}

/// The full screen, redrawn every second, until `q` or a signal ends it.
fn watch(cfg: Config, interval: u64, depth: Depth) -> u8 {
    term::catch_signals();
    let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
    {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || collector(&cfg, &shared, interval));
    }
    let mut screen = term::Screen::take(std::io::stdout(), libc::STDIN_FILENO);
    let mut ui = Ui::default();
    let mut last: Vec<String> = Vec::new();
    while !term::stopping() {
        if term::suspending() {
            screen.leave();
            term::stop_here();
            screen.enter();
            last.clear();
        }
        if term::resized() {
            last.clear();
        }
        let (cols, rows) = term::fd_size(libc::STDOUT_FILENO).unwrap_or((120, 50));
        let (w, h) = (
            cols.saturating_sub(2).max(40),
            rows.saturating_sub(1).max(10),
        );
        let (plain, hosts) = {
            let s = lock(&shared.0);
            let hosts: Vec<String> = s.model.as_ref().map_or_else(Vec::new, |m| {
                let mut h: Vec<String> = m.sessions.iter().map(|x| x.host.clone()).collect();
                crate::order::canonical_strings(&mut h);
                h.dedup();
                h
            });
            (frame(&ui, &s, w, h, interval), hosts)
        };
        let shown = if ui.colour {
            colourise(&plain, true, depth)
        } else {
            plain
        };
        if shown != last {
            screen.draw(&shown);
            last = shown;
        }
        if !screen.keys() {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let Some(input) = term::read_key(libc::STDIN_FILENO, Duration::from_millis(1000)) else {
            continue;
        };
        match key(&mut ui, &input, &hosts) {
            Effect::Quit => break,
            Effect::Refresh => {
                let mut s = lock(&shared.0);
                s.paused = ui.paused;
                s.kick = true;
                shared.1.notify_all();
            }
            Effect::Redraw | Effect::Ignore => {}
        }
        last.clear();
    }
    let mut s = lock(&shared.0);
    s.quit = true;
    shared.1.notify_all();
    0
}

fn lock(m: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Collect every `interval` seconds, at once when kicked, never while paused.
fn collector(cfg: &Config, shared: &(Mutex<Shared>, Condvar), interval: u64) {
    loop {
        let got = top::overview(cfg, true);
        let mut s = lock(&shared.0);
        match got {
            Ok(m) => {
                s.model = Some(m);
                s.at = Some(Instant::now());
                s.error = None;
            }
            Err(e) => s.error = Some(e),
        }
        let until = Instant::now() + Duration::from_secs(interval);
        while !s.quit && !s.kick && (s.paused || Instant::now() < until) {
            let left = until
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(200));
            s = shared
                .1
                .wait_timeout(s, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        if s.quit {
            return;
        }
        s.kick = false;
    }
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
        let f = frame(&ui, &s, 120, 40, 60);
        assert_eq!(f.len(), 40);
        assert!(f[0].contains("collecting from the mesh"));
        assert!(f[1].contains("collector cannot read x"));
        s.model = Some(Overview::default());
        s.at = Some(Instant::now());
        s.paused = true;
        let help = Ui {
            help: true,
            view: View {
                host: Some("alpha".into()),
                ..View::default()
            },
            ..Ui::default()
        };
        let f = frame(&help, &s, 160, 45, 60);
        assert_eq!(f.len(), 45);
        assert!(f.iter().all(|l| crate::mesh::top::draw::cells(l) == 160));
        assert!(
            f[1].contains("PAUSED") && f[1].contains("host=alpha"),
            "{}",
            f[1]
        );
        assert!(f.iter().any(|l| l.contains("[?] HELP")));
        assert!(f[44].starts_with("1-9/0"));
        s.paused = false;
        s.at = Instant::now().checked_sub(Duration::from_secs(200));
        let f = frame(&ui, &s, 160, 45, 60);
        assert!(
            f[1].contains("STALE 3m") && f[1].contains("next  0s"),
            "{}",
            f[1]
        );
    }
}
