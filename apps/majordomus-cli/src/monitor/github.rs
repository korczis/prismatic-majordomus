//! GitHub, folded into signals: pull requests opened, merged and closed, and finished
//! workflow runs.
//!
//! GitHub keeps the history, so the read is stateless: each pull request and each run says
//! when it was opened, merged, closed or finished, and a signal is one of those moments
//! after the cursor's second. Reaching GitHub is the network, so the fetch is bounded in
//! time, shared by every reader of the same root for [`TTL`], and an unreachable or missing
//! `gh` is a source state with its reason — never a quiet repository. One server answers for
//! every worktree of its repository, so each root keeps its own entry: with one slot, two
//! roots asking in turn evicted each other and every read went to the network (I5123).
//!
//! A run that succeeded is news only on the trunk (master's checks, a deploy, a release);
//! a pull request's green run is the expected and is counted as suppressed. A failed run is
//! always news, and so is a cancelled one: a person or a newer push stopped it, and nobody
//! learns which by its silence. A failed deploy workflow is asked for its jobs, because a
//! Pages run fails when its publisher asks for help even after the deploy job went out:
//! that is `deploy_needs_help`, not `deploy_failed`. A completed run's jobs never change, so
//! they are asked once per run and kept: on 2026-12-09 one server asked `gh run view` 28
//! times a minute for eight finished runs, most of the shared token's hourly budget.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::peers::{parse_rfc3339, rfc3339};

use super::{
    MonitorSeverity, MonitorSignal, MonitorSource, MonitorSourceHealth, Reader, SourceRead,
};

/// How long one fetch is shared by every reader of the same root.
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
    /// Why `runs` is empty without being asked: GitHub's REST quota is spent, so the runs are
    /// held until it resets while the pull requests, a GraphQL read with a quota of its own,
    /// are still read. `None` when the runs were read.
    pub(crate) runs_held: Option<String>,
}

/// How long the runs are held when the quota's reset cannot be read.
const HOLD_UNKNOWN: Duration = Duration::from_secs(300);

/// The longest hold: GitHub's REST quota is a window of one hour.
const HOLD_MAX: Duration = Duration::from_secs(3600);

/// Per repository, until when its workflow runs are not asked of GitHub's REST API, and the
/// note a page says meanwhile. `gh pr list` is GraphQL and `gh run list` and `gh run view` are
/// REST: the two quotas are separate, and on 2026-12-13 REST stood at 0 of 5000 while GraphQL
/// had 4376 left. A fetch that kept asking `gh run list` every [`TTL`] while REST was spent
/// failed whole, pull requests included, and spent nothing but the wait for the reset.
static REST_HELD: Mutex<Option<HashMap<PathBuf, (Instant, String)>>> = Mutex::new(None);

type Fetch = Result<Fetched, (MonitorSourceHealth, String)>;

/// The last fetch of each repository, by [`repository_key`], with when it was made.
static CACHE: Mutex<Option<HashMap<PathBuf, (Instant, Fetch)>>> = Mutex::new(None);

/// The repositories a fetch is under way for: a reader of one waits for it instead of asking
/// `gh` itself, so concurrent readers of an expired entry cost one fetch (single flight).
static IN_FLIGHT: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Wakes the readers waiting on [`IN_FLIGHT`] when a fetch ends.
static LANDED: Condvar = Condvar::new();

/// The jobs of each completed run read so far, by repository, run id and the run's
/// `updatedAt`: a finished run is final, and a re-run keeps its id but moves its
/// `updatedAt`, so it is asked again. `updatedAt` rather than `attempt`: `gh` 2.48, on one
/// mesh host, has no `attempt` field, and asking for it would fail the whole run list.
static JOBS: Mutex<Option<HashMap<JobKey, Value>>> = Mutex::new(None);

/// One completed run's place in [`JOBS`]: its repository, run id and `updatedAt`.
type JobKey = (PathBuf, u64, String);

/// The repository each root belongs to, as asked of git once per root.
static KEYS: Mutex<Option<HashMap<PathBuf, PathBuf>>> = Mutex::new(None);

