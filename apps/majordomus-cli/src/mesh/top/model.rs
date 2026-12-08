//! The model of `mesh top`: one collection of every source turned into what the panels show
//! (machines, sessions, host counters, findings, trends and the change log), derived once a
//! frame. It is the output of the capability `mesh.overview`, so the terminal page and the
//! `/ui` screen (I4997) draw one model.
//!
//! A source that did not answer is `None` in the [`Collection`] and a finding here; a source
//! that answered with another shape than the one expected answers nothing, and a field a
//! source leaves out is a default. Nothing in a collection can make the derivation fail.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::store::{self, Facts, Store};

/// Below this many GiB free a machine may not run a builder (the cooperation model's floor).
pub const DISK_FLOOR_G: f64 = 35.0;
/// Below this many GiB free the disk is critical.
pub const DISK_CRIT_G: f64 = 10.0;
/// Load per core above which a machine is degraded.
pub const LOAD_WARN: f64 = 1.2;
/// Load per core above which a machine is critical.
pub const LOAD_CRIT: f64 = 2.5;
/// Memory used, in percent, from which a machine is degraded.
pub const MEM_WARN: f64 = 90.0;
/// A session holding claims with no progress this long is stalled, in milliseconds.
pub const STALL_MS: f64 = 30.0 * 60.0 * 1000.0;
/// A task session opened longer ago than this, in seconds, that reports no progress is idle.
pub const IDLE_S: u64 = 24 * 3600;
/// A trunk that has not moved for this long, in seconds, is a warning.
pub const TRUNK_STILL_S: u64 = 3 * 3600;

/// The answers of one collection, each `None` when its source did not answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(rename = "MeshTopCollection")]
pub struct Collection {
    /// When it was collected, in Unix seconds; a replay without it is drawn as of now.
    pub at: Option<u64>,
    /// How long the collection took, in seconds.
    pub elapsed: f64,
    /// This machine's host name, short and lower case.
    pub hostname: String,
    /// The trunk's name (`main`, `master`, ...), derived at collection: `MESHMON_TRUNK`, else
    /// the remote's `origin/HEAD`, else GitHub's default branch. Empty in a recording made
    /// before it was recorded, which [`Collection::trunk`] reads as `master`.
    pub trunk: String,
    /// `majordomus mesh peers --format json`.
    pub peers: Option<Value>,
    /// `majordomus mesh nodes --format json`.
    pub nodes: Option<Value>,
    /// `majordomus mesh status --format json`.
    pub status: Option<Value>,
    /// `majordomus mesh state --format json`.
    pub state: Option<Value>,
    /// `majordomus monitor --since 60m --format json`.
    pub monitor: Option<Value>,
    /// The open pull requests, from `gh pr list`.
    pub prs: Option<Value>,
    /// The newest workflow runs, from `gh run list`.
    pub runs: Option<Value>,
    /// The queued workflow runs.
    pub queued: Option<Value>,
    /// The repository's self-hosted runners, from `gh api .../actions/runners`: each one's
    /// name, status, whether it is busy and its labels.
    pub runners: Option<Value>,
    /// The MCP servers running on this machine, `pid executable` each, from `ps`.
    pub mcp: Option<Vec<String>>,
    /// The recorded decisions, newest first, from `majordomus decision list`.
    pub decisions: Option<Vec<String>>,
    /// `majordomus blackboard --format json`.
    pub blackboard: Option<Value>,
    /// The commit times of the trunk's first-parent history over the last seven days.
    pub merges: Vec<u64>,
    /// The coordinator's own acts, oldest first, one `HH:MM text` line each.
    pub coordination: Vec<String>,
    /// The tailnet: address to machine name and whether it is online.
    pub tailnet: BTreeMap<String, TailnetNode>,
    /// This machine's counters.
    pub local: Option<HostStats>,
    /// The trunk and the last release.
    pub git: Option<GitFacts>,
    /// Each probed machine's counters, or why there are none, by tailnet name.
    pub probes: BTreeMap<String, Probe>,
}

impl Collection {
    /// The trunk's name, `master` when the collection did not record one.
    pub fn trunk(&self) -> &str {
        if self.trunk.is_empty() {
            "master"
        } else {
            &self.trunk
        }
    }
}

/// One machine of the tailnet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopTailnetNode")]
pub struct TailnetNode {
    /// Its name on the tailnet.
    pub name: String,
    /// Whether the tailnet sees it online.
    pub online: bool,
}

/// A machine's load, memory, disk and uptime.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(rename = "MeshTopHostStats")]
pub struct HostStats {
    /// The one-minute load average.
    pub load: Option<f64>,
    /// Its cores.
    pub ncpu: Option<u64>,
    /// Memory used, in percent.
    pub mem_used_pct: Option<f64>,
    /// Free disk, in GiB.
    pub disk_free_g: Option<f64>,
    /// Seconds since it booted.
    pub up_s: Option<f64>,
    /// Where the numbers came from: `local`, `ssh` or `mesh` (a session's phase).
    pub via: String,
}

/// What probing one machine answered: its counters, or why there are none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(rename = "MeshTopProbe")]
pub struct Probe {
    /// The counters, when the probe answered.
    pub stats: Option<HostStats>,
    /// Why there are none: `host key unknown`, `key refused`, `timeout`, `unreachable`,
    /// `unreadable answer`.
    pub err: Option<String>,
}

/// The trunk and the last release.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(rename = "MeshTopGitFacts")]
pub struct GitFacts {
    /// The trunk's head, abbreviated.
    pub sha: String,
    /// When it was committed, in Unix seconds.
    pub at: u64,
    /// Its subject.
    pub subject: String,
    /// The last release's tag.
    pub tag: String,
    /// Commits on the trunk since that tag.
    pub since_tag: Option<u64>,
    /// The worktrees of the repository.
    pub worktrees: u64,
    /// `github`, or `git` when GitHub did not answer and the local `origin/<trunk>` did.
    pub via: String,
}

/// How serious a finding is.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "MeshTopSeverity")]
pub enum Severity {
    /// Worth knowing.
    #[default]
    Info,
    /// Degrades the mesh.
    Warning,
    /// Needs somebody now.
    Critical,
}

impl Severity {
    /// The finding's mark on a page.
    pub fn mark(self) -> &'static str {
        match self {
            Severity::Critical => "■ CRIT",
            Severity::Warning => "▲ WARN",
            Severity::Info => "· info",
        }
    }

    /// The verdict a page whose worst finding is this one shows.
    pub fn verdict(self) -> &'static str {
        match self {
            Severity::Critical => "■ CRITICAL",
            Severity::Warning => "▲ DEGRADED",
            Severity::Info => "● HEALTHY",
        }
    }
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopAlert")]
pub struct Alert {
    /// How serious it is.
    pub severity: Severity,
    /// What it says, its area first.
    pub text: String,
}

/// One machine of the mesh.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopMachine")]
pub struct Machine {
    /// Its node id.
    pub node: String,
    /// Its name as shown.
    pub host: String,
    /// Whether it is this machine.
    pub local: bool,
    /// Its runtimes in the journal.
    pub rt_total: u64,
    /// Those that are live (or this one).
    pub rt_live: u64,
    /// The round trip of each live link, in milliseconds.
    pub rtt: Vec<f64>,
    /// The versions its live runtimes run, the most common first, with their counts.
    pub versions: Vec<(String, u64)>,
    /// Its active sessions.
    pub sessions: u64,
    /// The claims its runtimes hold.
    pub claims: u64,
}

