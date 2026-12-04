//! Gathering what the stall model judges: the trunk's runs from GitHub's REST API, the
//! carrier records of this machine, the mesh's exclusive claims and the release currency.
//!
//! Each source is read on its own and one that cannot be read is a [`SourceState`] with its
//! reason, never an empty answer: a watchdog that reads "nothing is stalled" because `gh`
//! was missing would be the silent stall it exists to end.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mesh::state::ClaimState;
use crate::peers::parse_rfc3339;

use super::model::{CarrierRecord, ClaimObservation, Observed, ReleaseObservation, RunObservation};

/// How long one `gh` call may take.
const BUDGET: Duration = Duration::from_secs(20);

/// How many of the trunk's newest runs are read.
const WINDOW: usize = 50;

/// Whether one source could be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogSource")]
pub struct SourceState {
    /// `github`, `carriers`, `mesh` or `release`.
    pub source: String,
    /// Whether it was read.
    pub read: bool,
    /// Why not, or what was read.
    pub detail: String,
}

/// Now, in Unix seconds.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// This machine's short name, as a carrier record names it.
pub(crate) fn this_host() -> String {
    crate::mesh::cache_provision::host_name().unwrap_or_default()
}

/// Whether process `pid` on `host` lives: `None` when it cannot be told here (another
/// machine's process, or no host recorded).
pub(crate) fn alive(host: &str, pid: u32) -> Option<bool> {
    if host.is_empty() || host != this_host() {
        return None;
    }
    Some(process_alive(pid))
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    // SAFETY: kill(2) with signal 0 performs the existence and permission checks only.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
fn process_alive(_: u32) -> bool {
    true
}

/// Where carrier records live: `<state dir>/carriers/`, per user and machine, so that every
/// checkout's watchdog on this machine reads the carriers any of them started.
pub(crate) fn carrier_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("MAJORDOMUS_CARRIER_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    crate::mesh::identity::default_state_dir().map(|d| d.join("carriers"))
}

/// Gather everything, as of now.
pub(crate) fn gather(ctx: &crate::capability::handler::Context) -> (Observed, Vec<SourceState>) {
    let root = Path::new(&ctx.index.repository.root);
    let mut observed = Observed {
        now: now(),
        ..Observed::default()
    };
    let mut states = Vec::new();

    match trunk_runs("gh", root) {
        Ok(runs) => {
            states.push(ok("github", format!("{} runs on master", runs.len())));
            observed.runs = runs;
        }
        Err(why) => states.push(not_read("github", why)),
    }

    match carrier_dir() {
        Some(dir) => {
            let (records, unreadable) = carriers(&dir);
            let mut detail = format!("{} records in {}", records.len(), dir.display());
            if unreadable > 0 {
                detail.push_str(&format!(", {unreadable} unreadable"));
            }
            states.push(ok("carriers", detail));
            observed.carriers = records;
        }
        None => states.push(not_read(
            "carriers",
            "no state directory: neither XDG_STATE_HOME nor HOME is set".into(),
        )),
    }

    match ctx.mesh.cooperation() {
        Some(c) => {
            let claims = claims(&c.state().claims);
            states.push(ok("mesh", format!("{} exclusive claims", claims.len())));
            observed.claims = claims;
        }
        None => states.push(not_read(
            "mesh",
            ctx.mesh
                .cooperation_status()
                .reason
                .unwrap_or_else(|| "the mesh is not running in this process".into()),
        )),
    }

    let currency = crate::release::currency::measure(root, &ctx.index.objects, SystemTime::now());
    let stance = currency.stance.as_str().to_string();
    if stance == "unknown" {
        states.push(not_read("release", currency.summary.clone()));
    } else {
        states.push(ok("release", stance.clone()));
        observed.release = Some(ReleaseObservation {
            stance,
            waited: currency.waited_seconds,
            summary: currency.summary,
        });
    }
    (observed, states)
}

fn ok(source: &str, detail: String) -> SourceState {
    SourceState {
        source: source.into(),
        read: true,
        detail,
    }
}

fn not_read(source: &str, detail: String) -> SourceState {
    SourceState {
        source: source.into(),
        read: false,
        detail,
    }
}

/// One `gh api` call, bounded, its stdout parsed as JSON.
pub(crate) fn gh(program: &str, root: &Path, args: &[&str]) -> Result<Value, String> {
    let run = crate::process::run_bounded(
        Command::new(program)
            .arg("api")
            .args(args)
            .current_dir(root),
        BUDGET,
        Duration::from_millis(25),
    )
    .map_err(|e| format!("{program} could not be started: {e}"))?;
    let Some(status) = run.status else {
        return Err(format!(
            "{program} api took longer than {}s",
            BUDGET.as_secs()
        ));
    };
    if !status.success() {
        let err = String::from_utf8_lossy(&run.stderr);
        let reason = err
            .lines()
            .next()
            .unwrap_or("no reason given")
            .trim()
            .to_string();
        return Err(format!(
            "{program} api {} failed: {reason}",
            args.first().unwrap_or(&"")
        ));
    }
    let out = String::from_utf8_lossy(&run.stdout);
    if out.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&out).map_err(|e| format!("{program} api printed no JSON: {e}"))
}

