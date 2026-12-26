//! `majordomus watchdog`: the `watchdog` capabilities on the command line, and `carry`, the
//! one thing here that is not a capability: it runs a command of a carrier's under the
//! watchdog, which no projection over HTTP or MCP may do.
//!
//! `status`, `act` and `carrier` render the capability's answer and choose the exit code
//! from it; the server that serves this checkout answers when there is one, because it
//! holds the mesh, and this process otherwise. `carry` records the carrier's state, holds
//! its mesh claim, beats while the command runs, and escalates when the command outlasts its
//! deadline or fails, so that a detached release carrier never again waits eighteen hours in
//! one state and dies into a local log.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::app::App;
use crate::cli::{OutputFormat, WatchdogArgs, WatchdogCommand};
use crate::error::{Error, Result};
use crate::watchdog::act::{act, owner, GithubChannel, Ledger};
use crate::watchdog::carrier::{parse_duration, record, CarrierInput};
use crate::watchdog::model::{classify, human, Action, Finding, Observed, StallKind, Standing};
use crate::watchdog::sources::{carrier_dir, carriers, now, this_host, GH};
use crate::watchdog::{Act, Report};

/// The exit code when something is stalled, or an action could not be delivered.
pub const EXIT_FINDINGS: u8 = 10;
/// The exit code when a source could not be read: not a pass.
pub const EXIT_UNMEASURED: u8 = 12;
/// The exit code when the carrier's state could not be recorded or its command not started.
pub const EXIT_NOT_CARRIED: u8 = 2;
/// The exit code when the carrier's claim is held by somebody else.
pub const EXIT_CLAIMED: u8 = 75;
/// The exit code of a command ended by `--kill-after`.
pub const EXIT_KILLED: u8 = 124;

/// How often a running carrier beats.
const BEAT: Duration = Duration::from_secs(60);

