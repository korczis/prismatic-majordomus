//! GitHub, folded into signals: pull requests opened, merged and closed, finished workflow
//! runs, and runs that have not finished past their deadline.
//!
//! GitHub keeps the history, so the read is stateless: each pull request and each run says
//! when it was opened, merged, closed or finished, and a signal is one of those moments
//! after the cursor's second. Reaching GitHub is the network, so the fetch is bounded in
//! time, shared by every reader for [`TTL`], and an unreachable or missing `gh` is a source
//! state with its reason — never a quiet repository.
//!
//! A run that succeeded is news only on the trunk (master's checks, a deploy, a release);
//! a pull request's green run is the expected and is counted as suppressed. A failed run is
//! always news, and so is a cancelled one: a person or a newer push stopped it, and nobody
//! learns which by its silence. A failed deploy workflow is asked for its jobs, because a
//! Pages run fails when its publisher asks for help even after the deploy job went out:
//! that is `deploy_needs_help`, not `deploy_failed`.
//!
//! A run that has not finished is news once it outlasts the watchdog's deadline for the
//! state it is in (`crate::watchdog::model::run_deadline`): `run_overdue`, `release_overdue`
//! or `deploy_overdue`, dated at the moment the deadline passed, so that a run queued for
//! twenty hours is one signal at its second hour rather than silence until it finishes. The
//! signal says it; `majordomus watchdog act` does something about it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::peers::parse_rfc3339;

use super::{
    MonitorSeverity, MonitorSignal, MonitorSource, MonitorSourceHealth, Reader, SourceRead,
};

/// How long one fetch is shared by every reader.
pub(crate) const TTL: Duration = Duration::from_secs(30);

/// How long one `gh` call may take before the source is reported as unreachable.
pub(crate) const BUDGET: Duration = Duration::from_secs(4);

/// How many pull requests and runs one fetch asks for.
const WINDOW: usize = 40;

/// The trunk: a run on it is news even when it succeeds.
const TRUNK: &str = "master";

/// What one fetch brought back: pull requests and runs as `gh` prints them.
#[derive(Debug, Clone)]
pub(crate) struct Fetched {
    pub(crate) prs: Value,
    pub(crate) runs: Value,
}

type Fetch = Result<Fetched, (MonitorSourceHealth, String)>;

static CACHE: Mutex<Option<(PathBuf, Instant, Fetch)>> = Mutex::new(None);

/// Serialises the tests that read or write [`CACHE`]: it holds one repository's fetch.
#[cfg(test)]
pub(crate) static CACHE_TESTS: Mutex<()> = Mutex::new(());

/// Put `fetched` in the cache for `root`, as a fetch a moment ago would have: what a test of
/// a reader of this source hands it instead of the network.
#[cfg(test)]
pub(crate) fn seed(root: &Path, fetched: Fetched) {
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((root.to_path_buf(), Instant::now(), Ok(fetched)));
    }
}

/// The pull requests and runs of the repository at `root`, from the cache when it is
/// younger than [`TTL`].
pub(crate) fn fetch(root: &Path) -> Fetch {
    fetch_with("gh", root)
}

/// [`fetch`], asking `program` in place of `gh`: the seam a test puts its own program in.
fn fetch_with(program: &str, root: &Path) -> Fetch {
    if let Ok(cache) = CACHE.lock() {
        if let Some((at_root, at, fetched)) = cache.as_ref() {
            if at_root == root && at.elapsed() < TTL {
                return fetched.clone();
            }
        }
    }
    let fetched = fetch_now(program, root);
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((root.to_path_buf(), Instant::now(), fetched.clone()));
    }
    fetched
}

fn fetch_now(program: &str, root: &Path) -> Fetch {
    let prs = run(
        program,
        root,
        &[
            "pr",
            "list",
            "--state",
            "all",
            "--limit",
            &WINDOW.to_string(),
            "--json",
            "number,title,state,createdAt,mergedAt,closedAt,headRefName,author,url",
        ],
    )?;
    let runs = run(
        program,
        root,
        &[
            "run",
            "list",
            "--limit",
            &WINDOW.to_string(),
            "--json",
            "databaseId,workflowName,displayTitle,status,conclusion,event,headBranch,createdAt,startedAt,updatedAt,url",
        ],
    )?;
    Ok(Fetched {
        prs,
        runs: with_deploy_jobs(program, root, runs),
    })
}