impl crate::order::Ordered for Machine {
    /// This machine first, then the busiest, then by name.
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        let rank = if self.local {
            i64::MIN
        } else {
            -i64::try_from(self.sessions).unwrap_or(i64::MAX)
        };
        crate::order::OrderKey::plain(&self.host, &self.node).ranked(rank)
    }
}

/// One active session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopSession")]
pub struct Session {
    /// The machine it runs on, as shown.
    pub host: String,
    /// Its client (`claude-code`, `codex`, `cli`).
    pub client: String,
    /// Its session id.
    pub id: String,
    /// What it says it does.
    pub intent: String,
    /// Its phase.
    pub phase: String,
    /// Its branch.
    pub branch: String,
    /// Milliseconds since its last progress.
    pub progress_ms: Option<f64>,
    /// When a task session (`task-t-YYYYMMDDhhmmss`) was opened, in Unix seconds.
    pub started: Option<u64>,
    /// Its age: since its last progress, or since it was opened when it reports none.
    pub age_ms: Option<f64>,
    /// The claims it holds.
    pub claims: u64,
    /// What it waits on, when it waits on a person.
    pub blocked: Option<String>,
    /// A task session opened over a day ago that reports no progress.
    pub idle: bool,
    /// It holds claims and has not moved for [`STALL_MS`].
    pub stalled: bool,
}

/// One minute's sample of the counts the trends draw.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(rename = "MeshTopSample")]
pub struct Sample {
    /// When, in Unix seconds.
    pub t: u64,
    /// Active sessions.
    pub sessions: Option<u64>,
    /// Live runtimes.
    pub rt_live: Option<u64>,
    /// Claims held.
    pub claims: Option<u64>,
    /// Mesh envelopes accepted since the server started.
    pub accepted: Option<u64>,
    /// Open pull requests.
    pub prs: Option<u64>,
    /// Workflow runs not finished.
    pub runs_active: Option<u64>,
    /// Each machine's load.
    pub load: BTreeMap<String, Option<f64>>,
    /// Each machine's slowest link, in milliseconds.
    pub rtt: BTreeMap<String, Option<f64>>,
}

/// The newest finished run of one workflow on the trunk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopTrunkRun")]
pub struct TrunkRun {
    /// The workflow.
    pub name: String,
    /// How it ended.
    pub conclusion: String,
    /// Its run id.
    pub id: u64,
    /// When it started, in Unix seconds.
    pub at: Option<u64>,
}

/// Everything the page shows, derived once a frame from one collection.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTopOverview")]
pub struct Overview {
    /// When the collection was made, in Unix seconds.
    pub at: u64,
    /// The worst finding's verdict.
    pub health: Severity,
    /// Every finding, the most serious first.
    pub alerts: Vec<Alert>,
    /// Every machine, this one first.
    pub machines: Vec<Machine>,
    /// Every active session.
    pub sessions: Vec<Session>,
    /// Each node's machine name.
    pub names: BTreeMap<String, String>,
    /// Long machine names shown short (`MESHMON_ALIASES`).
    pub aliases: BTreeMap<String, String>,
    /// This machine's node.
    pub local_node: Option<String>,
    /// Each node's counters.
    pub host_stats: BTreeMap<String, HostStats>,
    /// Each node whose probe failed, and why.
    pub probe_errors: BTreeMap<String, String>,
    /// Each node's present runtimes.
    pub present: BTreeMap<String, Vec<String>>,
    /// The versions each node's present runtimes run.
    pub node_versions: BTreeMap<String, Vec<(String, u64)>>,
    /// The newest finished run of each workflow on the trunk.
    pub trunk_runs: Vec<TrunkRun>,
    /// The samples of the last minutes, this one last.
    pub history: Vec<Sample>,
    /// Envelopes accepted a minute, for each sample.
    pub rates: Vec<Option<f64>>,
    /// The change log, oldest first, one dated line each.
    pub changes: Vec<String>,
    /// Changes a minute over the last two hours, the newest last.
    pub change_rate: Vec<u64>,
    /// Changes in the last ten minutes.
    pub changes_10m: u64,
    /// What was collected.
    pub sources: Collection,
}

/// A source's answer as an object, or an empty one when it answered nothing or another shape.
pub fn obj(v: &Option<Value>) -> &serde_json::Map<String, Value> {
    static EMPTY: std::sync::OnceLock<serde_json::Map<String, Value>> = std::sync::OnceLock::new();
    match v {
        Some(Value::Object(m)) => m,
        _ => EMPTY.get_or_init(serde_json::Map::new),
    }
}

/// A source's answer as a list, or an empty one when it answered nothing or another shape.
pub fn list(v: &Option<Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// The list under `key`, or none.
pub fn items<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The string under `key`, or empty.
pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The count under `key`, or none.
pub fn count(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(Value::as_u64)
}

/// Values counted, the most common first and ties in the order first seen.
pub fn most_common<I: IntoIterator<Item = String>>(it: I) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    for k in it {
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some((_, n)) => *n += 1,
            None => out.push((k, 1)),
        }
    }
    // the most common first, ties in the order first seen, without a comparator of its own
    let top = out.iter().map(|(_, n)| *n).max().unwrap_or(0);
    (1..=top)
        .rev()
        .flat_map(|c| out.iter().filter(move |(_, n)| *n == c).cloned())
        .collect()
}

/// The numbers of a version, for comparing (`v1.4.0` → `[1, 4, 0]`).
pub fn vtuple(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .take(3)
        .filter_map(|x| x.parse().ok())
        .collect()
}

/// The start of a task session (`task-t-YYYYMMDDhhmmss…`), in Unix seconds.
pub fn task_started(id: &str) -> Option<u64> {
    let at = id.find("t-")?;
    let digits: String = id[at + 2..].chars().take(14).collect();
    if digits.len() != 14 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let iso = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    );
    crate::peers::parse_rfc3339(&iso)
}

/// `YYYY-MM-DD HH:MM` of a Unix time, in UTC.
pub fn minute(t: u64) -> String {
    let iso = crate::peers::rfc3339(std::time::UNIX_EPOCH + std::time::Duration::from_secs(t));
    format!("{} {}", &iso[0..10], &iso[11..16])
}

/// What the model is derived with besides the collection.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Long machine names shown short.
    pub aliases: BTreeMap<String, String>,
    /// The machines named for probing by `MESHMON_SSH`.
    pub ssh_hosts: Vec<String>,
    /// Whether this frame's sample and changes are recorded in the store.
    pub record: bool,
}

impl Overview {
    /// The model of one collection, its history and change log read from `store` and, when
    /// `opts.record` holds, this minute written to it.
    pub fn derive(c: Collection, opts: &Options, store: &Store) -> Overview {
        let at = c.at.unwrap_or_else(store::now);
        let mut m = Overview {
            at,
            aliases: opts.aliases.clone(),
            ..Overview::default()
        };
        m.names(&c);
        m.machines_and_sessions(&c);
        m.host_stats(&c, opts);
        m.history(&c, opts.record, store);
        m.changes(&c, opts.record, store);
        m.sources = c;
        m.alerts();
        m
    }

    /// A node's machine name as shown: its alias, its name, or the start of its id.
    pub fn hn(&self, node: &str) -> String {
        let name = self
            .names
            .get(node)
            .cloned()
            .unwrap_or_else(|| node.chars().take(8).collect());
        self.aliases.get(&name).cloned().unwrap_or(name)
    }

