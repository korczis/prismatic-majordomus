//! The `observatory` module: what the Observatory (`/ui/observatory`) may carry to a place
//! where no mesh runs, and the recording the repository carries there (ADR 0158, I2678).
//!
//! The reader of a published snapshot is a process that runs no mesh, so the three scenes of
//! the mesh have nothing live to draw on the public site. They may draw a **recording**: the
//! scenes of a process that did run one, captured at a moment, made fit for publication, and
//! committed. A recording is drawn only where no mesh runs, and it is labelled a replay with
//! the time it was recorded; it is never drawn as live.
//!
//! - `observatory.capture` answers the recording this process would make now: the mesh
//!   scenes it has live, pseudonymized. It writes nothing; whoever publishes it commits it.
//! - `observatory.replay` answers the recording the repository carries at [`RECORDING`].
//!
//! Fit for publication means that a recording names no machine, runtime, worker or event by
//! its identity: machines are `machine 1`, `machine 2` in the order the mesh listed them,
//! runtimes are ordinals, the cooperation scene's workers (the blackboard's, I2985) are
//! `worker 1`, `worker 2` in the order the blackboard listed them, and an event keeps only its
//! kind, its logical clock and its time. What remains is the shape of the cooperation, which
//! is what the scene draws.
//!
//! The lifecycle, from capture to replay: a process that runs the mesh projects its scenes,
//! the projection is redacted with a manifest, the recording is committed, and a process that
//! runs none reads it back.
//!
//! ```
//! use majordomus_cli::capability::builtin::observatory::{redact, replay_at, RECORDING, RECORDING_SCHEMA};
//! use serde_json::json;
//! let live = [("mesh".to_string(), json!({
//!     "machines": [{ "id": "641bdb94dae9f622", "label": "641bdb94", "local": true, "runtimes": [] }],
//!     "known": 1, "refused": 0,
//! }))].into_iter().collect();
//! let scenes = redact(&live);
//! let dir = tempfile::tempdir().unwrap();
//! assert!(!replay_at(dir.path()).unwrap().present, "nothing recorded yet");
//! let recording = json!({
//!     "schema": RECORDING_SCHEMA, "recorded_at": "2026-10-14T05:00:00Z", "scenes": scenes,
//!     "manifest": { "sources": ["mesh.peers"], "removed": ["identities"] },
//! });
//! let path = dir.path().join(RECORDING);
//! std::fs::create_dir_all(path.parent().unwrap()).unwrap();
//! std::fs::write(&path, recording.to_string()).unwrap();
//! let replayed = replay_at(dir.path()).unwrap().recording.unwrap();
//! assert_eq!(replayed.scenes["mesh"]["machines"][0]["label"], "machine 1");
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::{capability, module};

use super::{get, mcp, Empty};

/// Where the repository carries its recording, relative to the repository root.
pub const RECORDING: &str = ".ai/repo/observatory/recording.json";

/// The schema word of a recording.
pub const RECORDING_SCHEMA: &str = "observatory-recording/v1";

/// The scenes a recording may carry: the ones that need a mesh.
pub const RECORDED: &[&str] = &["mesh", "activity", "coop"];

/// The mesh scenes of one process at one moment, fit for publication.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::ObservatoryRecording;
/// let r: ObservatoryRecording = serde_json::from_value(serde_json::json!({
///     "schema": "observatory-recording/v1", "recorded_at": "2026-10-14T05:00:00Z", "scenes": {},
///     "manifest": { "sources": [], "removed": [] },
/// })).unwrap();
/// assert!(r.scenes.is_empty() && r.revision.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ObservatoryRecording {
    /// [`RECORDING_SCHEMA`].
    pub schema: String,
    /// When the scenes were read.
    pub recorded_at: String,
    /// The commit the recording process stood at, short; absent when it could not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Each recorded scene's model, by scene id; a scene the process had nothing live for is
    /// absent, never empty.
    pub scenes: BTreeMap<String, Value>,
    /// What the recording is a record of, and what it leaves out.
    pub manifest: RecordingManifest,
}