/// `runs` with the jobs of every failed deploy run attached under `jobs`, each asked within
/// [`BUDGET`]; a run whose jobs could not be read keeps its plain verdict.
fn with_deploy_jobs(program: &str, root: &Path, mut runs: Value) -> Value {
    for item in runs.as_array_mut().into_iter().flatten() {
        let failed_deploy = text(item, "status") == "completed"
            && verdict(&text(item, "conclusion")) == Verdict::Failed
            && family(&text(item, "workflowName")) == "deploy";
        let Some(id) = item["databaseId"].as_u64().filter(|_| failed_deploy) else {
            continue;
        };
        if let Ok(view) = run(
            program,
            root,
            &["run", "view", &id.to_string(), "--json", "jobs"],
        ) {
            item["jobs"] = view["jobs"].clone();
        }
    }
    runs
}

/// One call of `program`, bounded by [`BUDGET`], its stdout parsed as JSON; every failure is
/// reported as `gh`'s, because `gh` is the only program asked in earnest.
fn run(program: &str, root: &Path, args: &[&str]) -> Result<Value, (MonitorSourceHealth, String)> {
    // a group of its own, ended with whatever it started at the budget, and its output read
    // while it runs: a `gh run list` longer than a pipe holds is answered, not timed out
    let run = crate::process::run_bounded(
        Command::new(program).args(args).current_dir(root),
        BUDGET,
        Duration::from_millis(25),
    )
    .map_err(|e| {
        (
            MonitorSourceHealth::Absent,
            format!("gh could not be started: {e}"),
        )
    })?;
    let Some(status) = run.status else {
        return Err((
            MonitorSourceHealth::Error,
            format!("gh {} took longer than {}s", args[0], BUDGET.as_secs()),
        ));
    };
    let out = String::from_utf8_lossy(&run.stdout);
    let err = String::from_utf8_lossy(&run.stderr);
    if !status.success() {
        let reason = err
            .lines()
            .next()
            .unwrap_or("no reason given")
            .trim()
            .to_string();
        return Err((
            MonitorSourceHealth::Error,
            format!("gh {} failed: {reason}", args[0]),
        ));
    }
    serde_json::from_str(&out).map_err(|e| {
        (
            MonitorSourceHealth::Error,
            format!("gh {} printed no JSON: {e}", args[0]),
        )
    })
}

/// Fold what `gh` printed into signals after `after` (Unix seconds); without a position,
/// only moments at or after `since` are shown.
pub(crate) fn fold(
    fetched: &Fetched,
    after: Option<u64>,
    since: u64,
    reader: &Reader,
) -> SourceRead<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    fold_at(fetched, after, since, reader, now)
}

/// [`fold`] as of `now` (Unix seconds): the clock an unfinished run's deadline is read on.
pub(crate) fn fold_at(
    fetched: &Fetched,
    after: Option<u64>,
    since: u64,
    reader: &Reader,
    now: u64,
) -> SourceRead<u64> {
    let mut moments: Vec<(u64, Option<MonitorSignal>)> = Vec::new();
    for pr in fetched.prs.as_array().into_iter().flatten() {
        moments.extend(pull_request(pr, reader));
    }
    for run in fetched.runs.as_array().into_iter().flatten() {
        if let Some(moment) = workflow_run(run, reader) {
            moments.push(moment);
        } else if let Some(moment) = overdue_run(run, reader, now) {
            moments.push(moment);
        }
    }
    moments.sort_by_key(|(at, _)| *at);
    let floor = after.unwrap_or_else(|| since.saturating_sub(1));
    let mut read = SourceRead::default();
    for (at, signal) in moments {
        read.high = Some(read.high.map_or(at, |h: u64| h.max(at)));
        if at <= floor {
            continue;
        }
        match signal {
            Some(signal) => read.signals.push((at, signal)),
            None => read.suppressed += 1,
        }
    }
    if let Some(after) = after {
        read.high = Some(read.high.map_or(after, |h| h.max(after)));
    }
    read
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn time(v: &Value, key: &str) -> Option<u64> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .and_then(parse_rfc3339)
}

