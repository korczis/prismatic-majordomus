//! `majordomus mesh top` end to end (I4993): the executable, its sources replaced by stubs on
//! `PATH` that print the invented fixture under `test/fixtures/mesh-monitor` (machines alpha
//! to golf, nothing real), so that every page is a function of the fixture and needs no
//! mesh, network or GitHub. The watching page runs in a pseudo-terminal and is driven by
//! its keys and by signals.

use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;

const BIN: &str = env!("CARGO_BIN_EXE_majordomus");

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/mesh-monitor")
}

/// A scratch directory with the stubs, a repository with a release tag behind master, a
/// home with an installed release, and a state directory.
struct Bench {
    dir: tempfile::TempDir,
}

const MAJORDOMUS_STUB: &str = r#"#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) echo "not json"; exit 1;; esac
case "${STUB_ODD:-no} $1 $2" in "yes mesh peers") echo "[]"; exit 0;; esac
case "$1 $2" in
  "mesh peers") cat "$F/peers.json";;
  "mesh nodes") cat "$F/nodes.json";;
  "mesh status") cat "$F/status.json";;
  "mesh state") cat "$F/state.json";;
  "monitor --since") cat "$F/monitor.json";;
  "blackboard --format") cat "$F/blackboard.json";;
  "decision list") cat "$F/decisions.txt";;
  "monitor --follow") [ -z "${STUB_FOLLOW:-}" ] || { echo $$ > "$STUB_FOLLOW"; exec sleep 300; };;
esac
"#;

const GH_STUB: &str = r#"#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) exit 1;; esac
case "${STUB_ODD:-no} $1 $2" in "yes pr list") echo "[{}]"; exit 0;; esac
case "$1 $2" in
  "pr list") cat "$F/prs.json";;
  "run list") case " $* " in *" queued "*) cat "$F/queued.json";; *) cat "$F/runs.json";; esac;;
  "api repos/{owner}/{repo}/commits/master") cat "$F/master.json";;
  "api repos/{owner}/{repo}/actions/runners") cat "$F/runners.json";;
  "repo view") echo "${STUB_TRUNK:-master}";;
  "api repos/{owner}/{repo}/releases/latest")
    [ "${STUB_RELEASE:-ok}" = ok ] || { echo '{"message":"Not Found","status":"404"}'; exit 1; }
    echo v1.4.0;;
  "api repos/{owner}/{repo}/compare/v1.4.0...master") echo 3;;
esac
"#;

const SSH_STUB: &str = r#"#!/bin/sh
case "${STUB_SSH:-ok} $5" in
  "ok bravo") cat "$F/ssh-bravo.txt";;
  "ok delta") echo "Host key verification failed." >&2; exit 255;;
  "ok echo") echo "Permission denied (publickey)." >&2; exit 255;;
  "ok "*) echo "ssh: connect to host $5: Connection timed out" >&2; exit 255;;
  "bad "*) printf 'x\ny\nz\nw\nv\n';;
  "slow "*) sleep 14;;
  *) exit 255;;
esac
"#;

impl Bench {
    fn new() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let b = Bench { dir };
        for d in ["bin", "home/.local/bin", "state", "repo"] {
            std::fs::create_dir_all(b.path(d)).unwrap();
        }
        b.stub("home/.local/bin/majordomus", MAJORDOMUS_STUB);
        b.stub("bin/gh", GH_STUB);
        b.stub("bin/ssh", SSH_STUB);
        b.stub("bin/tailscale", "#!/bin/sh\ncat \"$F/tailscale.txt\"\n");
        b.stub(
            "bin/memory_pressure",
            "#!/bin/sh\n[ \"${STUB_MEM:-ok}\" = ok ] && echo \"System-wide memory free percentage: 25%\"\nexit 0\n",
        );
        b.stub(
            "bin/sysctl",
            "#!/bin/sh\n[ \"${STUB_MEM:-ok}\" = ok ] && [ \"$2\" = kern.boottime ] && echo \"{ sec = $(( $(date +%s) - 3600 )), usec = 0 }\"\nexit 0\n",
        );
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .args(args)
                .current_dir(b.path("repo"))
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q", "."]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&["tag", "v1.4.0"]);
        git(&[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "two: the newest commit",
        ]);
        git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
        b
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn stub(&self, rel: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        let p = self.path(rel);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `mesh top` as the case runs it: the stubs first on PATH, the fixture's machine.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if k.starts_with("MAJORDOMUS_") || k.starts_with("MESHMON_") || k == "XDG_STATE_HOME" {
                c.env_remove(k);
            }
        }
        let path = format!(
            "{}:{}",
            self.path("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        c.args(["mesh", "top"])
            .args(args)
            .current_dir(self.dir.path())
            .env("HOME", self.path("home"))
            .env("PATH", path)
            .env("F", fixtures())
            .env("MESHMON_REPO", self.path("repo"))
            .env("MESHMON_STATE", self.path("state"))
            .env("MESHMON_SSH", "bravo")
            .env("MESHMON_ALIASES", "charlie=c3")
            .env("MESHMON_PROC", fixtures().join("proc"))
            .env_remove("COLORTERM");
        c
    }

    fn page(&self, args: &[&str], env: &[(&str, &str)]) -> (String, String, i32) {
        let mut c = self.cmd(args);
        for (k, v) in env {
            c.env(k, v);
        }
        let out = c.output().unwrap();
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
            out.status.code().unwrap_or(-1),
        )
    }
}