/// The trunk's newest runs.
fn trunk_runs(program: &str, root: &Path) -> Result<Vec<RunObservation>, String> {
    let path = format!("repos/{{owner}}/{{repo}}/actions/runs?branch=master&per_page={WINDOW}");
    let v = gh(program, root, &[&path])?;
    Ok(parse_runs(&v))
}

/// The runs of one `actions/runs` answer.
pub(crate) fn parse_runs(v: &Value) -> Vec<RunObservation> {
    let text = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_string();
    let time = |r: &Value, k: &str| r[k].as_str().and_then(parse_rfc3339);
    v["workflow_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(RunObservation {
                id: r["id"].as_u64()?,
                workflow: text(r, "name"),
                status: text(r, "status"),
                conclusion: r["conclusion"].as_str().map(str::to_string),
                created: time(r, "created_at")?,
                started: time(r, "run_started_at"),
                updated: time(r, "updated_at"),
                attempt: r["run_attempt"].as_u64().unwrap_or(1),
                head_sha: text(r, "head_sha"),
                url: r["html_url"].as_str().map(str::to_string),
            })
        })
        .collect()
}

/// Every carrier record in `dir`, and how many files there could not be read as one.
pub(crate) fn carriers(dir: &Path) -> (Vec<CarrierRecord>, usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (Vec::new(), 0);
    };
    let mut records = Vec::new();
    let mut unreadable = 0;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
    {
        match std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<CarrierRecord>(&t).ok())
        {
            Some(r) => records.push(r),
            None => unreadable += 1,
        }
    }
    (records, unreadable)
}

/// The exclusive claims of a folded mesh state.
fn claims(views: &[crate::mesh::state::ClaimView]) -> Vec<ClaimObservation> {
    views
        .iter()
        .filter(|c| c.mode == crate::mesh::journal::ClaimMode::Exclusive)
        .filter_map(|c| {
            let (state, reason) = match &c.state {
                ClaimState::Held => ("held", None),
                ClaimState::Suspended(why) => ("suspended", Some(why.clone())),
                _ => return None,
            };
            Some(ClaimObservation {
                key: c.key.clone(),
                session: c.session.clone(),
                scope: c.scope.clone(),
                state: state.into(),
                reason,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rest_answer_becomes_runs_and_a_run_without_an_id_or_creation_is_skipped() {
        let v = json!({"workflow_runs": [
            {"id": 47113579011u64, "name": "validate", "status": "queued", "conclusion": null,
             "created_at": "2026-12-03T10:00:00Z", "updated_at": "2026-12-03T10:00:00Z",
             "run_attempt": 1, "head_sha": "ee6581a1e02", "html_url": "https://x/1"},
            {"name": "broken", "status": "queued", "created_at": "2026-12-03T10:00:00Z"}
        ]});
        let runs = parse_runs(&v);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, 47113579011);
        assert_eq!(
            runs[0].created,
            parse_rfc3339("2026-12-03T10:00:00Z").unwrap()
        );
        assert_eq!(runs[0].started, None);
    }

    #[test]
    fn carriers_are_read_from_their_directory_and_a_bad_file_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.json"),
            json!({"name": "a", "state": "s", "entered": 1, "deadline": 2}).to_string(),
        )
        .unwrap();
        std::fs::write(dir.path().join("b.json"), "not json").unwrap();
        std::fs::write(dir.path().join("c.txt"), "ignored").unwrap();
        let (records, bad) = carriers(dir.path());
        assert_eq!((records.len(), bad), (1, 1));
    }

    #[test]
    fn another_machine_s_process_cannot_be_told() {
        assert_eq!(alive("", 1), None);
        assert_eq!(alive("certainly-not-this-host", 1), None);
    }
}