/// The moments of one pull request: opened, and merged or closed.
fn pull_request(pr: &Value, reader: &Reader) -> Vec<(u64, Option<MonitorSignal>)> {
    let number = pr["number"].as_u64();
    let title = text(pr, "title");
    let branch = text(pr, "headRefName");
    let author = pr["author"]["login"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let n = number.map(|n| format!("#{n}")).unwrap_or_default();
    let make = |at: u64, kind: &str, severity, what: String| {
        let mut s = MonitorSignal::new(at, MonitorSource::Github, kind, severity, &what);
        s.pr = number;
        s.branch = Some(branch.clone()).filter(|b| !b.is_empty());
        s.actor = Some(author.clone()).filter(|a| !a.is_empty());
        s.link = Some(text(pr, "url")).filter(|u| !u.is_empty());
        s.for_you = reader.named_in(&title) || reader.named_in(&branch);
        s
    };
    let mut moments = Vec::new();
    if let Some(at) = time(pr, "createdAt") {
        moments.push((
            at,
            Some(make(
                at,
                "pr_opened",
                MonitorSeverity::Info,
                format!("{n} opened: {title}"),
            )),
        ));
    }
    if let Some(at) = time(pr, "mergedAt") {
        moments.push((
            at,
            Some(make(
                at,
                "pr_merged",
                MonitorSeverity::Info,
                format!("{n} merged: {title}"),
            )),
        ));
    } else if text(pr, "state") == "CLOSED" {
        if let Some(at) = time(pr, "closedAt") {
            moments.push((
                at,
                Some(make(
                    at,
                    "pr_closed",
                    MonitorSeverity::Info,
                    format!("{n} closed: {title}"),
                )),
            ));
        }
    }
    moments
}

/// The moment a workflow run finished, and whether it is news.
fn workflow_run(run: &Value, reader: &Reader) -> Option<(u64, Option<MonitorSignal>)> {
    if text(run, "status") != "completed" {
        return None;
    }
    let at = time(run, "updatedAt")?;
    let conclusion = text(run, "conclusion");
    let workflow = text(run, "workflowName");
    let branch = text(run, "headBranch");
    let trunk = branch == TRUNK;
    let verdict = verdict(&conclusion);
    if verdict == Verdict::Succeeded && !trunk {
        return Some((at, None));
    }
    let family = family(&workflow);
    let failed_jobs = failed_jobs(run);
    let deployed = family == "deploy" && verdict == Verdict::Failed && job_succeeded(run, "deploy");
    let (outcome, severity) = match verdict {
        Verdict::Failed if deployed => ("needs_help", MonitorSeverity::Attention),
        Verdict::Failed => ("failed", MonitorSeverity::Attention),
        Verdict::Cancelled if trunk => ("cancelled", MonitorSeverity::Attention),
        Verdict::Cancelled => ("cancelled", MonitorSeverity::Info),
        Verdict::Succeeded => ("succeeded", MonitorSeverity::Info),
    };
    let detail = if deployed {
        format!(" (deployed; {} failed)", failed_jobs.join(", "))
    } else {
        String::new()
    };
    let mut s = MonitorSignal::new(
        at,
        MonitorSource::Github,
        &format!("{family}_{outcome}"),
        severity,
        &format!(
            "{workflow} {conclusion} on {branch}{detail}: {}",
            text(run, "displayTitle")
        ),
    );
    s.branch = Some(branch.clone()).filter(|b| !b.is_empty());
    s.link = Some(text(run, "url")).filter(|u| !u.is_empty());
    s.for_you = verdict != Verdict::Succeeded && reader.named_in(&branch);
    Some((at, Some(s)))
}

/// The moment a run that has not finished outlasted its deadline, once it has: dated at the
/// deadline, so it is one signal however often the source is read. A run without the time
/// its state began is not judged.
fn overdue_run(run: &Value, reader: &Reader, now: u64) -> Option<(u64, Option<MonitorSignal>)> {
    let status = text(run, "status");
    let workflow = text(run, "workflowName");
    let deadline = crate::watchdog::model::run_deadline(&workflow, &status)?;
    let began = if status == "in_progress" {
        time(run, "startedAt").or_else(|| time(run, "createdAt"))?
    } else {
        time(run, "createdAt")?
    };
    let at = began + deadline;
    if now < at {
        return None;
    }
    let branch = text(run, "headBranch");
    let mut s = MonitorSignal::new(
        at,
        MonitorSource::Github,
        &format!("{}_overdue", family(&workflow)),
        MonitorSeverity::Attention,
        &format!(
            "{workflow} {status} on {branch} past its {} deadline: {}",
            crate::watchdog::model::human(deadline),
            text(run, "displayTitle")
        ),
    );
    s.branch = Some(branch.clone()).filter(|b| !b.is_empty());
    s.link = Some(text(run, "url")).filter(|u| !u.is_empty());
    s.for_you = branch == TRUNK || reader.named_in(&branch);
    Some((at, Some(s)))
}

/// What a finished run's conclusion says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Succeeded,
    Cancelled,
    Failed,
}

