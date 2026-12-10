//! The shared token's remaining budget, as this process last read it, and the decision it
//! drives: fetch now (with the TTL stretched by the backoff), or make no call at all (I5123).
//!
//! `gh api rate_limit` does not count against the limit. It is read at most once per TTL,
//! by one caller at a time: a caller that finds a read under way waits for it (bounded)
//! instead of starting its own. The lock on the reading is never held across the `gh` call,
//! so a reader of the reading (the page, the capability) never waits behind the network.
//! Both budgets matter: `gh pr list` spends the GraphQL budget and `gh run list`/`run view`
//! the core one, so the lower share decides.
//!
//! This is a local circuit breaker, not fleet protection: every other process spends the same
//! token, and between two readings any of them can cross the floor. It keeps this server from
//! being the one that spends the last of it.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::settings::Settings;
use super::{lock, recover, run_kind};

/// How many readings the capability shows: two hours at the default TTL × backoff.
pub(crate) const SAMPLES: usize = 120;

/// How long a rate-limit refusal backs off when no reading names the reset, and how long a
/// secondary (abuse) rate limit backs off when GitHub names no `Retry-After`.
const SHORT_BACKOFF_SECONDS: u64 = 60;

/// One budget as GitHub reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubLimit {
    /// Requests left in this window.
    pub remaining: u64,
    /// Requests the window holds.
    pub limit: u64,
    /// When the window resets, Unix seconds.
    pub reset: u64,
}

impl GithubLimit {
    /// The remaining share, in percent of the limit (a limit of 0 reads as full).
    pub(crate) fn percent(&self) -> u64 {
        if self.limit == 0 {
            100
        } else {
            self.remaining.saturating_mul(100) / self.limit
        }
    }
}

/// One reading of both budgets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) core: Option<GithubLimit>,
    pub(crate) graphql: Option<GithubLimit>,
    /// When it was read, for its age; `None` is never read.
    pub(crate) read_at: Option<Instant>,
    /// Why the last read failed, when it did. The limits a failed read could not refresh are
    /// kept while their window lasts, so one timeout cannot lift the floor.
    pub(crate) error: Option<String>,
}

/// One reading, as the capability's sample ring keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GithubSample {
    /// When it was read, Unix seconds.
    pub at: u64,
    /// The core budget, when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<GithubLimit>,
    /// The GraphQL budget, when it was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphql: Option<GithubLimit>,
}

/// What a reader does now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Fetch, and share the answer for the TTL × `factor`.
    Fetch { factor: u64 },
    /// Make no call: below the floor.
    Floor(String),
    /// Make no call: GitHub refused a call for its rate limit, until its reset.
    Backoff(String),
}

/// This process's view of the token.
#[derive(Debug, Default)]
pub(crate) struct Budget {
    pub(crate) reading: Reading,
    /// No call before this Unix second: GitHub answered "rate limit" until then.
    pub(crate) backoff_until: Option<u64>,
    pub(crate) samples: VecDeque<GithubSample>,
    /// A caller is reading the budget now; the others wait on [`REFRESHED`].
    pub(crate) refreshing: bool,
}

/// The budget of each `gh` executable this process asks: the token belongs to the `gh` that
/// is logged in, so a server keeps one entry (`gh`), and a test's stand-in its own.
pub(crate) static STATE: Mutex<Option<HashMap<String, Budget>>> = Mutex::new(None);

/// The budget `program` reads, created empty on first use.
pub(crate) fn of<'a>(
    state: &'a mut Option<HashMap<String, Budget>>,
    program: &str,
) -> &'a mut Budget {
    state
        .get_or_insert_with(HashMap::new)
        .entry(program.to_string())
        .or_default()
}

/// A copy of what `program`'s budget holds: its reading, backoff and samples.
pub(crate) fn snapshot(program: &str) -> (Reading, Option<u64>, Vec<GithubSample>) {
    lock(&STATE)
        .as_ref()
        .and_then(|s| s.get(program))
        .map_or_else(
            || (Reading::default(), None, Vec::new()),
            |b| {
                (
                    b.reading.clone(),
                    b.backoff_until,
                    b.samples.iter().copied().collect(),
                )
            },
        )
}

/// Wakes the callers waiting for a budget read under way.
static REFRESHED: Condvar = Condvar::new();

/// Now, Unix seconds.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The two budgets in what `gh api rate_limit` printed.
pub(crate) fn parse(answer: &Value) -> (Option<GithubLimit>, Option<GithubLimit>) {
    let limit =
        |name: &str| serde_json::from_value::<GithubLimit>(answer["resources"][name].clone()).ok();
    (limit("core"), limit("graphql"))
}

