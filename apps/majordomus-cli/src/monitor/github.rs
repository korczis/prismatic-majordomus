//! GitHub, folded into signals: pull requests opened, merged and closed, and finished
//! workflow runs.
//!
//! GitHub keeps the history, so the read is stateless: each pull request and each run says
//! when it was opened, merged, closed or finished, and a signal is one of those moments
//! after the cursor's second. Reaching GitHub is the network, so the fetch is bounded in
//! time, shared by every reader of the same repository for its TTL, and an unreachable or
//! missing `gh` is a source state with its reason — never a quiet repository. One server
//! answers for every worktree of its repository, so the cache is keyed by the repository:
//! with one slot, two roots asking in turn evicted each other and every read went to the
//! network (I5123).
//!
//! A run that succeeded is news only on the trunk (its checks, a deploy, a release); a pull
//! request's green run is the expected and is counted as suppressed. A failed run is always
//! news, and so is a cancelled one: a person or a newer push stopped it, and nobody learns
//! which by its silence. A failed deploy workflow is asked for its jobs, because a Pages run
//! fails when its publisher asks for help even after the deploy job went out: that is
//! `deploy_needs_help`, not `deploy_failed`. A completed run's jobs never change, so they are
//! asked once per run and kept: on 2026-12-09 one server asked `gh run view` 28 times a
//! minute for eight finished runs, most of the shared token's hourly budget.
//!
//! What it reads by is `monitor.github` in policy ([`settings`]); how much of the shared
//! token is left decides whether it reads at all ([`budget`]); and the `monitor.github`
//! capability shows all of it ([`report`]). An error after a good fetch answers with that
//! fetch, marked stale with its age, rather than with nothing.

mod budget;
mod settings;

pub use budget::{GithubLimit, GithubSample};
use settings::GithubPolicyValue;
pub(crate) use settings::{Rules, Settings};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::peers::parse_rfc3339;

use super::{
    MonitorSeverity, MonitorSignal, MonitorSource, MonitorSourceHealth, Reader, SourceRead,
};

/// How long one `gh` call may take by default (`monitor.github.call_budget_seconds`).
#[cfg(test)]
pub(crate) const BUDGET: Duration = Duration::from_secs(settings::CALL_BUDGET_SECONDS.0);

/// What one fetch brought back: pull requests and runs as `gh` prints them, and the rules
/// their signals are named by.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fetched {
    pub(crate) prs: Value,
    pub(crate) runs: Value,
    pub(crate) rules: Rules,
}

type Fetch = Result<Fetched, (MonitorSourceHealth, String)>;

/// One repository's cached answer.
#[derive(Debug, Clone)]
struct Entry {
    /// When it was cached, for the TTL.
    at: Instant,
    /// When what it answers with was fetched (earlier than `at` for a stale answer).
    fetched_at: SystemTime,
    fetch: Fetch,
    /// How long it is shared: the policy's TTL × the backoff band's factor.
    ttl: Duration,
    /// Whether it is the last good fetch standing in for a failed or skipped one.
    stale: bool,
    /// Why it is stale: the error, or why no call was made.
    reason: Option<String>,
}

/// The last answer of each repository, by [`repository_key`].
static CACHE: Mutex<Option<HashMap<PathBuf, Entry>>> = Mutex::new(None);

/// The last good fetch of each repository: what an error or a skipped call answers with.
static LAST_OK: Mutex<Option<HashMap<PathBuf, (SystemTime, Fetched)>>> = Mutex::new(None);

/// The settings each repository's last fetch read: a waiter's wait comes from them, so a
/// reader that only waits never parses the policy.
static SETTINGS: Mutex<Option<HashMap<PathBuf, Settings>>> = Mutex::new(None);

/// The repositories a fetch is under way for: a reader of one waits for it instead of asking
/// `gh` itself, so concurrent readers of an expired entry cost one fetch (single flight).
static IN_FLIGHT: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Wakes the readers waiting on [`IN_FLIGHT`] when a fetch ends.
static LANDED: Condvar = Condvar::new();

/// The jobs of each completed run read so far, by repository, run id and the run's
/// `updatedAt`: a finished run is final, and a re-run keeps its id but moves its
/// `updatedAt`, so it is asked again. `updatedAt` rather than `attempt`: `gh` 2.48, on one
/// mesh host, has no `attempt` field, and asking for it would fail the whole run list.
static JOBS: Mutex<Option<HashMap<(PathBuf, u64, String), Value>>> = Mutex::new(None);

/// The repository each root belongs to, as asked of git once per root.
static KEYS: Mutex<Option<HashMap<PathBuf, PathBuf>>> = Mutex::new(None);

/// What this process's GitHub source did since it started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubCounters {
    /// Reads answered from the cache.
    pub hits: u64,
    /// Reads that found no fresh entry and fetched, or decided not to.
    pub misses: u64,
    /// Reads that waited for another reader's fetch of the same repository.
    pub single_flight_waits: u64,
    /// `gh` calls made, by kind (`pr list`, `run list`, `run view`, `api rate_limit`).
    pub gh_calls: BTreeMap<String, u64>,
    /// Calls GitHub refused for its rate limit, by kind.
    pub rate_limited: BTreeMap<String, u64>,
    /// Fetches not made because the budget was under the floor.
    pub calls_skipped_floor: u64,
    /// Fetches not made because GitHub's rate limit was still backing off.
    pub calls_skipped_backoff: u64,
    /// Finished runs whose jobs are kept, answered without a call.
    pub jobs_kept: u64,
}

static STATS: Mutex<Option<GithubCounters>> = Mutex::new(None);

/// Change the counters.
pub(crate) fn count(change: impl FnOnce(&mut GithubCounters)) {
    change(lock(&STATS).get_or_insert_with(GithubCounters::default));
}