/// Run `majordomus watchdog`.
pub fn run(args: WatchdogArgs) -> Result<u8> {
    let exe = std::env::current_exe().unwrap_or(PathBuf::from("majordomus"));
    run_with(
        args,
        &exe,
        GH,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// [`run`], with the executable a carrier asks the mesh through, the program GitHub is asked
/// through, and where the answer and a carrier's lines go.
pub(crate) fn run_with(
    args: WatchdogArgs,
    exe: &Path,
    gh: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let format = args.format;
    match args.command {
        WatchdogCommand::Status { observed } => {
            let v = execute(
                &app,
                &["watchdog", "status"],
                json!({ "observed": observed }),
            )?;
            let report: Report = serde_json::from_value(v.clone()).unwrap_or_default();
            emit(out, format, &v, &render(&report));
            Ok(status_code(&report))
        }
        WatchdogCommand::Act {
            dry_run,
            mention,
            observed,
        } => {
            let v = execute(
                &app,
                &["watchdog", "act"],
                json!({ "dry_run": dry_run, "mention": mention, "observed": observed }),
            )?;
            let report: Report = serde_json::from_value(v.clone()).unwrap_or_default();
            emit(out, format, &v, &render(&report));
            let undelivered = report.acts.iter().any(|a| a.did == "failed");
            Ok(if undelivered { EXIT_FINDINGS } else { 0 })
        }
        WatchdogCommand::Carrier {
            name,
            state,
            deadline,
            pid,
            session,
            done,
        } => {
            let v = execute(
                &app,
                &["watchdog", "carrier"],
                json!({ "name": name, "state": state, "deadline": deadline, "pid": pid,
                        "session": session, "done": done }),
            )?;
            let progressed = v["progressed"] == json!(true);
            let text = format!(
                "carrier    {} {} `{}` (deadline {}) in {}\n",
                v["record"]["name"].as_str().unwrap_or_default(),
                if progressed { "entered" } else { "still in" },
                v["record"]["state"].as_str().unwrap_or_default(),
                human(v["record"]["deadline"].as_u64().unwrap_or_default()),
                v["path"].as_str().unwrap_or_default(),
            );
            emit(out, format, &v, &text);
            Ok(0)
        }
        WatchdogCommand::Carry {
            name,
            state,
            deadline,
            session,
            claim,
            kill_after,
            last,
            mention,
            command,
        } => {
            let root = PathBuf::from(&app.context.index.repository.root);
            let deadline = deadline.unwrap_or("3h".into());
            let plan = Carry {
                deadline: parse_duration(&deadline).map_err(|reason| Error::Protocol { reason })?,
                kill_after: match kill_after {
                    Some(k) => {
                        Some(parse_duration(&k).map_err(|reason| Error::Protocol { reason })?)
                    }
                    None => None,
                },
                session: session.unwrap_or(format!("carrier-{name}")),
                name,
                state,
                claim,
                last,
                mention: match mention {
                    Some(m) => Some(m),
                    None => owner(gh, &root),
                },
                command,
            };
            Ok(carry(&root, exe, gh, &plan, err))
        }
    }
}

/// The exit code a status earns: 10 when something is stalled, 12 when a source could not be
/// read, 0 otherwise.
fn status_code(report: &Report) -> u8 {
    if report.stalled > 0 {
        EXIT_FINDINGS
    } else if report.sources.iter().any(|s| !s.read) {
        EXIT_UNMEASURED
    } else {
        0
    }
}

fn execute(app: &App, words: &[&str], input: Value) -> Result<Value> {
    // absent options are left out rather than sent as null
    let input = match input {
        Value::Object(map) => {
            Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect())
        }
        other => other,
    };
    let ctx = &app.context;
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let Some(capability) = ctx.registry.by_cli(&words) else {
        return Err(Error::Protocol {
            reason: format!(
                "no capability is exposed as `majordomus {}`",
                words.join(" ")
            ),
        });
    };
    let id = capability.id.as_str();
    // the server holds the mesh: asked when one serves this checkout, so that claims are
    // read and an escalation reaches the mesh; in this process otherwise
    match crate::lease::serving(&app.repository) {
        Some(url) => {
            super::executions::ask_server_within(ctx, &url, id, &input, Duration::from_secs(180))
        }
        None => ctx.execute(id, input).map_err(|e| Error::Protocol {
            reason: e.to_string(),
        }),
    }
}

/// Write the answer as `format` shows it. A closed output is not an error worth more than
/// the answer: the exit code still says what the answer was.
fn emit(out: &mut dyn Write, format: OutputFormat, v: &Value, text: &str) {
    let _ = match format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(v).unwrap_or_default()
        ),
        OutputFormat::Text => write!(out, "{text}"),
    };
}

/// The report as a person reads it: what is stalled first, then what waits, then how each
/// source was read and what was done.
pub(crate) fn render(r: &Report) -> String {
    let mut out = format!("watchdog   {} ({})\n", r.summary, r.at);
    for f in &r.findings {
        let deadline = match f.deadline_seconds {
            Some(d) => format!(" / {}", human(d)),
            None => String::new(),
        };
        let next = match &f.action {
            Action::Nothing => String::new(),
            Action::RerunFailed { run } => format!("  -> rerun {run} once"),
            Action::Escalate => "  -> escalate".into(),
        };
        let standing = match f.standing {
            Standing::Waiting => f.standing.as_str().to_string(),
            _ => f.standing.as_str().to_uppercase(),
        };
        out.push_str(&format!(
            "{standing:<10} {:<9} {} `{}` {}{deadline}{next}\n           {}\n           reproduce: {}\n",
            f.kind.as_str(),
            f.subject,
            f.state,
            human(f.age_seconds),
            f.evidence,
            f.reproduce,
        ));
    }
    for s in &r.sources {
        let read = if s.read { "read" } else { "NOT READ" };
        out.push_str(&format!("source     {:<9} {read} {}\n", s.source, s.detail));
    }
    for a in &r.acts {
        out.push_str(&format!("act        {:<9} {} {}\n", a.did, a.key, a.detail));
    }
    out
}

