//! What a hub tells the mesh about its updates, and what the mesh tells it back (I4817).
//!
//! Each run of `mesh hub update --apply` ends with one typed record (`docs/MESH.md`, Typed
//! records) written through the hub's own HTTP API: an `outcome` of task `mesh.hub.update`
//! naming the machine, the published, installed, served and checkout versions after the run,
//! and the result. Every linked runtime replicates it, so `mesh hub status` on any hub reads
//! every node's last update, where until then it read only this machine's state file.
//!
//! Admission decides the shape. A write over HTTP names its session; its scope lies inside
//! a live claim of that session; only the session that wrote a record revises it, and a hub
//! restart, which an update makes, is a new stream. So the update revises its own record
//! while the hub's stream is the one that wrote it, and writes a new record superseding it
//! once the stream changed: one live record per node, a revision per run. The write runs
//! under an advisory claim (never refused) that is let go after it, together with any such
//! claim an earlier run left behind, so no hub holds a standing claim on the board. The
//! session itself is not closed: a revision after its author's session closed is not the
//! author's (the fold ignores it, `mesh::records`), so the session lives as long as the hub's
//! stream, holds nothing between runs, and ends with the stream. The scope is the hub
//! checkout's local half, which no committed change touches. The lease is two update
//! intervals: a hub that stops updating leaves a record every runtime reads as stale.
//!
//! The records are keyed by node id, never by display name: two machines sharing a label stay
//! two, and a record past its lease by more than a day is a retired machine's and is no
//! longer listed. A broadcast is bounded by a deadline of its own and waits for the hub's mesh
//! only after a restart; one that cannot be written is a failed step of the update's report
//! and is remembered in the state file, and changes neither the update's result nor its `ok`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{
    check, checkout_version, hub_base, render, served_version, version_of, views, FileState, Host,
    HubCheck, Level, Manager, Spec, Step, UnitRole, UPDATE_INTERVAL_SECONDS,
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
/// Past its lease by this much more, a record is a retired machine's and is not listed.
pub(crate) const GONE_AFTER_SECONDS: u64 = LEASE_SECONDS + 86_400;
/// The longest a broadcast spends, from its first request to the write; letting its claim go
/// is the one request it makes after that.
pub(crate) const BROADCAST_WITHIN_SECONDS: u64 = 45;
/// The records of the update, as the hub serves them.
pub(crate) const RECORDS: &str = "/api/v1/mesh/records?task=mesh.hub.update&kind=outcome";
/// The hub's mesh: whether it runs, its stream and its node.
const COOPERATION: &str = "/api/v1/mesh/cooperation";
/// The hub's node identity: its display name.
const IDENTITY: &str = "/api/v1/mesh/identity";
/// Where a claim is let go.
const RELEASE: &str = "/api/v1/mesh/claims/release";
/// How long a broadcast after a restart waits between two asks of the hub's mesh.
const MESH_WAIT: Duration = Duration::from_secs(3);
/// The results a person must look at.
const BAD: [&str; 3] = ["failed", "rolled_back", "unknown"];
/// The bytes of free text a record carries in one field: under the journal's 2048.
const TEXT_MAX: usize = 2000;

/// What the update remembers of its last broadcast, so status can say it failed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct BroadcastRun {
    /// When it ran, in seconds since the epoch.
    pub(crate) at: u64,
    /// Whether the record was written.
    pub(crate) ok: bool,
    /// The record's key, or what went wrong.
    pub(crate) detail: String,
}

/// One node's update, as its record says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FleetUpdate {
    /// The record's key, `<stream>/<id>`.
    pub(crate) key: String,
    /// The node id of the runtime that wrote it.
    pub(crate) node: String,
    /// `<stream>/<session>` of its author.
    pub(crate) author: String,
    /// Its current revision.
    pub(crate) revision: u64,
    /// The node's display name: a label, never an identity.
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

/// `text` as one line of at most `max` bytes, cut at a character boundary: ANSI escape
/// sequences dropped, every other control character a space, runs of white space one space.
/// The journal refuses control characters in a record's text, so none may reach it.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.next_if_eq(&'[').is_some() {
            // a control sequence: parameters, then one final byte from '@' to '~'
            for f in chars.by_ref() {
                if ('@'..='~').contains(&f) {
                    break;
                }
            }
        } else if c.is_control() {
            clean.push(' ');
        } else {
            clean.push(c);
        }
    }
    let mut line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut end = max.min(line.len());
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line.truncate(end);
    line
}