    fn names(&mut self, c: &Collection) {
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        let nodes = obj(&c.nodes).get("nodes").and_then(Value::as_array);
        for n in nodes.into_iter().flatten() {
            let id = text(n, "node_id");
            if id.is_empty() {
                continue;
            }
            let mut ips: Vec<&str> = items(n, "endpoints")
                .iter()
                .filter_map(Value::as_str)
                .map(host_of)
                .collect();
            ips.extend(
                items(n, "sources")
                    .iter()
                    .filter(|s| text(s, "source") == "udp_multicast")
                    .map(|s| host_of(text(s, "path"))),
            );
            for ip in ips {
                if let Some(t) = c.tailnet.get(ip) {
                    if !ip.starts_with("127.") {
                        names
                            .entry(id.to_string())
                            .or_insert_with(|| t.name.clone());
                    }
                }
            }
        }
        let machines = obj(&c.peers).get("machines").and_then(Value::as_array);
        self.local_node = machines
            .into_iter()
            .flatten()
            .find(|m| m.get("local") == Some(&Value::Bool(true)))
            .map(|m| text(m, "node").to_string());
        if let Some(local) = &self.local_node {
            if !c.hostname.is_empty() {
                names
                    .entry(local.clone())
                    .or_insert_with(|| c.hostname.clone());
            }
        }
        // without the tailnet, the names the mesh itself carries
        for m in machines.into_iter().flatten() {
            if !text(m, "name").is_empty() {
                names
                    .entry(text(m, "node").to_string())
                    .or_insert_with(|| text(m, "name").to_string());
            }
        }
        for n in nodes.into_iter().flatten() {
            if !text(n, "display_name").is_empty() {
                names
                    .entry(text(n, "node_id").to_string())
                    .or_insert_with(|| text(n, "display_name").to_string());
            }
        }
        self.names = names;
    }

    fn machines_and_sessions(&mut self, c: &Collection) {
        let state = summary(c);
        let mut claims_by_node: BTreeMap<String, u64> = BTreeMap::new();
        for r in items(state, "runtimes") {
            let node = text(r, "runtime")
                .split('-')
                .next()
                .unwrap_or("")
                .to_string();
            let held = r.get("claims").and_then(|x| count(x, "held")).unwrap_or(0);
            *claims_by_node.entry(node).or_default() += held;
        }
        let machines = obj(&c.peers).get("machines").and_then(Value::as_array);
        let at = c.at.unwrap_or_else(store::now);
        for m in machines.into_iter().flatten() {
            let node = text(m, "node").to_string();
            if node.is_empty() {
                continue; // a machine with no node is nobody's: it cannot be named or counted
            }
            let host = self.hn(&node);
            let rts = items(m, "runtimes");
            let live: Vec<&Value> = rts
                .iter()
                .filter(|r| matches!(text(r, "liveness"), "live" | "own"))
                .collect();
            let mut rtt = Vec::new();
            let mut vers = Vec::new();
            for r in &live {
                let link = r.get("link").unwrap_or(&Value::Null);
                if let Some(ms) = link.get("rtt_ms").and_then(Value::as_f64) {
                    rtt.push(ms);
                }
                if !text(link, "version").is_empty() {
                    vers.push(text(link, "version").to_string());
                }
            }
            for r in rts {
                for s in items(r, "sessions") {
                    if text(s, "state") != "active" {
                        continue;
                    }
                    self.sessions.push(session(s, &host, at));
                }
            }
            let sessions = self.sessions.iter().filter(|s| s.host == host).count() as u64;
            self.machines.push(Machine {
                claims: claims_by_node.get(&node).copied().unwrap_or(0),
                node,
                host,
                local: m.get("local") == Some(&Value::Bool(true)),
                rt_total: rts.len() as u64,
                rt_live: live.len() as u64,
                rtt,
                versions: most_common(vers),
                sessions,
            });
        }
        let nodes = obj(&c.nodes).get("nodes").and_then(Value::as_array);
        let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in nodes.into_iter().flatten() {
            if text(n, "presence") == "present" {
                let id = text(n, "node_id").to_string();
                self.present
                    .entry(id.clone())
                    .or_default()
                    .push(text(n, "runtime").to_string());
                let v = n.get("version").and_then(Value::as_str).unwrap_or("?");
                versions.entry(id).or_default().push(v.to_string());
            }
        }
        self.node_versions = versions
            .into_iter()
            .map(|(k, v)| (k, most_common(v)))
            .collect();
        let known: Vec<String> = self.machines.iter().map(|m| m.node.clone()).collect();
        for nid in self.present.keys() {
            if !known.contains(nid) {
                self.machines.push(Machine {
                    node: nid.clone(),
                    host: self.hn(nid),
                    claims: claims_by_node.get(nid).copied().unwrap_or(0),
                    ..Machine::default()
                });
            }
        }
        crate::order::canonical(&mut self.machines);
    }

    fn host_stats(&mut self, c: &Collection, opts: &Options) {
        let mut st = BTreeMap::new();
        if let (Some(local), Some(stats)) = (&self.local_node, &c.local) {
            st.insert(
                local.clone(),
                HostStats {
                    via: "local".into(),
                    ..stats.clone()
                },
            );
        }
        let mut probed: Vec<&String> = opts.ssh_hosts.iter().collect();
        probed.extend(c.probes.keys().filter(|h| !opts.ssh_hosts.contains(h)));
        for h in probed {
            let Some(nid) = self
                .names
                .iter()
                .find(|(_, v)| *v == h)
                .map(|(k, _)| k.clone())
            else {
                continue;
            };
            match c.probes.get(h) {
                Some(Probe { err: Some(why), .. }) => {
                    self.probe_errors.insert(nid, why.clone());
                }
                Some(Probe { stats: Some(s), .. }) => {
                    st.insert(
                        nid,
                        HostStats {
                            via: "ssh".into(),
                            ..s.clone()
                        },
                    );
                }
                _ => {}
            }
        }
        // a host-* session may publish its machine's counters in its phase
        for s in &self.sessions {
            let Some((load, used, total, free)) = phase_stats(&s.phase) else {
                continue;
            };
            let Some(nid) = self.names.keys().find(|k| self.hn(k) == s.host).cloned() else {
                continue;
            };
            st.entry(nid).or_insert(HostStats {
                load: Some(load),
                ncpu: None,
                mem_used_pct: Some((100.0 * used / total.max(1.0)).round()),
                disk_free_g: Some(free),
                up_s: None,
                via: "mesh".into(),
            });
        }
        self.host_stats = st;
    }

    fn history(&mut self, c: &Collection, record: bool, store: &Store) {
        let state = summary(c);
        let tallies = obj(&c.status)
            .get("tallies")
            .cloned()
            .unwrap_or(Value::Null);
        let snap = Sample {
            t: self.at,
            sessions: Some(self.sessions.len() as u64),
            rt_live: Some(self.machines.iter().map(|m| m.rt_live).sum()),
            claims: state.get("claims").and_then(|x| count(x, "held")),
            accepted: count(&tallies, "accepted"),
            // a source that did not answer is a gap in its trend, not a zero
            prs: c.prs.is_some().then(|| list(&c.prs).len() as u64),
            runs_active: c.runs.is_some().then(|| {
                list(&c.runs)
                    .iter()
                    .filter(|r| text(r, "status") != "completed")
                    .count() as u64
            }),
            load: self
                .host_stats
                .iter()
                .map(|(k, v)| (self.hn(k), v.load))
                .collect(),
            rtt: self
                .machines
                .iter()
                .map(|m| (m.host.clone(), m.rtt.iter().copied().reduce(f64::max)))
                .collect(),
        };
        let mut hist = store.history();
        let prev_t = hist.last().map(|p| p.t);
        let too_close = prev_t.is_some_and(|t| snap.t.saturating_sub(t) < 50);
        // another writer (the watcher or a chat tick) sampled this minute; and a collection
        // whose host names are unresolved never stores node ids as host names
        let named = c.peers.is_some() && self.names.len() + 1 >= self.machines.len();
        let record = record && !too_close && named;
        hist.push(snap);
        if record {
            store.write_history(&hist);
        }
        let mut rates = vec![None; hist.len()];
        for i in 1..hist.len() {
            let (a, b) = (&hist[i - 1], &hist[i]);
            if let (Some(x), Some(y)) = (a.accepted, b.accepted) {
                let r = (y as f64 - x as f64) / (b.t.saturating_sub(a.t).max(1)) as f64 * 60.0;
                rates[i] = (r >= 0.0).then_some(r); // a counter a restart set back is no rate
            }
        }
        if !record && too_close && hist.len() >= 2 {
            // too close to the last sample to rate: the last rate stands
            let n = hist.len();
            rates[n - 1] = rates[n - 2];
        }
        self.history = hist;
        self.rates = rates;
    }

