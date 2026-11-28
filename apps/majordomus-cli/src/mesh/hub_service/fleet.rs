//! What a hub tells the mesh about its updates, and what the mesh tells it back (I4817).
//!
//! Each run of `mesh hub update --apply` ends with one typed record (`docs/MESH.md`, Typed
//! records) written through the hub's own HTTP API: an `outcome` of task `mesh.hub.update`
//! naming the machine, the published, installed, served and checkout versions after the run,
//! and the result. Every linked runtime replicates it, so `mesh hub status` on any hub reads
//! every machine's last update, where until then it read only this machine's state file.
//!
//! Admission decides the shape. A write over HTTP names its session; its scope lies inside
//! a live claim of that session; only the session that wrote a record revises it, and a hub
//! restart, which an update makes, is a new stream. So each run writes a new record that
//! supersedes the machine's previous one instead of revising it, under an advisory claim
//! (never refused) that is let go after the write, so no hub holds a standing claim on the
//! board. The scope is the hub checkout's local half, which no committed change touches.
//! The lease is two update intervals: a hub that stops updating leaves a record every
//! runtime reads as stale.
//!
//! A broadcast that cannot be written is a failed step of the update's report and nothing
//! more: the update's result and `ok` are the update's.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};

use super::{
    check, checkout_version, hub_base, render, served_version, version_of, views, FileState, Host,
    HubCheck, Level, Manager, Spec, Step, UPDATE_INTERVAL_SECONDS,
};
use crate::mesh::doctor::DoctorCheck;

/// The mesh session the update writes as, on its own hub's runtime.
pub(crate) const SESSION: &str = "hub-update";
/// The task every update record names: what the records are read back by.
pub(crate) const TASK: &str = "mesh.hub.update";
/// The path the record is about: inside the hub checkout's local state, which no committed
/// change touches, so the advisory claim the write needs meets no worker's scope.
pub(crate) const SCOPE: &str = ".ai/local/state/hub-update";
/// How long a record holds: two runs of the update. Status warns at the same age.
pub(crate) const LEASE_SECONDS: u64 = 2 * UPDATE_INTERVAL_SECONDS;
/// The records of the update, as the hub serves them.
pub(crate) const RECORDS: &str = "/api/v1/mesh/records?task=mesh.hub.update&kind=outcome";
/// How many times the update asks a hub whose mesh is not running yet, after a restart.
const MESH_WAIT_ATTEMPTS: u32 = 10;
/// How long it waits between two of them.
const MESH_WAIT: Duration = Duration::from_secs(3);
/// The results a person must look at.
const BAD: [&str; 3] = ["failed", "rolled_back", "unknown"];

/// One machine's update, as its record says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FleetUpdate {
    /// The record's key, `<stream>/<id>`.
    pub(crate) key: String,
    /// The node's display name: the name the mesh's links carry.
    pub(crate) machine: String,
    /// The update's result.
    pub(crate) result: String,
    /// What it said about it.
    pub(crate) detail: String,
    /// The published release.
    pub(crate) published: String,
    /// The release the executable is, after the run.
    pub(crate) installed: String,
    /// The release the hub serves, after the run.
    pub(crate) served: String,
    /// The release the hub's checkout is at, after the run.
    pub(crate) checkout: String,
    /// When it was written, in seconds since the epoch.
    pub(crate) at: u64,
    /// Whether a newer record replaces it.
    pub(crate) superseded: bool,
}