/// A line with its ANSI codes taken out.
fn strip(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Terminal cells, as the page counts them.
fn cells(s: &str) -> usize {
    majordomus_cli::environment::text::width(s)
}

fn assert_size(page: &str, w: usize, h: usize) {
    let lines: Vec<&str> = page.lines().collect();
    assert_eq!(lines.len(), h, "{page}");
    for l in &lines {
        assert_eq!(cells(l), w, "{l:?}");
    }
}

#[test]
fn one_page_of_every_size_names_every_finding_and_every_panel_zooms() {
    let b = Bench::new();
    // a coordinator's acts, and two earlier minutes so that trends and sparklines draw
    std::fs::write(
        b.path("state/coordination.log"),
        "12:00 landed #3400\n12:05 asked bravo\n",
    )
    .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let hist: String = (2..5u64)
        .rev()
        .map(|k| {
            format!(
                "{{\"t\": {}, \"sessions\": {}, \"rt_live\": 4, \"claims\": 8, \"accepted\": {}, \"prs\": 5, \"load\": {{\"bravo\": {}.0}}, \"rtt\": {{\"bravo\": 40.0, \"c3\": null}}}}\n",
                now - 60 * k,
                4 + k,
                50_000 - 900 * k,
                20 + k
            )
        })
        .collect();
    std::fs::write(
        b.path("state/history.jsonl"),
        format!("{{\"t\": 1, \"sess\n[1, 2]\n{hist}"),
    )
    .unwrap();

    // a page too short for its header is cut, not a crash
    for h in [1, 2] {
        let (page, err, code) = b.page(&["--width", "100", "--height", &h.to_string()], &[]);
        assert_eq!(code, 0, "{err}");
        assert_size(&page, 100, h);
    }
    for (w, h) in [(182, 43), (236, 58), (150, 30), (118, 40), (100, 30)] {
        let (page, err, code) = b.page(
            &["--width", &w.to_string(), "--height", &h.to_string()],
            &[],
        );
        assert_eq!(code, 0, "{err}");
        assert_size(&page, w, h);
        assert!(
            !page.contains('\x1b'),
            "a peer's text never reaches the terminal as a control"
        );
        if w == 182 {
            for want in [
                "MAJORDOMUS MESH MONITOR",
                "■ CRITICAL",
                "[n] NOW",
                "[1] MACHINES",
                "[b] BLACKBOARD",
                "[4] TRENDS",
                "[7] GITHUB",
                "[8] WORK IN FLIGHT",
                "★ alpha",
                " c3 ",
                "tailnet offline 1: foxtrot",
                "RELEASE v1.4.0+3",
                "Write the release notes",
                "FOR YOU 2",
                "Translate 日本語",
                "⚠ key refused",
            ] {
                assert!(page.contains(want), "{want} is missing:\n{page}");
            }
        }
        if w == 100 {
            assert!(page.contains("[n] NOW"), "{page}");
            assert!(
                !page.contains("[0] SPARKLINES"),
                "the least important panel goes first"
            );
        }
    }

    let (health, _, _) = b.page(&["--zoom", "2", "--width", "182", "--height", "60"], &[]);
    for want in [
        "ci     master failed: ci (run 0,",
        "claims 1 conflicted",
        "load   bravo: 25.0 on 8 cores",
        "disk   bravo: 5 GiB free",
        "memory bravo: 94% used",
        "absent golf: 1 runtime, newest v1.4.0 since 19:58Z",
        "probe  delta: no load, memory or disk (host key unknown)",
        "probe  echo: no load, memory or disk (key refused)",
        "idle   1 task sessions opened over a day ago",
        "stale  1 expired runtimes",
        "stale  1 superseded runtimes",
        "old    present runtimes on 1.3.0",
        "claims 3 suspended",
        "blocked alpha/board-p3: asks the owner a question",
        "blocked alpha/board-p4: waits on a person",
        "stalled 1 sessions hold 3 claims",
        "board  the blackboard could not read every source",
        "master has not moved for",
    ] {
        assert!(health.contains(want), "{want} is missing:\n{health}");
    }
    for k in "1234567890knhba".chars() {
        let (z, _, _) = b.page(
            &["--zoom", &k.to_string(), "--width", "160", "--height", "40"],
            &[],
        );
        assert!(
            z.lines().nth(4).unwrap().starts_with(&format!("╭─ [{k}] ")),
            "{z}"
        );
        assert_size(&z, 160, 40);
    }
    let zoom = |k: &str| {
        b.page(&["--zoom", k, "--width", "160", "--height", "60"], &[])
            .0
    };
    let coop = zoom("6");
    assert!(coop.contains("review   feature/example → bravo"), "{coop}");
    assert!(
        coop.contains("handover feature/handed I0001 from c3"),
        "{coop}"
    );
    let signals = zoom("9");
    assert!(signals.contains("» mesh   review_requested"), "{signals}");
    assert!(signals.contains("×2 board-p9, board-p8"), "{signals}");
    assert!(
        signals.contains("×3 telemetry"),
        "a workflow's runs fold into one line: {signals}"
    );
    let coord = zoom("k");
    assert!(coord.contains("CI queue 1 waiting, oldest"), "{coord}");
    assert!(coord.contains("· 12:05 asked bravo"), "{coord}");
    let work = zoom("8");
    assert!(
        work.contains("z alpha"),
        "an idle task session folds into one line: {work}"
    );
    assert!(
        work.contains("~ c3"),
        "a task session's age comes from its start: {work}"
    );
    assert!(zoom("0").contains("load bravo"));
    assert!(zoom("b").contains("✗ incomplete · 2 checkouts"));
    assert!(zoom("3").contains("refused stale 3 · version 1"));
    let auto = zoom("a");
    for want in [
        "runners  2/3 online · 1 busy · 1 runs queued",
        "○ delta-1      offline  gpu",
        "decisions 2 recorded, newest first",
        "· 2026-12-02 — The aggregate ci job runs on the self-hosted runners",
        "servers on this machine",
    ] {
        assert!(auto.contains(want), "{want} is missing:\n{auto}");
    }
    assert!(health.contains("runner delta-1 offline"), "{health}");
    let (_, _, _) = b.page(&[], &[]);

    // a second minute that differs from the first is a change, which NOW and CHANGES show
    let last = std::fs::read_to_string(b.path("state/last.json")).unwrap();
    let mut facts: serde_json::Value = serde_json::from_str(&last).unwrap();
    facts["prs"]["9"] = "an older change".into();
    facts["master"] = serde_json::json!(["0000000", "older"]);
    std::fs::write(b.path("state/last.json"), facts.to_string()).unwrap();
    let (now_page, _, _) = b.page(&["--zoom", "h", "--width", "160", "--height", "40"], &[]);
    assert!(
        now_page.contains("+ PR #9 merged or closed: an older change"),
        "{now_page}"
    );
    assert!(
        now_page.contains("+ master moved to abc1234def"),
        "{now_page}"
    );
}

#[test]
fn the_trunk_is_derived_from_the_remote_then_github_and_never_assumed() {
    let b = Bench::new();
    let zoom = |k: &str, env: &[(&str, &str)]| {
        let (page, err, code) = b.page(&["--zoom", k, "--width", "160", "--height", "40"], env);
        assert_eq!(code, 0, "{err}");
        page
    };
    // the remote names no trunk and GitHub says main: the fixture's runs on master judge nothing
    let on_main = [("STUB_TRUNK", "main")];
    let health = zoom("2", &on_main);
    assert!(
        !health.contains("master failed") && !health.contains("main failed"),
        "{health}"
    );
    assert!(
        zoom("7", &on_main).contains("│ main "),
        "the trunk by its name"
    );
    // MESHMON_TRUNK names it outright
    let named = zoom("2", &[("MESHMON_TRUNK", "main")]);
    assert!(!named.contains("master failed"), "{named}");
    // the remote's origin/HEAD outranks GitHub
    let ok = Command::new("git")
        .args([
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/master",
        ])
        .current_dir(b.path("repo"))
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let health = zoom("2", &on_main);
    assert!(health.contains("ci     master failed"), "{health}");
}

#[test]
fn colour_moves_nothing_and_a_transcript_marks_only_one_box_lines() {
    let b = Bench::new();
    let rec = b.path("rec.json");
    let (_, err, code) = b.page(&["--record", rec.to_str().unwrap()], &[]);
    assert_eq!(code, 0, "{err}");
    // one sample each: a state directory that cannot be made keeps no history between runs
    std::fs::write(b.path("afile"), "").unwrap();
    let nowhere = b.path("afile/state");
    let replay = [
        ("MESHMON_REPLAY", rec.to_str().unwrap()),
        ("MESHMON_STATE", nowhere.to_str().unwrap()),
    ];
    let (plain, _, _) = b.page(&["--width", "182", "--height", "43"], &replay);
    for colorterm in ["truecolor", "xterm"] {
        let mut env = replay.to_vec();
        env.push(("COLORTERM", colorterm));
        let (coloured, _, _) = b.page(&["--colour", "--width", "182", "--height", "43"], &env);
        assert!(coloured.contains("\x1b["), "--colour printed no ANSI code");
        let stripped: Vec<String> = coloured.lines().map(strip).collect();
        assert_eq!(
            stripped,
            plain.lines().collect::<Vec<_>>(),
            "colour moved a character"
        );
    }
    let (diff, _, _) = b.page(
        &["--diff-colour", "--width", "182", "--height", "43"],
        &replay,
    );
    assert_size(&diff, 182, 43);
    for l in diff.lines() {
        let mark = l.chars().next().unwrap();
        assert!(matches!(mark, ' ' | '+' | '-'), "{l}");
        if mark != ' ' {
            assert_eq!(
                l[1..].matches('│').count(),
                2,
                "only a one-box line is marked: {l}"
            );
        }
    }
    assert!(diff.lines().any(|l| l.starts_with("-│ ■ CRIT")), "{diff}");
    // a replay with no time is drawn as of now
    let mut c: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&rec).unwrap()).unwrap();
    c.as_object_mut().unwrap().remove("at");
    let no_at = b.path("no-at.json");
    std::fs::write(&no_at, c.to_string()).unwrap();
    let (p, _, code) = b.page(
        &["--width", "160", "--height", "40"],
        &[("MESHMON_REPLAY", no_at.to_str().unwrap())],
    );
    assert_eq!(code, 0);
    assert!(p.contains("★ alpha"));
}