    /// What the change log compares from one minute to the next.
    fn facts(&self, c: &Collection) -> Facts {
        // the local origin/<trunk> is only as fresh as the last fetch: it stands in for GitHub
        // on the page and is never compared with what GitHub said a minute ago
        let g = c.git.clone().filter(|g| g.via != "git").unwrap_or_default();
        Facts {
            prs: list(&c.prs)
                .iter()
                .filter_map(|p| Some((count(p, "number")?.to_string(), text(p, "title").into())))
                .collect(),
            runs: list(&c.runs)
                .iter()
                .filter(|r| text(r, "status") == "completed")
                .filter_map(|r| {
                    Some((
                        count(r, "databaseId")?.to_string(),
                        [
                            text(r, "name").to_string(),
                            text(r, "headBranch").to_string(),
                            text(r, "conclusion").to_string(),
                        ],
                    ))
                })
                .collect(),
            sessions: self
                .sessions
                .iter()
                .filter(|s| !s.idle)
                .map(|s| {
                    let intent: String = s.intent.chars().take(60).collect();
                    (
                        format!("{}/{}", s.host, s.id),
                        format!("{} {intent}", s.client),
                    )
                })
                .collect(),
            hosts: {
                let mut h: Vec<String> = self
                    .machines
                    .iter()
                    .filter(|m| m.rt_live > 0)
                    .map(|m| m.host.clone())
                    .collect();
                crate::order::canonical_strings(&mut h);
                h
            },
            master: (!g.sha.is_empty()).then(|| (g.sha.clone(), g.subject.clone())),
            tag: (!g.tag.is_empty()).then(|| g.tag.clone()),
            trunk: c.trunk().to_string(),
            named_by: [c.nodes.is_some(), !c.tailnet.is_empty()],
        }
    }

    fn changes(&mut self, c: &Collection, record: bool, store: &Store) {
        let mut now = self.facts(c);
        if record && c.peers.is_some() && c.prs.is_some() {
            if let Some(old) = store.last() {
                let (old, kept) = now.since(old, c.runs.is_some());
                store.append_changes(&store::diff(&old, &kept, &minute(self.at)));
                now = kept;
            }
            store.write_last(&now);
        }
        self.changes = store
            .changes()
            .into_iter()
            .filter(|c| store::dated(c))
            .collect();
        let mut per_minute: BTreeMap<&str, u64> = BTreeMap::new();
        for line in &self.changes {
            *per_minute.entry(&line[..16]).or_default() += 1;
        }
        self.change_rate = (0..120u64)
            .rev()
            .map(|i| {
                let stamp = minute(self.at.saturating_sub(60 * i));
                per_minute.get(stamp.as_str()).copied().unwrap_or(0)
            })
            .collect();
        self.changes_10m = self.change_rate[110..].iter().sum();
    }

    /// The envelopes accepted a minute at the newest sample.
    pub fn rate(&self) -> Option<f64> {
        self.rates.last().copied().flatten()
    }

    /// The journal's summary (`mesh state`'s `summary`).
    pub fn state(&self) -> &Value {
        summary(&self.sources)
    }