/// The kind a `gh` call is counted by: its first two words.
pub(crate) fn run_kind(args: &[&str]) -> String {
    args.iter().take(2).copied().collect::<Vec<_>>().join(" ")
}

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
    lock(&CACHE).get_or_insert_with(HashMap::new).insert(
        repository_key(root),
        Entry {
            at: Instant::now(),
            fetched_at: SystemTime::now(),
            fetch: Ok(fetched),
            ttl: Settings::default().ttl,
            stale: false,
            reason: None,
        },
    );
}

/// Put `fetched` in the cache for `root` as a last good fetch standing in for a failed one,
/// with `reason` as why: what a test of the stale path of a reader hands it.
#[cfg(test)]
pub(crate) fn seed_stale(root: &Path, fetched: Fetched, reason: &str) {
    lock(&CACHE).get_or_insert_with(HashMap::new).insert(
        repository_key(root),
        Entry {
            at: Instant::now(),
            fetched_at: SystemTime::now(),
            fetch: Ok(fetched),
            ttl: Settings::default().ttl,
            stale: true,
            reason: Some(reason.into()),
        },
    );
}

/// The pull requests and runs of the repository at `root`, from the cache when that
/// repository's entry is younger than its TTL.
pub(crate) fn fetch(root: &Path) -> Fetch {
    fetch_with("gh", root)
}

/// The cached answer of `key` while it is younger than its TTL.
fn fresh(key: &Path) -> Option<Fetch> {
    lock(&CACHE)
        .as_ref()
        .and_then(|c| c.get(key))
        .filter(|e| e.at.elapsed() < e.ttl)
        .map(|e| e.fetch.clone())
}

/// Takes the fetch of `key` off [`IN_FLIGHT`] when dropped, even by a panic, and wakes every
/// reader waiting for it.
struct Flight(PathBuf);

impl Drop for Flight {
    fn drop(&mut self) {
        for set in lock(&IN_FLIGHT).iter_mut() {
            set.remove(&self.0);
        }
        LANDED.notify_all();
    }
}

/// [`fetch`], asking `program` in place of `gh`: the seam a test puts its own program in.
/// A reader waits for another reader's fetch as long as one fetch can take
/// ([`Settings::wait`]), so a fetch under way always lands before a waiter gives up on it.
fn fetch_with(program: &str, root: &Path) -> Fetch {
    fetch_waiting(program, root, None)
}

/// [`fetch_with`], waiting at most `wait` (default: the repository's [`Settings::wait`]) for
/// another reader's fetch of the same repository before asking itself.
fn fetch_waiting(program: &str, root: &Path, wait: Option<Duration>) -> Fetch {
    let key = repository_key(root);
    if let Some(fetched) = fresh(&key) {
        count(|c| c.hits += 1);
        return fetched;
    }
    let wait = wait.unwrap_or_else(|| {
        lock(&SETTINGS)
            .as_ref()
            .and_then(|s| s.get(&key))
            .map_or_else(|| Settings::default().wait(), Settings::wait)
    });
    // one fetch per repository at a time: a reader that finds one under way waits for it, at
    // most `wait`, and then reads what it brought. Checking and claiming happen under one
    // lock (IN_FLIGHT, then CACHE: the only order the two are ever held in), so two readers
    // arriving together cannot both start one.
    let deadline = Instant::now() + wait;
    let mut flights = lock(&IN_FLIGHT);
    let mut waited = false;
    let claimed = loop {
        // a fetch that landed meanwhile answers, whether or not a marker is still up
        if let Some(fetched) = fresh(&key) {
            drop(flights);
            count(|c| c.hits += 1);
            return fetched;
        }
        let set = flights.get_or_insert_with(HashSet::new);
        if !set.contains(&key) {
            set.insert(key.clone());
            break true;
        }
        if !waited {
            waited = true;
            count(|c| c.single_flight_waits += 1);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break false;
        }
        flights = LANDED.wait_timeout(flights, left).unwrap_or_else(recover).0;
    };
    drop(flights);
    count(|c| c.misses += 1);
    // a reader whose wait ran out fetches without claiming the flight: the one under way
    // keeps its marker, and only its owner takes it off
    let _flight = claimed.then(|| Flight(key.clone()));
    let started = Instant::now();
    let settings = Settings::resolve(root);
    lock(&SETTINGS)
        .get_or_insert_with(HashMap::new)
        .insert(key.clone(), settings.clone());
    let (reading, backoff_until) = budget::current(program, root, &settings);
    let entry = match budget::decide(&settings, &reading, backoff_until, budget::now()) {
        budget::Decision::Fetch { factor } => {
            let fetched = fetch_now(program, root, &key, &settings);
            settle(
                &key,
                fetched,
                settings.ttl * factor as u32,
                settings.max_stale(),
            )
        }
        budget::Decision::Floor(reason) => {
            count(|c| c.calls_skipped_floor += 1);
            settle(
                &key,
                Err((MonitorSourceHealth::Error, reason)),
                settings.ttl,
                settings.max_stale(),
            )
        }
        budget::Decision::Backoff(reason) => {
            count(|c| c.calls_skipped_backoff += 1);
            settle(
                &key,
                Err((MonitorSourceHealth::Error, reason)),
                settings.ttl,
                settings.max_stale(),
            )
        }
    };
    let answer = entry.fetch.clone();
    let mut guard = lock(&CACHE);
    let cache = guard.get_or_insert_with(HashMap::new);
    cache.retain(|_, e| e.at.elapsed() < e.ttl);
    // an overlapping fetch that landed while this one ran is newer: it is not overwritten
    if !cache.get(&key).is_some_and(|e| e.at > started) {
        cache.insert(key, entry);
    }
    drop(guard);
    // wake the waiters now, also for a fetch that claimed no flight (no guard to wake them)
    LANDED.notify_all();
    answer
}