/// Ends a budget read when dropped, even by a panic: the flag goes down and every waiter
/// wakes.
struct Refreshing<'a>(&'a str);

impl Drop for Refreshing<'_> {
    fn drop(&mut self) {
        of(&mut lock(&STATE), self.0).refreshing = false;
        REFRESHED.notify_all();
    }
}

/// The reading, refreshed when it is older than the TTL (or was never made). One caller
/// reads while the others wait for it, at most twice the call budget, and then take what it
/// read (or, if it is still not back, the reading they had). The lock is never held across
/// the `gh` call.
pub(crate) fn current(program: &str, root: &Path, settings: &Settings) -> (Reading, Option<u64>) {
    let deadline = Instant::now() + settings.call_budget * 2;
    let mut state = lock(&STATE);
    loop {
        let budget = of(&mut state, program);
        let stale = budget
            .reading
            .read_at
            .is_none_or(|at| at.elapsed() >= settings.ttl);
        if !stale {
            return (budget.reading.clone(), budget.backoff_until);
        }
        if !budget.refreshing {
            budget.refreshing = true;
            break;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return (budget.reading.clone(), budget.backoff_until);
        }
        state = REFRESHED
            .wait_timeout(state, left)
            .unwrap_or_else(recover)
            .0;
    }
    drop(state);
    let _refreshing = Refreshing(program);
    // outside the lock: a refusal here goes through `note_failure`, which takes it briefly
    let answer = super::run(program, root, &["api", "rate_limit"], settings.call_budget);
    let now = now();
    let mut state = lock(&STATE);
    let budget = of(&mut state, program);
    let previous = budget.reading.clone();
    let kept = |l: Option<GithubLimit>| l.filter(|l| l.reset > now);
    let reading = match answer {
        Ok(v) => {
            let (core, graphql) = parse(&v);
            Reading {
                core: core.or_else(|| kept(previous.core)),
                graphql: graphql.or_else(|| kept(previous.graphql)),
                read_at: Some(Instant::now()),
                error: None,
            }
        }
        Err((_, reason)) => Reading {
            core: kept(previous.core),
            graphql: kept(previous.graphql),
            read_at: Some(Instant::now()),
            error: Some(reason),
        },
    };
    budget.samples.push_back(GithubSample {
        at: now,
        core: reading.core,
        graphql: reading.graphql,
    });
    while budget.samples.len() > SAMPLES {
        budget.samples.pop_front();
    }
    budget.reading = reading;
    (budget.reading.clone(), budget.backoff_until)
}

/// What a reader does now, given `reading` and a backoff, at Unix second `now`:
/// - a backoff that has not passed: no call;
/// - no reading (it failed, or names no budget): fetch, with the TTL × 4, since nothing says
///   the budget is safe;
/// - a reading whose reset has passed: the window is new, fetch;
/// - under the floor: no call;
/// - else fetch, with the TTL × the backoff band's factor.
pub(crate) fn decide(
    settings: &Settings,
    reading: &Reading,
    backoff_until: Option<u64>,
    now: u64,
) -> Decision {
    if let Some(until) = backoff_until.filter(|u| *u > now) {
        return Decision::Backoff(format!(
            "GitHub refused a call for its rate limit; no call until {} ({}s)",
            crate::peers::rfc3339(UNIX_EPOCH + std::time::Duration::from_secs(until)),
            until - now
        ));
    }
    let known: Vec<(&str, GithubLimit)> = [("core", reading.core), ("graphql", reading.graphql)]
        .into_iter()
        .filter_map(|(name, l)| l.map(|l| (name, l)))
        .collect();
    if known.is_empty() {
        return Decision::Fetch { factor: 4 };
    }
    let current: Vec<&(&str, GithubLimit)> = known.iter().filter(|(_, l)| l.reset > now).collect();
    let Some((name, lowest)) = current.into_iter().min_by_key(|(_, l)| l.percent()) else {
        return Decision::Fetch { factor: 1 };
    };
    let percent = lowest.percent();
    if percent < settings.floor_percent {
        return Decision::Floor(format!(
            "GitHub {name} budget {}/{} ({percent} %) is under this server's {} % floor; \
             no call until it resets at {}",
            lowest.remaining,
            lowest.limit,
            settings.floor_percent,
            crate::peers::rfc3339(UNIX_EPOCH + std::time::Duration::from_secs(lowest.reset))
        ));
    }
    Decision::Fetch {
        factor: settings.factor(percent),
    }
}