/// One state of a carrier, run under the watchdog.
struct Carry {
    name: String,
    state: String,
    deadline: u64,
    kill_after: Option<u64>,
    session: String,
    claim: Vec<String>,
    last: bool,
    mention: Option<String>,
    command: Vec<String>,
}

impl Carry {
    /// Record the carrier in `state`; whether it was recorded.
    fn note(&self, state: &str, done: bool) -> std::result::Result<(), String> {
        let input = CarrierInput {
            name: self.name.clone(),
            state: Some(state.to_string()),
            deadline: Some(self.deadline.to_string()),
            pid: Some(std::process::id()),
            session: Some(self.session.clone()),
            done,
        };
        record(&input).map(|_| ())
    }
}

/// A line of `carry`'s own, on `err`.
fn say(err: &mut dyn Write, line: &str) {
    let _ = writeln!(err, "carry      {line}");
}

/// Run one state of `plan` in `root`, asking the mesh through `exe` and GitHub through `gh`,
/// saying what it does on `err`; the exit code is the command's, or this module's when the
/// carrier could not be carried.
fn carry(root: &Path, exe: &Path, gh: &str, plan: &Carry, err: &mut dyn Write) -> u8 {
    if let Err(why) = plan.note(&plan.state, false) {
        say(err, &format!("not recorded: {why}"));
        return EXIT_NOT_CARRIED;
    }

    // the landing claim: held for the whole carrier, refused when somebody else holds it
    let mut claim_key: Option<String> = None;
    if !plan.claim.is_empty() {
        let asked = Command::new(exe)
            .args(["mesh", "claim", "--session", &plan.session, "--intent"])
            .arg(format!("carrier {}: {}", plan.name, plan.state))
            .args(["--format", "json"])
            .args(&plan.claim)
            .current_dir(root)
            .output();
        let out = match asked {
            Ok(out) if out.status.success() => out,
            Ok(out) => {
                let why = String::from_utf8_lossy(&out.stderr);
                say(err, &format!("claim refused: {}", why.trim()));
                return EXIT_CLAIMED;
            }
            Err(e) => {
                say(err, &format!("claim could not be asked: {e}"));
                return EXIT_CLAIMED;
            }
        };
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        match v["key"].as_str() {
            Some(key) => {
                say(err, &format!("claimed {} as {key}", plan.claim.join(", ")));
                claim_key = Some(key.to_string());
            }
            None => say(
                err,
                "the mesh is not active here: no claim held, the record and the escalation still stand",
            ),
        }
    }

    let program = plan.command.first().map(String::as_str).unwrap_or_default();
    let mut cmd = Command::new(program);
    cmd.args(plan.command.iter().skip(1)).current_dir(root);
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            let why = format!("could not start `{}`: {e}", plan.command.join(" "));
            say(err, &why);
            let _ = plan.note(&format!("failed in {}", plan.state), false);
            for a in escalate_failed(root, gh, plan, &why) {
                say(err, &format!("{} {} {}", a.did, a.key, a.detail));
            }
            return EXIT_NOT_CARRIED;
        }
    };
    let started = Instant::now();
    let mut last_beat: Option<Instant> = None;
    let mut escalated = false;
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break Some(status);
        }
        let elapsed = started.elapsed().as_secs();
        if last_beat.is_none_or(|b| b.elapsed() >= BEAT) {
            last_beat = Some(Instant::now());
            // the beat says the process lives; the record keeps when the state was entered
            let _ = plan.note(&plan.state, false);
            // bounded: a beat that cannot reach a server must never hold the carrier up
            let _ = crate::process::run_bounded(
                Command::new(exe)
                    .args([
                        "mesh",
                        "beat",
                        "--session",
                        &plan.session,
                        "--phase",
                        &plan.state,
                    ])
                    .args(["--pid", &child.id().to_string()])
                    .current_dir(root),
                Duration::from_secs(15),
                Duration::from_millis(50),
            );
        }
        if elapsed >= plan.deadline && !escalated {
            escalated = true;
            for a in escalate_overdue(root, gh, plan) {
                say(err, &format!("{} {} {}", a.did, a.key, a.detail));
            }
        }
        if plan.kill_after.is_some_and(|k| elapsed >= k) {
            // SAFETY: kill(2) on the process group this command was started in, and only it
            unsafe {
                libc::kill(-(child.id() as libc::pid_t), libc::SIGTERM);
            }
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };

    match status {
        Some(s) if s.success() => {
            if plan.last {
                let _ = plan.note(&plan.state, true);
                if let Some(key) = &claim_key {
                    let _ = crate::process::run_bounded(
                        Command::new(exe)
                            .args(["mesh", "release", "--claim", key])
                            .current_dir(root),
                        Duration::from_secs(30),
                        Duration::from_millis(50),
                    );
                    say(err, &format!("released {key}"));
                }
            }
            0
        }
        Some(s) => {
            let code = s.code().unwrap_or(1);
            let failed = format!("failed in {} (exit {code})", plan.state);
            let _ = plan.note(&failed, false);
            for a in escalate_failed(root, gh, plan, &failed) {
                say(err, &format!("{} {} {}", a.did, a.key, a.detail));
            }
            u8::try_from(code).unwrap_or(1).max(1)
        }
        None => {
            let killed = format!(
                "killed in {} after {}",
                plan.state,
                human(started.elapsed().as_secs())
            );
            let _ = plan.note(&killed, false);
            for a in escalate_failed(root, gh, plan, &killed) {
                say(err, &format!("{} {} {}", a.did, a.key, a.detail));
            }
            EXIT_KILLED
        }
    }
}