/// The entry a fetch leaves: a good one is kept as the repository's last good fetch; an
/// error answers with that last good fetch, marked stale with the error as its reason, while
/// it is younger than `max_stale`; past that, or with none, the error answers.
fn settle(key: &Path, fetched: Fetch, ttl: Duration, max_stale: Duration) -> Entry {
    let now = SystemTime::now();
    match fetched {
        Ok(good) => {
            lock(&LAST_OK)
                .get_or_insert_with(HashMap::new)
                .insert(key.to_path_buf(), (now, good.clone()));
            Entry {
                at: Instant::now(),
                fetched_at: now,
                fetch: Ok(good),
                ttl,
                stale: false,
                reason: None,
            }
        }
        Err(error) => {
            let last = lock(&LAST_OK)
                .as_ref()
                .and_then(|l| l.get(key))
                .cloned()
                .filter(|(at, _)| at.elapsed().is_ok_and(|age| age <= max_stale));
            match last {
                Some((fetched_at, good)) => Entry {
                    at: Instant::now(),
                    fetched_at,
                    fetch: Ok(good),
                    ttl,
                    stale: true,
                    reason: Some(error.1),
                },
                None => Entry {
                    at: Instant::now(),
                    fetched_at: now,
                    fetch: Err(error),
                    ttl,
                    stale: false,
                    reason: None,
                },
            }
        }
    }
}

fn fetch_now(program: &str, root: &Path, key: &Path, settings: &Settings) -> Fetch {
    let window = settings.window.to_string();
    let prs = run(
        program,
        root,
        &[
            "pr",
            "list",
            "--state",
            "all",
            "--limit",
            &window,
            "--json",
            "number,title,state,createdAt,mergedAt,closedAt,headRefName,author,url",
        ],
        settings.call_budget,
    )?;
    let runs = run(
        program,
        root,
        &[
            "run",
            "list",
            "--limit",
            &window,
            "--json",
            "databaseId,workflowName,displayTitle,status,conclusion,event,headBranch,updatedAt,url",
        ],
        settings.call_budget,
    )?;
    Ok(Fetched {
        prs,
        runs: with_deploy_jobs(program, root, key, settings, runs),
        rules: settings.rules.clone(),
    })
}

/// `runs` with the jobs of every failed deploy run attached under `jobs`, each asked within
/// the call budget once per run and update and then kept, since a completed run is final; a
/// run whose jobs could not be read keeps its plain verdict and is asked again next time.
/// What is kept is pruned to the runs of this answer, so it never outgrows one window.
fn with_deploy_jobs(
    program: &str,
    root: &Path,
    key: &Path,
    settings: &Settings,
    mut runs: Value,
) -> Value {
    let mut seen = HashSet::new();
    for item in runs.as_array_mut().into_iter().flatten() {
        let failed_deploy = text(item, "status") == "completed"
            && verdict(&text(item, "conclusion")) == Verdict::Failed
            && settings.rules.family(&text(item, "workflowName")) == "deploy";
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
            settings.call_budget,
        ) {
            item["jobs"] = view["jobs"].clone();
            lock(&JOBS)
                .get_or_insert_with(HashMap::new)
                .insert(memo, view["jobs"].clone());
        }
    }
    for jobs in lock(&JOBS).iter_mut() {
        jobs.retain(|memo, _| memo.0 != key || seen.contains(memo));
    }
    runs
}

/// One call of `program`, bounded by `budget`, its stdout parsed as JSON; every failure is
/// reported as `gh`'s, because `gh` is the only program asked in earnest. A failure that
/// names GitHub's rate limit backs every reader off until the reset.
fn run(
    program: &str,
    root: &Path,
    args: &[&str],
    budget: Duration,
) -> Result<Value, (MonitorSourceHealth, String)> {
    count(|c| *c.gh_calls.entry(run_kind(args)).or_insert(0) += 1);
    // a group of its own, ended with whatever it started at the budget, and its output read
    // while it runs: a `gh run list` longer than a pipe holds is answered, not timed out
    let run = crate::process::run_bounded(
        Command::new(program).args(args).current_dir(root),
        budget,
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
            format!("gh {} took longer than {}s", args[0], budget.as_secs()),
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
        budget::note_failure(program, args, &reason, budget::now());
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

/// How fresh the GitHub source's answer for a repository is, as the monitor page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubFreshness {
    /// When what it answers with was fetched, RFC 3339.
    pub fetched_at: String,
    /// How old that is, in seconds.
    pub age_seconds: u64,
    /// Whether it is the last good fetch standing in for a failed or skipped one.
    pub stale: bool,
    /// Why it is stale: the error, or why no call was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The lower of the two budgets as last read: `remaining/limit`, when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<String>,
}

/// The freshness of the cached answer for the repository at `root`, if there is one.
pub(crate) fn freshness(root: &Path) -> Option<GithubFreshness> {
    freshness_with("gh", root)
}

/// [`freshness`], with the budget `program` read.
fn freshness_with(program: &str, root: &Path) -> Option<GithubFreshness> {
    let key = repository_key(root);
    let entry = lock(&CACHE).as_ref().and_then(|c| c.get(&key)).cloned()?;
    let (reading, _, _) = budget::snapshot(program);
    let lowest = [reading.core, reading.graphql]
        .into_iter()
        .flatten()
        .min_by_key(GithubLimit::percent);
    Some(GithubFreshness {
        fetched_at: crate::peers::rfc3339(entry.fetched_at),
        age_seconds: entry.fetched_at.elapsed().map_or(0, |d| d.as_secs()),
        stale: entry.stale,
        reason: entry.reason,
        budget: lowest.map(|l| format!("{}/{}", l.remaining, l.limit)),
    })
}

/// One repository's entry, as the `monitor.github` capability shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubRepositoryEntry {
    /// The repository: git's common directory.
    pub key: String,
    /// `ok`, `absent` or `error`.
    pub state: MonitorSourceHealth,
    /// Why it is not ok, or why it is stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When what it answers with was fetched, RFC 3339.
    pub fetched_at: String,
    /// How old that is, in seconds.
    pub age_seconds: u64,
    /// How long the entry is shared, in seconds (the TTL × the backoff band's factor).
    pub ttl_seconds: u64,
    /// Whether it is the last good fetch standing in for a failed or skipped one.
    pub stale: bool,
    /// Pull requests in it.
    pub prs: usize,
    /// Runs in it.
    pub runs: usize,
}