#[test]
fn sources_that_fail_are_findings_and_never_a_crash() {
    let b = Bench::new();
    let (fail, _, code) = b.page(
        &["--zoom", "2", "--width", "160", "--height", "40"],
        &[
            ("STUB_FAIL", "state"),
            ("STUB_SSH", "bad"),
            ("STUB_MEM", "none"),
            ("MESHMON_PROC", "/no/such/proc"),
        ],
    );
    assert_eq!(code, 0);
    assert!(fail.contains("source state did not answer"), "{fail}");
    assert!(fail.contains("(unreadable answer)"), "{fail}");
    // gh answers nothing: master comes from the local origin/master
    let (local, _, _) = b.page(
        &["--width", "182", "--height", "43"],
        &[("STUB_FAIL", "api"), ("STUB_SSH", "none")],
    );
    assert!(local.contains("RELEASE v1.4.0+1"), "{local}");
    // gh prints GitHub's error body and fails: that is no release
    let (none, _, _) = b.page(
        &["--width", "182", "--height", "43"],
        &[("STUB_RELEASE", "none")],
    );
    assert!(none.contains("RELEASE ?+?"), "{none}");
    assert!(!none.contains("Not Found"), "{none}");
    // nothing answers at all: no majordomus, no gh, a directory that is not a repository
    let (down, _, _) = b.page(
        &["--zoom", "2", "--width", "150", "--height", "40"],
        &[
            ("STUB_FAIL", "list"),
            ("HOME", "/nonexistent"),
            ("MESHMON_REPO", "/nonexistent"),
        ],
    );
    assert!(down.contains("mesh DOWN"), "{down}");
    assert!(down.contains("source peers did not answer"), "{down}");
    // a source that answers with the wrong shape answers nothing
    let (odd, _, code) = b.page(
        &["--zoom", "7", "--width", "160", "--height", "40"],
        &[("STUB_ODD", "yes")],
    );
    assert_eq!(code, 0);
    assert!(odd.contains("unknown"), "{odd}");
    // nowhere to keep the history: the page is drawn and nothing is remembered
    std::fs::write(b.path("afile"), "").unwrap();
    let (p, _, _) = b.page(
        &[],
        &[("MESHMON_STATE", b.path("afile/state").to_str().unwrap())],
    );
    assert!(p.contains("[1] MACHINES"));
    // a replay that cannot be read: one line that names it, on stderr
    let (_, err, code) = b.page(&[], &[("MESHMON_REPLAY", "/no/such/replay.json")]);
    assert_eq!(code, 1);
    assert!(
        err.starts_with("mesh top: the page could not be drawn: cannot read"),
        "{err}"
    );
    std::fs::write(b.path("broken.json"), "{").unwrap();
    let (_, err, code) = b.page(
        &[],
        &[("MESHMON_REPLAY", b.path("broken.json").to_str().unwrap())],
    );
    assert_eq!(code, 1, "{err}");
    let (_, err, code) = b.page(&["--record", "/no/such/dir/rec.json"], &[]);
    assert_eq!(code, 1);
    assert!(err.contains("could not be recorded"), "{err}");
    // ssh missing from PATH: the system's programs without it, since macOS and most Linux
    // images ship /usr/bin/ssh; and one that never answers
    let no_ssh = b.path("no-ssh");
    std::fs::create_dir_all(&no_ssh).unwrap();
    for dir in ["/usr/bin", "/bin"] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name() != "ssh" {
                // the first directory's program wins, as it would on PATH
                let _ = std::os::unix::fs::symlink(e.path(), no_ssh.join(e.file_name()));
            }
        }
    }
    let (p, _, _) = b.page(
        &["--zoom", "2", "--width", "160", "--height", "40"],
        &[("PATH", no_ssh.to_str().unwrap()), ("MESHMON_SSH", "bravo")],
    );
    assert!(p.contains("(ssh failed)"), "{p}");
    let (p, _, _) = b.page(
        &["--zoom", "2", "--width", "160", "--height", "40"],
        &[("STUB_SSH", "slow"), ("MESHMON_SSH", "")],
    );
    assert!(p.contains("(timeout)"), "{p}");
}