/// `text` on one line, at most `max` characters.
fn one_line(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

impl FleetUpdate {
    /// The record's body: one `name: value` line each, the detail last.
    pub(crate) fn body(&self) -> String {
        format!(
            "machine: {}\nresult: {}\npublished: {}\ninstalled: {}\nserved: {}\ncheckout: {}\ndetail: {}",
            self.machine,
            self.result,
            self.published,
            self.installed,
            self.served,
            self.checkout,
            one_line(&self.detail, 2000)
        )
    }

    /// Read one record of `mesh.records` back; `None` when it names no machine.
    pub(crate) fn of_record(record: &Value) -> Option<FleetUpdate> {
        let body = record["body"].as_str()?;
        let field = |name: &str| -> String {
            body.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
                .unwrap_or("")
                .to_string()
        };
        let machine = field("machine");
        if machine.is_empty() {
            return None;
        }
        let at = record["history"]
            .as_array()
            .and_then(|h| h.last())
            .and_then(|h| h["written_at"].as_str())
            .and_then(crate::peers::parse_rfc3339)
            .unwrap_or(0);
        Some(FleetUpdate {
            key: record["key"].as_str().unwrap_or("").to_string(),
            machine,
            result: field("result"),
            detail: field("detail"),
            published: field("published"),
            installed: field("installed"),
            served: field("served"),
            checkout: field("checkout"),
            at,
            superseded: record["superseded_by"]
                .as_array()
                .is_some_and(|s| !s.is_empty()),
        })
    }
}

/// Every machine's last update in a `mesh.records` answer: per machine the newest record not
/// superseded, by machine name.
pub(crate) fn fleet(records: &Value) -> Vec<FleetUpdate> {
    let mut last: BTreeMap<String, FleetUpdate> = BTreeMap::new();
    for u in records["records"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["task"] == TASK)
        .filter_map(FleetUpdate::of_record)
    {
        if u.superseded {
            continue;
        }
        if last.get(&u.machine).is_none_or(|p| u.at > p.at) {
            last.insert(u.machine.clone(), u);
        }
    }
    last.into_values().collect()
}

/// What this machine's update left, as the record says it: the versions read again after
/// the run, which an update or a rollback has changed.
pub(crate) fn after_run(
    host: &Host<'_>,
    spec: &Spec,
    published: Option<String>,
    result: &str,
    detail: &str,
) -> FleetUpdate {
    FleetUpdate {
        result: result.to_string(),
        detail: detail.to_string(),
        published: published.unwrap_or_default(),
        installed: version_of(host, &spec.executable).unwrap_or_default(),
        served: served_version(host, spec.port).unwrap_or_default(),
        checkout: checkout_version(host, &spec.repo).unwrap_or_default(),
        ..FleetUpdate::default()
    }
}

/// The record `mesh.record.write` is asked to admit for `u`, superseding `previous`.
pub(crate) fn record(u: &FleetUpdate, previous: Option<&str>, now: u64) -> Value {
    let at = |s: u64| crate::peers::rfc3339(UNIX_EPOCH + Duration::from_secs(s));
    let mut r = json!({
        "session": SESSION,
        "kind": "outcome",
        "task": TASK,
        "scope": [SCOPE],
        "title": one_line(&format!("hub update on {}: {}", u.machine, u.result), 200),
        "body": u.body(),
        "sources": [{
            "type": "tool",
            "command": "majordomus mesh hub update --apply",
            "result": one_line(&format!("{}: {}", u.result, u.detail), 2000),
            "observed_at": at(now),
        }],
        "expires_at": at(now + LEASE_SECONDS),
    });
    if let Some(p) = previous {
        r["supersedes"] = json!(p);
    }
    r
}

/// A step of the broadcast, and the answer's JSON when it succeeded.
fn step(line: String, answer: Result<String, String>) -> (Step, Option<Value>) {
    let ok = answer.is_ok();
    let text = match answer {
        Ok(t) | Err(t) => t,
    };
    let value = ok
        .then(|| serde_json::from_str::<Value>(&text).ok())
        .flatten();
    (
        Step {
            line,
            ran: true,
            ok: Some(ok),
            output: text.trim().chars().take(2000).collect(),
        },
        value,
    )
}

/// The hub's records of the update, once its mesh runs: a hub restarted a moment ago
/// answers before its mesh does.
fn records_once_running(host: &Host<'_>, base: &str) -> Result<Value, String> {
    let mut said = "the hub does not answer".to_string();
    for i in 0..MESH_WAIT_ATTEMPTS {
        let answer = (host.get)(base, RECORDS).and_then(|b| serde_json::from_str::<Value>(&b).ok());
        if let Some(v) = answer {
            if v["active"] == true {
                return Ok(v);
            }
            said = format!(
                "the hub runs no mesh: {}",
                v["reason"].as_str().unwrap_or("it gives no reason")
            );
        }
        if i + 1 < MESH_WAIT_ATTEMPTS {
            (host.sleep)(MESH_WAIT);
        }
    }
    Err(said)
}

/// The display name of the hub's node.
fn machine(host: &Host<'_>, base: &str) -> Option<String> {
    (host.get)(base, "/api/v1/mesh/identity")
        .and_then(|b| serde_json::from_str::<Value>(&b).ok())
        .and_then(|v| v["identity"]["display_name"].as_str().map(str::to_string))
        .filter(|n| !n.is_empty())
}

/// Write `u` to the mesh through the hub on `port`: claim the scope, write the record,
/// let the claim go. Every request is a step; none fails the update.
pub(crate) fn broadcast(host: &Host<'_>, port: u16, mut u: FleetUpdate, now: u64) -> Vec<Step> {
    let base = hub_base(port);
    let mut steps = Vec::new();
    let failed = |output: String| Step {
        line: format!("broadcast through the hub on port {port}"),
        ran: true,
        ok: Some(false),
        output,
    };
    let records = match records_once_running(host, &base) {
        Ok(v) => v,
        Err(why) => {
            steps.push(failed(why));
            return steps;
        }
    };
    let Some(name) = machine(host, &base) else {
        steps.push(failed(
            "the hub does not say its node's name (GET /api/v1/mesh/identity)".into(),
        ));
        return steps;
    };
    u.machine = name;
    let previous = fleet(&records)
        .into_iter()
        .find(|p| p.machine == u.machine)
        .map(|p| p.key);
    let claim = json!({
        "session": SESSION,
        "client": "majordomus-hub-update",
        "scope": [SCOPE],
        "mode": "advisory",
        "intent": "broadcast this hub's update result",
        "task": TASK,
    });
    let (s, claimed) = step(
        format!("broadcast POST /api/v1/mesh/claims {SCOPE} (advisory)"),
        (host.post)(&base, "/api/v1/mesh/claims", &claim.to_string()),
    );
    steps.push(s);
    let Some(key) = claimed.and_then(|a| a["key"].as_str().map(str::to_string)) else {
        return steps;
    };
    let (s, _) = step(
        format!(
            "broadcast POST /api/v1/mesh/records outcome {TASK}{}",
            previous
                .as_deref()
                .map(|p| format!(" superseding {p}"))
                .unwrap_or_default()
        ),
        (host.post)(
            &base,
            "/api/v1/mesh/records",
            &record(&u, previous.as_deref(), now).to_string(),
        ),
    );
    steps.push(s);
    let (s, _) = step(
        format!("broadcast POST /api/v1/mesh/claims/release {key}"),
        (host.post)(
            &base,
            "/api/v1/mesh/claims/release",
            &json!({ "claim": key }).to_string(),
        ),
    );
    steps.push(s);
    steps
}

/// The `fleet_updates` check of `mesh hub status`: every machine's last update, as the hub
/// on `port` holds the records. A warning at most: another machine's update never fails
/// this machine's status.
pub(crate) fn fleet_check(host: &Host<'_>, port: u16, now: u64) -> HubCheck {
    let answer = (host.get)(&hub_base(port), RECORDS)
        .and_then(|b| serde_json::from_str::<Value>(&b).ok())
        .filter(|v| v["active"] == true);
    let Some(records) = answer else {
        return check(
            "fleet_updates",
            Level::Warn,
            "the hub's mesh answers no records: it runs no mesh, or a release without mesh.records"
                .into(),
            None,
        );
    };
    let updates = fleet(&records);
    if updates.is_empty() {
        return check(
            "fleet_updates",
            Level::Warn,
            "no hub has broadcast an update result yet".into(),
            None,
        );
    }
    let mut lines = Vec::new();
    let mut look = Vec::new();
    for u in &updates {
        let age = now.saturating_sub(u.at);
        let result = if u.result.is_empty() {
            "unknown"
        } else {
            u.result.as_str()
        };
        lines.push(format!(
            "{} {result} serving {} installed {} ({age}s ago)",
            u.machine, u.served, u.installed
        ));
        if BAD.contains(&result) || age > LEASE_SECONDS {
            look.push(u.machine.as_str());
        }
    }
    if look.is_empty() {
        return check("fleet_updates", Level::Pass, lines.join("; "), None);
    }
    check(
        "fleet_updates",
        Level::Warn,
        format!("{}; look at {}", lines.join("; "), look.join(", ")),
        Some("majordomus mesh hub status, on each machine named".into()),
    )
}

/// `<string>X</string>` as the value it holds.
fn plist_string(line: &str) -> Option<String> {
    let inner = line.strip_prefix("<string>")?.strip_suffix("</string>")?;
    Some(
        inner
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&"),
    )
}

/// The value `n` lines after the line `key` of a plist.
fn after(lines: &[&str], key: &str, n: usize) -> Option<String> {
    let i = lines.iter().position(|l| *l == key)?;
    plist_string(lines.get(i + n)?)
}

/// The first word of an `ExecStart=` value, as systemd reads it.
fn first_word(rest: &str) -> String {
    let word = match rest.strip_prefix('"') {
        Some(quoted) => {
            let mut out = String::new();
            let mut chars = quoted.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => out.extend(chars.next()),
                    '"' => break,
                    c => out.push(c),
                }
            }
            out
        }
        None => rest.split(' ').next().unwrap_or("").to_string(),
    };
    word.replace("$$", "$").replace("%%", "%")
}