/// The budget, as the `monitor.github` capability shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubBudget {
    /// The core budget as last read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<GithubLimit>,
    /// The GraphQL budget as last read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphql: Option<GithubLimit>,
    /// How old the reading is, in seconds; absent when it was never read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_age_seconds: Option<u64>,
    /// Why the last reading failed, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The floor, in percent of the limit.
    pub floor_percent: u64,
    /// Whether the lower budget is under the floor now.
    pub below_floor: bool,
    /// No call before this time, RFC 3339: GitHub refused one for its rate limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backoff_until: Option<String>,
}

/// Everything the GitHub source of this process reads by and did: the `monitor.github`
/// capability's answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GithubReport {
    /// The values in force for this repository, each with where it came from.
    pub policy: Vec<GithubPolicyValue>,
    /// Every repository this process holds an answer for.
    pub repositories: Vec<GithubRepositoryEntry>,
    /// What it did since the process started.
    pub counters: GithubCounters,
    /// The shared token, as this process last read it.
    pub budget: GithubBudget,
    /// The last readings, oldest first, at most 120.
    pub samples: Vec<GithubSample>,
    /// Whose numbers these are: one process (`process`), never the fleet's.
    pub scope: String,
    /// The process.
    pub pid: u32,
}

/// The `monitor.github` capability's answer for the repository at `root`.
pub(crate) fn report(root: &Path) -> GithubReport {
    report_with("gh", root)
}

/// [`report`], with the budget `program` read.
fn report_with(program: &str, root: &Path) -> GithubReport {
    let settings = Settings::resolve(root);
    let entries: Vec<(PathBuf, Entry)> = lock(&CACHE)
        .as_ref()
        .map(|c| c.iter().map(|(k, e)| (k.clone(), e.clone())).collect())
        .unwrap_or_default();
    let mut repositories: Vec<GithubRepositoryEntry> = entries
        .into_iter()
        .map(|(key, e)| {
            let (state, reason, prs, runs) = match &e.fetch {
                Ok(f) => (
                    MonitorSourceHealth::Ok,
                    e.reason.clone(),
                    len(&f.prs),
                    len(&f.runs),
                ),
                Err((state, reason)) => (*state, Some(reason.clone()), 0, 0),
            };
            GithubRepositoryEntry {
                key: key.display().to_string(),
                state,
                reason,
                fetched_at: crate::peers::rfc3339(e.fetched_at),
                age_seconds: e.fetched_at.elapsed().map_or(0, |d| d.as_secs()),
                ttl_seconds: e.ttl.as_secs(),
                stale: e.stale,
                prs,
                runs,
            }
        })
        .collect();
    repositories.sort_by(|a, b| a.key.cmp(&b.key));
    let mut counters = lock(&STATS).clone().unwrap_or_default();
    counters.jobs_kept = lock(&JOBS).as_ref().map_or(0, |j| j.len() as u64);
    let (reading, backoff_until, samples) = budget::snapshot(program);
    let now = budget::now();
    let below_floor = matches!(
        budget::decide(&settings, &reading, None, now),
        budget::Decision::Floor(_)
    );
    GithubReport {
        policy: settings.report(),
        repositories,
        counters,
        budget: GithubBudget {
            core: reading.core,
            graphql: reading.graphql,
            read_age_seconds: reading.read_at.map(|at| at.elapsed().as_secs()),
            error: reading.error,
            floor_percent: settings.floor_percent,
            below_floor,
            backoff_until: backoff_until
                .filter(|u| *u > now)
                .map(|u| crate::peers::rfc3339(std::time::UNIX_EPOCH + Duration::from_secs(u))),
        },
        samples,
        scope: "process".into(),
        pid: std::process::id(),
    }
}