/// A pseudo-terminal of 190 × 50: the controller and the terminal.
fn pty() -> (OwnedFd, OwnedFd) {
    let (mut c, mut t) = (0, 0);
    let mut ws = libc::winsize {
        ws_row: 50,
        ws_col: 190,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut c,
            &mut t,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            // raw mutable pointers: Linux declares these two const and macOS mutable
            &raw mut ws,
        )
    };
    assert_eq!(rc, 0);
    // no child holds the controller open: closing it here hangs the terminal up
    for fd in [c, t] {
        assert_eq!(
            unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) },
            0
        );
    }
    unsafe { (OwnedFd::from_raw_fd(c), OwnedFd::from_raw_fd(t)) }
}

/// Start `cmd` as the leader of a session whose terminal is `tty`.
fn start_on(mut cmd: Command, tty: OwnedFd) -> Child {
    cmd.stdin(Stdio::from(tty.try_clone().unwrap()))
        .stdout(Stdio::from(tty.try_clone().unwrap()))
        .stderr(Stdio::from(tty));
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    cmd.spawn().unwrap()
}

/// Run `cmd` on a terminal of its own: everything it writes is gathered.
fn on_pty(cmd: Command) -> (Child, OwnedFd, Arc<Mutex<Vec<u8>>>) {
    let (ctl, tty) = pty();
    let child = start_on(cmd, tty);
    let buf = Arc::new(Mutex::new(Vec::new()));
    let mut reader = std::fs::File::from(ctl.try_clone().unwrap());
    let sink = Arc::clone(&buf);
    std::thread::spawn(move || {
        let mut chunk = [0u8; 65536];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    (child, ctl, buf)
}

fn text(buf: &Arc<Mutex<Vec<u8>>>) -> String {
    String::from_utf8_lossy(&buf.lock().unwrap()).into_owned()
}

fn wait_for(buf: &Arc<Mutex<Vec<u8>>>, what: &str, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if text(buf).contains(what) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never appeared:\n{}", text(buf));
}

/// The screen a terminal shows after `bytes`: as much of a VT100 as ratatui's backend speaks.
/// The backend writes only the cells that changed since its last frame, so a word on the
/// screen is not a word in the byte stream; this reads what a person would see. Cursor moves
/// (`CSI row;col H`) and clears (`CSI 2 J`, entering the alternate screen) are followed,
/// every other sequence (SGR, modes, OSC) is skipped, and a wide glyph takes two cells.
fn screen(bytes: &[u8]) -> Vec<String> {
    const W: usize = 200;
    const H: usize = 60;
    let blank = || vec![vec![" ".to_string(); W]; H];
    let mut grid = blank();
    let (mut row, mut col) = (0usize, 0usize);
    let s = String::from_utf8_lossy(bytes);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut params = String::new();
                    let mut fin = ' ';
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            fin = c;
                            break;
                        }
                        params.push(c);
                    }
                    match (fin, params.as_str()) {
                        ('H' | 'f', p) => {
                            let mut n = p.split(';').map(|x| x.parse::<usize>().unwrap_or(1));
                            row = n.next().unwrap_or(1).max(1) - 1;
                            col = n.next().unwrap_or(1).max(1) - 1;
                        }
                        ('J', "2") | ('h', "?1049") => grid = blank(),
                        _ => {}
                    }
                }
                Some(']') => {
                    // OSC: to BEL or ST
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => col = 0,
            '\n' => row += 1,
            c if c < ' ' => {}
            c => {
                let w = cells(&c.to_string()).max(1);
                if row < H && col < W {
                    grid[row][col] = c.to_string();
                    if w == 2 && col + 1 < W {
                        grid[row][col + 1] = String::new();
                    }
                }
                col += w;
            }
        }
    }
    grid.into_iter().map(|r| r.concat()).collect()
}