/// `spec` with the checkout and the executable the installed hub unit names: what the unit
/// is judged against, wherever the doctor runs. Unchanged when there is no unit.
pub(crate) fn installed(spec: &Spec) -> Spec {
    let mut out = spec.clone();
    let path = render(spec).into_iter().next().map(|r| r.path);
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return out;
    };
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let (repo, executable) = if spec.manager == Manager::Launchd {
        (
            after(&lines, "<key>WorkingDirectory</key>", 1),
            after(&lines, "<key>ProgramArguments</key>", 2),
        )
    } else {
        (
            lines
                .iter()
                .find_map(|l| l.strip_prefix("WorkingDirectory="))
                .map(|r| r.replace("%%", "%")),
            lines
                .iter()
                .find_map(|l| l.strip_prefix("ExecStart="))
                .map(first_word),
        )
    };
    if let Some(r) = repo {
        out.repo = PathBuf::from(r);
    }
    if let Some(e) = executable {
        out.executable = PathBuf::from(e);
    }
    out
}

/// The `hub_service` check of `mesh doctor`, on a declared hub alone: whether the units are
/// written as this release renders them for the checkout and executable the installed hub
/// unit names, loaded and enabled, and whether the hub answers on its port.
pub(crate) fn doctor_check(host: &Host<'_>, spec: &Spec, declared: bool) -> Option<DoctorCheck> {
    if !declared {
        return None;
    }
    let spec = installed(spec);
    let mut problems: Vec<String> = Vec::new();
    if spec.manager == Manager::Unsupported {
        problems.push("neither launchd nor systemd runs here".into());
    }
    for u in views(host, &render(&spec)) {
        match (u.state, u.loaded && u.enabled) {
            (FileState::Current, true) => {}
            (FileState::Current, false) => {
                problems.push(format!("{} is not loaded or disabled", u.name))
            }
            (FileState::Drifted, _) => {
                problems.push(format!("{} differs from what this release renders", u.path))
            }
            (FileState::Missing, _) => problems.push(format!("{} is missing", u.path)),
        }
    }
    let served = served_version(host, spec.port);
    if served.is_none() {
        problems.push(format!("nothing answers on port {}", spec.port));
    }
    Some(crate::mesh::doctor::hub_service_check(
        spec.port,
        served.as_deref(),
        &problems,
    ))
}