    fn alerts(&mut self) {
        let mut al: Vec<Alert> = Vec::new();
        let mut add = |severity, text: String| al.push(Alert { severity, text });
        for (nid, st) in &self.host_stats {
            let host = self.hn(nid);
            if let Some(free) = st.disk_free_g.filter(|f| *f < DISK_FLOOR_G) {
                let sev = if free < DISK_CRIT_G {
                    Severity::Critical
                } else {
                    Severity::Warning
                };
                add(
                    sev,
                    format!("disk   {host}: {free:.0} GiB free (builders need {DISK_FLOOR_G:.0})"),
                );
            }
            if let (Some(load), Some(ncpu)) = (st.load, st.ncpu) {
                if load > ncpu as f64 * LOAD_WARN {
                    let sev = if load > ncpu as f64 * LOAD_CRIT {
                        Severity::Critical
                    } else {
                        Severity::Warning
                    };
                    add(sev, format!("load   {host}: {load:.1} on {ncpu} cores"));
                }
            }
            if let Some(mem) = st.mem_used_pct.filter(|m| *m >= MEM_WARN) {
                add(Severity::Warning, format!("memory {host}: {mem:.0}% used"));
            }
        }
        // each workflow's newest finished run on the trunk (GitHub lists the newest first)
        let trunk = self.sources.trunk().to_string();
        let mut trunk_runs: Vec<TrunkRun> = Vec::new();
        for r in list(&self.sources.runs) {
            if text(r, "headBranch") == trunk && text(r, "status") == "completed" {
                let name = text(r, "name").to_string();
                if !trunk_runs.iter().any(|m| m.name == name) {
                    trunk_runs.push(TrunkRun {
                        name,
                        conclusion: text(r, "conclusion").to_string(),
                        id: count(r, "databaseId").unwrap_or(0),
                        at: crate::peers::parse_rfc3339(text(r, "createdAt")),
                    });
                }
            }
        }
        let fails: BTreeMap<&str, &TrunkRun> = trunk_runs
            .iter()
            .filter(|r| r.conclusion == "failure")
            .map(|r| (r.name.as_str(), r))
            .collect();
        if !fails.is_empty() {
            let at = self.at;
            let named: Vec<String> = fails
                .values()
                .map(|r| match r.at {
                    // how old the failure is, and the run to open
                    Some(t) => format!(
                        "{} (run {}, {} ago)",
                        r.name,
                        r.id,
                        super::draw::ago(at.saturating_sub(t) as f64 * 1000.0)
                    ),
                    None => format!("{} (run {})", r.name, r.id),
                })
                .collect();
            add(
                Severity::Critical,
                format!("ci     {trunk} failed: {}", named.join(", ")),
            );
        }
        let state = summary(&self.sources).clone();
        let claims = state.get("claims").cloned().unwrap_or(Value::Null);
        if let Some(n) = count(&claims, "conflicted").filter(|n| *n > 0) {
            add(Severity::Critical, format!("claims {n} conflicted"));
        }
        // an absent runtime is reported once per machine, with its count
        let mut superseded = 0;
        let mut absent: Vec<(String, Vec<&Value>)> = Vec::new();
        let nodes = obj(&self.sources.nodes)
            .get("nodes")
            .and_then(Value::as_array);
        for n in nodes.into_iter().flatten() {
            if text(n, "presence") == "present" {
                continue;
            }
            let id = text(n, "node_id").to_string();
            if self.present.contains_key(&id) {
                superseded += 1; // the node restarted: its new runtime is here
                continue;
            }
            match absent.iter_mut().find(|(k, _)| *k == id) {
                Some((_, v)) => v.push(n),
                None => absent.push((id, vec![n])),
            }
        }
        for (id, rts) in &absent {
            let newest = rts
                .iter()
                .max_by_key(|n| text(n, "last_seen"))
                .copied()
                .unwrap_or(&Value::Null);
            let seen = text(newest, "last_seen");
            let since = seen.get(11..16).unwrap_or("?");
            add(
                Severity::Warning,
                format!(
                    "absent {}: {} runtime{}, newest v{} since {since}Z",
                    self.hn(id),
                    rts.len(),
                    if rts.len() == 1 { "" } else { "s" },
                    newest.get("version").and_then(Value::as_str).unwrap_or("?"),
                ),
            );
        }
        let probe_errors: BTreeMap<String, String> = self
            .probe_errors
            .iter()
            .map(|(k, v)| (self.hn(k), v.clone()))
            .collect();
        for (host, why) in probe_errors {
            add(
                Severity::Warning,
                format!("probe  {host}: no load, memory or disk ({why})"),
            );
        }
        let idle: Vec<&Session> = self.sessions.iter().filter(|s| s.idle).collect();
        if !idle.is_empty() {
            let by_host = most_common(idle.iter().map(|s| s.host.clone()));
            add(
                Severity::Info,
                format!(
                    "idle   {} task sessions opened over a day ago report no progress: {}",
                    idle.len(),
                    by_host
                        .iter()
                        .map(|(h, n)| format!("{h} {n}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
        if let Some(bb) = &self.sources.blackboard {
            if bb.get("complete") == Some(&Value::Bool(false)) {
                add(
                    Severity::Warning,
                    "board  the blackboard could not read every source".into(),
                );
            }
        }
        for s in &self.sessions {
            if let Some(why) = &s.blocked {
                add(
                    Severity::Warning,
                    format!("blocked {}/{}: {why}", s.host, s.id),
                );
            }
        }
        let stalled: Vec<&Session> = self.sessions.iter().filter(|s| s.stalled).collect();
        if !stalled.is_empty() {
            add(
                Severity::Warning,
                format!(
                    "stalled {} sessions hold {} claims, no progress for {} min: {}",
                    stalled.len(),
                    stalled.iter().map(|s| s.claims).sum::<u64>(),
                    (STALL_MS / 60_000.0) as u64,
                    stalled
                        .iter()
                        .take(4)
                        .map(|s| format!("{}/{}", s.host, s.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
        let src = &self.sources;
        for (k, v) in [
            ("peers", &src.peers),
            ("nodes", &src.nodes),
            ("status", &src.status),
            ("state", &src.state),
            ("monitor", &src.monitor),
            ("prs", &src.prs),
            ("runs", &src.runs),
        ] {
            if v.is_none() {
                add(Severity::Warning, format!("source {k} did not answer"));
            }
        }
        // the self-hosted runners: one that is not online is degraded, and a queue that no
        // runner is online to take is critical; a repository with none says nothing
        let runners = list(&src.runners);
        let online = runners
            .iter()
            .filter(|r| text(r, "status") == "online")
            .count();
        let queued = list(&src.queued).len();
        if !runners.is_empty() && online == 0 && queued > 0 {
            add(
                Severity::Critical,
                format!("ci     no runner online, {queued} runs queued"),
            );
        }
        for r in runners.iter().filter(|r| text(r, "status") != "online") {
            let status = text(r, "status");
            let status = if status.is_empty() { "unknown" } else { status };
            add(
                Severity::Warning,
                format!("runner {} {status}", text(r, "name")),
            );
        }
        if let Some(g) = &src.git {
            let still = self.at.saturating_sub(g.at);
            if g.at > 0 && still > TRUNK_STILL_S {
                add(
                    Severity::Warning,
                    format!(
                        "{trunk} has not moved for {} (head {}: {})",
                        super::draw::ago(still as f64 * 1000.0),
                        g.sha,
                        g.subject
                    ),
                );
            }
        }
        let stale: u64 = self.machines.iter().map(|m| m.rt_total - m.rt_live).sum();
        if stale > 0 {
            add(
                Severity::Info,
                format!("stale  {stale} expired runtimes still in the journal"),
            );
        }
        if superseded > 0 {
            add(
                Severity::Info,
                format!("stale  {superseded} superseded runtimes of present nodes"),
            );
        }
        let current = vtuple(src.git.as_ref().map_or("", |g| g.tag.as_str()));
        if !current.is_empty() {
            let mut old: Vec<&String> = self
                .node_versions
                .values()
                .flatten()
                .map(|(v, _)| v)
                .filter(|v| vtuple(v) < current)
                .collect();
            crate::order::canonical_strings(&mut old);
            old.dedup();
            if !old.is_empty() {
                add(
                    Severity::Info,
                    format!(
                        "old    present runtimes on {}",
                        old.iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
        }
        if let Some(n) = count(&claims, "suspended").filter(|n| *n > 0) {
            add(Severity::Info, format!("claims {n} suspended"));
        }
        // the most serious first, each severity in the order its rules ran
        let al: Vec<Alert> = [Severity::Critical, Severity::Warning, Severity::Info]
            .iter()
            .flat_map(|s| al.iter().filter(move |a| a.severity == *s).cloned())
            .collect();
        self.health = al.first().map_or(Severity::Info, |a| a.severity);
        self.trunk_runs = trunk_runs;
        self.alerts = al;
    }
}

/// The journal's summary of a collection.
fn summary(c: &Collection) -> &Value {
    static NULL: Value = Value::Null;
    obj(&c.state).get("summary").unwrap_or(&NULL)
}

/// The address of `ip:port`.
fn host_of(endpoint: &str) -> &str {
    endpoint.rsplit_once(':').map_or(endpoint, |(h, _)| h)
}

/// One active session of the peers' answer.
fn session(s: &Value, host: &str, at: u64) -> Session {
    let info = s.get("info").unwrap_or(&Value::Null);
    let or = |v: &str, d: &str| {
        if v.is_empty() {
            d.to_string()
        } else {
            v.to_string()
        }
    };
    let id = or(text(info, "session"), "?");
    let progress_ms = s.get("progress_ms").and_then(Value::as_f64);
    let claims = count(s, "claims_held").unwrap_or(0);
    let started = task_started(&id);
    let age_ms = progress_ms.or_else(|| started.map(|t| at.saturating_sub(t) as f64 * 1000.0));
    let blocked = match s.get("blocked") {
        Some(Value::String(why)) if !why.is_empty() => Some(why.clone()),
        Some(Value::Bool(true)) => Some("waits on a person".to_string()),
        _ => None,
    };
    Session {
        host: host.to_string(),
        client: or(text(info, "client"), "?"),
        intent: text(info, "intent").to_string(),
        phase: text(s, "phase").to_string(),
        branch: text(info, "branch").to_string(),
        idle: progress_ms.is_none() && started.is_some_and(|t| at.saturating_sub(t) > IDLE_S),
        stalled: claims > 0 && age_ms.unwrap_or(0.0) > STALL_MS,
        id,
        progress_ms,
        started,
        age_ms,
        claims,
        blocked,
    }
}

/// `load L mem U/TMiB free FG` in a session's phase: load, used and total MiB, free GiB.
fn phase_stats(phase: &str) -> Option<(f64, f64, f64, f64)> {
    let rest = &phase[phase.find("load ")? + 5..];
    let mut words = rest.split_whitespace();
    let load = words.next()?.parse().ok()?;
    if words.next()? != "mem" {
        return None;
    }
    let (used, total) = words.next()?.strip_suffix("MiB")?.split_once('/')?;
    if words.next()? != "free" {
        return None;
    }
    let free = words.next()?.strip_suffix('G')?.parse().ok()?;
    Some((load, used.parse().ok()?, total.parse().ok()?, free))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    macro_rules! fixture {
        ($name:literal) => {
            include_str!(concat!("../../../../../test/fixtures/mesh-monitor/", $name))
        };
    }

    /// The fixture's collection, as of 2026-12-03 20:00Z: machines alpha to golf, nothing real.
    pub(crate) fn collection() -> Collection {
        let j = |s: &str| Some(serde_json::from_str::<Value>(s).unwrap());
        let mut c = Collection {
            at: crate::peers::parse_rfc3339("2026-12-03T20:00:00Z"),
            elapsed: 1.5,
            hostname: "alpha".into(),
            trunk: "master".into(),
            peers: j(fixture!("peers.json")),
            nodes: j(fixture!("nodes.json")),
            status: j(fixture!("status.json")),
            state: j(fixture!("state.json")),
            monitor: j(fixture!("monitor.json")),
            prs: j(fixture!("prs.json")),
            runs: j(fixture!("runs.json")),
            queued: j(fixture!("queued.json")),
            runners: j(fixture!("runners.json")),
            mcp: Some(super::super::collect::mcp_servers(fixture!("ps.txt"))),
            decisions: Some(super::super::collect::decisions(fixture!("decisions.txt"))),
            blackboard: j(fixture!("blackboard.json")),
            merges: vec![],
            coordination: vec!["12:00 landed #3400".into()],
            tailnet: super::super::collect::tailnet(fixture!("tailscale.txt")),
            local: Some(HostStats {
                load: Some(3.0),
                ncpu: Some(10),
                mem_used_pct: Some(50.0),
                disk_free_g: Some(200.0),
                up_s: Some(90_000.0),
                via: String::new(),
            }),
            git: Some(GitFacts {
                sha: "abc1234def0".into(),
                at: crate::peers::parse_rfc3339("2026-12-03T12:00:00Z").unwrap(),
                subject: "Merge pull request #3400".into(),
                tag: "v1.4.0".into(),
                since_tag: Some(3),
                worktrees: 2,
                via: "github".into(),
            }),
            probes: BTreeMap::new(),
        };
        c.merges = (0..10).map(|i| c.at.unwrap() - 3600 * 7 * i).collect();
        c.probes.insert(
            "bravo".into(),
            super::super::collect::parse_probe(fixture!("ssh-bravo.txt"), ""),
        );
        c.probes.insert(
            "echo".into(),
            super::super::collect::parse_probe("", "Permission denied (publickey)."),
        );
        c
    }

    pub(crate) fn options() -> Options {
        Options {
            aliases: [("charlie".to_string(), "c3".to_string())].into(),
            ssh_hosts: vec!["bravo".into(), "nobody".into()],
            record: false,
        }
    }

    pub(crate) fn overview() -> Overview {
        Overview::derive(collection(), &options(), &Store::default())
    }

    fn texts(m: &Overview) -> Vec<String> {
        m.alerts
            .iter()
            .map(|a| format!("{} {}", a.severity.mark(), a.text))
            .collect()
    }

    #[test]
    fn machines_are_named_this_one_first_and_counted() {
        let m = overview();
        let hosts: Vec<&str> = m.machines.iter().map(|x| x.host.as_str()).collect();
        assert_eq!(hosts[0], "alpha", "this machine first");
        assert!(
            hosts.contains(&"c3"),
            "a long name is shown by its alias: {hosts:?}"
        );
        assert!(
            hosts.contains(&"echo"),
            "a node present without a peer row is a machine too"
        );
        let alpha = &m.machines[0];
        assert_eq!((alpha.rt_live, alpha.rt_total, alpha.claims), (1, 2, 3));
        assert_eq!(alpha.versions, [("1.4.0".to_string(), 1)]);
        assert_eq!(
            m.hn("ffffffffffffffff"),
            "ffffffff",
            "an unnamed node by its id"
        );
        assert_eq!(
            m.local_node.as_deref(),
            Some("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1")
        );
    }

    #[test]
    fn sessions_carry_their_age_and_idle_and_stalled_marks() {
        let m = overview();
        let by = |id: &str| m.sessions.iter().find(|s| s.id == id).unwrap();
        let idle = by("task-t-20261101000000");
        assert!(idle.idle && !idle.stalled);
        assert_eq!(idle.age_ms, Some(32.0 * 86_400_000.0 + 20.0 * 3_600_000.0));
        assert!(by("board-p1").stalled || m.sessions.iter().any(|s| s.host == "c3" && s.stalled));
        assert_eq!(
            by("board-p3").blocked.as_deref(),
            Some("asks the owner a question")
        );
        assert_eq!(by("board-p4").blocked.as_deref(), Some("waits on a person"));
        assert!(
            m.sessions.iter().all(|s| s.id != "old-1"),
            "a closed session is not active"
        );
        // a task session that reports nothing is aged from its start, so it can stall
        let s = session(
            &serde_json::json!({"info": {"session": "task-t-20261203190000"}, "claims_held": 1}),
            "x",
            crate::peers::parse_rfc3339("2026-12-03T20:00:00Z").unwrap(),
        );
        assert!(s.stalled && !s.idle && s.client == "?");
        assert_eq!(task_started("task-t-2026"), None);
        assert_eq!(task_started("board-p1"), None);
        assert_eq!(task_started("task-t-2026120x190000"), None);
    }

    #[test]
    fn host_counters_come_from_here_ssh_or_a_session_phase() {
        let m = overview();
        let via = |host: &str| {
            let nid = m.names.iter().find(|(_, v)| *v == host).unwrap().0;
            m.host_stats.get(nid).map(|s| s.via.clone())
        };
        assert_eq!(via("alpha").as_deref(), Some("local"));
        assert_eq!(
            via("bravo").as_deref(),
            Some("ssh"),
            "ssh outranks a session's phase"
        );
        assert_eq!(via("delta").as_deref(), Some("mesh"));
        assert_eq!(via("echo"), None);
        assert_eq!(m.probe_errors.values().collect::<Vec<_>>(), ["key refused"]);
        assert_eq!(
            phase_stats("x load 2.4 mem 3000/8000MiB free 759G y"),
            Some((2.4, 3000.0, 8000.0, 759.0))
        );
        for bad in [
            "",
            "load x",
            "load 1 cpu",
            "load 1 mem 3/4",
            "load 1 mem 3/4MiB used 5G",
            "load 1 mem 3/4MiB free 5",
        ] {
            assert_eq!(phase_stats(bad), None, "{bad}");
        }
    }

    /// A collection whose every source answered empty, with `runs`, `queued` and `runners`
    /// as given and the trunk named `trunk`.
    fn answered(trunk: &str, runs: Value, queued: Value, runners: Value) -> Overview {
        Overview::derive(
            Collection {
                at: Some(1),
                trunk: trunk.into(),
                peers: Some(serde_json::json!({})),
                nodes: Some(serde_json::json!({})),
                status: Some(serde_json::json!({})),
                state: Some(serde_json::json!({})),
                monitor: Some(serde_json::json!({})),
                prs: Some(serde_json::json!([])),
                runs: Some(runs),
                queued: Some(queued),
                runners: Some(runners),
                ..Collection::default()
            },
            &Options::default(),
            &Store::default(),
        )
    }

    #[test]
    fn the_trunk_is_the_collections_and_never_assumed() {
        let failed = |branch: &str| serde_json::json!([{"headBranch": branch, "status": "completed", "name": "ci", "conclusion": "failure"}]);
        let none = || serde_json::json!([]);
        let main = answered("main", failed("main"), none(), none());
        assert_eq!(texts(&main), ["■ CRIT ci     main failed: ci (run 0)"]);
        assert_eq!(main.trunk_runs.len(), 1);
        let elsewhere = answered("main", failed("master"), none(), none());
        assert!(
            texts(&elsewhere).is_empty(),
            "a run on a branch that is not the trunk is no verdict on it"
        );
        assert!(elsewhere.trunk_runs.is_empty());
        assert_eq!(Collection::default().trunk(), "master");
        assert_eq!(main.sources.trunk(), "main");
        let mut c = collection();
        c.trunk = "main".into();
        c.git.as_mut().unwrap().at = 1;
        let still = texts(&Overview::derive(c, &options(), &Store::default())).join("\n");
        assert!(still.contains("▲ WARN main has not moved for"), "{still}");
    }

    #[test]
    fn runners_are_judged_against_the_queue() {
        let none = || serde_json::json!([]);
        let queued = serde_json::json!([{"name": "validate"}, {"name": "docs"}]);
        let down = serde_json::json!([{"name": "r1", "status": "offline"}, {"name": "r2"}]);
        assert_eq!(
            texts(&answered("main", none(), queued.clone(), down.clone())),
            [
                "■ CRIT ci     no runner online, 2 runs queued",
                "▲ WARN runner r1 offline",
                "▲ WARN runner r2 unknown"
            ]
        );
        assert_eq!(
            texts(&answered("main", none(), none(), down)),
            ["▲ WARN runner r1 offline", "▲ WARN runner r2 unknown"],
            "nothing waits: no runner online is not yet critical"
        );
        let up = serde_json::json!([{"name": "r1", "status": "online", "busy": true}]);
        assert!(texts(&answered("main", none(), queued.clone(), up)).is_empty());
        assert!(
            texts(&answered("main", none(), queued, none())).is_empty(),
            "a repository with no self-hosted runner says nothing of them"
        );
    }

    #[test]
    fn every_health_rule_finds_what_the_fixture_holds() {
        let m = overview();
        let all = texts(&m).join("\n");
        for want in [
            "■ CRIT ci     master failed: ci (run 0, 60m ago)",
            "■ CRIT claims 1 conflicted",
            "■ CRIT disk   bravo: 5 GiB free (builders need 35)",
            "■ CRIT load   bravo: 25.0 on 8 cores",
            "▲ WARN memory bravo: 94% used",
            "▲ WARN absent golf: 1 runtime, newest v1.4.0 since 19:58Z",
            "▲ WARN probe  echo: no load, memory or disk (key refused)",
            "▲ WARN board  the blackboard could not read every source",
            "▲ WARN blocked alpha/board-p3: asks the owner a question",
            "▲ WARN stalled 1 sessions hold 3 claims, no progress for 30 min: c3/board-p1",
            "▲ WARN master has not moved for 8h (head abc1234def0: Merge pull request #3400)",
            "▲ WARN runner delta-1 offline",
            "· info idle   1 task sessions opened over a day ago report no progress: alpha 1",
            "· info stale  1 expired runtimes still in the journal",
            "· info stale  1 superseded runtimes of present nodes",
            "· info old    present runtimes on 1.3.0",
            "· info claims 3 suspended",
        ] {
            assert!(all.contains(want), "{want} is missing:\n{all}");
        }
        assert_eq!(m.health, Severity::Critical);
        assert_eq!(m.health.verdict(), "■ CRITICAL");
        // load past 2.5× the cores is critical; a critical-free page is degraded or healthy
        let mut c = collection();
        c.local.as_mut().unwrap().load = Some(30.0);
        c.local.as_mut().unwrap().disk_free_g = Some(20.0);
        c.local.as_mut().unwrap().mem_used_pct = Some(95.0);
        let m = Overview::derive(c, &options(), &Store::default());
        let all = texts(&m).join("\n");
        assert!(
            all.contains("■ CRIT load   alpha: 30.0 on 10 cores"),
            "{all}"
        );
        assert!(all.contains("▲ WARN disk   alpha: 20 GiB free"), "{all}");
        let quiet = Overview::derive(
            Collection {
                at: Some(1),
                peers: Some(serde_json::json!({})),
                nodes: Some(serde_json::json!({})),
                status: Some(serde_json::json!({})),
                state: Some(serde_json::json!({})),
                monitor: Some(serde_json::json!({})),
                prs: Some(serde_json::json!([])),
                runs: Some(
                    serde_json::json!([{"headBranch": "master", "status": "completed", "name": "ci", "conclusion": "failure"}]),
                ),
                ..Collection::default()
            },
            &Options::default(),
            &Store::default(),
        );
        assert_eq!(texts(&quiet), ["■ CRIT ci     master failed: ci (run 0)"]);
        let healthy = Overview::derive(
            Collection {
                peers: Some(serde_json::json!({})),
                nodes: Some(serde_json::json!({})),
                status: Some(serde_json::json!({})),
                state: Some(serde_json::json!({})),
                monitor: Some(serde_json::json!({})),
                prs: Some(serde_json::json!([])),
                runs: Some(serde_json::json!([])),
                ..Collection::default()
            },
            &Options::default(),
            &Store::default(),
        );
        assert_eq!(healthy.health.verdict(), "● HEALTHY");
        let silent = Overview::derive(
            Collection::default(),
            &Options::default(),
            &Store::default(),
        );
        assert_eq!(silent.alerts.len(), 7, "every silent source is a finding");
        assert_eq!(silent.health.verdict(), "▲ DEGRADED");
    }

    #[test]
    fn history_rates_and_changes_are_recorded_a_minute_apart() {
        let dir = std::env::temp_dir().join(format!("mesh-top-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::at(Some(dir.clone()));
        let record = Options {
            record: true,
            ..options()
        };
        let mut c = collection();
        let t0 = c.at.unwrap();
        c.status.as_mut().unwrap()["tallies"]["accepted"] = 1000.into();
        let first = Overview::derive(c.clone(), &record, &store);
        assert_eq!(first.history.len(), 1);
        assert!(
            first.changes.is_empty(),
            "nothing to compare the first minute with"
        );
        // the next minute: a pull request merged, master moved, a session left
        c.at = Some(t0 + 60);
        c.status.as_mut().unwrap()["tallies"]["accepted"] = 1600.into();
        c.prs.as_mut().unwrap().as_array_mut().unwrap().pop();
        c.git.as_mut().unwrap().sha = "fff0000aaaa".into();
        let second = Overview::derive(c.clone(), &record, &store);
        assert_eq!(second.history.len(), 2);
        assert_eq!(second.rate(), Some(600.0));
        assert!(
            second
                .changes
                .iter()
                .any(|l| l.contains("+ master moved to fff0000aaaa")),
            "{:?}",
            second.changes
        );
        assert!(second
            .changes
            .iter()
            .any(|l| l.contains("merged or closed")));
        assert_eq!(second.changes_10m, second.changes.len() as u64);
        assert_eq!(second.change_rate.len(), 120);
        // too close to the last sample: not recorded, and the last rate stands
        c.at = Some(t0 + 70);
        c.status.as_mut().unwrap()["tallies"]["accepted"] = 1700.into();
        let close = Overview::derive(c.clone(), &record, &store);
        assert_eq!(close.history.len(), 3);
        assert_eq!(close.rate(), Some(600.0));
        assert_eq!(store.history().len(), 2);
        // a counter a restart set back is no rate
        c.at = Some(t0 + 180);
        c.status.as_mut().unwrap()["tallies"]["accepted"] = 10.into();
        let reset = Overview::derive(c.clone(), &record, &store);
        assert_eq!(reset.rate(), None);
        // a collection whose names are unresolved is not recorded
        c.at = Some(t0 + 300);
        c.peers = None;
        Overview::derive(c, &record, &store);
        assert_eq!(store.history().len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_silent_source_adds_no_change_line_and_leaves_a_gap_in_its_trend() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(Some(dir.path().to_path_buf()));
        let record = Options {
            record: true,
            ..options()
        };
        let full = collection();
        let t0 = full.at.unwrap();
        assert!(Overview::derive(full.clone(), &record, &store)
            .changes
            .is_empty());
        let mut silent = full.clone();
        silent.at = Some(t0 + 60);
        silent.runs = None;
        silent.nodes = None;
        silent.tailnet.clear();
        // GitHub did not name master: the local origin/master, older and abbreviated otherwise
        let git = silent.git.as_mut().unwrap();
        git.via = "git".into();
        git.sha = "0123456789ab".into();
        git.tag = "v1.3.0".into();
        let m = Overview::derive(silent.clone(), &record, &store);
        assert!(m.changes.is_empty(), "{:?}", m.changes);
        assert_eq!(m.history.last().unwrap().runs_active, None);
        // every source answers again: what it says is what it said before the silence
        let mut back = full.clone();
        back.at = Some(t0 + 120);
        let m = Overview::derive(back.clone(), &record, &store);
        assert!(m.changes.is_empty(), "{:?}", m.changes);
        assert!(m.history.last().unwrap().runs_active.is_some());
        // and a change after the silence is still a change
        back.at = Some(t0 + 180);
        back.git.as_mut().unwrap().sha = "fff0000aaaa".into();
        let m = Overview::derive(back, &record, &store);
        assert_eq!(m.changes.len(), 1, "{:?}", m.changes);
        silent.prs = None;
        let m = Overview::derive(silent, &record, &store);
        assert_eq!(m.history.last().unwrap().prs, None);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(vtuple("v1.4.0"), [1, 4, 0]);
        assert_eq!(vtuple("1.3"), [1, 3]);
        assert!(vtuple("1.3.0") < vtuple("v1.4.0"));
        assert_eq!(
            most_common(["a", "b", "b", "c"].map(String::from)),
            [
                ("b".to_string(), 2),
                ("a".to_string(), 1),
                ("c".to_string(), 1)
            ]
        );
        assert_eq!(minute(0), "1970-01-01 00:00");
        assert_eq!(host_of("100.64.0.1:8791"), "100.64.0.1");
        assert_eq!(host_of("plain"), "plain");
        assert!(obj(&Some(serde_json::json!([]))).is_empty());
        assert!(list(&Some(serde_json::json!({}))).is_empty());
        assert_eq!(Severity::Info.mark(), "· info");
        assert_eq!(Severity::Warning.verdict(), "▲ DEGRADED");
        let m = Overview::default();
        assert!(m.state().is_null());
        assert_eq!(m.rate(), None);
    }

    #[test]
    fn malformed_sources_cost_nothing() {
        let c = Collection {
            peers: Some(
                serde_json::json!({"machines": [{}, {"node": "n1", "runtimes": [{"sessions": [{"state": "active"}]}]}]}),
            ),
            nodes: Some(
                serde_json::json!({"nodes": [{}, {"node_id": "n2", "presence": "present"}, {"node_id": "n3", "presence": "absent"}, {"node_id": "n3", "presence": "absent", "last_seen": "2026-12-03T10:00:00Z", "version": "1.0.0"}]}),
            ),
            state: Some(
                serde_json::json!({"summary": {"runtimes": [{"runtime": "n1-1"}], "claims": {"held": 1}}}),
            ),
            runs: Some(serde_json::json!("not a list")),
            prs: Some(serde_json::json!([{}])),
            ..Collection::default()
        };
        let m = Overview::derive(c, &Options::default(), &Store::default());
        assert_eq!(m.machines.len(), 2, "a machine with no node is nobody's");
        assert_eq!(m.sessions[0].id, "?");
        let all = texts(&m).join("\n");
        assert!(
            all.contains("absent n3: 2 runtimes, newest v1.0.0 since 10:00Z"),
            "{all}"
        );
        assert_eq!(m.node_versions["n2"], [("?".to_string(), 1)]);
    }

    #[test]
    fn every_rule_has_its_other_side() {
        let mut c = collection();
        c.hostname = String::new();
        c.tailnet.insert(
            "127.0.0.1".into(),
            TailnetNode {
                name: "lo".into(),
                online: true,
            },
        );
        c.local.as_mut().unwrap().load = Some(15.0);
        c.probes.insert("bravo".into(), Probe::default());
        c.runs = Some(serde_json::json!([
            {"headBranch": "master", "status": "completed", "name": "ci", "conclusion": "success", "databaseId": 2},
            {"headBranch": "master", "status": "completed", "name": "ci", "conclusion": "failure", "databaseId": 1}
        ]));
        c.blackboard = Some(serde_json::json!({"complete": true}));
        c.git.as_mut().unwrap().tag = "v0.1.0".into();
        c.peers.as_mut().unwrap()["machines"].as_array_mut().unwrap().push(serde_json::json!(
            {"node": "n9", "runtimes": [{"liveness": "live", "sessions": [
                {"state": "active", "info": {"session": "host-n9"}, "phase": "load 1 mem 1/2MiB free 3G"}]}]}
        ));
        let m = Overview::derive(c, &options(), &Store::default());
        let all = texts(&m).join("\n");
        assert!(
            all.contains("▲ WARN load   alpha: 15.0 on 10 cores"),
            "{all}"
        );
        assert!(
            !all.contains("master failed"),
            "the newest run of a workflow decides: {all}"
        );
        assert!(
            !all.contains("board "),
            "a complete blackboard is no finding"
        );
        assert!(
            !all.contains("old    present"),
            "nothing is older than the last tag"
        );
        assert!(
            !m.names.values().any(|n| n == "lo"),
            "a loopback address names nobody"
        );
        assert!(
            !m.host_stats.contains_key("n9"),
            "an unnamed machine's phase names no node"
        );
        let n9 = m.machines.iter().find(|x| x.node == "n9").unwrap();
        assert!(n9.rtt.is_empty() && n9.versions.is_empty());
        let local = m.local_node.clone().unwrap();
        assert_eq!(
            m.names[&local], "alpha",
            "no host name: the mesh's own name"
        );
    }

    #[test]
    fn a_phase_that_is_not_counters_says_nothing() {
        for bad in [
            "load 1 mem",
            "load 1 mem 3/4MiB",
            "load 1 mem 3/4MiB free",
            "load 1 mem x/4MiB free 5G",
            "load 1 mem 3/yMiB free 5G",
            "load 1 mem 34MiB free 5G",
            "load 1 mem 3/4 free 5G",
            "load 1 mem 3/4MiB free xG",
            "load",
            "load ",
            "load 1",
        ] {
            assert_eq!(phase_stats(bad), None, "{bad}");
        }
    }
}