/// What a recording is a record of: the capabilities read, the window of events it holds,
/// and what was removed from what they answered, with the reason.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::RecordingManifest;
/// let m: RecordingManifest = serde_json::from_value(serde_json::json!({
///     "sources": ["mesh.events"], "removed": ["event bodies"],
/// })).unwrap();
/// assert!(m.window.is_none(), "a recording that holds no event has no window");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecordingManifest {
    /// The capabilities whose answers the recorded scenes were projected from.
    pub sources: Vec<String>,
    /// The first and last event the recording holds, by time and by logical clock; absent
    /// when it holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<RecordingWindow>,
    /// Every kind of thing removed before publication, and why.
    pub removed: Vec<String>,
}

/// The events a recording holds, from first to last.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::RecordingWindow;
/// let w = RecordingWindow { events: 2, from_at: Some(100), to_at: Some(160), from_lamport: Some(9), to_lamport: Some(10) };
/// assert_eq!(w.to_at.unwrap() - w.from_at.unwrap(), 60, "a minute of the journal");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecordingWindow {
    /// How many events.
    pub events: usize,
    /// The earliest event's time, in seconds since the epoch.
    pub from_at: Option<u64>,
    /// The latest event's time, in seconds since the epoch.
    pub to_at: Option<u64>,
    /// The smallest logical clock.
    pub from_lamport: Option<u64>,
    /// The largest logical clock.
    pub to_lamport: Option<u64>,
}

/// What every recording removes, and why: the manifest states it rather than leaving a reader
/// to infer it from what is missing.
pub const REMOVED: &[&str] = &[
    "machine, runtime and session identities: replaced by ordinals, because a node id names a machine and a session key names a person's work",
    "worker keys and names: replaced by `worker N` in the order the blackboard listed them, because a key names a checkout and a session",
    "machine names: replaced by `machine N` in the order the mesh listed them",
    "event bodies: an intent, a path or a message is the capability's to show to a reader of the repository, not a public page's",
    "event identities (stream and sequence): replaced by ordinals in the recorded order",
];

/// The manifest of a set of redacted scenes.
fn manifest(scenes: &BTreeMap<String, Value>) -> RecordingManifest {
    let sources = ["mesh.peers", "mesh.events", "blackboard.snapshot"]
        .into_iter()
        .zip(RECORDED)
        .filter(|(_, scene)| scenes.contains_key(**scene))
        .map(|(capability, _)| capability.to_string())
        .collect();
    let events: Vec<&Value> = scenes
        .get("activity")
        .and_then(|a| a.get("events"))
        .and_then(Value::as_array)
        .map(|v| v.iter().collect())
        .unwrap_or_default();
    let of = |key: &str| {
        events
            .iter()
            .filter_map(|e| e.get(key).and_then(Value::as_u64))
            .collect::<Vec<_>>()
    };
    let (at, lamport) = (of("at"), of("lamport"));
    let window = (!events.is_empty()).then(|| RecordingWindow {
        events: events.len(),
        from_at: at.iter().min().copied(),
        to_at: at.iter().max().copied(),
        from_lamport: lamport.iter().min().copied(),
        to_lamport: lamport.iter().max().copied(),
    });
    RecordingManifest {
        sources,
        window,
        removed: REMOVED.iter().map(|r| r.to_string()).collect(),
    }
}

/// The recording the repository carries, or that it carries none.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::{replay_at, ObservatoryReplay, RECORDING};
/// let dir = tempfile::tempdir().unwrap();
/// let none: ObservatoryReplay = replay_at(dir.path()).unwrap();
/// assert!(!none.present && none.recording.is_none());
/// assert_eq!(none.path, RECORDING);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ObservatoryReplay {
    /// Whether the repository carries a recording.
    pub present: bool,
    /// The file it is read from.
    pub path: String,
    /// The recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<ObservatoryRecording>,
}