fn channel<'a>(root: &'a Path, gh: &str) -> GithubChannel<'a> {
    GithubChannel {
        program: gh.into(),
        root,
        cooperation: None,
    }
}

/// The carrier's record judged now: overdue, by the same model `watchdog status` uses.
fn escalate_overdue(root: &Path, gh: &str, plan: &Carry) -> Vec<Act> {
    let records = carriers(&carrier_dir().unwrap_or_default()).0;
    let observed = Observed {
        now: now(),
        carriers: records
            .into_iter()
            .filter(|r| r.name == plan.name)
            .collect(),
        ..Observed::default()
    };
    let findings: Vec<Finding> = classify(&observed)
        .into_iter()
        .filter(|f| f.standing != Standing::Waiting)
        .collect();
    act(
        &findings,
        &mut channel(root, gh),
        &mut Ledger::load(),
        now(),
        false,
        plan.mention.as_deref(),
    )
}

fn escalate_failed(root: &Path, gh: &str, plan: &Carry, what: &str) -> Vec<Act> {
    let at = now();
    let finding = Finding {
        key: format!("carrier:{}:{}:{at}", plan.name, what.replace(' ', "-")),
        kind: StallKind::Carrier,
        subject: format!("carrier {} on {}", plan.name, this_host()),
        state: what.to_string(),
        standing: Standing::Failed,
        age_seconds: 0,
        deadline_seconds: Some(plan.deadline),
        action: Action::Escalate,
        evidence: format!("`{}` {what}", plan.command.join(" ")),
        reproduce: "majordomus watchdog status".into(),
        link: None,
    };
    act(
        &[finding],
        &mut channel(root, gh),
        &mut Ledger::load(),
        at,
        false,
        plan.mention.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{DiscoveryMode, RepoArgs};
    use crate::watchdog::model::{CarrierRecord, StallKind};
    use crate::watchdog::sources::testing::{asked, program};
    use crate::watchdog::SourceState;

    fn repo_args(root: &Path) -> RepoArgs {
        RepoArgs {
            repo: Some(root.to_path_buf()),
            discovery: DiscoveryMode::Filesystem,
            strict: false,
            share: Some(crate::synthetic::crate_share()),
        }
    }

    fn args(root: &Path, command: WatchdogCommand, format: OutputFormat) -> WatchdogArgs {
        WatchdogArgs {
            repo: repo_args(root),
            command,
            format,
        }
    }

    /// Run `command` in `root` with `exe` and `gh`, and what it wrote on each output.
    fn run_in(
        root: &Path,
        command: WatchdogCommand,
        format: OutputFormat,
        exe: &Path,
        gh: &str,
    ) -> (Result<u8>, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_with(args(root, command, format), exe, gh, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    fn finding(action: Action, standing: Standing, deadline: Option<u64>) -> Finding {
        Finding {
            key: "k".into(),
            kind: StallKind::TrunkRun,
            subject: "validate on master".into(),
            state: "queued".into(),
            standing,
            age_seconds: 7_300,
            deadline_seconds: deadline,
            action,
            evidence: "e".into(),
            reproduce: "r".into(),
            link: None,
        }
    }

    #[test]
    fn a_report_is_rendered_stalled_first_with_what_will_be_done() {
        let report = Report {
            at: "2026-12-04T07:06:00Z".into(),
            summary: "2 stalled".into(),
            stalled: 2,
            findings: vec![
                finding(Action::Escalate, Standing::Overdue, Some(7_200)),
                finding(Action::RerunFailed { run: 9 }, Standing::Failed, None),
                finding(Action::Nothing, Standing::Waiting, Some(7_200)),
            ],
            sources: vec![
                SourceState {
                    source: "github".into(),
                    read: true,
                    detail: "50 runs".into(),
                },
                SourceState {
                    source: "mesh".into(),
                    read: false,
                    detail: "off".into(),
                },
            ],
            deadlines: vec![],
            acts: vec![Act {
                key: "k".into(),
                did: "planned".into(),
                detail: "d".into(),
            }],
        };
        let text = render(&report);
        assert!(
            text.contains(
                "OVERDUE    trunk_run validate on master `queued` 2h01m / 2h00m  -> escalate"
            ),
            "{text}"
        );
        assert!(
            text.contains("FAILED") && text.contains("-> rerun 9 once"),
            "{text}"
        );
        assert!(text.contains("waiting    trunk_run"), "{text}");
        assert!(text.contains("source     mesh      NOT READ off"), "{text}");
        assert!(text.contains("act        planned   k d"), "{text}");
        assert_eq!(status_code(&report), EXIT_FINDINGS);
        let unread = Report {
            stalled: 0,
            ..report.clone()
        };
        assert_eq!(status_code(&unread), EXIT_UNMEASURED);
        let clean = Report {
            stalled: 0,
            sources: vec![],
            ..report
        };
        assert_eq!(status_code(&clean), 0);
    }

    #[test]
    fn status_act_and_carrier_answer_through_the_capability() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let root = repo.root();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../test/fixtures/watchdog/stalls-20261203.json"),
            root.join("stalls.json"),
        )
        .unwrap();
        let exe = Path::new("/bin/true");
        let observed = Some("stalls.json".to_string());
        let (code, out, _) = run_in(
            root,
            WatchdogCommand::Status {
                observed: observed.clone(),
            },
            OutputFormat::Text,
            exe,
            GH,
        );
        assert_eq!(code.unwrap(), EXIT_FINDINGS);
        assert!(out.contains("4 stalled of 6"), "{out}");
        let (code, out, _) = run_in(
            root,
            WatchdogCommand::Status {
                observed: observed.clone(),
            },
            OutputFormat::Json,
            exe,
            GH,
        );
        assert_eq!(code.unwrap(), EXIT_FINDINGS);
        assert!(out.contains("\"stalled\": 4"), "{out}");
        let (code, _, _) = run_in(
            root,
            WatchdogCommand::Status {
                observed: Some("absent.json".into()),
            },
            OutputFormat::Text,
            exe,
            GH,
        );
        assert!(code.is_err());

        let dry = WatchdogCommand::Act {
            dry_run: true,
            mention: None,
            observed,
        };
        let (code, out, _) = run_in(root, dry, OutputFormat::Text, exe, GH);
        assert_eq!(code.unwrap(), 0);
        assert!(
            out.contains("would rerun the failed jobs of run 47113579011"),
            "{out}"
        );

        // something overdue and no gh to say it with: the act could not be delivered
        let overdue = CarrierRecord {
            name: "command-test-overdue".into(),
            state: "s".into(),
            entered: 0,
            deadline: 1,
            pid: None,
            host: String::new(),
            done: false,
            session: None,
        };
        let dir = carrier_dir().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("command-test-overdue.json"),
            serde_json::to_string(&overdue).unwrap(),
        )
        .unwrap();
        let real = WatchdogCommand::Act {
            dry_run: false,
            mention: Some("o".into()),
            observed: None,
        };
        let (code, out, _) = run_in(root, real, OutputFormat::Text, exe, GH);
        assert_eq!(code.unwrap(), EXIT_FINDINGS, "{out}");
        let live = WatchdogCommand::Status { observed: None };
        assert!(run_in(root, live, OutputFormat::Text, exe, GH).0.is_ok());

        let carrier = |state: &str| WatchdogCommand::Carrier {
            name: "command-test".into(),
            state: Some(state.into()),
            deadline: Some("4h".into()),
            pid: None,
            session: None,
            done: false,
        };
        let (code, out, _) = run_in(root, carrier("a"), OutputFormat::Text, exe, GH);
        assert_eq!(code.unwrap(), 0);
        assert!(
            out.contains("command-test entered `a` (deadline 4h00m)"),
            "{out}"
        );
        let (_, out, _) = run_in(root, carrier("a"), OutputFormat::Text, exe, GH);
        assert!(out.contains("still in `a`"), "{out}");
        let (code, _, _) = run_in(
            root,
            WatchdogCommand::Carrier {
                name: "../x".into(),
                state: Some("a".into()),
                deadline: None,
                pid: None,
                session: None,
                done: false,
            },
            OutputFormat::Text,
            exe,
            GH,
        );
        assert!(code.is_err());

        let replayed = WatchdogCommand::Act {
            dry_run: false,
            mention: None,
            observed: Some("stalls.json".into()),
        };
        assert!(
            run_in(root, replayed, OutputFormat::Text, exe, GH)
                .0
                .is_err(),
            "a snapshot is replayed only dry"
        );

        // the command line itself, through the one dispatcher every command goes through
        use clap::Parser;
        let cli = crate::cli::Cli::try_parse_from([
            "majordomus",
            "watchdog",
            "--repo",
            root.to_str().unwrap(),
            "--discovery",
            "filesystem",
            "--share",
            crate::synthetic::crate_share().to_str().unwrap(),
            "status",
            "--observed",
            "stalls.json",
        ])
        .unwrap();
        assert_eq!(crate::commands::run(cli).unwrap(), EXIT_FINDINGS);

        let nowhere = tempfile::tempdir().unwrap();
        let (code, _, _) = run_in(
            &nowhere.path().join("absent"),
            WatchdogCommand::Status { observed: None },
            OutputFormat::Text,
            exe,
            GH,
        );
        assert!(code.is_err(), "no repository");
    }

    #[test]
    fn an_unknown_command_is_refused_and_a_served_checkout_is_asked_through_its_server() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let app = App::load(&repo_args(repo.root())).unwrap();
        let e = execute(&app, &["watchdog", "nothing"], json!(null)).unwrap_err();
        assert!(
            e.to_string()
                .contains("no capability is exposed as `majordomus watchdog nothing`"),
            "{e}"
        );

        let url = crate::monitor::testing::http_stub(
            crate::repository::identity(app.repository.root()),
            r#"{"served": "by the stub"}"#,
        );
        let lease = crate::lease::lease_path(&app.repository);
        std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
        let doc = crate::lease::LeaseDocument {
            schema: crate::lease::SCHEMA.into(),
            pid: std::process::id(),
            token: "t".into(),
            root: app.repository.root().to_path_buf(),
            url: Some(url),
            started_at: "2026-12-04T00:00:00Z".into(),
            executable: None,
            version: Some(crate::VERSION.into()),
        };
        std::fs::write(&lease, serde_json::to_string(&doc).unwrap()).unwrap();
        let v = execute(&app, &["watchdog", "status"], json!({})).unwrap();
        assert_eq!(v["served"], "by the stub", "{v}");
    }

    /// A `gh` that answers the escalation's REST calls, and a `majordomus` whose `mesh claim`
    /// answers as the file `claim` in its directory says.
    fn tools(dir: &Path) -> (PathBuf, String) {
        let gh = program(
            dir,
            "gh",
            r#"case "$*" in
  *"issues?labels=watchdog"*) echo '[]' ;;
  *"-X POST repos/{owner}/{repo}/issues -f"*) echo '{"number": 5}' ;;
  *"comments?per_page"*) echo '[]' ;;
  *"issues/5/comments -f"*) echo '{"html_url": "https://x/5#c"}' ;;
  "api repos/{owner}/{repo}") echo '{"owner": {"login": "owner"}}' ;;
  *) echo '[]' ;;