fn verdict(conclusion: &str) -> Verdict {
    match conclusion {
        "success" | "skipped" | "neutral" => Verdict::Succeeded,
        "cancelled" => Verdict::Cancelled,
        _ => Verdict::Failed,
    }
}

/// The family a workflow's signals are named by: `release`, `deploy` or `run`.
fn family(workflow: &str) -> &'static str {
    let lower = workflow.to_lowercase();
    if lower.contains("release") {
        "release"
    } else if lower.contains("pages") || lower.contains("deploy") {
        "deploy"
    } else {
        "run"
    }
}

/// The names of a run's jobs that failed, when its jobs were read.
fn failed_jobs(run: &Value) -> Vec<String> {
    run["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|j| verdict(j["conclusion"].as_str().unwrap_or("failure")) == Verdict::Failed)
        .map(|j| text(j, "name"))
        .collect()
}

fn job_succeeded(run: &Value, name: &str) -> bool {
    run["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|j| text(j, "name") == name && j["conclusion"].as_str() == Some("success"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fetched() -> Fetched {
        Fetched {
            prs: json!([
                {"number": 868, "title": "fix: the lab image survives", "state": "MERGED",
                 "createdAt": "2026-10-10T19:00:00Z", "mergedAt": "2026-10-10T20:00:00Z",
                 "closedAt": "2026-10-10T20:00:00Z", "headRefName": "fix/lab",
                 "author": {"login": "korczis"}, "url": "https://github.com/o/r/pull/868"},
                {"number": 870, "title": "a hello names its recipient", "state": "CLOSED",
                 "createdAt": "2026-10-10T19:30:00Z", "mergedAt": null,
                 "closedAt": "2026-10-10T20:30:00Z", "headRefName": "fix/1b-hello",
                 "author": {"login": "korczis"}, "url": ""},
                {"number": 871, "title": "open", "state": "OPEN",
                 "createdAt": "2026-10-10T20:45:00Z", "headRefName": "fix/y", "author": {}}
            ]),
            runs: json!([
                {"status": "completed", "conclusion": "success", "workflowName": "Deploy Pages",
                 "headBranch": "master", "updatedAt": "2026-10-10T20:10:00Z",
                 "displayTitle": "Merge #868", "url": "https://github.com/o/r/actions/runs/1"},
                {"status": "completed", "conclusion": "success", "workflowName": "ci",
                 "headBranch": "fix/y", "updatedAt": "2026-10-10T20:20:00Z", "displayTitle": "y"},
                {"status": "completed", "conclusion": "failure", "workflowName": "ci",
                 "headBranch": "fix/1b-hello", "updatedAt": "2026-10-10T20:25:00Z",
                 "displayTitle": "hello"},
                {"status": "in_progress", "conclusion": "", "workflowName": "Release",
                 "headBranch": "master", "updatedAt": "2026-10-10T20:50:00Z", "displayTitle": "v"}
            ]),
        }
    }

    #[test]
    fn every_moment_is_a_signal_and_a_green_branch_run_is_suppressed() {
        let read = fold(&fetched(), Some(0), 0, &Reader::named(Some("1b")));
        let kinds: Vec<&str> = read.signals.iter().map(|(_, s)| s.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec![
                "pr_opened",
                "pr_opened",
                "pr_merged",
                "deploy_succeeded",
                "run_failed",
                "pr_closed",
                "pr_opened"
            ]
        );
        assert_eq!(read.suppressed, 1, "the green run of a pull-request branch");
        let failed = &read.signals[4].1;
        assert_eq!(failed.severity, MonitorSeverity::Attention);
        assert!(failed.for_you, "it is the reader's branch");
        assert_eq!(
            read.signals[2].1.link.as_deref(),
            Some("https://github.com/o/r/pull/868")
        );
        assert_eq!(read.high, parse_rfc3339("2026-10-10T20:45:00Z"));
    }

    /// Master's validate run queued for twenty hours on 2026-12-03: one `run_overdue` at its
    /// second hour, never before, and a run still within its deadline is no signal at all.
    #[test]
    fn a_run_that_has_not_finished_is_news_once_it_outlasts_its_deadline() {
        let fetched = Fetched {
            prs: json!([]),
            runs: json!([
                {"status": "queued", "conclusion": "", "workflowName": "validate",
                 "headBranch": "master", "createdAt": "2026-12-03T10:50:00Z",
                 "updatedAt": "2026-12-03T10:50:00Z", "displayTitle": "Merge #3421"},
                {"status": "in_progress", "conclusion": "", "workflowName": "validate",
                 "headBranch": "fix/y", "createdAt": "2026-12-03T10:00:00Z",
                 "startedAt": "2026-12-04T06:40:00Z", "displayTitle": "y"},
                {"status": "queued", "conclusion": "", "workflowName": "validate",
                 "headBranch": "fix/z", "displayTitle": "a run without its creation time"}
            ]),
        };
        let now = parse_rfc3339("2026-12-04T07:06:00Z").unwrap();
        let read = fold_at(&fetched, Some(0), 0, &Reader::named(None), now);
        assert_eq!(read.signals.len(), 1, "{:?}", read.signals);
        let (at, s) = &read.signals[0];
        assert_eq!(s.kind, "run_overdue");
        assert_eq!(
            *at,
            parse_rfc3339("2026-12-03T12:50:00Z").unwrap(),
            "dated at the deadline"
        );
        assert_eq!(s.severity, MonitorSeverity::Attention);
        assert!(s.for_you, "the trunk's stall is everybody's");
        // a branch's overdue run is for whoever the branch names
        let late = parse_rfc3339("2026-12-04T10:41:00Z").unwrap();
        let read = fold_at(&fetched, Some(0), 0, &Reader::named(Some("y")), late);
        let branch = read
            .signals
            .iter()
            .find(|(_, s)| s.branch.as_deref() == Some("fix/y"))
            .unwrap();
        assert!(branch.1.for_you, "{:?}", read.signals);
        let early = parse_rfc3339("2026-12-03T12:49:00Z").unwrap();
        assert!(fold_at(&fetched, Some(0), 0, &Reader::named(None), early)
            .signals
            .is_empty());
    }

    #[test]
    fn a_cancelled_run_is_news_and_a_deployed_pages_run_needs_help_rather_than_failed() {
        let fetched = Fetched {
            prs: json!([]),
            runs: json!([
                {"status": "completed", "conclusion": "cancelled", "workflowName": "ci",
                 "headBranch": "fix/1b-lane", "updatedAt": "2026-10-11T09:53:00Z",
                 "displayTitle": "lane"},
                {"status": "completed", "conclusion": "cancelled", "workflowName": "pages",
                 "headBranch": "master", "updatedAt": "2026-10-11T09:54:00Z",
                 "displayTitle": "schedule"},
                {"status": "completed", "conclusion": "failure", "workflowName": "pages",
                 "headBranch": "master", "updatedAt": "2026-10-11T13:33:34Z",
                 "displayTitle": "schedule",
                 "jobs": [{"name": "owed", "conclusion": "success"},
                          {"name": "deploy", "conclusion": "success"},
                          {"name": "intervention", "conclusion": "failure"}]},
                {"status": "completed", "conclusion": "failure", "workflowName": "pages",
                 "headBranch": "master", "updatedAt": "2026-10-11T14:00:00Z",
                 "displayTitle": "schedule",
                 "jobs": [{"name": "deploy", "conclusion": "failure"}]},
                {"status": "completed", "conclusion": "failure", "workflowName": "pages",
                 "headBranch": "master", "updatedAt": "2026-10-11T14:30:00Z",
                 "displayTitle": "jobs unread"}
            ]),
        };
        let read = fold(&fetched, Some(0), 0, &Reader::named(Some("1b")));
        let seen: Vec<(&str, MonitorSeverity, bool)> = read
            .signals
            .iter()
            .map(|(_, s)| (s.kind.as_str(), s.severity, s.for_you))
            .collect();
        assert_eq!(
            seen,
            vec![
                ("run_cancelled", MonitorSeverity::Info, true),
                ("deploy_cancelled", MonitorSeverity::Attention, false),
                ("deploy_needs_help", MonitorSeverity::Attention, false),
                ("deploy_failed", MonitorSeverity::Attention, false),
                ("deploy_failed", MonitorSeverity::Attention, false),
            ]
        );
        assert_eq!(read.suppressed, 0, "nothing that stopped is folded away");
        assert!(
            read.signals[2]
                .1
                .summary
                .contains("(deployed; intervention failed)"),
            "{}",
            read.signals[2].1.summary
        );
    }

    #[test]
    fn a_position_is_a_second_and_resumes_after_it() {
        let after = parse_rfc3339("2026-10-10T20:25:00Z");
        let read = fold(&fetched(), after, 0, &Reader::default());
        let kinds: Vec<&str> = read.signals.iter().map(|(_, s)| s.kind.as_str()).collect();
        assert_eq!(kinds, vec!["pr_closed", "pr_opened"]);
        let late = parse_rfc3339("2026-10-11T00:00:00Z");
        let nothing = fold(&fetched(), late, 0, &Reader::default());
        assert!(nothing.signals.is_empty());
        assert_eq!(nothing.high, late, "the position never moves back");
    }

    #[test]
    fn a_fresh_read_reaches_back_to_the_window() {
        let since = parse_rfc3339("2026-10-10T20:30:00Z").unwrap();
        let read = fold(&fetched(), None, since, &Reader::default());
        assert_eq!(read.signals.len(), 2, "closed at 20:30 and opened at 20:45");
    }

    /// A program standing in for `gh`: it answers `pr list` and `run list` with JSON, counts
    /// its calls in `calls`, and fails `run list` when the file `fail-runs` exists.
    fn fake_gh(dir: &Path) -> PathBuf {
        let program = dir.join("fake-gh");
        std::fs::write(
            &program,
            concat!(
                "#!/bin/sh\n",
                "echo \"$1\" >> \"$(dirname \"$0\")/calls\"\n",
                "case \"$1\" in\n",
                "  pr) echo '[{\"number\": 5, \"title\": \"t\", \"state\": \"OPEN\", ",
                "\"createdAt\": \"2026-10-10T20:00:00Z\", \"headRefName\": \"fix/x\", \"author\": {}}]' ;;\n",
                "  run) [ -e \"$(dirname \"$0\")/fail-runs\" ] && { echo 'gh: no runs today' >&2; exit 1; }\n",
                "       echo '[]' ;;\n",
                "esac\n"
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        program
    }

    #[test]
    #[cfg(unix)]
    fn a_fetch_asks_twice_and_is_shared_until_it_is_stale_or_another_root_asks() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mj-gh-fetch-{}", std::process::id()));
        let (one, two) = (dir.join("one"), dir.join("two"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let program = fake_gh(&dir);
        let program = program.to_str().unwrap();
        let calls = || {
            std::fs::read_to_string(dir.join("calls"))
                .unwrap_or_default()
                .lines()
                .count()
        };

        let fetched = fetch_with(program, &one).expect("the fake answers");
        assert_eq!(fetched.prs[0]["number"], 5);
        assert_eq!(fetched.runs, json!([]));
        assert_eq!(calls(), 2, "one call for pull requests, one for runs");

        fetch_with(program, &one).expect("the cache answers");
        assert_eq!(calls(), 2, "a second read within the TTL asks nobody");

        std::fs::write(dir.join("fail-runs"), "").unwrap();
        let (state, reason) = fetch_with(program, &two).expect_err("runs fail for this root");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(
            reason.contains("gh run failed: gh: no runs today"),
            "{reason}"
        );
        assert_eq!(calls(), 4, "another root is asked afresh");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cache poisoned by a reader that panicked is passed by: the fetch asks afresh and
    /// leaves the cache alone.
    #[test]
    fn a_poisoned_cache_is_passed_by_and_the_fetch_asks_afresh() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let poisoner = std::thread::spawn(|| {
            let _held = CACHE.lock();
            panic!("a reader panics holding the cache");
        });
        assert!(poisoner.join().is_err());
        assert!(CACHE.is_poisoned());
        let fetched = fetch_with("majordomus-no-such-gh-binary", &std::env::temp_dir());
        CACHE.clear_poison();
        let (state, _) = fetched.expect_err("no such binary");
        assert_eq!(state, MonitorSourceHealth::Absent);
    }

    /// A program standing in for `gh run view <id> --json jobs`: it records each id it is
    /// asked for in `asked`, answers run 77 with two jobs and fails for any other.
    #[cfg(unix)]
    fn fake_gh_jobs(dir: &Path) -> PathBuf {
        let program = dir.join("fake-gh-jobs");
        std::fs::write(
            &program,
            concat!(
                "#!/bin/sh\n",
                "echo \"$3\" >> \"$(dirname \"$0\")/asked\"\n",
                "[ \"$1 $2 $3\" = \"run view 77\" ] || { echo 'gh: no such run' >&2; exit 1; }\n",
                "echo '{\"jobs\": [{\"name\": \"deploy\", \"conclusion\": \"success\"}, ",
                "{\"name\": \"owed\", \"conclusion\": \"failure\"}]}'\n"
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    #[test]
    #[cfg(unix)]
    fn only_a_failed_deploy_run_is_asked_for_its_jobs_and_one_that_cannot_be_read_keeps_its_verdict(
    ) {
        let dir = tempfile::tempdir().unwrap();
        let program = fake_gh_jobs(dir.path());
        let program = program.to_str().unwrap();
        let runs = json!([
            {"databaseId": 77, "status": "completed", "conclusion": "failure",
             "workflowName": "Deploy Pages"},
            {"databaseId": 78, "status": "completed", "conclusion": "failure",
             "workflowName": "pages"},
            {"databaseId": 79, "status": "completed", "conclusion": "failure",
             "workflowName": "ci"},
            {"databaseId": 80, "status": "completed", "conclusion": "success",
             "workflowName": "Deploy Pages"},
            {"databaseId": 81, "status": "in_progress", "conclusion": "",
             "workflowName": "Deploy Pages"},
            {"status": "completed", "conclusion": "failure", "workflowName": "Deploy Pages"}
        ]);
        let read = with_deploy_jobs(program, dir.path(), runs);
        assert_eq!(
            read[0]["jobs"],
            json!([{"name": "deploy", "conclusion": "success"},
                   {"name": "owed", "conclusion": "failure"}]),
            "the failed deploy run carries its jobs"
        );
        assert_eq!(failed_jobs(&read[0]), ["owed"]);
        assert!(
            read[1].get("jobs").is_none(),
            "a run whose jobs failed to read"
        );
        for (i, why) in [
            (2, "not a deploy"),
            (3, "succeeded"),
            (4, "not completed"),
            (5, "no id"),
        ] {
            assert!(read[i].get("jobs").is_none(), "{why}");
        }
        let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
        assert_eq!(asked.lines().collect::<Vec<_>>(), ["77", "78"]);
        assert_eq!(
            with_deploy_jobs(program, dir.path(), json!(null)),
            json!(null),
            "an answer that is no list is passed through"
        );
    }

    #[test]
    fn a_gh_that_outlives_its_budget_is_killed_and_reported() {
        let dir = std::env::temp_dir();
        let started = Instant::now();
        let (state, reason) = run("sleep", &dir, &["30"]).expect_err("sleep outlives the budget");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert_eq!(
            reason,
            format!("gh 30 took longer than {}s", BUDGET.as_secs())
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "it was not waited out"
        );
    }

    #[test]
    fn a_moment_without_its_time_is_no_moment_and_a_release_is_named_so() {
        let fetched = Fetched {
            prs: json!([
                {"number": 1, "title": "no dates", "state": "OPEN", "headRefName": "a"},
                {"number": 2, "title": "closed, no date", "state": "CLOSED",
                 "createdAt": "2026-10-10T19:00:00Z", "headRefName": "b"}
            ]),
            runs: json!([
                {"status": "completed", "conclusion": "failure", "workflowName": "ci",
                 "headBranch": "master"},
                {"status": "completed", "conclusion": "success", "workflowName": "Release",
                 "headBranch": "master", "updatedAt": "2026-10-10T20:00:00Z", "displayTitle": "v1"}
            ]),
        };
        let read = fold(&fetched, Some(0), 0, &Reader::default());
        let kinds: Vec<&str> = read.signals.iter().map(|(_, s)| s.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec!["pr_opened", "release_succeeded"],
            "#1 has no moment, #2 only its opening, the undated run none"
        );
        assert_eq!(read.suppressed, 0);
    }

    /// A `gh` whose answer is longer than a pipe holds is read while it runs and answered
    /// within the budget, not held on its full pipe until the budget ends it.
    #[test]
    #[cfg(unix)]
    fn a_gh_answer_longer_than_a_pipe_is_read_within_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("gh");
        std::fs::write(
            &program,
            "#!/bin/sh\nprintf '['\ni=0\nwhile [ $i -lt 40000 ]; do printf '%s,' $i; i=$((i+1)); done\necho '0]'\n",
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let started = Instant::now();
        let answer = run(program.to_str().unwrap(), dir.path(), &["run"]).expect("gh answers");
        assert!(
            started.elapsed() < BUDGET,
            "the answer waited out the budget: {:?}",
            started.elapsed()
        );
        let items = answer.as_array().expect("a list").len();
        assert_eq!(items, 40_001, "every item of the long answer is read");
    }

    #[test]
    fn a_missing_gh_is_absent_and_a_failing_one_is_an_error() {
        let dir = std::env::temp_dir();
        let (state, reason) =
            run("majordomus-no-such-gh-binary", &dir, &["pr"]).expect_err("no such binary");
        assert_eq!(state, MonitorSourceHealth::Absent);
        assert!(reason.contains("could not be started"), "{reason}");
        let (state, reason) = run("false", &dir, &["pr"]).expect_err("false fails");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(reason.starts_with("gh pr failed"), "{reason}");
        let (state, reason) = run("echo", &dir, &["not json"]).expect_err("echo prints text");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(reason.contains("printed no JSON"), "{reason}");
        assert_eq!(run("echo", &dir, &["[1]"]).unwrap(), json!([1]));
    }
}
