//! `majordomus watchdog`: the `watchdog` capabilities on the command line, and `carry`, the
//! one thing here that is not a capability: it runs a command of a carrier's under the
//! watchdog, which no projection over HTTP or MCP may do.
//!
//! `status`, `act` and `carrier` render the capability's answer and choose the exit code
//! from it; the server that serves this checkout answers when there is one, because it
//! holds the mesh, and this process otherwise. `carry` records the carrier's state, holds its mesh claim, beats while the
//! command runs, and escalates when the command outlasts its deadline or fails, so that a
//! detached release carrier never again waits eighteen hours in one state and dies into a
//! local log.

use std::io::Write;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::app::App;
use crate::cli::{OutputFormat, WatchdogArgs, WatchdogCommand};
use crate::error::{Error, Result};
use crate::watchdog::act::{act, owner, GithubChannel, Ledger};
use crate::watchdog::carrier::{parse_duration, record, CarrierInput};
use crate::watchdog::model::{classify, human, Action, Finding, Observed, StallKind, Standing};
use crate::watchdog::sources::now;
use crate::watchdog::{Act, Report};

/// The exit code when something is stalled, or an action could not be delivered.
pub const EXIT_FINDINGS: u8 = 10;
/// The exit code when a source could not be read: not a pass.
pub const EXIT_UNMEASURED: u8 = 12;
/// The exit code when the carrier's claim is held by somebody else.
pub const EXIT_CLAIMED: u8 = 75;
/// The exit code of a command ended by `--kill-after`.
pub const EXIT_KILLED: u8 = 124;

/// How often a running carrier beats.
const BEAT: Duration = Duration::from_secs(60);

/// Run `majordomus watchdog`.
pub fn run(args: WatchdogArgs) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let format = args.format;
    match args.command {
        WatchdogCommand::Status { observed } => {
            let v = execute(
                &app,
                &["watchdog", "status"],
                json!({ "observed": observed }),
            )?;
            let report = read_report(&v)?;
            emit(format, &v, || render(&report))?;
            Ok(if report.stalled > 0 {
                EXIT_FINDINGS
            } else if report.sources.iter().any(|s| !s.read) {
                EXIT_UNMEASURED
            } else {
                0
            })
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
            let report = read_report(&v)?;
            emit(format, &v, || render(&report))?;
            Ok(if report.acts.iter().any(|a| a.did == "failed") {
                EXIT_FINDINGS
            } else {
                0
            })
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
            emit(format, &v, || {
                format!(
                    "carrier    {} {} `{}` (deadline {}) in {}\n",
                    v["record"]["name"].as_str().unwrap_or_default(),
                    if v["progressed"] == json!(true) {
                        "entered"
                    } else {
                        "still in"
                    },
                    v["record"]["state"].as_str().unwrap_or_default(),
                    human(v["record"]["deadline"].as_u64().unwrap_or_default()),
                    v["path"].as_str().unwrap_or_default(),
                )
            })?;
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
            let plan = Carry {
                deadline: parse_duration(deadline.as_deref().unwrap_or("3h"))
                    .map_err(|reason| Error::Protocol { reason })?,
                kill_after: kill_after
                    .as_deref()
                    .map(parse_duration)
                    .transpose()
                    .map_err(|reason| Error::Protocol { reason })?,
                session: session.unwrap_or_else(|| format!("carrier-{name}")),
                name,
                state,
                claim,
                last,
                mention: mention.or_else(|| {
                    owner(
                        "gh",
                        std::path::Path::new(&app.context.index.repository.root),
                    )
                }),
                command,
            };
            carry(&app, &plan)
        }
    }
}

fn execute(app: &App, words: &[&str], input: Value) -> Result<Value> {
    let ctx = &app.context;
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let id = ctx
        .registry
        .by_cli(&words)
        .map(|c| c.id.as_str())
        .ok_or_else(|| Error::Protocol {
            reason: format!(
                "no capability is exposed as `majordomus {}`",
                words.join(" ")
            ),
        })?;
    // absent options are left out rather than sent as null
    let input = match input {
        Value::Object(map) => {
            Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect())
        }
        other => other,
    };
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

fn read_report(v: &Value) -> Result<Report> {
    serde_json::from_value(v.clone()).map_err(|e| Error::Protocol {
        reason: format!("the watchdog answered with something this command cannot read: {e}"),
    })
}

fn emit(format: OutputFormat, v: &Value, text: impl FnOnce() -> String) -> Result<()> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
        ),
        OutputFormat::Text => write!(out, "{}", text()),
    }
    .map_err(Error::Transport)
}