esac"#,
        );
        let exe = program(
            dir,
            "majordomus",
            &format!(
                r#"case "$*" in
  "mesh claim"*) mode=$(cat '{d}/claim' 2>/dev/null); case "$mode" in
      refuse) echo 'held by s/c1' >&2; exit 3 ;;
      inactive) echo '{{}}' ;;
      *) echo '{{"key": "s/k1"}}' ;;
    esac ;;
esac"#,
                d = dir.display()
            ),
        );
        (exe, gh.to_string_lossy().into_owned())
    }

    fn carry_command(name: &str, deadline: &str, command: &[&str]) -> WatchdogCommand {
        WatchdogCommand::Carry {
            name: name.into(),
            state: "waiting for master ci".into(),
            deadline: Some(deadline.into()),
            session: None,
            claim: vec![],
            kill_after: None,
            last: false,
            mention: None,
            command: command.iter().map(|w| w.to_string()).collect(),
        }
    }

    #[test]
    fn a_carrier_is_claimed_beaten_released_and_escalated_as_its_command_goes() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let root = repo.root();
        let bin = tempfile::tempdir().unwrap();
        let (exe, gh) = tools(bin.path());
        let run = |command| run_in(root, command, OutputFormat::Text, &exe, &gh);

        // the last state succeeds: claimed, beaten, recorded done, released
        // a step that runs long enough to be beaten at least once
        let mut last = carry_command("carry-test-last", "1h", &["sleep", "1"]);
        if let WatchdogCommand::Carry { claim, last: l, .. } = &mut last {
            *claim = vec!["CHANGELOG.md".into()];
            *l = true;
        }
        let (code, _, err) = run(last);
        assert_eq!(code.unwrap(), 0, "{err}");
        assert!(
            err.contains("claimed CHANGELOG.md as s/k1") && err.contains("released s/k1"),
            "{err}"
        );
        let calls = asked(bin.path(), "majordomus");
        assert!(
            calls.contains("mesh beat --session carrier-carry-test-last"),
            "{calls}"
        );
        assert!(calls.contains("mesh release --claim s/k1"), "{calls}");

        // the last state without a claim records the carrier done and releases nothing
        let mut unclaimed = carry_command("carry-test-unclaimed", "1h", &["true"]);
        if let WatchdogCommand::Carry { last: l, .. } = &mut unclaimed {
            *l = true;
        }
        let (code, _, err) = run(unclaimed);
        assert_eq!(code.unwrap(), 0);
        assert!(!err.contains("released"), "{err}");

        // a claim somebody else holds stops the carrier before it runs anything
        std::fs::write(bin.path().join("claim"), "refuse").unwrap();
        let mut claimed = carry_command("carry-test-claimed", "1h", &["true"]);
        if let WatchdogCommand::Carry { claim, .. } = &mut claimed {
            *claim = vec!["x".into()];
        }
        let (code, _, err) = run(claimed);
        assert_eq!(code.unwrap(), EXIT_CLAIMED);
        assert!(err.contains("claim refused: held by s/c1"), "{err}");
        // no mesh here: the claim is not held and the carrier still runs
        std::fs::write(bin.path().join("claim"), "inactive").unwrap();
        let mut inactive = carry_command("carry-test-inactive", "1h", &["true"]);
        if let WatchdogCommand::Carry { claim, .. } = &mut inactive {
            *claim = vec!["x".into()];
        }
        let (code, _, err) = run(inactive);
        assert_eq!(code.unwrap(), 0);
        assert!(err.contains("the mesh is not active here"), "{err}");
        // an executable that cannot be asked cannot claim
        let mut lost = args(
            root,
            carry_command("carry-test-lost", "1h", &["true"]),
            OutputFormat::Text,
        );
        if let WatchdogCommand::Carry { claim, .. } = &mut lost.command {
            *claim = vec!["x".into()];
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_with(
            lost,
            Path::new("/nonexistent/majordomus"),
            &gh,
            &mut out,
            &mut err,
        );
        assert_eq!(code.unwrap(), EXIT_CLAIMED);

        // a failing step is escalated with its exit code, and the code is the carrier's
        let (code, _, err) = run(carry_command(
            "carry-test-fails",
            "1h",
            &["sh", "-c", "exit 3"],
        ));
        assert_eq!(code.unwrap(), 3);
        assert!(
            err.contains("escalated carrier:carry-test-fails:failed-in-waiting-for-master-ci"),
            "{err}"
        );
        assert!(
            asked(bin.path(), "gh").contains("body=@owner "),
            "the owner is named"
        );

        // a command that does not exist is not carried, and says so
        let (code, _, err) = run(carry_command(
            "carry-test-absent",
            "1h",
            &["/nonexistent/step"],
        ));
        assert_eq!(code.unwrap(), EXIT_NOT_CARRIED);
        assert!(err.contains("could not start"), "{err}");

        // a name that cannot be recorded is refused before anything runs
        let (code, _, err) = run(carry_command("../bad", "1h", &["true"]));
        assert_eq!(code.unwrap(), EXIT_NOT_CARRIED);
        assert!(err.contains("not recorded"), "{err}");
    }

    #[test]
    fn a_step_that_outlasts_its_deadline_is_escalated_and_one_past_its_limit_is_ended() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let root = repo.root();
        let bin = tempfile::tempdir().unwrap();
        let (exe, gh) = tools(bin.path());
        let run = |command| run_in(root, command, OutputFormat::Text, &exe, &gh);

        let mut slow = carry_command("carry-test-slow", "1", &["sleep", "2"]);
        if let WatchdogCommand::Carry { mention, .. } = &mut slow {
            *mention = Some("me".into());
        }
        let (code, _, err) = run(slow);
        assert_eq!(
            code.unwrap(),
            0,
            "a slow step is told about, never ended: {err}"
        );
        assert!(
            err.contains("escalated carrier:carry-test-slow:waiting-for-master-ci"),
            "{err}"
        );

        let mut stuck = carry_command("carry-test-stuck", "1h", &["sleep", "30"]);
        if let WatchdogCommand::Carry { kill_after, .. } = &mut stuck {
            *kill_after = Some("1".into());
        }
        let (code, _, err) = run(stuck);
        assert_eq!(code.unwrap(), EXIT_KILLED);
        assert!(err.contains("killed-in-waiting-for-master-ci"), "{err}");

        assert!(run(carry_command("carry-test-x", "4d", &["true"]))
            .0
            .is_err());
        let mut bad_limit = carry_command("carry-test-x", "1h", &["true"]);
        if let WatchdogCommand::Carry { kill_after, .. } = &mut bad_limit {
            *kill_after = Some("soon".into());
        }
        assert!(run(bad_limit).0.is_err());
    }
}