/// The seconds a secondary rate limit asks to wait, when GitHub's message names them
/// (`retry after 30`, `Retry-After: 30`).
fn retry_after(reason: &str) -> Option<u64> {
    let lower = reason.to_lowercase();
    let at = lower
        .find("retry after")
        .map(|i| i + "retry after".len())
        .or_else(|| lower.find("retry-after:").map(|i| i + "retry-after:".len()))?;
    lower[at..]
        .trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|n| n.parse().ok())
}

/// Remember a refused call. A reason that names GitHub's rate limit backs every reader off
/// until the reset of the budget that refused: `pr` calls spend GraphQL, the others core. A
/// secondary (abuse) rate limit backs off for its `Retry-After`, or a minute. Takes the lock
/// briefly; it is never called with the lock held.
pub(crate) fn note_failure(program: &str, args: &[&str], reason: &str, now: u64) {
    let lower = reason.to_lowercase();
    if !lower.contains("rate limit") {
        return;
    }
    let mut state = lock(&STATE);
    let budget = of(&mut state, program);
    let until = if lower.contains("secondary rate limit") {
        now + retry_after(reason).unwrap_or(SHORT_BACKOFF_SECONDS)
    } else {
        let limit = if args.first() == Some(&"pr") {
            budget.reading.graphql
        } else {
            budget.reading.core
        };
        limit
            .map(|l| l.reset)
            .filter(|r| *r > now)
            .unwrap_or(now + SHORT_BACKOFF_SECONDS)
    };
    budget.backoff_until = Some(budget.backoff_until.map_or(until, |b| b.max(until)));
    drop(state);
    super::count(|s| *s.rate_limited.entry(run_kind(args)).or_insert(0) += 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(remaining: u64, reset: u64) -> Option<GithubLimit> {
        Some(GithubLimit {
            remaining,
            limit: 5000,
            reset,
        })
    }

    #[test]
    fn the_answer_of_rate_limit_is_parsed_for_both_budgets() {
        let answer = serde_json::json!({"resources": {
            "core": {"limit": 5000, "remaining": 4000, "reset": 99, "used": 1000},
            "graphql": {"limit": 5000, "remaining": 10, "reset": 77}
        }});
        assert_eq!(parse(&answer), (limit(4000, 99), limit(10, 77)));
        assert_eq!(parse(&serde_json::json!({})), (None, None));
        assert_eq!(
            GithubLimit {
                remaining: 1,
                limit: 0,
                reset: 0
            }
            .percent(),
            100
        );
    }

    #[test]
    fn a_secondary_rate_limit_names_its_retry_after_or_none() {
        assert_eq!(
            retry_after("secondary rate limit; retry after 30 seconds"),
            Some(30)
        );
        assert_eq!(
            retry_after("You have exceeded a secondary rate limit. Retry-After: 45"),
            Some(45)
        );
        assert_eq!(retry_after("secondary rate limit"), None);
    }

    #[test]
    fn the_decision_follows_the_floor_the_bands_the_reset_and_the_backoff() {
        let s = Settings::default();
        let at = |core, graphql| Reading {
            core,
            graphql,
            ..Reading::default()
        };
        assert_eq!(
            decide(&s, &at(None, None), None, 10),
            Decision::Fetch { factor: 4 }
        );
        assert_eq!(
            decide(&s, &at(limit(4000, 100), limit(4500, 100)), None, 10),
            Decision::Fetch { factor: 1 }
        );
        assert_eq!(
            decide(&s, &at(limit(4000, 100), limit(2000, 100)), None, 10),
            Decision::Fetch { factor: 4 },
            "the lower of the two budgets decides: 40 % is under the 50 % band"
        );
        let Decision::Floor(why) = decide(&s, &at(limit(900, 100), None), None, 10) else {
            panic!("900/5000 is under the 20 % floor");
        };
        assert!(why.contains("core budget 900/5000 (18 %)"), "{why}");
        assert_eq!(
            decide(&s, &at(limit(0, 5), None), None, 10),
            Decision::Fetch { factor: 1 },
            "a reading whose reset has passed is a new window"
        );
        let Decision::Backoff(why) = decide(&s, &at(limit(4000, 100), None), Some(70), 10) else {
            panic!("a backoff that has not passed refuses");
        };
        assert!(why.contains("(60s)"), "{why}");
        assert_eq!(
            decide(&s, &at(limit(4000, 100), None), Some(5), 10),
            Decision::Fetch { factor: 1 },
            "a backoff in the past is over"
        );
    }
}