/// A lock that a reader which panicked while holding it does not disable: the data behind a
/// poisoned lock is a cache, still correct to read, and skipping it would bring back the very
/// calls it exists to save.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(recover)
}

/// What a poisoned lock still holds: see [`lock`].
fn recover<G>(poisoned: PoisonError<G>) -> G {
    poisoned.into_inner()
}

/// The repository `root` belongs to: git's common directory, which every linked worktree of
/// one repository shares, so all of them share one fetch. A root git cannot place keys itself.
/// Git exports `GIT_DIR` and its kin to hooks; inherited, they would place every root in the
/// hook's repository, so they are removed, as everywhere else this crate runs git.
pub(crate) fn repository_key(root: &Path) -> PathBuf {
    if let Some(key) = lock(&KEYS).as_ref().and_then(|k| k.get(root)) {
        return key.clone();
    }
    let key = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| root.to_path_buf());
    lock(&KEYS)
        .get_or_insert_with(HashMap::new)
        .insert(root.to_path_buf(), key.clone());
    key
}

/// Serialises the tests that read or write [`CACHE`]: it holds one repository's fetch.
#[cfg(test)]
pub(crate) static CACHE_TESTS: Mutex<()> = Mutex::new(());

/// Put `fetched` in the cache for `root`, as a fetch a moment ago would have: what a test of
/// a reader of this source hands it instead of the network.
#[cfg(test)]
pub(crate) fn seed(root: &Path, fetched: Fetched) {
    lock(&CACHE)
        .get_or_insert_with(HashMap::new)
        .insert(repository_key(root), (Instant::now(), Ok(fetched)));
}

/// The pull requests and runs of the repository at `root`, from the cache when that
/// repository's entry is younger than [`TTL`].
pub(crate) fn fetch(root: &Path) -> Fetch {
    fetch_with("gh", root)
}

/// The cached fetch of `key` while it is younger than [`TTL`].
fn fresh(key: &Path) -> Option<Fetch> {
    lock(&CACHE)
        .as_ref()
        .and_then(|c| c.get(key))
        .filter(|(at, _)| at.elapsed() < TTL)
        .map(|(_, fetched)| fetched.clone())
}

/// Takes the fetch of `key` off [`IN_FLIGHT`] when dropped, even by a panic, and wakes every
/// reader waiting for it.
struct Flight(PathBuf);

impl Drop for Flight {
    fn drop(&mut self) {
        // the set exists: the flight was claimed in it (a loop, not `if let`, so no branch
        // that cannot happen is left for the changed-line coverage gate to call uncovered)
        for set in lock(&IN_FLIGHT).iter_mut() {
            set.remove(&self.0);
        }
        LANDED.notify_all();
    }
}

/// [`fetch`], asking `program` in place of `gh`: the seam a test puts its own program in.
/// A reader waits for another reader's fetch as long as one fetch can take: every `gh` call
/// is bounded by [`BUDGET`], and one fetch makes two calls and at most one per run of its
/// window, so a fetch under way always lands before a waiter gives up on it.
fn fetch_with(program: &str, root: &Path) -> Fetch {
    fetch_waiting(program, root, BUDGET * (2 + WINDOW as u32))
}

/// [`fetch_with`], waiting at most `wait` for another reader's fetch of the same repository
/// before asking itself.
fn fetch_waiting(program: &str, root: &Path, wait: Duration) -> Fetch {
    let key = repository_key(root);
    if let Some(fetched) = fresh(&key) {
        return fetched;
    }
    // one fetch per repository at a time: a reader that finds one under way waits for it, at
    // most `wait`, and then reads what it brought. Checking and claiming happen under one
    // lock (IN_FLIGHT, then CACHE: the only order the two are ever held in), so two readers
    // arriving together cannot both start one.
    let deadline = Instant::now() + wait;
    let mut flights = lock(&IN_FLIGHT);
    let claimed = loop {
        // a fetch that landed meanwhile answers, whether or not a marker is still up
        if let Some(fetched) = fresh(&key) {
            return fetched;
        }
        let set = flights.get_or_insert_with(HashSet::new);
        if !set.contains(&key) {
            set.insert(key.clone());
            break true;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break false;
        }
        flights = LANDED.wait_timeout(flights, left).unwrap_or_else(recover).0;
    };
    drop(flights);
    // a reader whose wait ran out fetches without claiming the flight: the one under way
    // keeps its marker, and only its owner takes it off
    let _flight = claimed.then(|| Flight(key.clone()));
    let started = Instant::now();
    let fetched = fetch_now(program, root, &key);
    let mut cache = lock(&CACHE);
    let cache = cache.get_or_insert_with(HashMap::new);
    cache.retain(|_, (at, _)| at.elapsed() < TTL);
    // an overlapping fetch that landed while this one ran is newer: it is not overwritten
    if !cache.get(&key).is_some_and(|(at, _)| *at > started) {
        cache.insert(key, (Instant::now(), fetched.clone()));
    }
    // wake the waiters now, also for a fetch that claimed no flight (no guard to wake them)
    LANDED.notify_all();
    fetched
}