/// Wait until the screen shows `what`.
fn wait_on_screen(buf: &Arc<Mutex<Vec<u8>>>, what: &str, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if screen(&buf.lock().unwrap())
            .iter()
            .any(|l| l.contains(what))
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "{what} never appeared on the screen:\n{}",
        screen(&buf.lock().unwrap()).join("\n")
    );
}

#[test]
fn the_screen_reader_follows_moves_clears_and_wide_glyphs() {
    let shown = screen(
        "\x1b[?1049h\x1b[2;3Hab\x1b[1mc\x1b[0m\x1b]0;t\x07\r\nx日y\x1b]1;u\x1b\\\x1b[Hz\x1b7\x01"
            .as_bytes(),
    );
    assert!(shown[0].starts_with("z "), "{:?}", shown[0]);
    assert!(shown[1].starts_with("  abc "), "{:?}", shown[1]);
    assert!(shown[2].starts_with("x日y "), "{:?}", shown[2]);
    let cleared = screen(b"\x1b[3;1Hgone\x1b[2J");
    assert!(cleared.iter().all(|l| l.trim().is_empty()));
}

fn exit_within(child: &mut Child, secs: u64) -> std::process::ExitStatus {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the page did not end");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Press `keys` on the terminal `ctl` controls.
fn press_on(ctl: &OwnedFd, keys: &str) {
    let n = unsafe { libc::write(ctl.as_raw_fd(), keys.as_ptr().cast(), keys.len()) };
    assert_eq!(n as usize, keys.len());
}

/// The state `ps` gives process `pid` (`S+`, `T`); empty when it is gone.
fn state_of(pid: i32) -> String {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Wait at most `secs` until `done` holds, and say whether it did.
fn within(secs: u64, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    done()
}

/// The process id a stub wrote to `file`.
fn pid_in(file: &Path) -> Option<i32> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

#[test]
fn the_watching_page_answers_every_key_and_signal_and_gives_the_terminal_back() {
    let b = Bench::new();
    let mut cmd = b.cmd(&["--watch", "--interval", "2"]);
    cmd.env("MESHMON_MAJORDOMUS", b.path("home/.local/bin/majordomus"));
    let (mut child, ctl, buf) = on_pty(cmd);
    wait_for(&buf, "\x1b[?1049h", 20);
    wait_on_screen(&buf, "[1] MACHINES", 60);
    wait_on_screen(&buf, "1-9/0", 10);
    let press = |k: &str| {
        let n = unsafe { libc::write(ctl.as_raw_fd(), k.as_ptr().cast(), k.len()) };
        assert_eq!(n as usize, k.len());
        std::thread::sleep(Duration::from_millis(400));
    };
    for k in ["1", "1", "2", "?"] {
        press(k);
    }
    wait_on_screen(&buf, "[?] HELP", 10);
    for k in ["?", "g", "\x1b", "f"] {
        press(k);
    }
    wait_on_screen(&buf, "host=", 10);
    press("f");
    // WORK zoomed to the whole body, so that its title is never clipped
    press("8");
    for sort in ["fresh", "host", "client", "attention"] {
        press("s");
        wait_on_screen(&buf, &format!("sort {sort}"), 10);
    }
    // a new screen with colours off and on: it fades in only where a fade can be shown
    for k in ["x", "c", "\t", "c", "\t", "r"] {
        press(k);
    }
    press("p");
    wait_on_screen(&buf, "PAUSED", 10);
    std::thread::sleep(Duration::from_secs(5));
    wait_on_screen(&buf, "STALE", 10);
    press("p");
    // Ctrl-Z: the screen is given back and taken again (an orphaned group is not stopped)
    unsafe { libc::kill(child.id() as i32, libc::SIGTSTP) };
    std::thread::sleep(Duration::from_millis(800));
    // a new size redraws
    let ws = libc::winsize {
        ws_row: 45,
        ws_col: 170,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe { libc::ioctl(ctl.as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
    std::thread::sleep(Duration::from_millis(800));
    press("q");
    let status = exit_within(&mut child, 20);
    assert!(status.success(), "{status:?}");
    let out = text(&buf);
    assert!(out.contains("\x1b[?1049l"), "the screen was given back");
    assert!(
        out.matches("\x1b[?1049h").count() >= 2,
        "Ctrl-Z gave the screen back and took it again"
    );
    assert!(out.ends_with("\x1b[?25h\x1b[?1049l") || out.contains("\x1b[?25h\x1b[?1049l"));

    // a signal on a terminal ends it the same way
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
        let (mut child, _ctl, buf) = on_pty(b.cmd(&["--watch", "--interval", "2"]));
        wait_for(&buf, "\x1b[?1049h", 20);
        unsafe { libc::kill(child.id() as i32, signal) };
        let status = exit_within(&mut child, 20);
        assert!(status.success(), "signal {signal}: {status:?}");
        wait_for(&buf, "\x1b[?1049l", 10);
    }
}

#[test]
fn tabs_open_by_key_and_click_and_the_follower_ends_with_the_page() {
    let b = Bench::new();
    let pid = b.path("follower.pid");
    let mut cmd = b.cmd(&["--watch", "--interval", "600"]);
    // inside a repository, and on a terminal that shows every colour, where effects run
    cmd.current_dir(b.path("repo"))
        .env("STUB_FOLLOW", &pid)
        .env("TERM", "xterm-256color")
        .env("FORCE_COLOR", "truecolor")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("NO_COLOR");
    let (mut child, ctl, buf) = on_pty(cmd);
    wait_on_screen(&buf, "[1] MACHINES", 60);
    // Tab opens Machines, whose NETWORK the overview leaves out; a click on the first tab
    // returns; F2 and Shift-Tab do the same
    for (keys, shown) in [
        ("\t", "[3] NETWORK"),
        ("\x1b[<0;3;5M", "[n] NOW"),
        ("\x1bOQ", "[3] NETWORK"),
        ("\x1b[Z", "[n] NOW"),
    ] {
        press_on(&ctl, keys);
        wait_on_screen(&buf, shown, 20);
    }
    // Ctrl-Z as a key: the screen is given back and, in an orphaned group, taken again
    press_on(&ctl, "\x1a");
    assert!(within(20, || text(&buf).matches("\x1b[?1049h").count() >= 2));
    assert!(within(20, || pid_in(&pid).is_some()), "no follower started");
    let follower = pid_in(&pid).unwrap();
    press_on(&ctl, "q");
    assert!(exit_within(&mut child, 20).success());
    let ended = within(10, || {
        let state = state_of(follower);
        state.is_empty() || state.starts_with('Z')
    });
    if !ended {
        unsafe { libc::kill(follower, libc::SIGKILL) };
    }
    assert!(ended, "the follower outlived the page");
}

#[test]
fn a_page_whose_terminal_is_closed_ends() {
    let b = Bench::new();
    let (ctl, tty) = pty();
    let mut child = start_on(b.cmd(&["--watch", "--interval", "600"]), tty);
    let mut ctl = std::fs::File::from(ctl);
    let mut seen = Vec::new();
    let end = Instant::now() + Duration::from_secs(60);
    while !String::from_utf8_lossy(&seen).contains("MACHINES") && Instant::now() < end {
        let mut ready = libc::pollfd {
            fd: ctl.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut ready, 1, 200) } > 0 {
            let mut chunk = [0u8; 65536];
            let n = ctl.read(&mut chunk).unwrap_or(0);
            seen.extend_from_slice(&chunk[..n]);
        }
    }
    drop(ctl);
    let status = exit_within(&mut child, 30);
    assert!(status.success(), "{status:?}");
    assert!(String::from_utf8_lossy(&seen).contains("MACHINES"));
}

#[test]
fn ctrl_z_stops_the_whole_job_and_not_only_the_page() {
    let b = Bench::new();
    let pid = b.path("wrapper.pid");
    // a shell with job control runs a wrapper (as `just` is) that runs the page
    let mut sh = Command::new("sh");
    sh.args([
        "-c",
        "set -m; sh -c 'echo $$ > \"$1\"; \"$0\" mesh top --watch; true' \"$0\" \"$1\"; sleep 60",
        BIN,
        pid.to_str().unwrap(),
    ]);
    for (k, v) in b.cmd(&[]).get_envs() {
        match v {
            Some(v) => sh.env(k, v),
            None => sh.env_remove(k),
        };
    }
    let (mut shell, ctl, buf) = on_pty(sh);
    wait_on_screen(&buf, "[1] MACHINES", 60);
    let wrapper = pid_in(&pid).unwrap();
    press_on(&ctl, "\x1a");
    let stopped = within(20, || state_of(wrapper).starts_with('T'));
    unsafe { libc::kill(-wrapper, libc::SIGKILL) };
    let _ = shell.kill();
    let _ = shell.wait();
    assert!(stopped, "the wrapper still ran: the shell would not answer");
}

#[test]
fn a_page_nobody_reads_ends() {
    let b = Bench::new();
    let mut child = b
        .cmd(&["--watch", "--interval", "2"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let status = exit_within(&mut child, 60);
    assert!(status.success(), "{status:?}");
}

#[test]
fn without_a_terminal_the_page_redraws_until_terminated_and_says_why_it_cannot_collect() {
    let b = Bench::new();
    for (replay, want) in [
        (None, "[1] MACHINES"),
        (Some("/no/such.json"), "collector cannot read"),
    ] {
        let mut cmd = b.cmd(&["--watch", "--interval", "2"]);
        if let Some(r) = replay {
            cmd.env("MESHMON_REPLAY", r);
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&buf);
        std::thread::spawn(move || {
            let mut chunk = [0u8; 65536];
            while let Ok(n @ 1..) = stdout.read(&mut chunk) {
                sink.lock().unwrap().extend_from_slice(&chunk[..n]);
            }
        });
        let shown = within(60, || strip(&text(&buf)).contains(want));
        if replay.is_some() {
            // a frame that does not change is printed once, however many times it is drawn
            std::thread::sleep(Duration::from_millis(1500));
            let page = strip(&text(&buf));
            assert_eq!(page.matches(want).count(), 1, "{page}");
        }
        unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
        assert!(exit_within(&mut child, 20).success());
        assert!(shown, "{want} is missing:\n{}", strip(&text(&buf)));
    }
}

#[test]
fn a_page_is_sized_by_the_terminal_it_runs_under_or_by_the_fallback() {
    let b = Bench::new();
    // its own output a terminal: that terminal's size, less the margins
    let (mut child, _ctl, buf) = on_pty(b.cmd(&[]));
    assert!(exit_within(&mut child, 60).success());
    let page = text(&buf);
    assert!(page.contains("[1] MACHINES"), "{page}");
    assert_eq!(page.lines().count(), 40, "{page}");
    // its output a file, under a terminal: the terminal its process still has
    let out = b.path("under.txt");
    let mut sh = Command::new("sh");
    sh.args([
        "-c",
        "\"$0\" mesh top > \"$1\" 2>&1 < /dev/null",
        BIN,
        out.to_str().unwrap(),
    ]);
    let base = b.cmd(&[]);
    for (k, v) in base.get_envs() {
        match v {
            Some(v) => sh.env(k, v),
            None => sh.env_remove(k),
        };
    }
    let (mut child, _ctl, _buf) = on_pty(sh);
    assert!(exit_within(&mut child, 60).success());
    let page = std::fs::read_to_string(&out).unwrap();
    assert_size(&page, 185, 40);
    // no terminal anywhere above it: the fallback, 182 × 43
    let orphan = b.path("orphan.txt");
    let done = b.path("orphan.done");
    let mut sh = Command::new("sh");
    sh.args([
        "-c",
        "( \"$0\" mesh top > \"$1\" 2>/dev/null < /dev/null; echo $? > \"$2\" ) &",
        BIN,
        orphan.to_str().unwrap(),
        done.to_str().unwrap(),
    ]);
    for (k, v) in base.get_envs() {
        match v {
            Some(v) => sh.env(k, v),
            None => sh.env_remove(k),
        };
    }
    unsafe {
        sh.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    assert!(sh
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success());
    let end = Instant::now() + Duration::from_secs(120);
    while !(done.exists() && !std::fs::read_to_string(&done).unwrap().is_empty()) {
        assert!(Instant::now() < end, "the orphaned page never finished");
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(std::fs::read_to_string(&done).unwrap().trim(), "0");
    assert_size(&std::fs::read_to_string(&orphan).unwrap(), 182, 43);
}

#[test]
fn the_capability_answers_the_model_the_page_draws() {
    let b = Bench::new();
    let rec = b.path("rec.json");
    let (_, err, code) = b.page(&["--record", rec.to_str().unwrap()], &[]);
    assert_eq!(code, 0, "{err}");
    let f = common::Fixture::new();
    let input = r#"{"record": false}"#;
    let mut c = common::majordomus();
    let out = c
        .args(["run", "mesh.overview", "--format", "json", "--input", input])
        .current_dir(f.root())
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .env("MESHMON_REPLAY", &rec)
        .env("MESHMON_STATE", b.path("state"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("\"health\""), "{stdout}");
    assert!(
        stdout.contains("conflicted"),
        "the findings are the page's: {stdout}"
    );
    // the same model over MCP, as a client calls the tool
    let mut child = common::majordomus()
        .arg("mcp")
        .current_dir(f.root())
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .env("MESHMON_REPLAY", &rec)
        .env("MESHMON_STATE", b.path("state"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().unwrap();
        let init = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } } });
        let call = serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "majordomus_mesh_overview", "arguments": { "record": false } } });
        writeln!(stdin, "{init}").unwrap();
        writeln!(stdin, "{call}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let frames: Vec<serde_json::Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let model = &frames[1]["result"]["structuredContent"];
    assert_eq!(model["health"], "critical", "{:?}", frames[1]);
    assert!(model["machines"].as_array().is_some_and(|m| !m.is_empty()));
    // a replay that cannot be read is the handler's error, named
    let out = common::majordomus()
        .args(["run", "mesh.overview", "--format", "json", "--input", input])
        .current_dir(f.root())
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .env("MESHMON_REPLAY", b.path("missing.json"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("cannot read"), "{all}");
}