/// The report as a person reads it: what is stalled first, then what waits, then how each
/// source was read and what was done.
pub(crate) fn render(r: &Report) -> String {
    let mut out = format!("watchdog   {} ({})\n", r.summary, r.at);
    for f in &r.findings {
        let deadline = f
            .deadline_seconds
            .map(|d| format!(" / {}", human(d)))
            .unwrap_or_default();
        let next = match &f.action {
            Action::Nothing => String::new(),
            Action::RerunFailed { run } => format!("  -> rerun {run} once"),
            Action::Escalate => "  -> escalate".into(),
        };
        let standing = if f.standing == Standing::Waiting {
            f.standing.as_str().to_string()
        } else {
            f.standing.as_str().to_uppercase()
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
        out.push_str(&format!(
            "source     {:<9} {} {}\n",
            s.source,
            if s.read { "read" } else { "NOT READ" },
            s.detail
        ));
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

fn carry(app: &App, plan: &Carry) -> Result<u8> {
    let root = std::path::PathBuf::from(&app.context.index.repository.root);
    let exe = std::env::current_exe().map_err(Error::Transport)?;
    let mut err = std::io::stderr();
    let say = |err: &mut std::io::Stderr, line: String| {
        let _ = writeln!(err, "carry      {line}");
    };
    let note = |state: &str, done: bool| {
        record(&CarrierInput {
            name: plan.name.clone(),
            state: Some(state.to_string()),
            deadline: Some(plan.deadline.to_string()),
            pid: Some(std::process::id()),
            session: Some(plan.session.clone()),
            done,
        })
    };
    note(&plan.state, false).map_err(|reason| Error::Protocol { reason })?;

    // the landing claim: held for the whole carrier, refused when somebody else holds it
    let mut claim_key: Option<String> = None;
    if !plan.claim.is_empty() {
        let out = Command::new(&exe)
            .args(["mesh", "claim", "--session", &plan.session, "--intent"])
            .arg(format!("carrier {}: {}", plan.name, plan.state))
            .args(["--format", "json"])
            .args(&plan.claim)
            .current_dir(&root)
            .output()
            .map_err(Error::Transport)?;
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        match (out.status.success(), v["key"].as_str()) {
            (true, Some(key)) => {
                say(&mut err, format!("claimed {} as {key}", plan.claim.join(", ")));
                claim_key = Some(key.to_string());
            }
            (true, None) => say(&mut err, "the mesh is not active here: no claim held, the record and the escalation still stand".into()),
            (false, _) => {
                say(&mut err, format!("claim refused: {}", String::from_utf8_lossy(&out.stderr).trim()));
                return Ok(EXIT_CLAIMED);
            }
        }
    }

    let (program, rest) = plan.command.split_first().ok_or_else(|| Error::Protocol {
        reason: "carry runs a command, after `--`".into(),
    })?;
    let mut cmd = Command::new(program);
    cmd.args(rest).current_dir(&root);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(Error::Transport)?;
    let started = Instant::now();
    let mut last_beat = Instant::now() - BEAT;
    let mut escalated = false;
    let status: Option<ExitStatus> = loop {
        if let Some(status) = child.try_wait().map_err(Error::Transport)? {
            break Some(status);
        }
        let elapsed = started.elapsed().as_secs();
        if last_beat.elapsed() >= BEAT {
            last_beat = Instant::now();
            // the beat says the process lives; the record keeps when the state was entered
            let _ = note(&plan.state, false);
            // bounded: a beat that cannot reach a server must never hold the carrier up
            let _ = crate::process::run_bounded(
                Command::new(&exe)
                    .args([
                        "mesh",
                        "beat",
                        "--session",
                        &plan.session,
                        "--phase",
                        &plan.state,
                    ])
                    .args(["--pid", &child.id().to_string()])
                    .current_dir(&root),
                Duration::from_secs(15),
                Duration::from_millis(50),
            );
        }
        if elapsed >= plan.deadline && !escalated {
            escalated = true;
            let acts = escalate_overdue(&root, plan);
            for a in acts {
                say(&mut err, format!("{} {} {}", a.did, a.key, a.detail));
            }
        }
        if plan.kill_after.is_some_and(|k| elapsed >= k) {
            #[cfg(unix)]
            // SAFETY: kill(2) on the process group this command was started in, and only it
            unsafe {
                libc::kill(-(child.id() as libc::pid_t), libc::SIGTERM);
            }
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_secs(1));
    };

    let release = |err: &mut std::io::Stderr| {
        if let Some(key) = &claim_key {
            let _ = crate::process::run_bounded(
                Command::new(&exe)
                    .args(["mesh", "release", "--claim", key])
                    .current_dir(&root),
                Duration::from_secs(30),
                Duration::from_millis(50),
            );
            say(err, format!("released {key}"));
        }
    };
    match status {
        Some(s) if s.success() => {
            if plan.last {
                let _ = note(&plan.state, true);
                release(&mut err);
            }
            Ok(0)
        }
        Some(s) => {
            let code = s.code().unwrap_or(1);
            let failed = format!("failed in {} (exit {code})", plan.state);
            let _ = note(&failed, false);
            for a in escalate_failed(&root, plan, &failed) {
                say(&mut err, format!("{} {} {}", a.did, a.key, a.detail));
            }
            Ok(u8::try_from(code).unwrap_or(1).max(1))
        }
        None => {
            let killed = format!(
                "killed in {} after {}",
                plan.state,
                human(started.elapsed().as_secs())
            );
            let _ = note(&killed, false);
            for a in escalate_failed(&root, plan, &killed) {
                say(&mut err, format!("{} {} {}", a.did, a.key, a.detail));
            }
            Ok(EXIT_KILLED)
        }
    }
}

fn channel(root: &std::path::Path) -> GithubChannel<'_> {
    GithubChannel {
        program: "gh".into(),
        root,
        cooperation: None,
    }
}

/// The carrier's record judged now: overdue, by the same model `watchdog status` uses.
fn escalate_overdue(root: &std::path::Path, plan: &Carry) -> Vec<Act> {
    let dir = crate::watchdog::sources::carrier_dir();
    let records = dir
        .map(|d| crate::watchdog::sources::carriers(&d).0)
        .unwrap_or_default();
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
        &mut channel(root),
        &mut Ledger::load(),
        now(),
        false,
        plan.mention.as_deref(),
    )
}

fn escalate_failed(root: &std::path::Path, plan: &Carry, what: &str) -> Vec<Act> {
    let at = now();
    let finding = Finding {
        key: format!("carrier:{}:{}:{at}", plan.name, what.replace(' ', "-")),
        kind: StallKind::Carrier,
        subject: format!(
            "carrier {} on {}",
            plan.name,
            crate::watchdog::sources::this_host()
        ),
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
        &mut channel(root),
        &mut Ledger::load(),
        at,
        false,
        plan.mention.as_deref(),
    )
}