/// Whether `gh`'s failure says GitHub's REST quota is spent: the primary hourly limit or a
/// secondary one.
///
/// ```text
/// rest_quota_spent("gh run failed: HTTP 403: API rate limit exceeded for user ID 1.") == true
/// rest_quota_spent("gh run failed: You have exceeded a secondary rate limit") == true
/// rest_quota_spent("gh run failed: HTTP 403: Resource not accessible by integration") == false
/// ```
pub(crate) fn rest_quota_spent(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("api rate limit exceeded") || m.contains("secondary rate limit")
}

/// The note of a hold on `key`'s runs while it lasts.
fn held(key: &Path) -> Option<String> {
    let mut holds = lock(&REST_HELD);
    let map = holds.as_mut()?;
    match map.get(key) {
        Some((until, note)) if Instant::now() < *until => Some(note.clone()),
        _ => {
            map.remove(key);
            None
        }
    }
}

/// Hold `key`'s runs until GitHub's REST quota resets, as `gh api rate_limit` says (a read the
/// quota does not count), at most [`HOLD_MAX`], or for [`HOLD_UNKNOWN`] when it cannot say;
/// returns the note a page says meanwhile.
fn hold(program: &str, root: &Path, key: &Path, reason: &str) -> String {
    let now = SystemTime::now();
    let wait = run(
        program,
        root,
        &["api", "rate_limit", "--jq", ".resources.core.reset"],
    )
    .ok()
    .and_then(|reset| reset.as_u64())
    .and_then(|reset| {
        (UNIX_EPOCH + Duration::from_secs(reset))
            .duration_since(now)
            .ok()
    })
    .map_or(HOLD_UNKNOWN, |wait| wait.min(HOLD_MAX));
    let note = format!(
        "workflow runs held until {}: GitHub's REST quota is spent ({reason}); pull requests are still read, over GraphQL, whose quota is separate",
        rfc3339(now + wait)
    );
    lock(&REST_HELD)
        .get_or_insert_with(HashMap::new)
        .insert(key.to_path_buf(), (Instant::now() + wait, note.clone()));
    note
}

fn fetch_now(program: &str, root: &Path, key: &Path) -> Fetch {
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
    // the runs are REST: while a hold lasts they are not asked, and a spent quota starts one
    // instead of failing the pull requests already read
    let (runs, runs_held) = match held(key) {
        Some(note) => (json!([]), Some(note)),
        None => match run(
            program,
            root,
            &[
                "run",
                "list",
                "--limit",
                &WINDOW.to_string(),
                "--json",
                "databaseId,workflowName,displayTitle,status,conclusion,event,headBranch,updatedAt,url",
            ],
        ) {
            Ok(runs) => (with_deploy_jobs(program, root, key, runs), None),
            Err((_, reason)) if rest_quota_spent(&reason) => {
                (json!([]), Some(hold(program, root, key, &reason)))
            }
            Err(failed) => return Err(failed),
        },
    };
    Ok(Fetched {
        prs,
        runs,
        runs_held,
    })
}