fn len(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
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
        if let Some(moment) = workflow_run(run, reader, &fetched.rules) {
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
fn workflow_run(
    run: &Value,
    reader: &Reader,
    rules: &Rules,
) -> Option<(u64, Option<MonitorSignal>)> {
    if text(run, "status") != "completed" {
        return None;
    }
    let at = time(run, "updatedAt")?;
    let conclusion = text(run, "conclusion");
    let workflow = text(run, "workflowName");
    let branch = text(run, "headBranch");
    let trunk = branch == rules.trunk;
    let verdict = verdict(&conclusion);
    if verdict == Verdict::Succeeded && !trunk {
        return Some((at, None));
    }
    let family = rules.family(&workflow);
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
    use super::settings::GithubValueSource;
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
            ..Fetched::default()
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
            ..Fetched::default()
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
                .filter(|l| *l != "api")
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
                prs: json!([{"number": 9}]),
                runs: json!([]),
                ..Fetched::default()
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
            .filter(|l| *l != "api")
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
                fetch_waiting(
                    program.to_str().unwrap(),
                    &root,
                    Some(Duration::from_millis(150)),
                )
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
                prs: json!([{"number": 9}]),
                runs: json!([]),
                ..Fetched::default()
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
        let read = with_deploy_jobs(program, dir.path(), dir.path(), &Settings::default(), runs);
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
        let again = with_deploy_jobs(
            program,
            dir.path(),
            dir.path(),
            &Settings::default(),
            read.clone(),
        );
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
            with_deploy_jobs(
                program,
                dir.path(),
                dir.path(),
                &Settings::default(),
                json!(null)
            ),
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
                .filter(|l| *l != "api")
                .count()
        };
        with_deploy_jobs(
            program,
            dir.path(),
            dir.path(),
            &Settings::default(),
            attempt(1),
        );
        with_deploy_jobs(
            program,
            dir.path(),
            dir.path(),
            &Settings::default(),
            attempt(1),
        );
        assert_eq!(asked(), 1, "one attempt is asked once");
        with_deploy_jobs(
            program,
            dir.path(),
            dir.path(),
            &Settings::default(),
            attempt(2),
        );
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
        with_deploy_jobs(
            program,
            dir.path(),
            dir.path(),
            &Settings::default(),
            json!([]),
        );
        assert!(!kept(77, 2), "a run that left the window is forgotten");
    }

    #[test]
    fn a_gh_that_outlives_its_budget_is_killed_and_reported() {
        let dir = std::env::temp_dir();
        let started = Instant::now();
        let (state, reason) =
            run("sleep", &dir, &["30"], BUDGET).expect_err("sleep outlives the budget");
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
            ..Fetched::default()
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
        let answer =
            run(program.to_str().unwrap(), dir.path(), &["run"], BUDGET).expect("gh answers");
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
            run("majordomus-no-such-gh-binary", &dir, &["pr"], BUDGET).expect_err("no such binary");
        assert_eq!(state, MonitorSourceHealth::Absent);
        assert!(reason.contains("could not be started"), "{reason}");
        let (state, reason) = run("false", &dir, &["pr"], BUDGET).expect_err("false fails");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(reason.starts_with("gh pr failed"), "{reason}");
        let (state, reason) =
            run("echo", &dir, &["not json"], BUDGET).expect_err("echo prints text");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(reason.contains("printed no JSON"), "{reason}");
        assert_eq!(run("echo", &dir, &["[1]"], BUDGET).unwrap(), json!([1]));
    }

    /// The budget this process reads by, set by a test, and forgotten when the test ends.
    struct BudgetIs(String);

    /// Forget the budget `program` reads.
    fn forget_budget(program: &str) {
        if let Some(s) = lock(&budget::STATE).as_mut() {
            s.remove(program);
        }
    }

    /// The backoff `program`'s budget holds.
    fn backoff_of(program: &str) -> Option<u64> {
        budget::snapshot(program).1
    }

    impl BudgetIs {
        fn reading(program: &str, core: Option<GithubLimit>, graphql: Option<GithubLimit>) -> Self {
            let mut state = lock(&budget::STATE);
            let b = budget::of(&mut state, program);
            b.reading = budget::Reading {
                core,
                graphql,
                read_at: Some(Instant::now()),
                error: None,
            };
            b.backoff_until = None;
            BudgetIs(program.into())
        }
    }

    impl BudgetIs {
        /// No reading: the test starts from an unknown budget and leaves none behind.
        fn forget(program: &str) -> Self {
            forget_budget(program);
            BudgetIs(program.into())
        }
    }

    impl Drop for BudgetIs {
        fn drop(&mut self) {
            forget_budget(&self.0);
        }
    }

    fn core(remaining: u64) -> Option<GithubLimit> {
        Some(GithubLimit {
            remaining,
            limit: 5000,
            reset: budget::now() + 3600,
        })
    }

    /// A `gh` that logs every argument line to `calls`, answers `api rate_limit` from the
    /// file `budget` (or fails), fails `pr` with the text of `fail` when that file exists,
    /// and answers `pr`/`run` with one item each.
    #[cfg(unix)]
    fn budget_gh(dir: &Path) -> PathBuf {
        let program = dir.join("budget-gh");
        std::fs::write(
            &program,
            concat!(
                "#!/bin/sh\nd=\"$(dirname \"$0\")\"\necho \"$*\" >> \"$d/calls\"\n",
                "case \"$1\" in\n",
                "  api) [ -e \"$d/slow\" ] && sleep 0.5\n",
                "       [ -e \"$d/api-fail\" ] && { cat \"$d/api-fail\" >&2; exit 1; }\n",
                "       [ -e \"$d/budget\" ] && cat \"$d/budget\" && exit 0; echo 'no budget' >&2; exit 1 ;;\n",
                "  pr) [ -e \"$d/fail\" ] && { cat \"$d/fail\" >&2; exit 1; }\n",
                "      echo '[{\"number\": 1, \"title\": \"t\", \"state\": \"OPEN\", ",
                "\"createdAt\": \"2026-10-10T20:00:00Z\", \"headRefName\": \"x\", \"author\": {}}]' ;;\n",
                "  run) echo '[]' ;;\n",
                "esac\n"
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    fn work_calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.starts_with("api"))
            .map(str::to_string)
            .collect()
    }

    fn entry_of(root: &Path) -> Entry {
        lock(&CACHE)
            .as_ref()
            .unwrap()
            .get(&repository_key(root))
            .cloned()
            .unwrap()
    }

    /// Under the floor the source makes no call: with no good fetch yet it answers an error
    /// naming the budget and the reset; with one, that fetch, marked stale (I5123).
    #[test]
    #[cfg(unix)]
    fn under_the_floor_no_call_is_made_and_the_last_good_fetch_answers_stale() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let skipped = || lock(&STATS).as_ref().map_or(0, |c| c.calls_skipped_floor);
        let before = skipped();
        {
            let _low = BudgetIs::reading(program, core(100), None);
            let (state, reason) =
                fetch_with(program, dir.path()).expect_err("no call, no fetch yet");
            assert_eq!(state, MonitorSourceHealth::Error);
            assert!(reason.contains("core budget 100/5000 (2 %)"), "{reason}");
            assert!(
                work_calls(dir.path()).is_empty(),
                "no pr, run or jobs call under the floor"
            );
            assert_eq!(skipped(), before + 1);
        }
        {
            let _fine = BudgetIs::reading(program, core(4000), None);
            lock(&CACHE)
                .as_mut()
                .unwrap()
                .remove(&repository_key(dir.path()));
            fetch_with(program, dir.path()).expect("a good fetch above the floor");
            assert_eq!(work_calls(dir.path()).len(), 2);
        }
        let _low = BudgetIs::reading(program, core(10), None);
        lock(&CACHE)
            .as_mut()
            .unwrap()
            .remove(&repository_key(dir.path()));
        let stale = fetch_with(program, dir.path()).expect("the last good fetch answers");
        assert_eq!(stale.prs[0]["number"], 1);
        assert_eq!(
            work_calls(dir.path()).len(),
            2,
            "still no call under the floor"
        );
        let fresh = freshness_with(program, dir.path()).unwrap();
        assert!(fresh.stale, "a stand-in answer says so");
        assert_eq!(fresh.budget.as_deref(), Some("10/5000"));
    }

    /// A budget under a backoff band stretches how long an answer is shared; an unknown one
    /// (the reading failed) shares it four times as long, since nothing says it is safe.
    #[test]
    #[cfg(unix)]
    fn the_backoff_band_and_an_unknown_budget_stretch_the_ttl() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        // a repository whose policy gives each gh call 30 s, so a loaded machine (a coverage
        // run) does not turn a slow stand-in into a timeout
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let policy = repo.root().join(".ai/repo/policy.yaml");
        let mut text = std::fs::read_to_string(&policy).unwrap();
        text.push_str("\nmonitor:\n  github:\n    call_budget_seconds: 30\n");
        std::fs::write(&policy, text).unwrap();
        let root = repo.root();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        {
            let _half = BudgetIs::reading(
                program,
                core(4500),
                Some(GithubLimit {
                    remaining: 2000,
                    limit: 5000,
                    reset: budget::now() + 60,
                }),
            );
            fetch_with(program, root).unwrap();
            assert_eq!(
                entry_of(root).ttl,
                Duration::from_secs(120),
                "40 % is under the 50 % band"
            );
        }
        {
            let _full = BudgetIs::reading(program, core(4500), None);
            lock(&CACHE).as_mut().unwrap().remove(&repository_key(root));
            fetch_with(program, root).unwrap();
            assert_eq!(entry_of(root).ttl, Duration::from_secs(30));
        }
        // no reading held: the source reads it, the fake refuses, and the budget is unknown
        forget_budget(program);
        lock(&CACHE).as_mut().unwrap().remove(&repository_key(root));
        fetch_with(program, root).unwrap();
        assert_eq!(entry_of(root).ttl, Duration::from_secs(120));
        let shown_report = report_with(program, root);
        assert_eq!(
            shown_report.budget.error.as_deref(),
            Some("gh api failed: no budget")
        );
        assert!(
            shown_report
                .counters
                .gh_calls
                .get("api rate_limit")
                .copied()
                .unwrap_or(0)
                >= 1
        );
        // a reading that names both budgets is parsed from what gh printed
        std::fs::write(
            dir.path().join("budget"),
            r#"{"resources": {"core": {"limit": 5000, "remaining": 4999, "reset": 4102444800},
                "graphql": {"limit": 5000, "remaining": 4000, "reset": 4102444800}}}"#,
        )
        .unwrap();
        forget_budget(program);
        lock(&CACHE).as_mut().unwrap().remove(&repository_key(root));
        fetch_with(program, root).unwrap();
        let shown = report_with(program, root);
        assert_eq!(shown.budget.graphql.unwrap().remaining, 4000);
        assert!(!shown.samples.is_empty() && shown.samples.len() <= budget::SAMPLES);
        assert_eq!(shown.scope, "process");
        forget_budget(program);
    }

    /// GitHub refusing a call for its rate limit backs every reader off until the core
    /// budget's reset: the next miss makes no call and says until when.
    #[test]
    #[cfg(unix)]
    fn a_rate_limit_refusal_backs_off_until_the_reset() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let _budget = BudgetIs::reading(program, core(4000), core(4000));
        std::fs::write(
            dir.path().join("fail"),
            "API rate limit exceeded for user ID 1.",
        )
        .unwrap();
        let (_, reason) = fetch_with(program, dir.path()).expect_err("the refused call");
        assert!(reason.contains("rate limit"), "{reason}");
        let until = backoff_of(program).unwrap();
        assert!(
            until > budget::now() + 3000,
            "a refused pull-request call waits for the GraphQL reset, about an hour away"
        );
        lock(&CACHE)
            .as_mut()
            .unwrap()
            .remove(&repository_key(dir.path()));
        let calls = work_calls(dir.path()).len();
        let (_, why) = fetch_with(program, dir.path()).expect_err("backing off");
        assert!(why.contains("no call until"), "{why}");
        assert_eq!(
            work_calls(dir.path()).len(),
            calls,
            "no call while backing off"
        );
        let shown_report = report_with(program, dir.path());
        assert!(shown_report.budget.backoff_until.is_some());
        assert!(shown_report.counters.calls_skipped_backoff >= 1);
        assert!(
            shown_report
                .counters
                .rate_limited
                .get("pr list")
                .copied()
                .unwrap_or(0)
                >= 1
        );
        // a refusal for any other reason backs nobody off
        budget::note_failure(program, &["pr", "list"], "HTTP 502", budget::now());
        // with no reading of the reset, a refusal backs off for a minute
        forget_budget(program);
        budget::note_failure(program, &["run", "list"], "secondary rate limit", 1000);
        assert_eq!(backoff_of(program), Some(1060));
    }

    /// An error after a good fetch answers with that fetch, marked stale with its age, and
    /// the capability's report lists the repository as such.
    #[test]
    #[cfg(unix)]
    fn an_error_after_a_good_fetch_serves_it_stale_with_its_age() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let _budget = BudgetIs::reading(program, core(4000), None);
        fetch_with(program, dir.path()).expect("good");
        assert!(!freshness(dir.path()).unwrap().stale);
        std::fs::write(dir.path().join("fail"), "HTTP 502: bad gateway").unwrap();
        lock(&CACHE)
            .as_mut()
            .unwrap()
            .remove(&repository_key(dir.path()));
        let answer = fetch_with(program, dir.path()).expect("the last good fetch answers");
        assert_eq!(answer.prs[0]["number"], 1);
        let shown_report = report(dir.path());
        let entry = shown_report
            .repositories
            .iter()
            .find(|r| r.key == repository_key(dir.path()).display().to_string())
            .unwrap();
        assert!(entry.stale && entry.state == MonitorSourceHealth::Ok && entry.prs == 1);
        assert!(shown_report.counters.misses >= 2);
    }

    /// The policy is what the source reads by: a supervised repository's `monitor.github`
    /// changes the window gh is asked for, and its families name the signals.
    #[test]
    #[cfg(unix)]
    fn the_policy_changes_what_gh_is_asked_and_how_runs_are_named() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let policy = repo.root().join(".ai/repo/policy.yaml");
        let mut text = std::fs::read_to_string(&policy).unwrap();
        text.push_str(
            "\nmonitor:\n  github:\n    ttl_seconds: 600\n    call_budget_seconds: 30\n    window: 7\n    families:\n      - match: validate\n        family: ci\n",
        );
        std::fs::write(&policy, text).unwrap();
        let settings = Settings::resolve(repo.root());
        assert_eq!(settings.call_budget, Duration::from_secs(30));
        assert_eq!(settings.ttl, Duration::from_secs(600));
        assert_eq!(settings.window, 7);
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let _budget = BudgetIs::reading(program, core(4000), None);
        fetch_with(program, repo.root()).unwrap();
        assert!(
            work_calls(dir.path())
                .iter()
                .all(|c| c.contains("--limit 7")),
            "{:?}",
            work_calls(dir.path())
        );
        assert_eq!(entry_of(repo.root()).ttl, Duration::from_secs(600));
        let shown = report(repo.root());
        let window = shown.policy.iter().find(|v| v.key == "window").unwrap();
        assert_eq!(
            (window.value.clone(), window.source),
            (7.into(), GithubValueSource::Policy)
        );
        let fetched = Fetched {
            prs: json!([]),
            runs: json!([{"status": "completed", "conclusion": "failure",
                          "workflowName": "validate", "headBranch": "x",
                          "updatedAt": "2026-10-10T20:00:00Z"}]),
            rules: settings.rules.clone(),
        };
        let read = fold(&fetched, None, 0, &Reader::default());
        assert_eq!(read.signals[0].1.kind, "ci_failed");
    }

    /// The monitor's page carries the GitHub answer's freshness, and the capability answers
    /// with what this process holds.
    #[test]
    fn the_page_and_the_capability_show_the_freshness() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        assert!(
            freshness(dir.path()).is_none(),
            "nothing cached, nothing to show"
        );
        seed(dir.path(), Fetched::default());
        let shown = freshness(dir.path()).unwrap();
        assert!(!shown.stale && shown.age_seconds < 5);
        let value = serde_json::to_value(report(dir.path())).unwrap();
        assert!(value["repositories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["key"] == repository_key(dir.path()).display().to_string()));
        assert_eq!(len(&json!(null)), 0);
    }

    /// The budget read never holds the lock across `gh`: a read GitHub refuses for its rate
    /// limit goes through `note_failure`, which takes the lock again, and returns instead of
    /// deadlocking. The refusal backs every reader off.
    #[test]
    #[cfg(unix)]
    fn a_refused_budget_read_records_its_backoff_and_does_not_deadlock() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let _budget = BudgetIs::forget(program.to_str().unwrap());
        std::fs::write(
            dir.path().join("api-fail"),
            "API rate limit exceeded for user ID 1.",
        )
        .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (program2, root) = (program.clone(), dir.path().to_path_buf());
        std::thread::spawn(move || {
            let r = budget::current(program2.to_str().unwrap(), &root, &Settings::default());
            tx.send(r).unwrap();
        });
        let (reading, backoff) = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("the budget read returned: no self-deadlock");
        assert!(reading.error.unwrap().contains("rate limit"));
        assert!(
            backoff.is_some_and(|u| u > budget::now()),
            "the refusal backs off"
        );
    }

    /// A failed read keeps the limits whose window still lasts and records only the error,
    /// so one timeout cannot lift the floor; the sample ring holds the last 120 readings.
    #[test]
    #[cfg(unix)]
    fn a_failed_read_keeps_the_last_limits_and_the_ring_holds_120() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let _budget = BudgetIs::reading(program, core(100), None);
        budget::of(&mut lock(&budget::STATE), program)
            .reading
            .read_at = None;
        let (reading, _) = budget::current(program, dir.path(), &Settings::default());
        assert_eq!(reading.error.as_deref(), Some("gh api failed: no budget"));
        assert_eq!(
            reading.core.unwrap().remaining,
            100,
            "the floor still holds"
        );
        std::fs::write(
            dir.path().join("budget"),
            r#"{"resources": {"graphql": {"limit": 5000, "remaining": 4000, "reset": 4102444800}}}"#,
        )
        .unwrap();
        budget::of(&mut lock(&budget::STATE), program)
            .reading
            .read_at = None;
        let (partial, _) = budget::current(program, dir.path(), &Settings::default());
        assert_eq!(
            (
                partial.core.unwrap().remaining,
                partial.graphql.unwrap().remaining
            ),
            (100, 4000),
            "an answer that names one budget keeps the other while its window lasts"
        );
        assert_eq!(
            budget::snapshot("a-gh-never-asked").0,
            budget::Reading::default(),
            "a program never asked has no reading"
        );
        std::fs::write(
            dir.path().join("budget"),
            r#"{"resources": {"core": {"limit": 5000, "remaining": 4900, "reset": 4102444800}}}"#,
        )
        .unwrap();
        for _ in 0..budget::SAMPLES + 5 {
            budget::of(&mut lock(&budget::STATE), program)
                .reading
                .read_at = None;
            budget::current(program, dir.path(), &Settings::default());
        }
        let mut state = lock(&budget::STATE);
        let b = budget::of(&mut state, program);
        assert_eq!(
            b.samples.len(),
            budget::SAMPLES,
            "the oldest readings fall off"
        );
        assert_eq!(b.reading.core.unwrap().remaining, 4900);
    }

    /// Readers that find the budget stale together cost one read: the others wait for it;
    /// a waiter whose bounded wait runs out takes the reading it had.
    #[test]
    #[cfg(unix)]
    fn concurrent_budget_reads_cost_one_call_and_a_wait_is_bounded() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let _budget = BudgetIs::forget(program.to_str().unwrap());
        std::fs::write(dir.path().join("slow"), "").unwrap();
        std::fs::write(
            dir.path().join("budget"),
            r#"{"resources": {"core": {"limit": 5000, "remaining": 4900, "reset": 4102444800}}}"#,
        )
        .unwrap();
        let gate = std::sync::Arc::new(std::sync::Barrier::new(3));
        let readers: Vec<_> = (0..3)
            .map(|_| {
                let (program, root, gate) =
                    (program.clone(), dir.path().to_path_buf(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    budget::current(program.to_str().unwrap(), &root, &Settings::default())
                })
            })
            .collect();
        for r in readers {
            assert_eq!(r.join().unwrap().0.core.unwrap().remaining, 4900);
        }
        let api = std::fs::read_to_string(dir.path().join("calls"))
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("api"))
            .count();
        assert_eq!(api, 1, "one budget read for three readers");
        // a read under way that never ends: a waiter gives up after twice the call budget
        {
            let mut state = lock(&budget::STATE);
            let b = budget::of(&mut state, program.to_str().unwrap());
            b.refreshing = true;
            b.reading.read_at = None;
        }
        let quick = Settings::from_policy(
            Some(&serde_json::from_value(json!({"call_budget_seconds": 1})).unwrap()),
            None,
        );
        let started = Instant::now();
        let (reading, _) = budget::current(program.to_str().unwrap(), dir.path(), &quick);
        assert!(started.elapsed() >= Duration::from_secs(2), "it waited");
        assert_eq!(
            reading.core.unwrap().remaining,
            4900,
            "and took the reading it had"
        );
    }

    /// A refusal backs off to the reset of the budget that refused: a pull-request call to
    /// GraphQL's, the others to core's; a secondary rate limit for its Retry-After.
    #[test]
    fn a_refusal_backs_off_to_the_budget_that_refused() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let now = budget::now();
        let graphql = Some(GithubLimit {
            remaining: 0,
            limit: 5000,
            reset: now + 500,
        });
        let core = Some(GithubLimit {
            remaining: 10,
            limit: 5000,
            reset: now + 3600,
        });
        let program = "refusal-test-gh";
        let _budget = BudgetIs::reading(program, core, graphql);
        budget::note_failure(
            program,
            &["pr", "list"],
            "GraphQL: API rate limit exceeded",
            now,
        );
        assert_eq!(backoff_of(program), Some(now + 500));
        budget::of(&mut lock(&budget::STATE), program).backoff_until = None;
        budget::note_failure(program, &["run", "list"], "API rate limit exceeded", now);
        assert_eq!(backoff_of(program), Some(now + 3600), "core's reset");
        budget::of(&mut lock(&budget::STATE), program).backoff_until = None;
        budget::note_failure(
            program,
            &["run", "view"],
            "secondary rate limit; retry after 30",
            now,
        );
        assert_eq!(backoff_of(program), Some(now + 30));
        // a refusal during a backoff keeps whichever ends later
        budget::note_failure(program, &["run", "list"], "API rate limit exceeded", now);
        assert_eq!(backoff_of(program), Some(now + 3600));
        budget::note_failure(program, &["run", "view"], "secondary rate limit", now);
        assert_eq!(
            backoff_of(program),
            Some(now + 3600),
            "the shorter one does not shorten it"
        );
    }

    /// A stale answer carries why it is stale, and a last good fetch older than ten TTLs no
    /// longer stands in: the error is shown, so a lost login is not reported as working.
    #[test]
    #[cfg(unix)]
    fn a_stale_answer_says_why_and_expires() {
        let _cache = CACHE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let program = budget_gh(dir.path());
        let program = program.to_str().unwrap();
        let _budget = BudgetIs::reading(program, core(4000), None);
        fetch_with(program, dir.path()).expect("good");
        std::fs::write(dir.path().join("fail"), "gh auth: not logged in").unwrap();
        lock(&CACHE)
            .as_mut()
            .unwrap()
            .remove(&repository_key(dir.path()));
        fetch_with(program, dir.path()).expect("the last good fetch answers");
        let shown = freshness(dir.path()).unwrap();
        assert!(shown.stale);
        assert!(shown.reason.unwrap().contains("not logged in"));
        let entry = report(dir.path())
            .repositories
            .into_iter()
            .find(|r| r.key == repository_key(dir.path()).display().to_string())
            .unwrap();
        assert!(entry.reason.unwrap().contains("not logged in"));
        // the last good fetch is now older than ten TTLs
        if let Some((at, _)) = lock(&LAST_OK)
            .as_mut()
            .unwrap()
            .get_mut(&repository_key(dir.path()))
        {
            *at = SystemTime::now() - Duration::from_secs(3600);
        }
        lock(&CACHE)
            .as_mut()
            .unwrap()
            .remove(&repository_key(dir.path()));
        let (state, reason) = fetch_with(program, dir.path()).expect_err("too old to stand in");
        assert_eq!(state, MonitorSourceHealth::Error);
        assert!(reason.contains("not logged in"), "{reason}");
    }
}
