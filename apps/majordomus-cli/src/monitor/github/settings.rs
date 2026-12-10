//! What the GitHub source reads by: `monitor.github` in `.ai/repo/policy.yaml`, each value
//! clamped to its bounds, and the trunk from the clone's `origin/HEAD` (I5123).
//!
//! The defaults are the constants this module replaced, so a repository whose policy has no
//! `monitor` block reads exactly as before. A value outside its bounds is clamped rather than
//! refused: a typo in policy must never be able to bring back the drain the bounds prevent
//! (a TTL of 1 second, a window of 10 000).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::policy::{MonitorBackoffBand, MonitorFamilyRule, MonitorGithubPolicy};

/// `ttl_seconds`: default and bounds.
pub(crate) const TTL_SECONDS: (u64, u64, u64) = (30, 10, 600);
/// `call_budget_seconds`: default and bounds.
pub(crate) const CALL_BUDGET_SECONDS: (u64, u64, u64) = (4, 1, 30);
/// `window`: default and bounds.
pub(crate) const WINDOW: (u64, u64, u64) = (40, 1, 100);
/// `budget_floor_percent`: default and bounds.
pub(crate) const FLOOR_PERCENT: (u64, u64, u64) = (20, 0, 90);
/// The trunk when the clone does not say: a run on it is news even when it succeeds.
pub(crate) const DEFAULT_TRUNK: &str = "master";
/// At most this many backoff bands and family rules are read (the schema's `maxItems`).
const MAX_BANDS: usize = 10;
const MAX_FAMILIES: usize = 50;

/// Where a value in force came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GithubValueSource {
    /// `.ai/repo/policy.yaml` declared it (clamped to its bounds if it was outside them).
    Policy,
    /// Nothing declared it: the executable's default.
    Default,
    /// Read from the clone (the trunk, from `origin/HEAD`).
    Repository,
}

/// One value the source reads by, as the `monitor.github` capability shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GithubPolicyValue {
    /// The key under `monitor.github` (or `trunk`).
    pub key: String,
    /// The value in force.
    pub value: serde_json::Value,
    /// Where it came from.
    pub source: GithubValueSource,
}

/// How a run's signals are named and which branch is the trunk: what [`super::fold`] needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rules {
    /// The trunk: a run on it is news even when it succeeds.
    pub(crate) trunk: String,
    /// `(match, family)`, first match wins; no match is `run`.
    pub(crate) families: Vec<(String, String)>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            trunk: DEFAULT_TRUNK.into(),
            families: default_families(),
        }
    }
}

/// The families this module named by code before they were policy: a `release` workflow is
/// a release, a `pages` or `deploy` one a deploy.
fn default_families() -> Vec<(String, String)> {
    [
        ("release", "release"),
        ("pages", "deploy"),
        ("deploy", "deploy"),
    ]
    .into_iter()
    .map(|(m, f)| (m.to_string(), f.to_string()))
    .collect()
}

impl Rules {
    /// The family a workflow's signals are named by: the first rule whose match its
    /// lower-cased name contains, else `run`.
    pub(crate) fn family(&self, workflow: &str) -> String {
        let lower = workflow.to_lowercase();
        self.families
            .iter()
            .find(|(m, _)| lower.contains(m.as_str()))
            .map_or_else(|| "run".to_string(), |(_, f)| f.clone())
    }
}

/// One band of the backoff: below `below_percent` of the limit, the TTL is multiplied by
/// `ttl_factor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Band {
    pub(crate) below_percent: u64,
    pub(crate) ttl_factor: u64,
}

/// Everything the GitHub source reads by, resolved for one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    /// How long one fetch is shared.
    pub(crate) ttl: Duration,
    /// How long one `gh` call may take.
    pub(crate) call_budget: Duration,
    /// How many pull requests and runs one fetch reads.
    pub(crate) window: u64,
    /// Below this share of the limit, no call is made.
    pub(crate) floor_percent: u64,
    /// TTL multipliers, ascending by `below_percent`, one per threshold.
    pub(crate) backoff: Vec<Band>,
    /// Families and trunk.
    pub(crate) rules: Rules,
    /// Where each value came from, for the capability.
    pub(crate) sources: Vec<(&'static str, GithubValueSource)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::from_policy(None, None)
    }
}