/// The scenes of a projection made fit for publication: identities replaced by ordinals,
/// event bodies and names never carried. A scene this does not know is dropped.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::redact;
/// use serde_json::json;
/// let scenes = [("mesh".to_string(), json!({
///     "machines": [{ "id": "641bdb94dae9f622", "label": "641bdb94", "local": true,
///                    "runtimes": [{ "id": "b10f19aa2cd888a6", "liveness": "live", "this": true, "sessions": 2 }] }],
///     "known": 1, "refused": 0,
/// }))].into_iter().collect();
/// let out = redact(&scenes);
/// let text = serde_json::to_string(&out).unwrap();
/// assert!(!text.contains("641bdb94") && !text.contains("b10f19aa"));
/// assert_eq!(out["mesh"]["machines"][0]["label"], "machine 1");
/// assert_eq!(out["mesh"]["machines"][0]["runtimes"][0]["liveness"], "live");
/// ```
pub fn redact(scenes: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    let list = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let prefix = |id: &str| id.chars().take(12).collect::<String>();
    // a machine is named by the order the mesh listed it, and every node prefix maps to it
    let mut machines: BTreeMap<String, String> = BTreeMap::new();
    let mut out = BTreeMap::new();
    if let Some(mesh) = scenes.get("mesh") {
        let listed = list(mesh, "machines");
        let redacted: Vec<Value> = listed
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let label = format!("machine {}", i + 1);
                let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
                machines.insert(prefix(id), label.clone());
                let runtimes: Vec<Value> = list(m, "runtimes")
                    .iter()
                    .enumerate()
                    .map(|(j, r)| {
                        serde_json::json!({
                            "id": format!("m{}-r{}", i + 1, j + 1),
                            "liveness": r.get("liveness").cloned().unwrap_or(Value::Null),
                            "this": r.get("this").cloned().unwrap_or(Value::Bool(false)),
                            "sessions": r.get("sessions").cloned().unwrap_or(Value::Null),
                        })
                    })
                    .collect();
                serde_json::json!({
                    "id": format!("m{}", i + 1),
                    "label": label,
                    "local": m.get("local").cloned().unwrap_or(Value::Null),
                    "runtimes": runtimes,
                })
            })
            .collect();
        out.insert(
            "mesh".to_string(),
            serde_json::json!({
                "machines": redacted,
                "known": mesh.get("known").cloned().unwrap_or(Value::Null),
                "refused": mesh.get("refused").cloned().unwrap_or(Value::Null),
            }),
        );
    }
    let machine = |node: Option<&str>| match node.map(prefix).and_then(|p| machines.get(&p)) {
        Some(label) => Value::String(label.clone()),
        None => Value::String("another machine".into()),
    };
    if let Some(activity) = scenes.get("activity") {
        let events: Vec<Value> = list(activity, "events")
            .iter()
            .enumerate()
            .map(|(k, e)| {
                serde_json::json!({
                    "id": format!("e{}", k + 1),
                    "kind": e.get("kind").cloned().unwrap_or(Value::Null),
                    "node": machine(e.get("node").and_then(Value::as_str)),
                    "lamport": e.get("lamport").cloned().unwrap_or(Value::Null),
                    "at": e.get("at").cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        out.insert(
            "activity".to_string(),
            serde_json::json!({
                "events": events,
                "lamport": activity.get("lamport").cloned().unwrap_or(Value::Null),
            }),
        );
    }
    if let Some(coop) = scenes.get("coop") {
        // a worker is named by the order the blackboard listed it, and every reference to its
        // key (a conflict's side, a review's thread) is to that ordinal or is dropped
        let listed = list(coop, "workers");
        let ordinal: BTreeMap<String, String> = listed
            .iter()
            .enumerate()
            .filter_map(|(k, w)| {
                let key = w.get("key").and_then(Value::as_str)?;
                Some((key.to_string(), format!("w{}", k + 1)))
            })
            .collect();
        let named = |v: Option<&Value>| {
            v.and_then(Value::as_str)
                .and_then(|key| ordinal.get(key))
                .cloned()
        };
        let workers: Vec<Value> = listed
            .iter()
            .enumerate()
            .map(|(k, w)| {
                serde_json::json!({
                    "key": format!("w{}", k + 1),
                    "label": format!("worker {}", k + 1),
                    "origin": w.get("origin").cloned().unwrap_or(Value::Null),
                    "presence": w.get("presence").cloned().unwrap_or(Value::Null),
                    "client": w.get("client").cloned().unwrap_or(Value::Null),
                    "claims": w.get("claims").cloned().unwrap_or(Value::Array(Vec::new())),
                    "asked": w.get("asked").cloned().unwrap_or(Value::Null),
                    "addressed": w.get("addressed").cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        let conflicts: Vec<Value> = list(coop, "conflicts")
            .iter()
            .filter_map(|c| {
                Some(serde_json::json!({
                    "certainty": c.get("certainty").cloned().unwrap_or(Value::Null),
                    "first": named(c.get("first"))?,
                    "second": named(c.get("second"))?,
                }))
            })
            .collect();
        let threads: Vec<Value> = list(coop, "threads")
            .iter()
            .filter_map(|t| {
                Some(
                    serde_json::json!({ "from": named(t.get("from"))?, "to": named(t.get("to"))? }),
                )
            })
            .collect();
        let mut model =
            serde_json::json!({ "workers": workers, "conflicts": conflicts, "threads": threads });
        for key in [
            "known",
            "present",
            "conflicts_total",
            "reviews",
            "unaddressed",
            "handovers",
            "complete",
            "unread",
        ] {
            model[key] = coop.get(key).cloned().unwrap_or(Value::Null);
        }
        out.insert("coop".to_string(), model);
    }
    out
}

fn capture(ctx: &Context, _: Empty) -> Result<ObservatoryRecording, CapabilityError> {
    let (projection, _) = crate::ui::observatory::project(ctx);
    // only what this process has live: a scene drawn from a replay is never recorded again
    let live: BTreeMap<String, Value> = projection
        .scenes
        .iter()
        .filter(|s| RECORDED.contains(&s.id) && s.available && s.replay.is_none())
        .map(|s| (s.id.to_string(), s.model.clone()))
        .collect();
    let scenes = redact(&live);
    Ok(ObservatoryRecording {
        schema: RECORDING_SCHEMA.into(),
        recorded_at: projection.observed_at,
        revision: projection.revision,
        manifest: manifest(&scenes),
        scenes,
    })
}

/// The recording at [`RECORDING`] under `root`. Absent is `present: false`; a file that is
/// there and cannot be read or is not a recording is an error, never an empty answer.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::{replay_at, RECORDING};
/// let dir = tempfile::tempdir().unwrap();
/// let path = dir.path().join(RECORDING);
/// std::fs::create_dir_all(path.parent().unwrap()).unwrap();
/// std::fs::write(&path, "{}").unwrap();
/// assert!(replay_at(dir.path()).is_err(), "a file that is not a recording is refused");
/// ```
pub fn replay_at(root: &Path) -> Result<ObservatoryReplay, CapabilityError> {
    let path = root.join(RECORDING);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ObservatoryReplay {
                present: false,
                path: RECORDING.into(),
                recording: None,
            })
        }
        Err(e) => {
            return Err(CapabilityError::Internal(format!(
                "{RECORDING} could not be read: {e}"
            )))
        }
    };
    let recording: ObservatoryRecording = serde_json::from_str(&text)
        .map_err(|e| CapabilityError::Internal(format!("{RECORDING} is not a recording: {e}")))?;
    if recording.schema != RECORDING_SCHEMA {
        return Err(CapabilityError::Internal(format!(
            "{RECORDING} declares schema {}, not {RECORDING_SCHEMA}",
            recording.schema
        )));
    }
    if let Some(other) = recording
        .scenes
        .keys()
        .find(|k| !RECORDED.contains(&k.as_str()))
    {
        return Err(CapabilityError::Internal(format!(
            "{RECORDING} carries the scene {other}, which is not one a recording may carry"
        )));
    }
    // an event is drawn by its kind, clock and time; one that lacks any of them was not
    // recorded from a source record, and the recording is refused naming it
    let events = recording
        .scenes
        .get("activity")
        .and_then(|a| a.get("events"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (i, e) in events.iter().enumerate() {
        let whole = e.get("kind").is_some_and(Value::is_string)
            && e.get("lamport").is_some_and(Value::is_u64)
            && e.get("at").is_some_and(Value::is_u64);
        if !whole {
            let id = e
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("#{}", i + 1));
            return Err(CapabilityError::Internal(format!(
                "{RECORDING} holds the event {id} without its kind, logical clock and time: it was not recorded from a source record"
            )));
        }
    }
    Ok(ObservatoryReplay {
        present: true,
        path: RECORDING.into(),
        recording: Some(recording),
    })
}

/// The input of `observatory.events`: a cursor and a page size.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::ObservatoryEventsInput;
/// let q: ObservatoryEventsInput = serde_json::from_value(serde_json::json!({ "after": 42 })).unwrap();
/// assert_eq!((q.after, q.limit), (Some(42), None));
/// assert!(serde_json::from_value::<ObservatoryEventsInput>(serde_json::json!({ "since": 1 })).is_err());
/// ```
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObservatoryEventsInput {
    /// The cursor: only events whose logical clock is above it. Absent is the newest page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u64>,
    /// At most this many (default 200, at most 1000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

impl BenchmarkCases for ObservatoryEventsInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("newest", ObservatoryEventsInput::default()),
            NamedCase::new(
                "after a cursor",
                ObservatoryEventsInput {
                    after: Some(0),
                    limit: Some(50),
                },
            ),
        ]
    }
}

/// The Observatory's events above a cursor, as the activity scene draws them.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::ObservatoryEvents;
/// let e: ObservatoryEvents = serde_json::from_value(serde_json::json!({
///     "active": true, "after": 9, "cursor": 12, "expired": false, "events": [{ "id": "s:3" }],
/// })).unwrap();
/// assert!(e.cursor > e.after.unwrap(), "the next request resumes past what was read");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ObservatoryEvents {
    /// Whether a mesh runs in this process; without one there is no journal to follow.
    pub active: bool,
    /// The cursor that was asked, when one was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u64>,
    /// The cursor to ask next: the logical clock of the newest event read, or the journal's
    /// newest clock when the cursor had expired.
    pub cursor: u64,
    /// The cursor names a clock this journal never reached (another runtime's journal, or one
    /// that restarted): nothing above it can be read, and the reader takes a fresh projection.
    pub expired: bool,
    /// The events above the cursor, newest first, as marks: identity, kind, node, logical
    /// clock and time, never a body.
    pub events: Vec<Value>,
}

fn events(
    ctx: &Context,
    input: ObservatoryEventsInput,
) -> Result<ObservatoryEvents, CapabilityError> {
    let limit = input.limit.unwrap_or(200).clamp(1, 1000);
    let newest = ctx.execute(
        "mesh.events",
        serde_json::json!({ "newest": true, "limit": limit }),
    )?;
    let active = newest.get("active").and_then(Value::as_bool) == Some(true);
    let head = newest.get("lamport").and_then(Value::as_u64).unwrap_or(0);
    let list = |v: &Value| {
        v.get("events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let Some(after) = input.after else {
        return Ok(ObservatoryEvents {
            active,
            after: None,
            cursor: head,
            expired: false,
            events: crate::ui::observatory::event_marks(&list(&newest)),
        });
    };
    if !active || after > head {
        return Ok(ObservatoryEvents {
            active,
            after: Some(after),
            cursor: head,
            expired: active,
            events: Vec::new(),
        });
    }
    let page = ctx.execute(
        "mesh.events",
        serde_json::json!({ "after": after, "limit": limit }),
    )?;
    Ok(ObservatoryEvents {
        active,
        after: Some(after),
        cursor: page.get("lamport").and_then(Value::as_u64).unwrap_or(after),
        expired: false,
        events: crate::ui::observatory::event_marks(&list(&page)),
    })
}

fn replay(ctx: &Context, _: Empty) -> Result<ObservatoryReplay, CapabilityError> {
    replay_at(Path::new(&ctx.index.repository.root))
}

/// The `observatory` module: three read-only capabilities, none cached, because each is read
/// to learn what is true now: the capture of this process's mesh, the recording the
/// repository carries, and the journal's events above a cursor.
///
/// ```
/// use majordomus_cli::capability::builtin::observatory::module;
/// use majordomus_cli::capability::Effect;
/// let m = module();
/// let ids: Vec<&str> = m.capabilities.iter().map(|e| e.capability.id.as_str()).collect();
/// assert_eq!(ids, ["observatory.capture", "observatory.replay", "observatory.events"]);
/// assert!(m.capabilities.iter().all(|e| e.capability.execution.effect == Effect::Read));
/// ```
pub fn module() -> ModuleDescriptor {
    module! {
        id: "observatory",
        title: "Observatory",
        description: "What the Observatory may carry to a place where no mesh runs: the mesh scenes this process has live, pseudonymized for publication, and the recording the repository carries, which the published Observatory replays and labels as a replay.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "observatory.capture",
                title: "Observatory capture",
                description: "The mesh scenes of the Observatory as this process has them live, fit for publication: machines, runtimes, workers and events by ordinal, the cooperation scene of the blackboard this caller is attached to, an event by its kind, logical clock and time only. Writes nothing; committing the answer to .ai/repo/observatory/recording.json is what publishes it.",
                input: Empty,
                output: ObservatoryRecording,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure { mcp: mcp("majordomus_observatory_capture"), http: get("/api/v1/observatory/capture"), cli: None },
                // the cooperation scene is the caller's own board, as blackboard.snapshot's is
                tags: ["observatory", "mesh", "ui", "coordination"],
                handler: capture,
            },
            capability! {
                id: "observatory.replay",
                title: "Observatory replay",
                description: "The recording of the mesh scenes the repository carries at .ai/repo/observatory/recording.json, which the Observatory draws, labelled as a replay, where no mesh runs. Absent is present: false; a file that cannot be read is an error.",
                input: Empty,
                output: ObservatoryReplay,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure { mcp: mcp("majordomus_observatory_replay"), http: get("/api/v1/observatory/replay"), cli: None },
                tags: ["observatory", "mesh", "ui"],
                handler: replay,
            },
            capability! {
                id: "observatory.events",
                title: "Observatory events",
                description: "The events of the mesh journal above a cursor, as the Observatory's activity scene draws them: identity, kind, node, logical clock and time, newest first, at most a page. The answer's cursor is the next request's `after`; a cursor this journal never reached is expired, and the reader takes a fresh projection. Without a cursor, the newest page.",
                input: ObservatoryEventsInput,
                output: ObservatoryEvents,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure { mcp: mcp("majordomus_observatory_events"), http: get("/api/v1/observatory/events"), cli: None },
                tags: ["observatory", "mesh", "ui"],
                handler: events,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scenes() -> BTreeMap<String, Value> {
        [
            (
                "mesh".to_string(),
                json!({ "machines": [
                    { "id": "aaaaaaaaaaaa1111", "label": "aaaaaaaa", "local": true,
                      "runtimes": [{ "id": "rt-secret-1", "liveness": "live", "this": true, "sessions": 1 }] },
                    { "id": "bbbbbbbbbbbb2222", "label": "bbbbbbbb", "local": false, "runtimes": [] },
                ], "known": 2, "refused": 1 }),
            ),
            (
                "activity".to_string(),
                json!({ "events": [
                    { "id": "aaaaaaaaaaaa1111-x:7", "kind": "claim_acquired", "node": "bbbbbbbbbbbb", "lamport": 9, "at": 100 },
                    { "id": "cccc:1", "kind": "session_opened", "node": "cccccccccccc", "lamport": 10, "at": 101 },
                ], "lamport": 10 }),
            ),
            (
                "coop".to_string(),
                json!({ "workers": [
                            { "key": "board:sess-secret/p1", "label": "p1-secret", "origin": "board", "presence": "attached",
                              "client": "claude-code", "claims": [{ "mode": "advisory", "conflicted": false }], "asked": 0, "addressed": 1 },
                            { "key": "mesh:aaaaaaaaaaaa-x/seat-secret", "label": "seat-secret", "origin": "mesh", "presence": "active",
                              "client": "codex", "claims": [{ "mode": "exclusive", "conflicted": true }], "asked": 1, "addressed": 0 },
                        ],
                        "conflicts": [
                            { "certainty": "confirmed", "first": "board:sess-secret/p1", "second": "mesh:aaaaaaaaaaaa-x/seat-secret" },
                            { "certainty": "potential", "first": "board:sess-secret/p1", "second": "mesh:not-drawn-secret/s" },
                        ],
                        "threads": [{ "from": "mesh:aaaaaaaaaaaa-x/seat-secret", "to": "board:sess-secret/p1" }],
                        "known": 2, "present": 2, "conflicts_total": 2, "reviews": 1, "unaddressed": 0,
                        "handovers": 1, "complete": true, "unread": [] }),
            ),
            ("heartbeat".to_string(), json!({ "checks": [] })),
        ]
        .into_iter()
        .collect()
    }

    /// A recording carries the shape of the cooperation and no identity of it: no id, label
    /// or session key of the input survives, events keep kind, clock and time, and a node is
    /// the machine it was listed as, or "another machine".
    #[test]
    fn a_recording_names_nothing_by_its_identity() {
        let out = redact(&scenes());
        let text = serde_json::to_string(&out).unwrap();
        for secret in ["aaaaaaaa", "bbbbbbbb", "cccc", "rt-secret", "secret"] {
            assert!(!text.contains(secret), "{secret} survived: {text}");
        }
        assert_eq!(out.keys().collect::<Vec<_>>(), ["activity", "coop", "mesh"]);
        assert_eq!(out["mesh"]["machines"][1]["label"], "machine 2");
        assert_eq!(out["mesh"]["machines"][0]["runtimes"][0]["id"], "m1-r1");
        assert_eq!(out["activity"]["events"][0]["node"], "machine 2");
        assert_eq!(out["activity"]["events"][1]["node"], "another machine");
        assert_eq!(out["activity"]["events"][0]["kind"], "claim_acquired");
        assert_eq!(out["activity"]["events"][1]["lamport"], 10);
        // the cooperation scene's workers are ordinals, and so is every side of a conflict
        // and a thread; a reference to a worker the scene did not draw is dropped
        assert_eq!(out["coop"]["workers"][1]["key"], "w2");
        assert_eq!(out["coop"]["workers"][1]["label"], "worker 2");
        assert_eq!(out["coop"]["workers"][1]["client"], "codex");
        assert_eq!(out["coop"]["workers"][1]["claims"][0]["conflicted"], true);
        assert_eq!(out["coop"]["workers"][0]["addressed"], 1);
        assert_eq!(
            out["coop"]["conflicts"],
            json!([{ "certainty": "confirmed", "first": "w1", "second": "w2" }])
        );
        assert_eq!(
            out["coop"]["threads"],
            json!([{ "from": "w2", "to": "w1" }])
        );
        assert_eq!(out["coop"]["handovers"], 1);
        assert_eq!(out["coop"]["conflicts_total"], 2);
    }

    /// A cooperation scene's reference is kept only when both of its sides are workers the
    /// scene listed by key, and then under their ordinals: a conflict or a thread with a side
    /// that is unlisted, or not a key at all, is dropped, and a worker that states no key
    /// keeps its place and ordinal but answers to no reference.
    #[test]
    fn a_cooperation_reference_to_an_unlisted_worker_is_dropped() {
        let coop = json!({
            "workers": [
                { "key": "board:sess-secret/p1", "origin": "board" },
                { "key": "mesh:node-secret/seat", "origin": "mesh" },
                { "origin": "board", "presence": "departed" },
            ],
            "conflicts": [
                { "certainty": "confirmed",
                  "first": "board:sess-secret/p1", "second": "mesh:node-secret/seat" },
                { "certainty": "potential",
                  "first": "mesh:unlisted-secret/s", "second": "board:sess-secret/p1" },
                { "certainty": "potential", "first": "board:sess-secret/p1", "second": 7 },
            ],
            "threads": [
                { "from": "mesh:node-secret/seat", "to": "board:sess-secret/p1" },
                { "from": "mesh:unlisted-secret/s", "to": "board:sess-secret/p1" },
                { "from": "board:sess-secret/p1", "to": "mesh:unlisted-secret/s" },
            ],
        });
        let out = redact(&[("coop".to_string(), coop)].into_iter().collect());
        let text = serde_json::to_string(&out).unwrap();
        assert!(!text.contains("secret"), "an identity survived: {text}");
        let keys: Vec<&Value> = out["coop"]["workers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| &w["key"])
            .collect();
        assert_eq!(keys, [&json!("w1"), &json!("w2"), &json!("w3")]);
        assert_eq!(out["coop"]["workers"][2]["presence"], "departed");
        assert_eq!(
            out["coop"]["conflicts"],
            json!([{ "certainty": "confirmed", "first": "w1", "second": "w2" }])
        );
        assert_eq!(
            out["coop"]["threads"],
            json!([{ "from": "w2", "to": "w1" }])
        );
    }

    /// No file is no recording; a file that is not a recording, or carries a scene a
    /// recording may not, is an error and never an empty answer.
    #[test]
    fn the_replay_is_the_file_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let absent = replay_at(dir.path()).unwrap();
        assert!(!absent.present && absent.recording.is_none());
        let path = dir.path().join(RECORDING);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert!(replay_at(dir.path()).is_err());
        let redacted = redact(&scenes());
        let mut recording = ObservatoryRecording {
            schema: RECORDING_SCHEMA.into(),
            recorded_at: "2026-10-14T05:00:00Z".into(),
            revision: Some("abc".into()),
            manifest: manifest(&redacted),
            scenes: redacted,
        };
        // the manifest names what was read, the window held and what was removed
        assert_eq!(
            recording.manifest.sources,
            ["mesh.peers", "mesh.events", "blackboard.snapshot"]
        );
        let window = recording.manifest.window.clone().expect("a window");
        assert_eq!(
            (window.events, window.from_lamport, window.to_lamport),
            (2, Some(9), Some(10))
        );
        assert_eq!((window.from_at, window.to_at), (Some(100), Some(101)));
        assert_eq!(recording.manifest.removed.len(), REMOVED.len());
        std::fs::write(&path, serde_json::to_string(&recording).unwrap()).unwrap();
        let read = replay_at(dir.path()).unwrap();
        assert!(read.present);
        assert_eq!(read.recording.as_ref(), Some(&recording));
        // an event without its clock is refused, by name
        let mut partial = recording.clone();
        partial.scenes.get_mut("activity").unwrap()["events"][1]
            .as_object_mut()
            .unwrap()
            .remove("lamport");
        std::fs::write(&path, serde_json::to_string(&partial).unwrap()).unwrap();
        match replay_at(dir.path()) {
            Err(CapabilityError::Internal(m)) => assert!(m.contains("the event e2 "), "{m}"),
            other => panic!("expected a refusal naming e2, got {other:?}"),
        }
        recording.scenes.insert("heartbeat".into(), json!({}));
        std::fs::write(&path, serde_json::to_string(&recording).unwrap()).unwrap();
        assert!(
            replay_at(dir.path()).is_err(),
            "a recording carries mesh scenes only"
        );
    }
}