/// The node id in a runtime key, `<node>-<runtime>`.
fn node_of(runtime: &str) -> String {
    runtime.split('-').next().unwrap_or("").to_string()
}

impl FleetUpdate {
    /// The record's body: one `name: value` line each, the detail last.
    pub(crate) fn body(&self) -> String {
        format!(
            "machine: {}\nresult: {}\npublished: {}\ninstalled: {}\nserved: {}\ncheckout: {}\ndetail: {}",
            one_line(&self.machine, 64),
            one_line(&self.result, 64),
            one_line(&self.published, 64),
            one_line(&self.installed, 64),
            one_line(&self.served, 64),
            one_line(&self.checkout, 64),
            one_line(&self.detail, TEXT_MAX)
        )
    }

    /// Read one record of `mesh.records` back; `None` when it names no machine or no node.
    pub(crate) fn of_record(record: &Value) -> Option<FleetUpdate> {
        let body = record["body"].as_str()?;
        let field = |name: &str| -> String {
            body.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
                .unwrap_or("")
                .to_string()
        };
        let machine = field("machine");
        let node = node_of(record["runtime"].as_str().unwrap_or(""));
        if machine.is_empty() || node.is_empty() {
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
            node,
            author: record["author"].as_str().unwrap_or("").to_string(),
            revision: record["revision"].as_u64().unwrap_or(0),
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

    /// The label a person reads: the display name and the node id's first eight characters.
    fn label(&self) -> String {
        format!(
            "{} ({})",
            self.machine,
            self.node.chars().take(8).collect::<String>()
        )
    }
}

/// Every node's last update in a `mesh.records` answer: per node id the newest record not
/// superseded, leaving out a retired machine's (past its lease by more than a day at `now`).
pub(crate) fn fleet(records: &Value, now: u64) -> Vec<FleetUpdate> {
    let mut last: BTreeMap<String, FleetUpdate> = BTreeMap::new();
    for u in records["records"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["task"] == TASK)
        .filter_map(FleetUpdate::of_record)
    {
        if u.superseded || u.at + GONE_AFTER_SECONDS < now {
            continue;
        }
        if last.get(&u.node).is_none_or(|p| u.at > p.at) {
            last.insert(u.node.clone(), u);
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

/// What the write does to the node's previous record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Previous {
    /// There is none.
    None,
    /// It was written by this very stream: revise it, at the revision read.
    Revise {
        /// Its key.
        key: String,
        /// Its current revision.
        revision: u64,
    },
    /// It was written by an earlier stream of this node: supersede it.
    Supersede(String),
}

/// The record `mesh.record.write` is asked to admit for `u`.
pub(crate) fn record(u: &FleetUpdate, previous: &Previous, now: u64) -> Value {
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
            "result": one_line(&format!("{}: {}", u.result, u.detail), TEXT_MAX),
            "observed_at": at(now),
        }],
        "expires_at": at(now + LEASE_SECONDS),
    });
    match previous {
        Previous::None => {}
        Previous::Revise { key, revision } => {
            r["record"] = json!(key);
            r["revision"] = json!(revision);
        }
        Previous::Supersede(key) => r["supersedes"] = json!(key),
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

/// The display name in a `mesh.identity` answer.
pub(crate) fn label_of(identity: &Value) -> Option<String> {
    identity["identity"]["display_name"]
        .as_str()
        .map(|n| one_line(n, 64))
        .filter(|n| !n.is_empty())
}

/// The keys of the live claims in a narrowed `mesh.state` answer.
fn held(state: &Value) -> Vec<String> {
    state["state"]["claims"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["state"]["state"] == "held")
        .filter_map(|c| c["key"].as_str().map(str::to_string))
        .collect()
}

/// One broadcast in flight: its requests, its deadline and its steps.
struct Cast<'h, 'a> {
    host: &'h Host<'a>,
    base: String,
    deadline: u64,
    steps: Vec<Step>,
}

impl Cast<'_, '_> {
    fn late(&self) -> bool {
        (self.host.now)() > self.deadline
    }

    /// A failed step that is no request: what stopped the broadcast.
    fn fail(&mut self, output: String) -> String {
        self.steps.push(Step {
            line: format!("broadcast through {}", self.base),
            ran: true,
            ok: Some(false),
            output: output.clone(),
        });
        output
    }

    fn get(&self, path: &str) -> Option<Value> {
        (self.host.get)(&self.base, path).and_then(|b| serde_json::from_str::<Value>(&b).ok())
    }

    fn post(&mut self, line: String, path: &str, body: &Value) -> Option<Value> {
        let (s, answer) = step(line, (self.host.post)(&self.base, path, &body.to_string()));
        self.steps.push(s);
        answer
    }

    fn last_output(&self) -> String {
        self.steps
            .last()
            .map(|s| s.output.clone())
            .unwrap_or_default()
    }

    /// The hub's stream and node, once its mesh runs. Asked once, unless the hub was just
    /// restarted: a restarted hub answers before its mesh does, so it is asked again until
    /// the deadline.
    fn running(&self, restarted: bool) -> Result<(String, String), String> {
        let mut said = "the hub does not answer".to_string();
        loop {
            if let Some(v) = self.get(COOPERATION) {
                let stream = v["stream"].as_str().unwrap_or("").to_string();
                let node = node_of(v["runtime"].as_str().unwrap_or(""));
                if v["active"] == true && !stream.is_empty() && !node.is_empty() {
                    return Ok((stream, node));
                }
                said = format!(
                    "the hub runs no mesh: {}",
                    v["reason"].as_str().unwrap_or("it gives no reason")
                );
            }
            if !restarted || self.late() {
                return Err(said);
            }
            (self.host.sleep)(MESH_WAIT);
        }
    }

    /// Let go every claim the session still holds: one an earlier run took and never heard
    /// the answer to, because its request timed out or its process was stopped.
    fn release_left(&mut self, author: &str) {
        let left = self
            .get(&format!(
                "/api/v1/mesh/state?view=full&kind=claims&open=true&session={author}"
            ))
            .map(|v| held(&v))
            .unwrap_or_default();
        for key in left {
            self.post(
                format!("broadcast POST {RELEASE} {key} (left by an earlier run)"),
                RELEASE,
                &json!({ "claim": key }),
            );
        }
    }

    /// Claim, write, let go. `Ok` is the record's key, `Err` what stopped it; either way
    /// every request is a step.
    fn cast(&mut self, u: &mut FleetUpdate, restarted: bool, now: u64) -> Result<String, String> {
        let (stream, node) = self.running(restarted).map_err(|why| self.fail(why))?;
        let short: String = node.chars().take(8).collect();
        u.machine = self
            .get(IDENTITY)
            .and_then(|v| label_of(&v))
            .unwrap_or(short);
        u.node = node;
        let Some(records) = self.get(RECORDS).filter(|v| v["active"] == true) else {
            return Err(self.fail("the hub answers no records".into()));
        };
        let author = format!("{stream}/{SESSION}");
        let previous = match fleet(&records, now).into_iter().find(|p| p.node == u.node) {
            Some(p) if p.author == author => Previous::Revise {
                key: p.key,
                revision: p.revision,
            },
            Some(p) => Previous::Supersede(p.key),
            None => Previous::None,
        };
        self.release_left(&author);
        if self.late() {
            return Err(self.fail(format!(
                "{BROADCAST_WITHIN_SECONDS}s passed before the claim; nothing was written"
            )));
        }
        let claim = json!({
            "session": SESSION,
            "client": "majordomus-hub-update",
            "scope": [SCOPE],
            "mode": "advisory",
            "intent": "broadcast this hub's update result",
            "task": TASK,
        });
        let claimed = self.post(
            format!("broadcast POST /api/v1/mesh/claims {SCOPE} (advisory)"),
            "/api/v1/mesh/claims",
            &claim,
        );
        let Some(key) = claimed.and_then(|a| a["key"].as_str().map(str::to_string)) else {
            return Err(self.last_output());
        };
        let written = if self.late() {
            Err(self.fail(format!(
                "{BROADCAST_WITHIN_SECONDS}s passed before the record; nothing was written"
            )))
        } else {
            let line = match &previous {
                Previous::None => String::new(),
                Previous::Revise { key, revision } => {
                    format!(" revising {key} at revision {revision}")
                }
                Previous::Supersede(key) => format!(" superseding {key}"),
            };
            self.post(
                format!("broadcast POST /api/v1/mesh/records outcome {TASK}{line}"),
                "/api/v1/mesh/records",
                &record(u, &previous, now),
            )
            .and_then(|a| a["key"].as_str().map(str::to_string))
            .ok_or_else(|| self.last_output())
        };
        self.post(
            format!("broadcast POST {RELEASE} {key}"),
            RELEASE,
            &json!({ "claim": key }),
        );
        written
    }
}

/// A broadcast's steps and what the update remembers of it.
pub(crate) struct Broadcast {
    /// Every request, and what stopped it.
    pub(crate) steps: Vec<Step>,
    /// What the state file keeps.
    pub(crate) run: BroadcastRun,
}

/// Write `u` to the mesh through the hub on `port`, within [`BROADCAST_WITHIN_SECONDS`];
/// `restarted` says the run restarted the hub, so its mesh may not run yet.
pub(crate) fn broadcast(
    host: &Host<'_>,
    port: u16,
    mut u: FleetUpdate,
    restarted: bool,
) -> Broadcast {
    let now = (host.now)();
    let mut c = Cast {
        host,
        base: hub_base(port),
        deadline: now + BROADCAST_WITHIN_SECONDS,
        steps: Vec::new(),
    };
    let written = c.cast(&mut u, restarted, now);
    let ok = written.is_ok();
    Broadcast {
        steps: c.steps,
        run: BroadcastRun {
            at: now,
            ok,
            detail: match written {
                Ok(t) | Err(t) => t,
            },
        },
    }
}

/// The `fleet_updates` check: every node's last update. A warning at most: another node's
/// update never fails this machine's status.
fn fleet_updates(updates: &[FleetUpdate], now: u64) -> HubCheck {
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
    for u in updates {
        let age = now.saturating_sub(u.at);
        let result = if u.result.is_empty() {
            "unknown"
        } else {
            u.result.as_str()
        };
        lines.push(format!(
            "{} {result} serving {} installed {} ({age}s ago)",
            u.label(),
            u.served,
            u.installed
        ));
        if BAD.contains(&result) || age > LEASE_SECONDS {
            look.push(u.label());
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

/// The `broadcast` check: whether this node's own record is on the mesh and fresh, matched
/// by node id, and whether the last broadcast the state file remembers failed. A hub that
/// never broadcasts is invisible to every other one, so this warns; it never fails.
fn own(updates: &[FleetUpdate], node: &str, now: u64, last: Option<&BroadcastRun>) -> HubCheck {
    let failed = last
        .filter(|b| !b.ok)
        .map(|b| {
            format!(
                "; the last broadcast, {}s ago, failed: {}",
                now.saturating_sub(b.at),
                b.detail
            )
        })
        .unwrap_or_default();
    let remedy = Some("majordomus mesh hub update --apply".to_string());
    match updates.iter().find(|u| !node.is_empty() && u.node == node) {
        Some(u) if now.saturating_sub(u.at) <= LEASE_SECONDS && failed.is_empty() => check(
            "broadcast",
            Level::Pass,
            format!(
                "this node's record {} at revision {}, {}s old",
                u.key,
                u.revision,
                now.saturating_sub(u.at)
            ),
            None,
        ),
        Some(u) => check(
            "broadcast",
            Level::Warn,
            format!(
                "this node's record {} is {}s old{failed}",
                u.key,
                now.saturating_sub(u.at)
            ),
            remedy,
        ),
        None => check(
            "broadcast",
            Level::Warn,
            format!(
                "no update record of this node ({}) is on the mesh{failed}",
                node.chars().take(8).collect::<String>()
            ),
            remedy,
        ),
    }
}

/// The checks of `mesh hub status` read from the hub's records: `fleet_updates`, and
/// `broadcast` for this node. `last` is the broadcast the state file remembers.
pub(crate) fn fleet_checks(
    host: &Host<'_>,
    port: u16,
    now: u64,
    last: Option<&BroadcastRun>,
) -> Vec<HubCheck> {
    let base = hub_base(port);
    let get =
        |path: &str| (host.get)(&base, path).and_then(|b| serde_json::from_str::<Value>(&b).ok());
    let Some(records) = get(RECORDS).filter(|v| v["active"] == true) else {
        return vec![check(
            "fleet_updates",
            Level::Warn,
            "the hub's mesh answers no records: it runs no mesh, or a release without mesh.records"
                .into(),
            None,
        )];
    };
    let node = get(COOPERATION)
        .map(|v| node_of(v["runtime"].as_str().unwrap_or("")))
        .unwrap_or_default();
    let updates = fleet(&records, now);
    vec![
        fleet_updates(&updates, now),
        own(&updates, &node, now, last),
    ]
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
/// unit names, loaded and enabled, the hub running and answering on its port, and whether
/// that checkout and executable are still there.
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
            (FileState::Current, true) if u.role == UnitRole::Hub && !u.active => {
                problems.push(format!("{} is loaded but not running", u.name))
            }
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
    if !spec.executable.is_file() {
        problems.push(format!(
            "the hub unit runs {}, which is not there",
            spec.executable.display()
        ));
    }
    if !spec.repo.is_dir() {
        problems.push(format!(
            "the hub unit serves {}, which is not there",
            spec.repo.display()
        ));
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