/// A numeric key: the declared value clamped to its bounds, or the default.
fn bounded(
    key: &'static str,
    declared: Option<u64>,
    (default, low, high): (u64, u64, u64),
    sources: &mut Vec<(&'static str, GithubValueSource)>,
) -> u64 {
    match declared {
        Some(v) => {
            sources.push((key, GithubValueSource::Policy));
            v.clamp(low, high)
        }
        None => {
            sources.push((key, GithubValueSource::Default));
            default
        }
    }
}

impl Settings {
    /// The settings `policy` declares, clamped, with `trunk` when the clone named one.
    pub(crate) fn from_policy(policy: Option<&MonitorGithubPolicy>, trunk: Option<String>) -> Self {
        let p = policy.cloned().unwrap_or_default();
        let mut sources = Vec::new();
        let ttl = bounded("ttl_seconds", p.ttl_seconds, TTL_SECONDS, &mut sources);
        let call = bounded(
            "call_budget_seconds",
            p.call_budget_seconds,
            CALL_BUDGET_SECONDS,
            &mut sources,
        );
        let window = bounded("window", p.window, WINDOW, &mut sources);
        let floor = bounded(
            "budget_floor_percent",
            p.budget_floor_percent,
            FLOOR_PERCENT,
            &mut sources,
        );
        let backoff = match p.backoff {
            Some(bands) => {
                sources.push(("backoff", GithubValueSource::Policy));
                bands_of(&bands)
            }
            None => {
                sources.push(("backoff", GithubValueSource::Default));
                vec![Band {
                    below_percent: 50,
                    ttl_factor: 4,
                }]
            }
        };
        let families = match p.families {
            Some(rules) => {
                sources.push(("families", GithubValueSource::Policy));
                families_of(&rules)
            }
            None => {
                sources.push(("families", GithubValueSource::Default));
                default_families()
            }
        };
        sources.push((
            "trunk",
            if trunk.is_some() {
                GithubValueSource::Repository
            } else {
                GithubValueSource::Default
            },
        ));
        Self {
            ttl: Duration::from_secs(ttl),
            call_budget: Duration::from_secs(call),
            window,
            floor_percent: floor,
            backoff,
            rules: Rules {
                trunk: trunk.unwrap_or_else(|| DEFAULT_TRUNK.into()),
                families,
            },
            sources,
        }
    }

    /// The settings of the repository at `root`: its policy's `monitor.github`, read once
    /// for this call, and its clone's trunk. A policy that cannot be read keeps the defaults.
    pub(crate) fn resolve(root: &Path) -> Self {
        let policy = crate::repository::Repository::discover(root)
            .ok()
            .and_then(|r| crate::policy::LoadedPolicy::load(&r).ok())
            .and_then(|p| p.policy.monitor.github);
        Self::from_policy(policy.as_ref(), trunk_of(root))
    }

    /// How long a reader waits for another reader's fetch: as long as one fetch can take, the
    /// budget read, the pull-request and run calls, and at most one jobs call per run of the
    /// window, each bounded by the call budget.
    pub(crate) fn wait(&self) -> Duration {
        self.call_budget * (3 + self.window as u32)
    }

    /// How old a last good fetch may be and still stand in for a failed one: ten TTLs,
    /// between one minute and one hour. Past it the error is shown, so a lost `gh` login is
    /// not reported as a working source for ever.
    pub(crate) fn max_stale(&self) -> Duration {
        (self.ttl * 10).clamp(Duration::from_secs(60), Duration::from_secs(3600))
    }

    /// What the TTL is multiplied by at `percent` of the limit remaining: the band with the
    /// lowest threshold the budget is under, else 1.
    pub(crate) fn factor(&self, percent: u64) -> u64 {
        self.backoff
            .iter()
            .find(|b| percent < b.below_percent)
            .map_or(1, |b| b.ttl_factor)
    }

    /// The values in force, each with where it came from.
    pub(crate) fn report(&self) -> Vec<GithubPolicyValue> {
        let source = |key: &str| {
            self.sources
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(GithubValueSource::Default, |(_, s)| *s)
        };
        let value = |key: &str| -> serde_json::Value {
            match key {
                "ttl_seconds" => self.ttl.as_secs().into(),
                "call_budget_seconds" => self.call_budget.as_secs().into(),
                "window" => self.window.into(),
                "budget_floor_percent" => self.floor_percent.into(),
                "backoff" => self
                    .backoff
                    .iter()
                    .map(|b| serde_json::json!({"below_percent": b.below_percent, "ttl_factor": b.ttl_factor}))
                    .collect(),
                "families" => self
                    .rules
                    .families
                    .iter()
                    .map(|(m, f)| serde_json::json!({"match": m, "family": f}))
                    .collect(),
                _ => self.rules.trunk.clone().into(),
            }
        };
        [
            "ttl_seconds",
            "call_budget_seconds",
            "window",
            "budget_floor_percent",
            "backoff",
            "families",
            "trunk",
        ]
        .into_iter()
        .map(|key| GithubPolicyValue {
            key: key.into(),
            value: value(key),
            source: source(key),
        })
        .collect()
    }
}

/// The declared bands, clamped (threshold 1-100, factor 1-20), ascending, one per threshold.
fn bands_of(declared: &[MonitorBackoffBand]) -> Vec<Band> {
    let mut bands: Vec<Band> = declared
        .iter()
        .take(MAX_BANDS)
        .map(|b| Band {
            below_percent: b.below_percent.clamp(1, 100),
            ttl_factor: b.ttl_factor.clamp(1, 20),
        })
        .collect();
    bands.sort_by_key(|b| b.below_percent);
    bands.dedup_by_key(|b| b.below_percent);
    bands
}

/// The declared family rules a workflow can be named by: a non-empty match (compared
/// lower-cased) and a family that is a plain name; any other rule is left out.
fn families_of(declared: &[MonitorFamilyRule]) -> Vec<(String, String)> {
    declared
        .iter()
        .filter(|r| !r.pattern.trim().is_empty())
        .filter(|r| {
            let mut chars = r.family.chars();
            chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .map(|r| (r.pattern.trim().to_lowercase(), r.family.clone()))
        .take(MAX_FAMILIES)
        .collect()
}

/// The branch `origin/HEAD` names in the clone at `root`, if it names one. The `GIT_*`
/// variables a hook exports are removed, so a server started from a hook reads its own clone.
pub(crate) fn trunk_of(root: &Path) -> Option<String> {
    Command::new("git")
        .args([
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ])
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .and_then(|s| s.strip_prefix("origin/").map(str::to_string))
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(json: serde_json::Value) -> MonitorGithubPolicy {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn no_policy_is_the_constants_it_replaced() {
        let s = Settings::default();
        assert_eq!(s.ttl, Duration::from_secs(30));
        assert_eq!(s.call_budget, Duration::from_secs(4));
        assert_eq!(s.window, 40);
        assert_eq!(s.floor_percent, 20);
        assert_eq!(s.factor(49), 4);
        assert_eq!(s.factor(50), 1);
        assert_eq!(s.rules, Rules::default());
        assert_eq!(s.wait(), Duration::from_secs(4 * 43));
        assert_eq!(s.max_stale(), Duration::from_secs(300));
        assert!(s
            .report()
            .iter()
            .all(|v| v.source == GithubValueSource::Default));
    }

    #[test]
    fn a_value_outside_its_bounds_is_clamped_never_obeyed() {
        let s = Settings::from_policy(
            Some(&policy(serde_json::json!({
                "ttl_seconds": 1, "call_budget_seconds": 999, "window": 10000,
                "budget_floor_percent": 100
            }))),
            Some("main".into()),
        );
        assert_eq!(
            s.ttl,
            Duration::from_secs(10),
            "a TTL of 1 s would bring back the drain"
        );
        assert_eq!(s.max_stale(), Duration::from_secs(100));
        assert_eq!(s.call_budget, Duration::from_secs(30));
        assert_eq!(s.window, 100);
        assert_eq!(s.floor_percent, 90);
        assert_eq!(s.rules.trunk, "main");
        let report = s.report();
        let ttl = report.iter().find(|v| v.key == "ttl_seconds").unwrap();
        assert_eq!(
            (ttl.value.clone(), ttl.source),
            (10.into(), GithubValueSource::Policy)
        );
        let trunk = report.iter().find(|v| v.key == "trunk").unwrap();
        assert_eq!(trunk.source, GithubValueSource::Repository);
    }

    #[test]
    fn backoff_bands_are_clamped_sorted_deduplicated_and_the_lowest_match_wins() {
        let s = Settings::from_policy(
            Some(&policy(serde_json::json!({"backoff": [
                {"below_percent": 50, "ttl_factor": 2},
                {"below_percent": 0, "ttl_factor": 99},
                {"below_percent": 30, "ttl_factor": 6},
                {"below_percent": 50, "ttl_factor": 3}
            ]}))),
            None,
        );
        assert_eq!(
            s.backoff,
            vec![
                Band {
                    below_percent: 1,
                    ttl_factor: 20
                },
                Band {
                    below_percent: 30,
                    ttl_factor: 6
                },
                Band {
                    below_percent: 50,
                    ttl_factor: 2
                },
            ]
        );
        assert_eq!(s.factor(0), 20);
        assert_eq!(s.factor(10), 6);
        assert_eq!(s.factor(40), 2);
        assert_eq!(s.factor(80), 1);
        let many: Vec<serde_json::Value> = (1..=30)
            .map(|i| serde_json::json!({"below_percent": i, "ttl_factor": 2}))
            .collect();
        let capped =
            Settings::from_policy(Some(&policy(serde_json::json!({"backoff": many}))), None);
        assert_eq!(
            capped.backoff.len(),
            10,
            "at most the schema's maxItems bands are read"
        );
        let rules: Vec<serde_json::Value> = (0..80)
            .map(|i| serde_json::json!({"match": format!("w{i}"), "family": "x"}))
            .collect();
        let capped =
            Settings::from_policy(Some(&policy(serde_json::json!({"families": rules}))), None);
        assert_eq!(capped.rules.families.len(), 50);
        let none = Settings::from_policy(Some(&policy(serde_json::json!({"backoff": []}))), None);
        assert_eq!(none.factor(0), 1, "an empty list declares no backoff");
        let shown = s.report();
        let backoff = shown.iter().find(|v| v.key == "backoff").unwrap();
        assert_eq!(backoff.value[0]["ttl_factor"], 20);
    }

    #[test]
    fn families_come_from_policy_first_match_wins_and_a_bad_rule_is_left_out() {
        assert_eq!(Rules::default().family("Deploy Pages"), "deploy");
        assert_eq!(Rules::default().family("Release"), "release");
        assert_eq!(Rules::default().family("validate"), "run");
        let s = Settings::from_policy(
            Some(&policy(serde_json::json!({"families": [
                {"match": " Validate ", "family": "ci"},
                {"match": "", "family": "empty"},
                {"match": "   ", "family": "blank"},
                {"match": "pages", "family": "Bad-Name"},
                {"match": "pages", "family": "site"},
                {"match": "pages", "family": "never"}
            ]}))),
            None,
        );
        assert_eq!(s.rules.family("validate"), "ci");
        assert_eq!(s.rules.family("Pages (fast)"), "site");
        assert_eq!(
            s.rules.family("release"),
            "run",
            "the policy's list replaces the default"
        );
        let families = s.report();
        let f = families.iter().find(|v| v.key == "families").unwrap();
        assert_eq!(f.value.as_array().unwrap().len(), 3);
        assert_eq!(f.source, GithubValueSource::Policy);
    }

    #[test]
    fn the_trunk_is_read_from_origin_head_and_absent_without_one() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(trunk_of(dir.path()), None, "not a clone");
        let git = |args: &[&str]| {
            assert!(Command::new("git")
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
                    "user.name=t"
                ])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap()
                .status
                .success());
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["commit", "-q", "--allow-empty", "-m", "root"]);
        git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        assert_eq!(trunk_of(dir.path()).as_deref(), Some("main"));
        assert_eq!(Settings::resolve(dir.path()).rules.trunk, "main");
    }
}