/// `runs` with the jobs of every failed deploy run attached under `jobs`, each asked within
/// [`BUDGET`] once per run and update and then kept, since a completed run is final; a run whose
/// jobs could not be read keeps its plain verdict and is asked again next time. What is kept
/// is pruned to the runs of this answer, so it never outgrows one window.
fn with_deploy_jobs(program: &str, root: &Path, key: &Path, mut runs: Value) -> Value {
    let mut seen = HashSet::new();
    for item in runs.as_array_mut().into_iter().flatten() {
        let failed_deploy = text(item, "status") == "completed"
            && verdict(&text(item, "conclusion")) == Verdict::Failed
            && family(&text(item, "workflowName")) == "deploy";
        let Some(id) = item["databaseId"].as_u64().filter(|_| failed_deploy) else {
            continue;
        };
        let memo = (key.to_path_buf(), id, text(item, "updatedAt"));
        seen.insert(memo.clone());
        let known = lock(&JOBS).as_ref().and_then(|j| j.get(&memo)).cloned();
        if let Some(jobs) = known {
            item["jobs"] = jobs;
        } else if let Ok(view) = run(
            program,
            root,
            &["run", "view", &id.to_string(), "--json", "jobs"],
        ) {
            item["jobs"] = view["jobs"].clone();
            lock(&JOBS)
                .get_or_insert_with(HashMap::new)
                .insert(memo, view["jobs"].clone());
        }
    }
    if let Some(jobs) = lock(&JOBS).as_mut() {
        jobs.retain(|memo, _| memo.0 != key || seen.contains(memo));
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
    let mut moments: Vec<(u64, Option<MonitorSignal>)> = Vec::new();
    for pr in fetched.prs.as_array().into_iter().flatten() {
        moments.extend(pull_request(pr, reader));
    }
    for run in fetched.runs.as_array().into_iter().flatten() {
        if let Some(moment) = workflow_run(run, reader) {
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
    read.note = fetched.runs_held.clone();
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
            runs_held: None,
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

    #[test]
    fn a_cancelled_run_is_news_and_a_deployed_pages_run_needs_help_rather_than_failed() {
        let fetched = Fetched {
            runs_held: None,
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

    /// A program standing in for `gh` whose REST quota is spent: `pr list` (GraphQL) answers,
    /// `run list` fails as GitHub does at 0 of 5000, and `api rate_limit` prints the contents of
    /// the file `reset` (a Unix second) or fails when it is absent. Every call's first two
    /// words are counted in `calls`.
    fn spent_gh(dir: &Path) -> PathBuf {
        let program = dir.join("spent-gh");
        std::fs::write(
            &program,
            concat!(
                "#!/bin/sh\n",
                "echo \"$1 $2\" >> \"$(dirname \"$0\")/calls\"\n",
                "case \"$1\" in\n",
                "  pr) echo '[{\"number\": 5, \"title\": \"t\", \"state\": \"OPEN\", ",
                "\"createdAt\": \"2026-10-10T20:00:00Z\", \"headRefName\": \"fix/x\", \"author\": {}}]' ;;\n",
                "  run) echo 'HTTP 403: API rate limit exceeded for user ID 1.' >&2; exit 1 ;;\n",
                "  api) [ -e \"$(dirname \"$0\")/reset\" ] || { echo 'gh: offline' >&2; exit 1; }\n",
                "       cat \"$(dirname \"$0\")/reset\" ;;\n",
                "esac\n"
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// The calls of `word` (e.g. "run list") a fake `gh` in `dir` has answered.
    fn calls_of(dir: &Path, word: &str) -> usize {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with(word))
            .count()
    }

    /// Forget `root`'s cached fetch and hold, as a TTL running out and a test ending do.
    fn forget(root: &Path) {
        let key = repository_key(root);
        if let Some(cache) = lock(&CACHE).as_mut() {
            cache.remove(&key);
        }
        if let Some(holds) = lock(&REST_HELD).as_mut() {
            holds.remove(&key);
        }
    }

    fn unix_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn a_spent_rest_quota_is_told_from_any_other_refusal() {
        assert!(rest_quota_spent(
            "gh run failed: HTTP 403: API rate limit exceeded for user ID 373331."
        ));
        assert!(rest_quota_spent(
            "gh run failed: You have exceeded a secondary rate limit."
        ));
        assert!(!rest_quota_spent(
            "gh run failed: HTTP 403: Resource not accessible by integration"
        ));
        assert!(!rest_quota_spent("gh run failed: gh: no runs today"));
    }

    /// REST spent, GraphQL not: the pull requests are still read, the runs are held with a
    /// note naming when the quota resets, and the page says so rather than failing whole.
    #[test]
    #[cfg(unix)]
    fn a_spent_rest_quota_holds_the_runs_and_keeps_the_pull_requests() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let reset = unix_now() + 120;
        std::fs::write(dir.path().join("reset"), reset.to_string()).unwrap();
        let program = spent_gh(dir.path());
        forget(&root);

        let fetched =
            fetch_with(program.to_str().unwrap(), &root).expect("REST spent is no failure");
        assert_eq!(fetched.prs[0]["number"], 5, "the GraphQL read survives");
        assert_eq!(fetched.runs, json!([]));
        let note = fetched.runs_held.clone().expect("the runs are held");
        assert!(note.contains("REST quota is spent"), "{note}");
        assert!(note.contains("over GraphQL"), "{note}");
        let until = rfc3339(UNIX_EPOCH + Duration::from_secs(reset));
        assert!(
            note.contains(&until),
            "the hold ends when the quota resets: {note}"
        );

        let reader = Reader::default();
        let read = fold(&fetched, None, 0, &reader);
        assert_eq!(
            read.note.as_deref(),
            Some(note.as_str()),
            "the page says it"
        );
        assert_eq!(read.signals.len(), 1, "the pull request is still news");
        forget(&root);
    }

    /// The measurement this change answers to: ten readers' fetches, each after the cache's
    /// TTL ran out, while REST stays spent. Before, each fetch asked `gh run list` again and
    /// failed whole (ten REST calls, ten pages without their pull requests); now the first
    /// fetch asks once, holds, and the other nine ask REST nothing.
    #[test]
    #[cfg(unix)]
    fn a_spent_quota_costs_one_rest_call_per_hold_not_one_per_ttl() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(dir.path().join("reset"), (unix_now() + 600).to_string()).unwrap();
        let program = spent_gh(dir.path());
        let program = program.to_str().unwrap();
        forget(&root);

        for _ in 0..10 {
            let fetched = fetch_with(program, &root).expect("every page is answered");
            assert_eq!(fetched.prs[0]["number"], 5);
            assert!(fetched.runs_held.is_some());
            // the TTL runs out: drop the cached fetch, keep the hold
            if let Some(cache) = lock(&CACHE).as_mut() {
                cache.remove(&repository_key(&root));
            }
        }
        assert_eq!(
            calls_of(dir.path(), "pr list"),
            10,
            "pull requests every time"
        );
        assert_eq!(
            calls_of(dir.path(), "run list"),
            1,
            "REST once per hold, not once per TTL"
        );
        assert_eq!(
            calls_of(dir.path(), "api rate_limit"),
            1,
            "the reset asked once, at no cost"
        );
        forget(&root);
    }

    /// A reset that cannot be read holds for [`HOLD_UNKNOWN`], and one further away than the
    /// quota's hour holds for [`HOLD_MAX`] at most.
    #[test]
    #[cfg(unix)]
    fn a_hold_is_bounded_whatever_the_reset_says() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let program = spent_gh(dir.path());
        let program = program.to_str().unwrap();
        let held_for = |root: &Path| {
            lock(&REST_HELD)
                .as_ref()
                .and_then(|h| h.get(&repository_key(root)))
                .map(|(until, _)| until.saturating_duration_since(Instant::now()))
                .expect("a hold")
        };

        forget(&root);
        fetch_with(program, &root).expect("answered");
        let unknown = held_for(&root);
        assert!(
            unknown <= HOLD_UNKNOWN && unknown > HOLD_UNKNOWN - Duration::from_secs(10),
            "{unknown:?}"
        );

        forget(&root);
        std::fs::write(dir.path().join("reset"), (unix_now() + 7200).to_string()).unwrap();
        fetch_with(program, &root).expect("answered");
        let capped = held_for(&root);
        assert!(
            capped <= HOLD_MAX && capped > HOLD_MAX - Duration::from_secs(10),
            "{capped:?}"
        );

        forget(&root);
        std::fs::write(dir.path().join("reset"), (unix_now() - 5).to_string()).unwrap();
        fetch_with(program, &root).expect("answered");
        assert!(
            held_for(&root) <= HOLD_UNKNOWN,
            "a reset already past holds as an unknown one"
        );
        forget(&root);
    }

    #[test]
    #[cfg(unix)]
    fn a_fetch_asks_twice_and_is_shared_per_root_until_it_is_stale() {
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

        fetch_with(program, &one).expect("the first root's entry survived the second root");
        assert_eq!(
            calls(),
            4,
            "a root another root asked after is still answered from the cache (I5123)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cache poisoned by a reader that panicked is still read: it holds a fetch, and
    /// skipping it would send every later reader to the network (I5123).
    #[test]
    fn a_poisoned_cache_is_still_read() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            Fetched {
                runs_held: None,
                prs: json!([{"number": 9}]),
                runs: json!([]),
            },
        );
        let poisoner = std::thread::spawn(|| {
            let _held = CACHE.lock();
            panic!("a reader panics holding the cache");
        });
        assert!(poisoner.join().is_err());
        assert!(CACHE.is_poisoned());
        let fetched = fetch_with("majordomus-no-such-gh-binary", dir.path());
        CACHE.clear_poison();
        assert_eq!(
            fetched.expect("the seeded fetch answers").prs[0]["number"],
            9,
            "the poisoned cache answered; nobody was asked"
        );
    }

    /// A `gh` that takes `delay` seconds, answers `pr` and `run` with `[]` and counts its
    /// calls in `calls`.
    #[cfg(unix)]
    fn slow_gh(dir: &Path, delay: &str) -> PathBuf {
        let program = dir.join("slow-gh");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho \"$1\" >> \"$(dirname \"$0\")/calls\"\nsleep {delay}\necho '[]'\n"
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    fn count_calls(dir: &Path) -> usize {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    /// Readers that ask at once for an expired entry cost one fetch: the others wait for it
    /// and read what it brought (single flight, I5123).
    #[test]
    #[cfg(unix)]
    fn concurrent_readers_of_one_repository_cost_one_fetch() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = slow_gh(dir.path(), "0.4");
        // a barrier releases every reader at once, so all of them reach the claim together
        let gate = std::sync::Arc::new(std::sync::Barrier::new(4));
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (program, root) = (program.clone(), dir.path().to_path_buf());
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    fetch_with(program.to_str().unwrap(), &root)
                })
            })
            .collect();
        for reader in readers {
            reader.join().unwrap().expect("every reader is answered");
        }
        assert_eq!(
            count_calls(dir.path()),
            2,
            "one pull-request call and one run call for four readers"
        );
    }

    /// A reader whose wait for another reader's fetch runs out asks for itself rather than
    /// waiting forever on a fetch that never lands; it does not take the other reader's
    /// marker off, and the other fetch, landing later than it started, is not overwritten.
    #[test]
    #[cfg(unix)]
    fn a_wait_that_runs_out_asks_for_itself_and_overwrites_nothing_newer() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = slow_gh(dir.path(), "0.4");
        let key = repository_key(dir.path());
        // another reader's fetch is under way and never lands within the wait
        lock(&IN_FLIGHT)
            .get_or_insert_with(HashSet::new)
            .insert(key.clone());
        let started = Instant::now();
        let reader = {
            let (program, root) = (program.clone(), dir.path().to_path_buf());
            std::thread::spawn(move || {
                fetch_waiting(program.to_str().unwrap(), &root, Duration::from_millis(150))
            })
        };
        // the other fetch lands while this reader's own (slow) fetch is still running: wait
        // for its first call, so the order does not depend on how fast the thread started
        let until = Instant::now() + Duration::from_secs(20);
        while count_calls(dir.path()) == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        seed(
            dir.path(),
            Fetched {
                runs_held: None,
                prs: json!([{"number": 9}]),
                runs: json!([]),
            },
        );
        let own = reader.join().unwrap().expect("it asked for itself");
        assert_eq!(own.prs, json!([]), "the reader got its own answer");
        assert!(
            started.elapsed() >= Duration::from_millis(150),
            "it waited first"
        );
        assert_eq!(count_calls(dir.path()), 2);
        assert!(
            lock(&IN_FLIGHT).as_ref().unwrap().contains(&key),
            "the marker of the fetch it did not own is left alone"
        );
        assert_eq!(
            fresh(&key).unwrap().unwrap().prs[0]["number"],
            9,
            "the newer fetch that landed meanwhile was not overwritten"
        );
        lock(&IN_FLIGHT).as_mut().unwrap().remove(&key);
    }

    /// Every linked worktree of one repository shares one fetch: the cache is keyed by the
    /// repository, not by the root a reader asked from (I5123).
    #[test]
    #[cfg(unix)]
    fn two_worktrees_of_one_repository_share_one_fetch() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let (main, linked) = (dir.path().join("main"), dir.path().join("linked"));
        let git = |cwd: &Path, args: &[&str]| {
            let ok = Command::new("git")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_COMMON_DIR")
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "user.name=t",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .current_dir(cwd)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        std::fs::create_dir_all(&main).unwrap();
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "root"]);
        git(&main, &["worktree", "add", "-q", linked.to_str().unwrap()]);
        assert_eq!(repository_key(&main), repository_key(&linked));
        assert_ne!(
            repository_key(&main),
            main,
            "a repository is keyed by git's common dir"
        );

        let program = slow_gh(dir.path(), "0");
        let program = program.to_str().unwrap();
        fetch_with(program, &main).expect("the main checkout is answered");
        fetch_with(program, &linked).expect("the linked worktree is answered");
        assert_eq!(
            count_calls(dir.path()),
            2,
            "the second root read the first one's fetch"
        );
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
        let read = with_deploy_jobs(program, dir.path(), dir.path(), runs);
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
        let again = with_deploy_jobs(program, dir.path(), dir.path(), read.clone());
        assert_eq!(
            again[0]["jobs"], read[0]["jobs"],
            "the kept jobs are the read ones"
        );
        let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
        assert_eq!(
            asked.lines().collect::<Vec<_>>(),
            ["77", "78", "78"],
            "a completed run's jobs are asked once; one that failed to read is asked again"
        );
        assert_eq!(
            with_deploy_jobs(program, dir.path(), dir.path(), json!(null)),
            json!(null),
            "an answer that is no list is passed through"
        );
    }

    /// A re-run keeps its run id but is a new attempt, so its jobs are asked again; and what
    /// is kept is only what the latest answer still lists.
    #[test]
    #[cfg(unix)]
    fn a_rerun_is_asked_again_and_what_is_kept_follows_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let program = fake_gh_jobs(dir.path());
        let program = program.to_str().unwrap();
        let attempt = |n: u64| {
            json!([{"databaseId": 77, "updatedAt": format!("2026-12-10T0{n}:00:00Z"),
                    "status": "completed", "conclusion": "failure",
                    "workflowName": "Deploy Pages"}])
        };
        let asked = || {
            std::fs::read_to_string(dir.path().join("asked"))
                .unwrap()
                .lines()
                .count()
        };
        with_deploy_jobs(program, dir.path(), dir.path(), attempt(1));
        with_deploy_jobs(program, dir.path(), dir.path(), attempt(1));
        assert_eq!(asked(), 1, "one attempt is asked once");
        with_deploy_jobs(program, dir.path(), dir.path(), attempt(2));
        assert_eq!(asked(), 2, "the re-run is a new attempt");
        let kept = |id: u64, n: u64| {
            let updated = format!("2026-12-10T0{n}:00:00Z");
            lock(&JOBS)
                .as_ref()
                .is_some_and(|j| j.contains_key(&(dir.path().to_path_buf(), id, updated)))
        };
        assert!(
            kept(77, 2) && !kept(77, 1),
            "only the attempt the window lists is kept"
        );
        with_deploy_jobs(program, dir.path(), dir.path(), json!([]));
        assert!(!kept(77, 2), "a run that left the window is forgotten");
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
            runs_held: None,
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
