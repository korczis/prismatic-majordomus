//! Peers: the clients attached to one shared server. Every MCP session, the owner's
//! stdio one and every one that arrived over HTTP, is a peer from the moment it attaches;
//! `initialize` gives it a name (the client's own `clientInfo`), and `peers.announce`
//! lets it say what it is working on. The board lives in the server's memory and nowhere
//! else: it ends with the process, and nothing here touches the repository.
//!
//! # Why it is in memory and stays there
//!
//! A peer board is about *now*: who is attached, what they said they are doing. Writing it
//! into the repository would make it a record of something that has already stopped being
//! true, and the layer's records are for what survives the session. The board ends with the
//! process, which is exactly right for a fact about the process.
//!
//! # What a peer may say
//!
//! An announcement is informational and enforces nothing. Its whole purpose is that another
//! agent working in the same checkout can read it and choose not to collide — the
//! coordination is between the peers, not imposed by the server.
//!
//! A peer may hold **several claims at once**, each under a name of its own. One connection
//! is not always one piece of work: a session that fans work out to subagents shares its MCP
//! session with all of them, so they are one peer here while being several workers there.
//! Before named claims the board could hold only the last thing said, and each announcement
//! silently erased the one before it — the other peers stopped being told about scope that
//! was still very much being written. Announcing under the same name updates that claim;
//! announcing under a new one leaves the others standing; announcing without a name is the
//! peer's one unnamed claim, which is all a single session ever needs.
//!
//! ```
//! use majordomus_cli::peers::{ClientInfo, PeerBoard, Transport};
//!
//! let board = PeerBoard::new();
//! let id = board.attach(Transport::Stdio);
//! board.identify(&id, ClientInfo::unknown());
//!
//! let announced = board
//!     .announce(&id, "landing the quality gate", vec!["apps/majordomus-cli".into()])
//!     .expect("the peer is attached");
//! assert_eq!(
//!     announced.peer.announcement.as_ref().map(|a| a.intent.as_str()),
//!     Some("landing the quality gate")
//! );
//! assert_eq!(board.list().len(), 1);
//!
//! // a session that ends is no longer counted; what it announced stays readable, so the
//! // next worker can still see the claim and avoid it
//! board.detach(&id);
//! assert_eq!(board.len(), 0);
//! assert!(!board.list()[0].attached);
//! ```

mod activity;

pub use activity::{
    parse_ps, standing, tree_of, Proc, ProcessTable, PsTable, Standing, SAMPLE_EVERY,
};
use activity::{Activity, Probe};

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A peer's identity for the life of the server: `p1`, `p2`, ... in attachment order.
/// `p1` is the session that started the server.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct PeerId(String);

impl PeerId {
    fn new(seq: u64) -> Self {
        PeerId(format!("p{seq}"))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn seq(&self) -> u64 {
        self.0[1..].parse().unwrap_or(u64::MAX)
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a client said about itself in `initialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientInfo {
    /// `clientInfo.name`: `claude-code`, `codex`, `gemini-cli`, whatever the client sends.
    pub name: String,
    /// `clientInfo.version`.
    pub version: String,
    // `default` as well as `skip_serializing_if`: a board is now read back off the wire
    // from a sibling checkout's server, and a field that is skipped when absent must also
    // be accepted when absent, or the peer that omitted it makes the whole board unreadable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// `clientInfo.title`, when the client sends one.
    pub title: Option<String>,
}

impl ClientInfo {
    /// A session that has attached and not yet initialised.
    pub fn unknown() -> Self {
        ClientInfo {
            name: "(not initialized)".into(),
            version: String::new(),
            title: None,
        }
    }

    /// Read `clientInfo` out of `initialize` params; `unknown` when it is missing or holds
    /// nothing a row can show. Every string is cut to a board row at intake — 64 bytes of
    /// name and version, 128 of title, no control or invisible formatting characters —
    /// because on a server bound beyond loopback whoever sends `initialize` is anyone
    /// (I4927).
    ///
    /// ```
    /// use majordomus_cli::peers::{ClientInfo, CLIENT_NAME_MAX, CLIENT_TITLE_MAX};
    /// let long = "é".repeat(4096);
    /// let info = ClientInfo::from_initialize(&serde_json::json!({
    ///     "clientInfo": { "name": long, "version": long, "title": format!("a\nb\u{202e}{long}") }
    /// }));
    /// assert!(info.name.len() <= CLIENT_NAME_MAX && info.version.len() <= CLIENT_NAME_MAX);
    /// let title = info.title.unwrap();
    /// assert!(title.len() <= CLIENT_TITLE_MAX && title.starts_with("abé"), "{title}");
    /// // a name of nothing a row can show is no name
    /// let blank = ClientInfo::from_initialize(&serde_json::json!({
    ///     "clientInfo": { "name": "\u{7}\u{200b}", "version": "1" }
    /// }));
    /// assert_eq!(blank, ClientInfo::unknown());
    /// ```
    pub fn from_initialize(params: &serde_json::Value) -> Self {
        let info = &params["clientInfo"];
        let name = bounded(info["name"].as_str().unwrap_or(""), CLIENT_NAME_MAX);
        let name = name.trim();
        if name.is_empty() {
            return Self::unknown();
        }
        ClientInfo {
            name: name.to_string(),
            version: bounded(info["version"].as_str().unwrap_or(""), CLIENT_NAME_MAX),
            title: info["title"].as_str().map(|t| bounded(t, CLIENT_TITLE_MAX)),
        }
    }
}

/// The most bytes of `clientInfo.name` or `clientInfo.version` the board keeps. The text
/// comes from whoever sent `initialize`, which on a server bound beyond loopback is anyone
/// (I4927); the journal's own bound on a client name is the same 64.
pub const CLIENT_NAME_MAX: usize = 64;

/// The most bytes of `clientInfo.title` the board keeps; the journal's bound on a worker.
pub const CLIENT_TITLE_MAX: usize = 128;

/// `text` cut to at most `max` bytes on a character boundary, with control characters and
/// the invisible formatting characters that reorder or hide text (bidirectional overrides
/// and isolates, zero-width characters, the byte-order mark) removed: what one board row may
/// hold of a string a caller chose. [`ClientInfo::from_initialize`] shows it working.
fn bounded(text: &str, max: usize) -> String {
    let mut out = String::new();
    let invisible = |c: char| {
        matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    for c in text.chars().filter(|c| !c.is_control() && !invisible(*c)) {
        if out.len() + c.len_utf8() > max {
            break;
        }
        out.push(c);
    }
    out
}

/// How a peer reached the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// The owner's own client, on the process's stdin and stdout.
    Stdio,
    /// MCP over HTTP at `/mcp`: a `majordomus mcp` bridge, or a client speaking it directly.
    Http,
}

/// The most characters [`PeerBoard::summary`] keeps of one claim's intent.
pub const SUMMARY_INTENT: usize = 60;

/// The most characters [`PeerBoard::summary`] keeps of a client's name or a claim's name.
pub const SUMMARY_NAME: usize = 32;

/// The most claims [`PeerBoard::summary`] names for one peer; the rest are counted.
pub const SUMMARY_CLAIMS: usize = 3;

/// The most characters [`PeerBoard::summary`] spends on the whole board, before the peers
/// that do not fit are counted rather than named.
pub const SUMMARY_LINE: usize = 600;

/// One claim a peer has made: what it is working on, and where.
///
/// A peer may hold several. The `name` is what tells them apart and what makes announcing
/// again an update rather than a second claim: announce under the same name and the claim
/// is replaced, announce under a new one and the peer now holds both. A peer that never
/// names anything holds exactly one claim, the unnamed one, which is what a single session
/// announcing about itself has always had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Announcement {
    /// What this claim is called, when the peer named it. Absent for a peer's unnamed claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One line: the task or intent, in the peer's words.
    pub intent: String,
    /// Repository-relative paths the peer expects to touch; informational, never enforced here.
    pub scope: Vec<String>,
    /// When it was announced, RFC 3339, UTC.
    pub at: String,
}

/// The key a claim is held under: its name, or the empty string for the unnamed claim.
///
/// Private, because the emptiness is an implementation of "unnamed" and not something a
/// reader of the board should ever see: [`Announcement::name`] is `None` there.
fn claim_key(name: Option<&str>) -> String {
    name.map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Which checkout of the repository a peer is attached to.
///
/// A board is one process's memory and a server serves one checkout, so a peer read from
/// a sibling checkout's server and a peer of this one are otherwise indistinguishable —
/// and worse than indistinguishable, because the ids collide: `p1` is the first session
/// of *every* board, so a repository-wide listing without this field would hold several
/// peers called `p1` and no way to tell them apart. This is the qualification. The
/// worktree path is the durable half of a worker's identity: the peer id is a position on
/// one board and is handed out again after a reconnect (`p3` this morning, `p1` after the
/// bridge re-attached), while the checkout a worker is working in outlives its connection.
///
/// Absent on a peer a server reports about its own board without being asked which
/// checkout that is — `peers.announce` answers about the announcing session and the
/// answer is this server's by construction. The repository-wide listing stamps every
/// peer it gathers, its own included, so that no entry of that answer is unqualified.
///
/// ```
/// use majordomus_cli::peers::PeerCheckout;
/// let c = PeerCheckout {
///     id: "b8293f11".into(),
///     worktree: "/repo-wt/feature/x".into(),
///     branch: Some("feature/x".into()),
///     this_checkout: false,
/// };
/// let v = serde_json::to_value(&c).unwrap();
/// assert_eq!(v["branch"], "feature/x");
/// assert_eq!(v["this_checkout"], false);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PeerCheckout {
    /// The checkout's identity digest, the same value `server.status` reports as
    /// `checkout_id`. One per checkout, never a path, and stable across a restart.
    pub id: String,
    /// Where the checkout is. The one thing on this board that a human can act on
    /// directly, and the one thing that survives a reconnect.
    pub worktree: PathBuf,
    /// The branch checked out there, when it could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Whether this is the checkout of the server answering the call.
    pub this_checkout: bool,
}

/// One peer as the board lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Peer {
    /// `p1`, `p2`, ...
    pub id: PeerId,
    /// The client behind it.
    pub client: ClientInfo,
    /// How it is attached.
    pub transport: Transport,
    /// When it attached, RFC 3339, UTC.
    pub connected_at: String,
    /// Seconds since its last message.
    pub last_seen_seconds_ago: u64,
    /// Seconds since it last did real work — a request other than `ping`, or an
    /// announcement — or absent when it has done none (I3990). `last_seen_seconds_ago`
    /// counts a keep-alive ping as a message, so a session stuck on a permission dialog
    /// behind a bridge that pings every 20 s looks seen forever; this is the number its
    /// mesh claims live by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_seconds_ago: Option<u64>,
    /// Seconds since the peer's client process tree last showed activity (I5055): CPU time
    /// grew or a descendant started between two samples. The second signal beside
    /// `progress_seconds_ago`, for a client that works through shell loops, a long
    /// `git push` or subagents and makes no MCP call. Sampled on read, at most every
    /// [`SAMPLE_EVERY`] per peer, and only for a peer on this host: absent means *not
    /// observed* (another host, no pid, process gone), never zero. A tree sampled once and
    /// quiet since is counted from that first sample and is not activity: see `standing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity_seconds_ago: Option<u64>,
    /// What the two signals say: `working` (progress recent), `busy_silent` (progress stale,
    /// activity recent), `idle` (both stale) or `unobserved` (no activity reading and
    /// progress stale). One stale bound, the mesh's session progress ttl
    /// (`cooperation.session_ttl_seconds`, 600 s by default). Only `idle` is stalled.
    #[serde(default)]
    pub standing: Standing,
    /// Whether the session is still attached. A peer that announced something and then
    /// went away is kept and listed with `attached: false`: what it said it was working on
    /// outlives the connection that said it, because the work does.
    pub attached: bool,
    /// Every claim this peer holds, in name order, the unnamed one first. Empty for a peer
    /// that has announced nothing.
    ///
    /// One connection may be doing several things at once — a session that fans work out to
    /// subagents shares its MCP session with all of them — and before this field the board
    /// could hold only the last thing said, so each announcement silently erased the one
    /// before it and the other peers stopped seeing the rest of the scope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<Announcement>,
    // `default` as well as `skip_serializing_if`, for the reason on `ClientInfo::title`:
    // a peer that has attached and not yet announced serializes without this field, and
    // before the board was gathered off the wire nothing ever read one back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The most recently made of [`Peer::claims`], for a reader that wants one line rather
    /// than all of them. Derived from `claims` and never a second account of it: a peer
    /// holding one claim reports the same thing in both, which is what every peer that does
    /// not name its claims reports.
    pub announcement: Option<Announcement>,
    /// Which checkout of the repository this peer is attached to; see [`PeerCheckout`].
    ///
    /// The board itself never sets it — a board does not know where it is — and it is
    /// stamped by the reader that gathered this peer, which is the one thing that knows
    /// which checkout's server it asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<PeerCheckout>,
    /// Where the worker behind this peer can be reached from outside its connection: its
    /// machine, its process, its provider session and the socket other sessions message it
    /// on; see [`PeerAddress`]. Derived when the peer attached, never announced by hand.
    /// Absent for a client that exposes none of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<PeerAddress>,
}

/// Two peers that claimed the same ground.
///
/// Reported when the second of them announces, so that a collision is known at the moment
/// it is created rather than discovered afterwards in the history of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Overlap {
    /// The other peer.
    pub peer: PeerId,
    /// Whether that peer is still attached. An overlap with a departed peer is a weaker
    /// signal than one with a live session, and the reader is told which it is.
    pub attached: bool,
    /// What it said it was doing.
    pub intent: String,
    /// The claims that meet: one line per pair, `yours` and `theirs`.
    pub paths: Vec<OverlapPath>,
    /// Which checkout the other peer is attached to, when the reader knew.
    ///
    /// The overlap that matters most is the one nobody could see before: two workers in
    /// two worktrees of one repository, each reading a board that held only itself, both
    /// claiming `apps/majordomus-cli/src`. Naming the checkout is what turns "p1 is on
    /// your ground" into something a reader can act on when `p1` is not on this board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<PeerCheckout>,
}

/// One pair of claims that contain one another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OverlapPath {
    /// The path the announcing peer claimed.
    pub yours: String,
    /// The path the other peer claimed.
    pub theirs: String,
}

/// What `announce` answers: the peer as recorded, and who else is on that ground.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Announced {
    /// The peer, with the announcement it just made.
    #[serde(flatten)]
    pub peer: Peer,
    /// Every other peer whose claimed scope meets this one. Empty is the ordinary case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlaps: Vec<Overlap>,
    /// Paths the claim this one replaced had, and this one does not.
    ///
    /// Announcing under a name a peer already used replaces that claim, which is what an
    /// update is. When the replacement is narrower, the peer has just stopped claiming
    /// ground it held a moment ago, and the other peers stop being warned off it. That is
    /// occasionally what was meant and is otherwise a mistake nobody would ever see, so it
    /// is said here, at the moment it happens, rather than left to be discovered in a
    /// collision later. Empty is the ordinary case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<String>,
}

/// Do two claimed paths meet? Equal, or one inside the other.
///
/// Repository-relative, `/`-separated, trailing slashes ignored. `apps` contains
/// `apps/majordomus-cli`; `app` does not, because a claim is a path and not a prefix of a
/// string.
///
/// ```
/// use majordomus_cli::peers::claims_meet;
/// assert!(claims_meet("apps", "apps/majordomus-cli"));
/// assert!(claims_meet("apps/majordomus-cli", "apps"));
/// assert!(claims_meet("docs/", "docs"));
/// assert!(!claims_meet("app", "apps/majordomus-cli"));
/// assert!(!claims_meet("docs", "site"));
/// ```
pub fn claims_meet(a: &str, b: &str) -> bool {
    let (a, b) = (
        a.trim().trim_end_matches('/'),
        b.trim().trim_end_matches('/'),
    );
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || b.starts_with(&format!("{a}/")) || a.starts_with(&format!("{b}/"))
}

// ---------------------------------------------------------------- the address (I3956)

/// Where the worker behind a peer can be reached from outside its MCP connection.
///
/// A board row named a client and a version, and nothing a person or another session could
/// act on: on 2026-10-22 the session running a 33-minute remote `cargo test --doc` could be
/// found only by walking an ssh client's parent chain to a provider pid, its messaging
/// socket, and a start time matched by hand. Every one of those facts is in the environment
/// the provider hands the processes it starts — the MCP server among them — so the address
/// is read from there when the peer attaches, and never asked of the model.
///
/// The provider's messaging *token* is a credential and is never read: the address is where
/// to knock, not the key.
///
/// ```
/// use majordomus_cli::peers::PeerAddress;
/// // a client that exposes nothing still has a machine and a parent process
/// let bare = PeerAddress::from_env(|_| None, Some(4242), "lundra").unwrap();
/// assert_eq!((bare.host.as_str(), bare.pid), ("lundra", Some(4242)));
/// assert!(bare.provider.is_none() && bare.mesh_session().is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PeerAddress {
    /// The provider whose session this is (`claude-code`), when its environment says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The machine the worker runs on.
    pub host: String,
    /// The worker's own process: the provider's pid, not the MCP bridge it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The provider's id for the session, the one its lifecycle hooks are given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The socket other sessions on the same machine message this one through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
}

/// The `_meta` key a bridge carries the address under in the `initialize` it forwards.
pub(crate) const ADDRESS_META: &str = "dev.majordomus/address";

impl PeerAddress {
    /// The address an environment describes. `env` answers a variable by name; `parent` is
    /// the pid of the process that started this one, used when the provider names no pid of
    /// its own; `host` is the machine. `None` only when there is no host to name.
    ///
    /// ```
    /// use majordomus_cli::peers::PeerAddress;
    /// let env = |k: &str| match k {
    ///     "CLAUDE_CODE_SESSION_ID" => Some("s-1".to_string()),
    ///     "CLAUDE_CODE_MESSAGING_TOKEN" => Some("secret".to_string()),
    ///     _ => None,
    /// };
    /// let a = PeerAddress::from_env(env, Some(7), "mac").unwrap();
    /// assert_eq!(a.provider.as_deref(), Some("claude-code"));
    /// assert_eq!(a.pid, Some(7), "no provider pid: the parent is the worker");
    /// assert!(!serde_json::to_string(&a).unwrap().contains("secret"));
    /// ```
    pub fn from_env(
        env: impl Fn(&str) -> Option<String>,
        parent: Option<u32>,
        host: &str,
    ) -> Option<PeerAddress> {
        let host = host.trim();
        if host.is_empty() {
            return None;
        }
        let read = |k: &str| {
            env(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let session = read("CLAUDE_CODE_SESSION_ID");
        let socket = read("CLAUDE_CODE_MESSAGING_SOCKET");
        let claude = session.is_some() || socket.is_some() || read("CLAUDECODE").is_some();
        let pid = read("CLAUDE_PID")
            .and_then(|p| p.parse::<u32>().ok())
            .filter(|p| *p > 1)
            .or(parent.filter(|p| *p > 1));
        Some(PeerAddress {
            provider: claude.then(|| "claude-code".to_string()),
            host: host.to_string(),
            pid,
            session,
            socket,
        })
    }

    /// The address of the worker that started this process: its environment, its parent
    /// and this machine.
    pub(crate) fn of_this_process() -> Option<PeerAddress> {
        Self::from_env(
            |k| std::env::var(k).ok(),
            Some(std::os::unix::process::parent_id()),
            &crate::integration::drain::host(),
        )
    }

    /// The address a bridge carried in `initialize` params, under
    /// `_meta["dev.majordomus/address"]`.
    ///
    /// ```
    /// use majordomus_cli::peers::PeerAddress;
    /// let params = serde_json::json!({ "_meta": { "dev.majordomus/address": { "host": "mac", "pid": 9 } } });
    /// assert_eq!(PeerAddress::from_initialize(&params).unwrap().pid, Some(9));
    /// assert!(PeerAddress::from_initialize(&serde_json::json!({})).is_none());
    /// ```
    pub fn from_initialize(params: &serde_json::Value) -> Option<PeerAddress> {
        serde_json::from_value(params.get("_meta")?.get(ADDRESS_META)?.clone()).ok()
    }

    /// The id this provider session has on the mesh, the one the edit guard judges its
    /// claims under (`<provider>-<session>`): what joins a board row to a mesh session.
    /// `None` unless both the provider and its session id are known.
    ///
    /// ```
    /// use majordomus_cli::peers::PeerAddress;
    /// let env = |k: &str| (k == "CLAUDE_CODE_SESSION_ID").then(|| "s1".to_string());
    /// let a = PeerAddress::from_env(env, Some(7), "mac").unwrap();
    /// assert_eq!(a.mesh_session().as_deref(), Some("claude-code-s1"));
    /// let bare = PeerAddress::from_env(|_| None, Some(7), "mac").unwrap();
    /// assert_eq!(bare.mesh_session(), None);
    /// ```
    pub fn mesh_session(&self) -> Option<String> {
        Some(format!(
            "{}-{}",
            self.provider.as_ref()?,
            self.session.as_ref()?
        ))
    }

    /// One line a person can act on: `claude-code pid 85501 on mac, /tmp/cc-socks/85501.sock`.
    ///
    /// ```
    /// use majordomus_cli::peers::PeerAddress;
    /// let a = PeerAddress::from_env(|_| None, Some(12), "lundra").unwrap();
    /// assert_eq!(a.line(), "pid 12 on lundra");
    /// ```
    pub fn line(&self) -> String {
        let mut out = String::new();
        if let Some(p) = &self.provider {
            out.push_str(p);
            out.push(' ');
        }
        if let Some(pid) = self.pid {
            out.push_str(&format!("pid {pid} "));
        }
        out.push_str(&format!("on {}", self.host));
        if let Some(socket) = &self.socket {
            out.push_str(&format!(", {socket}"));
        }
        out
    }
}

/// Put the address of the worker that started this process into an `initialize` message's
/// params, under `_meta["dev.majordomus/address"]`, unless the client already put one there.
///
/// ```
/// use majordomus_cli::peers::{with_address, PeerAddress};
/// let a = PeerAddress::from_env(|_| None, Some(3), "mac").unwrap();
/// let mut init = serde_json::json!({ "method": "initialize", "params": { "clientInfo": { "name": "x" } } });
/// with_address(&mut init, &a);
/// assert_eq!(PeerAddress::from_initialize(&init["params"]), Some(a));
/// ```
pub fn with_address(message: &mut serde_json::Value, address: &PeerAddress) {
    let Some(params) = message.get_mut("params").and_then(|p| p.as_object_mut()) else {
        return;
    };
    let meta = params
        .entry("_meta")
        .or_insert_with(|| serde_json::Value::Object(Default::default()));
    // an address always serialises (string keys, plain values); a `_meta` that is not an
    // object is left as the client sent it
    if let (Some(meta), Ok(v)) = (meta.as_object_mut(), serde_json::to_value(address)) {
        meta.entry(ADDRESS_META).or_insert(v);
    }
}

struct Slot {
    client: ClientInfo,
    transport: Transport,
    connected_at: SystemTime,
    last_seen: Instant,
    /// When it last did real work: see [`Peer::progress_seconds_ago`].
    last_progress: Option<Instant>,
    /// What its client's process tree showed, sampled on read (I5055).
    activity: Activity,
    departed: bool,
    /// Where the worker can be reached, once its client said so (I3956).
    address: Option<PeerAddress>,
    /// The peer's claims, by [`claim_key`]. A `BTreeMap` rather than a `Vec` because
    /// announcing under a name a peer already used must replace that claim and not append
    /// a second one — idempotence is the map, not a search.
    claims: BTreeMap<String, Announcement>,
    /// Whether the session was opened by a caller on another host: a stranger to this
    /// machine, whose board row is never projected into the journal this node signs
    /// (I4927).
    remote: bool,
}

impl Slot {
    /// The claims, in name order, the unnamed one first.
    fn claims(&self) -> Vec<Announcement> {
        self.claims.values().cloned().collect()
    }

    /// The most recently made claim, which is what a one-line reader wants.
    fn latest(&self) -> Option<Announcement> {
        self.claims.values().max_by(|a, b| a.at.cmp(&b.at)).cloned()
    }
}

/// How many departed peers the board keeps. A retained announcement is the whole point —
/// a long session that reconnects must not vanish from the board — but a server that ran
/// all day must not accumulate every connection it ever saw either, so the oldest departed
/// slot is dropped past this. Attached peers are never dropped.
const RETAINED: usize = 32;

/// The peers of one server process.
#[derive(Default)]
pub struct PeerBoard {
    next: AtomicU64,
    slots: Mutex<BTreeMap<u64, Slot>>,
    probe: Probe,
}

impl fmt::Debug for PeerBoard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PeerBoard")
            .field("peers", &self.len())
            .finish()
    }
}

impl PeerBoard {
    /// An empty board.
    pub fn new() -> Self {
        Self::default()
    }

    /// A session attached; it has no name until [`PeerBoard::identify`].
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let a = board.attach(Transport::Stdio);
    /// let b = board.attach(Transport::Http);
    /// assert_eq!((a.as_str(), b.as_str()), ("p1", "p2"));
    /// board.detach(&a);
    /// assert_eq!(board.list().len(), 1);
    /// ```
    pub fn attach(&self, transport: Transport) -> PeerId {
        self.attach_from(transport, false)
    }

    /// A session opened by a caller on another host (ADR 0126): listed like any other, and
    /// never projected into the journal this node signs, because nothing it says about
    /// itself is something this node can vouch for (I4927).
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let local = board.attach(Transport::Http);
    /// let stranger = board.attach_remote(Transport::Http);
    /// assert!(!board.is_remote(&local));
    /// assert!(board.is_remote(&stranger));
    /// assert_eq!(board.list().len(), 2, "both are listed");
    /// board.detach(&stranger);
    /// assert!(!board.is_remote(&stranger), "an id the board no longer holds is nobody");
    /// ```
    pub fn attach_remote(&self, transport: Transport) -> PeerId {
        self.attach_from(transport, true)
    }

    /// Whether `id` was opened by a caller on another host; `false` for an id the board
    /// does not hold.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let stdio = board.attach(Transport::Stdio);
    /// let remote = board.attach_remote(Transport::Http);
    /// assert!(!board.is_remote(&stdio) && board.is_remote(&remote));
    /// let other = PeerBoard::new();
    /// assert!(!other.is_remote(&remote), "another board does not hold it");
    /// ```
    pub fn is_remote(&self, id: &PeerId) -> bool {
        self.lock().get(&id.seq()).is_some_and(|s| s.remote)
    }

    /// Whether `id` is a session this machine opened and the board still holds: the
    /// fail-closed question a reader asks before it vouches for a row. An id the board no
    /// longer holds is not local — a stranger's session that is closed while a reader walks
    /// a snapshot of the board must not read as this machine's (I4927).
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let mine = board.attach(Transport::Http);
    /// let stranger = board.attach_remote(Transport::Http);
    /// assert!(board.is_local(&mine) && !board.is_local(&stranger));
    /// board.detach(&mine);
    /// assert!(!board.is_local(&mine), "gone is not local");
    /// ```
    pub fn is_local(&self, id: &PeerId) -> bool {
        self.lock().get(&id.seq()).is_some_and(|s| !s.remote)
    }

    fn attach_from(&self, transport: Transport, remote: bool) -> PeerId {
        let seq = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        self.lock().insert(
            seq,
            Slot {
                client: ClientInfo::unknown(),
                transport,
                connected_at: SystemTime::now(),
                last_seen: Instant::now(),
                last_progress: None,
                activity: Activity::default(),
                departed: false,
                address: None,
                claims: BTreeMap::new(),
                remote,
            },
        );
        crate::change::BLACKBOARD.advance();
        PeerId::new(seq)
    }

    /// The client behind a peer, from its `initialize`.
    pub fn identify(&self, id: &PeerId, client: ClientInfo) {
        if let Some(s) = self.lock().get_mut(&id.seq()) {
            s.client = client;
            crate::change::BLACKBOARD.advance();
            s.last_seen = Instant::now();
        }
    }

    /// Where the worker behind a peer can be reached, derived when it attached (I3956).
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerAddress, PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let id = board.attach(Transport::Http);
    /// let env = |k: &str| match k {
    ///     "CLAUDE_CODE_SESSION_ID" => Some("877e4b89-549b".to_string()),
    ///     "CLAUDE_CODE_MESSAGING_SOCKET" => Some("/tmp/cc-socks/85501.sock".to_string()),
    ///     "CLAUDE_PID" => Some("85501".to_string()),
    ///     _ => None,
    /// };
    /// board.locate(&id, PeerAddress::from_env(env, None, "mac").unwrap());
    /// let listed = board.get(&id).unwrap();
    /// let address = listed.address.expect("the board row carries the address");
    /// assert_eq!(address.socket.as_deref(), Some("/tmp/cc-socks/85501.sock"));
    /// assert_eq!(address.mesh_session().as_deref(), Some("claude-code-877e4b89-549b"));
    /// ```
    pub fn locate(&self, id: &PeerId, address: PeerAddress) {
        if let Some(s) = self.lock().get_mut(&id.seq()) {
            s.address = Some(address);
        }
    }

    /// [`PeerBoard::locate`] when there is an address: a process whose machine has no name
    /// ([`PeerAddress::of_this_process`] answers `None`) leaves the row as it is.
    pub(crate) fn locate_known(&self, id: &PeerId, address: Option<PeerAddress>) {
        if let Some(address) = address {
            self.locate(id, address);
        }
    }

    /// A message arrived from this peer.
    pub fn touch(&self, id: &PeerId) {
        if let Some(s) = self.lock().get_mut(&id.seq()) {
            s.last_seen = Instant::now();
        }
    }

    /// This peer did real work: a request that is not a keep-alive (I3990). It is what the
    /// peer's mesh claims live by, and it is never set by a `ping` — a bridge pings every
    /// 20 s whether or not anybody is answering the dialog in front of its client.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let p = board.attach(Transport::Http);
    /// board.touch(&p);
    /// assert_eq!(board.get(&p).unwrap().progress_seconds_ago, None, "seen is not progress");
    /// assert!(board.progressed_at(&p).is_none());
    /// board.progress(&p);
    /// assert_eq!(board.get(&p).unwrap().progress_seconds_ago, Some(0));
    /// assert!(board.progressed_at(&p).is_some());
    /// ```
    pub fn progress(&self, id: &PeerId) {
        if let Some(s) = self.lock().get_mut(&id.seq()) {
            let now = Instant::now();
            s.last_seen = now;
            s.last_progress = Some(now);
        }
    }

    /// When this peer last did real work, on this process's clock; `None` for a peer that
    /// has done none, or is not on the board.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let p = board.attach(Transport::Http);
    /// assert!(board.progressed_at(&p).is_none(), "attached is not progress");
    /// board.progress(&p);
    /// assert!(board.progressed_at(&p).is_some());
    /// ```
    pub fn progressed_at(&self, id: &PeerId) -> Option<Instant> {
        self.lock().get(&id.seq()).and_then(|s| s.last_progress)
    }

    /// Record a peer's unnamed claim, and answer with who else is on that ground.
    ///
    /// This is the whole of what a session announcing about itself needs, and it is what
    /// announcing has always meant: the peer holds one claim and each announcement replaces
    /// it. A connection doing several things at once wants [`PeerBoard::announce_claim`].
    ///
    /// `None` when the id is not attached. The overlap is computed here, under the same
    /// lock as the write, so that two peers announcing at once cannot both be told they
    /// are alone.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let a = board.attach(Transport::Stdio);
    /// let b = board.attach(Transport::Http);
    /// board.announce(&a, "the ordering rule", vec!["apps/majordomus-cli/src".into()]);
    /// let second = board
    ///     .announce(&b, "the release model", vec!["apps/majordomus-cli/src/release".into()])
    ///     .unwrap();
    /// assert_eq!(second.overlaps.len(), 1, "a claim inside another claim is an overlap");
    /// assert_eq!(second.overlaps[0].intent, "the ordering rule");
    ///
    /// // announcing again, narrower: the peer is told what it stopped claiming
    /// let again = board.announce(&b, "the release model", vec![]).unwrap();
    /// assert_eq!(again.released, vec!["apps/majordomus-cli/src/release".to_string()]);
    /// ```
    pub fn announce(&self, id: &PeerId, intent: &str, scope: Vec<String>) -> Option<Announced> {
        self.announce_claim(id, None, intent, scope)
    }

    /// The same, naming which of the peer's claims this is.
    ///
    /// `None` is [`PeerBoard::announce`]: the peer's one unnamed claim. Every other value
    /// is a claim of its own, held beside the rest until it is announced again under the
    /// same name.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let fleet = board.attach(Transport::Http);
    /// board.announce(&fleet, "the whole mandate", vec!["docs".into()]);
    /// let named = board
    ///     .announce_claim(&fleet, Some("worker-a"), "the guard", vec![".claude".into()])
    ///     .unwrap();
    /// assert_eq!(named.peer.claims.len(), 2, "the unnamed claim still stands");
    /// assert_eq!(named.peer.claims[1].name.as_deref(), Some("worker-a"));
    /// ```
    pub fn announce_claim(
        &self,
        id: &PeerId,
        claim: Option<&str>,
        intent: &str,
        scope: Vec<String>,
    ) -> Option<Announced> {
        let announced = self.announce_locked(id, claim, intent, scope);
        if announced.is_some() {
            if claim.is_some() {
                self.drop_repeated_departures(id);
            }
            crate::change::BLACKBOARD.advance();
        }
        announced
    }

    fn announce_locked(
        &self,
        id: &PeerId,
        claim: Option<&str>,
        intent: &str,
        scope: Vec<String>,
    ) -> Option<Announced> {
        let mut slots = self.lock();
        if !slots.contains_key(&id.seq()) {
            return None;
        }
        let overlaps = overlaps_against(&slots, id.seq(), &scope);
        let key = claim_key(claim);
        let s = slots.get_mut(&id.seq())?;
        s.last_seen = Instant::now();
        // saying what one is doing is doing something: an announcement is progress (I3990)
        s.last_progress = Some(s.last_seen);
        s.departed = false;
        let released = s
            .claims
            .get(&key)
            .map(|old| {
                old.scope
                    .iter()
                    .filter(|held| !scope.iter().any(|now| claims_meet(held, now)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        s.claims.insert(
            key.clone(),
            Announcement {
                name: (!key.is_empty()).then(|| key.clone()),
                intent: intent.to_string(),
                scope,
                at: rfc3339(SystemTime::now()),
            },
        );
        Some(Announced {
            peer: peer(id.seq(), s, self.probe.stale),
            overlaps,
            released,
        })
    }

    /// Every pair of claims that meet, each pair once, in peer order.
    ///
    /// A peer holding several claims is asked about each of them, so two connections that
    /// collide on two different claims are reported twice, with the intent of each. That is
    /// the answer a reader wants: it is not "these two sessions overlap" but "these two
    /// pieces of work overlap", and the intent says which.
    pub fn overlaps(&self) -> Vec<Overlap> {
        overlaps_among(&self.list())
    }

    /// One peer, as listed.
    pub fn get(&self, id: &PeerId) -> Option<Peer> {
        self.lock()
            .get(&id.seq())
            .map(|s| peer(id.seq(), s, self.probe.stale))
    }

    /// The session ended.
    ///
    /// A peer that announced something is kept and marked departed rather than removed:
    /// what a session said it was working on is a fact about the repository, and it does
    /// not stop being true because a socket closed. A peer that never announced leaves
    /// nothing behind. The oldest departed slot past `RETAINED` is dropped.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Transport};
    /// let board = PeerBoard::new();
    /// let quiet = board.attach(Transport::Http);
    /// let spoken = board.attach(Transport::Http);
    /// board.announce(&spoken, "the ordering rule", vec!["apps".into()]);
    /// board.detach(&quiet);
    /// board.detach(&spoken);
    /// assert_eq!(board.len(), 0, "neither is attached any more");
    /// let listed = board.list();
    /// assert_eq!(listed.len(), 1, "the one that said something is still on the board");
    /// assert!(!listed[0].attached);
    /// assert_eq!(listed[0].announcement.as_ref().unwrap().intent, "the ordering rule");
    /// ```
    pub fn detach(&self, id: &PeerId) {
        self.detach_locked(id);
        crate::change::BLACKBOARD.advance();
    }

    fn detach_locked(&self, id: &PeerId) {
        let mut slots = self.lock();
        match slots.get_mut(&id.seq()) {
            Some(s) if !s.claims.is_empty() => s.departed = true,
            _ => {
                slots.remove(&id.seq());
                return;
            }
        }
        let departed: Vec<u64> = slots
            .iter()
            .filter(|(_, s)| s.departed)
            .map(|(seq, _)| *seq)
            .collect();
        for seq in departed
            .iter()
            .take(departed.len().saturating_sub(RETAINED))
        {
            slots.remove(seq);
        }
    }

    /// Drop the departed slots that `id` has just made redundant by announcing (I4227).
    ///
    /// A client that re-attaches on a timer and announces the same named claim each time
    /// (the ChatGPT bridge, every ten minutes) is one worker, but it left a departed slot
    /// behind at every reconnect: on 2026-10-25 all [`RETAINED`] slots of the primary
    /// checkout's board were copies of that one bridge, so every real session that
    /// departed lost its retained announcement at once — the very thing retention keeps.
    ///
    /// A departed slot is the same worker when it has the announcer's client name and
    /// address (both absent counts as the same), and it is redundant when every one of its
    /// claims is a named claim the announcer now holds under the same name. A slot that
    /// says anything more — an unnamed claim, or a name the announcer does not hold — is
    /// kept, and so is another session that happens to use the same claim name, because
    /// its address differs.
    fn drop_repeated_departures(&self, id: &PeerId) {
        let mut slots = self.lock();
        let Some(me) = slots.get(&id.seq()) else {
            return;
        };
        let (client, address) = (me.client.name.clone(), me.address.clone());
        let held: Vec<String> = me.claims.keys().cloned().collect();
        slots.retain(|seq, s| {
            let repeats = *seq != id.seq()
                && s.departed
                && s.client.name == client
                && s.address == address
                && s.claims.keys().all(|k| !k.is_empty() && held.contains(k));
            !repeats
        });
    }

    /// Every peer, in attachment order. Reading the board is where the activity of each
    /// local peer's process tree is sampled (I5055), throttled per peer.
    ///
    /// ```
    /// use majordomus_cli::peers::{PeerBoard, Standing, Transport};
    /// let board = PeerBoard::new();
    /// let p = board.attach(Transport::Http);
    /// let listed = board.list();
    /// assert_eq!(listed[0].activity_seconds_ago, None, "no address: not observed, not 0");
    /// assert_eq!(listed[0].standing, Standing::Unobserved);
    /// board.progress(&p);
    /// assert_eq!(board.list()[0].standing, Standing::Working);
    /// ```
    pub fn list(&self) -> Vec<Peer> {
        self.sample();
        self.lock()
            .iter()
            .map(|(seq, s)| peer(*seq, s, self.probe.stale))
            .collect()
    }

    /// A board that probes through `table`, counts `host` as this machine, samples a peer at
    /// most every `every` and calls progress older than `stale` stale.
    ///
    /// ```
    /// use std::time::Duration;
    /// use majordomus_cli::peers::{PeerBoard, PsTable};
    /// let board = PeerBoard::with_probe(PsTable, "mac", Duration::from_secs(15), Duration::from_secs(600));
    /// assert!(board.list().is_empty());
    /// ```
    pub fn with_probe(
        table: impl ProcessTable + 'static,
        host: &str,
        every: Duration,
        stale: Duration,
    ) -> Self {
        PeerBoard {
            probe: Probe {
                table: Box::new(table),
                host: Some(host.to_string()),
                every,
                stale,
            },
            ..Self::default()
        }
    }

    /// Sample every due local peer from one process-table snapshot, taken outside the lock.
    fn sample(&self) {
        let now = Instant::now();
        let due: Vec<(u64, u32)> = self
            .lock()
            .iter()
            .filter(|(_, s)| !s.remote && !s.departed)
            .filter(|(_, s)| {
                s.activity
                    .sampled
                    .is_none_or(|t| now.duration_since(t) >= self.probe.every)
            })
            .filter_map(|(seq, s)| {
                let a = s.address.as_ref()?;
                self.probe.is_local(&a.host).then_some((*seq, a.pid?))
            })
            .collect();
        if due.is_empty() {
            return;
        }
        let table = self.probe.table.snapshot();
        let mut slots = self.lock();
        for (seq, pid) in due {
            if let (Some(s), Some(table)) = (slots.get_mut(&seq), &table) {
                s.activity.observe(tree_of(table, pid), now);
            }
        }
    }

    /// How many peers are attached. A departed peer whose announcement the board kept is
    /// listed but not counted: the count is what the lifecycle asks, and the lifecycle
    /// asks who is here now.
    pub fn len(&self) -> usize {
        self.lock().values().filter(|s| !s.departed).count()
    }

    /// Nobody attached?
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The peers, one bounded line, for a log or the `initialize` instructions.
    ///
    /// Bounded because a client cuts the instructions it is handed: on 2026-10-22 five
    /// peers with twenty claims made this line about 6 kB, Claude Code cut the
    /// instructions inside it, and the sentences after it — the ones about the caller
    /// itself — never reached the caller. Each claim keeps its name and the first
    /// [`SUMMARY_INTENT`] characters of its intent, each peer at most [`SUMMARY_CLAIMS`]
    /// claims, and the line at most [`SUMMARY_LINE`] characters; what is past a bound is
    /// counted, and `majordomus_peers` carries every word of it.
    pub fn summary(&self) -> String {
        use crate::environment::text::truncate;
        // a stranger's row is not named to this machine's agents: its name is text a caller
        // on another host chose, and the summary is read into their instructions (I4927)
        let peers: Vec<Peer> = self
            .list()
            .into_iter()
            .filter(|p| self.is_local(&p.id))
            .collect();
        if peers.is_empty() {
            return "none".into();
        }
        let mut line = String::new();
        for (i, p) in peers.iter().enumerate() {
            // a client and a claim name are the peer's own words too, and cut like them
            let client = truncate(&p.client.name, SUMMARY_NAME);
            let entry = if p.claims.is_empty() {
                format!("{} {client} ({:?})", p.id, p.transport)
            } else {
                let mut claims = p
                    .claims
                    .iter()
                    .take(SUMMARY_CLAIMS)
                    .map(|a| {
                        let intent = truncate(a.intent.trim(), SUMMARY_INTENT);
                        match &a.name {
                            Some(n) => format!("{}: {intent}", truncate(n, SUMMARY_NAME)),
                            None => intent,
                        }
                    })
                    .collect::<Vec<_>>();
                if p.claims.len() > SUMMARY_CLAIMS {
                    claims.push(format!("{} more", p.claims.len() - SUMMARY_CLAIMS));
                }
                format!(
                    "{} {client} ({:?}: {})",
                    p.id,
                    p.transport,
                    claims.join(" | ")
                )
            };
            let sep = if line.is_empty() { "" } else { "; " };
            if line.chars().count() + sep.len() + entry.chars().count() > SUMMARY_LINE {
                line.push_str(&format!(
                    "{sep}{} more peer(s), every claim in full: majordomus_peers",
                    peers.len() - i
                ));
                break;
            }
            line.push_str(sep);
            line.push_str(&entry);
        }
        line
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn peer(seq: u64, s: &Slot, stale: Duration) -> Peer {
    let progress = s.last_progress.map(|t| t.elapsed().as_secs());
    let (activity, grew) = s.activity.reading();
    Peer {
        id: PeerId::new(seq),
        client: s.client.clone(),
        transport: s.transport,
        connected_at: rfc3339(s.connected_at),
        last_seen_seconds_ago: s.last_seen.elapsed().as_secs(),
        progress_seconds_ago: progress,
        activity_seconds_ago: activity,
        standing: standing(progress, activity, grew, stale.as_secs()),
        attached: !s.departed,
        claims: s.claims(),
        announcement: s.latest(),
        // a board does not know which checkout it is the board of; whoever gathered this
        // peer stamps it (`peers.list`), because that is the reader that asked a server
        checkout: None,
        address: s.address.clone(),
    }
}

/// Every pair of claims that meet among an arbitrary set of peers, each pair once.
///
/// The listing side of the overlap question, and the only account of it: [`PeerBoard::overlaps`]
/// is this function over its own peers, and the repository-wide listing is this function
/// over the peers of every checkout's board. They cannot drift into two answers, and a
/// collision between two worktrees is found by exactly the algorithm that found a
/// collision between two sessions of one — which is the whole point, because until the
/// board became repository-wide the second kind was the only kind anyone could see.
///
/// A pair is reported once, against the later peer of the two, naming the earlier one:
/// `yours` is the later peer's path and `theirs` the earlier's, and [`Overlap::peer`]
/// with [`Overlap::checkout`] says who and where the earlier one is. Peers are paired by
/// position, never by [`PeerId`], because ids are unique to one board and a gathered list
/// holds a `p1` per checkout.
///
/// ```
/// use majordomus_cli::peers::{overlaps_among, PeerBoard, Transport};
/// let board = PeerBoard::new();
/// let a = board.attach(Transport::Stdio);
/// let b = board.attach(Transport::Http);
/// board.announce(&a, "the ordering rule", vec!["apps/majordomus-cli/src".into()]);
/// board.announce(&b, "the release model", vec!["apps/majordomus-cli/src/release".into()]);
/// let found = overlaps_among(&board.list());
/// assert_eq!(found.len(), 1);
/// assert_eq!(found[0].peer.as_str(), "p1", "reported against the later peer, naming the earlier");
/// assert_eq!(found[0].paths[0].yours, "apps/majordomus-cli/src/release");
/// assert_eq!(found[0].paths[0].theirs, "apps/majordomus-cli/src");
/// // and it is the same answer the board gives about itself
/// assert_eq!(board.overlaps(), found);
/// ```
pub fn overlaps_among(peers: &[Peer]) -> Vec<Overlap> {
    let mut out = Vec::new();
    for (i, later) in peers.iter().enumerate() {
        for mine in &later.claims {
            for earlier in peers.iter().take(i) {
                for theirs in &earlier.claims {
                    let mut paths: Vec<OverlapPath> = Vec::new();
                    for yours in &mine.scope {
                        for their in &theirs.scope {
                            if claims_meet(yours, their) {
                                paths.push(OverlapPath {
                                    yours: yours.clone(),
                                    theirs: their.clone(),
                                });
                            }
                        }
                    }
                    if !paths.is_empty() {
                        out.push(Overlap {
                            peer: earlier.id.clone(),
                            attached: earlier.attached,
                            intent: theirs.intent.clone(),
                            paths,
                            checkout: earlier.checkout.clone(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// Every claim of every peer other than `seq` whose scope meets `scope`.
///
/// One entry per claim, not per peer: a connection holding two claims that both meet this
/// scope is two entries, because they are two pieces of work and the reader needs the
/// intent of each to know which one to talk about.
fn overlaps_against(slots: &BTreeMap<u64, Slot>, seq: u64, scope: &[String]) -> Vec<Overlap> {
    let mut out = Vec::new();
    for (other, s) in slots.iter() {
        if *other == seq {
            continue;
        }
        for theirs in s.claims.values() {
            let mut paths: Vec<OverlapPath> = Vec::new();
            for mine in scope {
                for path in &theirs.scope {
                    if claims_meet(mine, path) {
                        paths.push(OverlapPath {
                            yours: mine.clone(),
                            theirs: path.clone(),
                        });
                    }
                }
            }
            if !paths.is_empty() {
                out.push(Overlap {
                    peer: PeerId::new(*other),
                    attached: !s.departed,
                    intent: theirs.intent.clone(),
                    paths,
                    // this board's own peers: the caller is on this checkout too, and the
                    // one answer that gathers several boards stamps them all itself
                    checkout: None,
                });
            }
        }
    }
    out
}

/// Seconds since the epoch of `YYYY-MM-DDTHH:MM:SSZ`, the one shape [`rfc3339`] writes, and
/// its inverse. Anything else is `None`: a reader that guessed at other shapes would turn a
/// malformed time into a plausible one.
///
/// ```
/// use std::time::{Duration, UNIX_EPOCH};
/// use majordomus_cli::peers::{parse_rfc3339, rfc3339};
/// assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
/// let t = UNIX_EPOCH + Duration::from_secs(1_788_000_000);
/// assert_eq!(parse_rfc3339(&rfc3339(t)), Some(1_788_000_000));
/// assert_eq!(parse_rfc3339("2026-08-29T10:40:00+02:00"), None);
/// ```
pub fn parse_rfc3339(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[19] != b'Z' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    // days-from-civil, Howard Hinnant's algorithm: the inverse of the one rfc3339 uses
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + se).ok()
}

/// A `SystemTime` as RFC 3339 in UTC, to the second (`2026-09-05T12:34:56Z`).
///
/// ```
/// use std::time::{Duration, UNIX_EPOCH};
/// use majordomus_cli::peers::rfc3339;
/// assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00Z");
/// assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_secs(1_788_000_000)), "2026-08-29T10:40:00Z");
/// ```
pub fn rfc3339(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil-from-days, Howard Hinnant's algorithm
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    format!("{y:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// The inverse of [`rfc3339`]: `2026-08-29T10:40:00Z` back to Unix seconds.
///
/// It lives beside the formatter because the two are one thing, and a repository that had
/// the one without the other grew a second parser every time somebody needed to compare two
/// recorded instants. Strict about the shape it accepts — exactly `YYYY-MM-DDTHH:MM:SSZ`,
/// which is the only shape this tool writes — because a lenient parser that guessed at a
/// half-recognised string would answer `None` for a *malformed* timestamp and a plausible
/// number for a *different* one, and only the first of those is safe.
///
/// `None` is the honest answer for anything else, and the caller's job is to report it as
/// unjudgeable rather than as fresh: an episode whose evidence cannot be read as a time is
/// one a recovery sweep must skip and count, never one it may sweep.
///
/// ```
/// use majordomus_cli::peers::{epoch_seconds, rfc3339};
/// use std::time::{Duration, UNIX_EPOCH};
///
/// assert_eq!(epoch_seconds("1970-01-01T00:00:00Z"), Some(0));
/// assert_eq!(epoch_seconds("2026-08-29T10:40:00Z"), Some(1_788_000_000));
/// assert_eq!(epoch_seconds("not a timestamp"), None);
/// assert_eq!(epoch_seconds("2026-08-29 10:40:00Z"), None, "the T is not optional");
/// assert_eq!(epoch_seconds("2026-08-29T10:40:00+02:00"), None, "UTC or nothing");
///
/// // and it round-trips with the formatter it is the inverse of
/// for secs in [0u64, 1, 1_788_000_000, 2_000_000_000] {
///     let text = rfc3339(UNIX_EPOCH + Duration::from_secs(secs));
///     assert_eq!(epoch_seconds(&text), Some(secs as i64), "{text}");
/// }
/// ```
pub fn epoch_seconds(ts: &str) -> Option<i64> {
    let b = ts.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let n = |from: usize, to: usize| -> Option<i64> {
        let part = ts.get(from..to)?;
        part.bytes().all(|c| c.is_ascii_digit()).then_some(())?;
        part.parse::<i64>().ok()
    };
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hh, mm, ss) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    // days-from-civil, Howard Hinnant's algorithm — the inverse of the civil-from-days
    // above, so the two agree by construction rather than by two tables being kept level.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address is read from what the provider hands its processes (I3956): the session,
    /// the socket and the provider's pid, and never its messaging token. A provider pid that
    /// cannot be parsed, or names init, gives way to the parent; with neither there is no pid.
    #[test]
    fn an_address_is_derived_from_the_providers_environment_and_never_carries_its_token() {
        let env = |k: &str| match k {
            "CLAUDECODE" => Some("1".to_string()),
            "CLAUDE_CODE_SESSION_ID" => Some(" 877e4b89 ".to_string()),
            "CLAUDE_CODE_MESSAGING_SOCKET" => Some("/tmp/cc-socks/24025.sock".to_string()),
            "CLAUDE_CODE_MESSAGING_TOKEN" => Some("never-on-the-board".to_string()),
            "CLAUDE_PID" => Some("24025".to_string()),
            _ => None,
        };
        let a = PeerAddress::from_env(env, Some(99), "mac").unwrap();
        assert_eq!(a.provider.as_deref(), Some("claude-code"));
        assert_eq!(a.session.as_deref(), Some("877e4b89"), "trimmed");
        assert_eq!(a.pid, Some(24025), "the provider's pid, not the parent's");
        assert_eq!(a.mesh_session().as_deref(), Some("claude-code-877e4b89"));
        assert_eq!(
            a.line(),
            "claude-code pid 24025 on mac, /tmp/cc-socks/24025.sock"
        );
        let text = serde_json::to_string(&a).unwrap();
        assert!(!text.contains("never-on-the-board"), "{text}");
        assert!(!text.contains("TOKEN"), "{text}");

        let garbled = |k: &str| (k == "CLAUDE_PID").then(|| "not-a-pid".to_string());
        assert_eq!(
            PeerAddress::from_env(garbled, Some(5), "h").unwrap().pid,
            Some(5)
        );
        let init = |k: &str| (k == "CLAUDE_PID").then(|| "1".to_string());
        assert_eq!(PeerAddress::from_env(init, Some(1), "h").unwrap().pid, None);
        assert!(PeerAddress::from_env(|_| None, Some(5), "  ").is_none());
    }

    /// A located peer is listed with its address, keeps it when it departs (the work it
    /// announced outlives the connection, and so must the way to reach whoever did it), and
    /// the address survives the wire a sibling board is read over.
    #[test]
    fn a_located_peer_is_listed_with_its_address_and_keeps_it_when_it_departs() {
        let board = PeerBoard::new();
        let unlocated = board.attach(Transport::Http);
        let located = board.attach(Transport::Http);
        let address = PeerAddress::from_env(|_| None, Some(4242), "lundra").unwrap();
        board.locate(&located, address.clone());
        board.locate(&PeerId::new(77), address.clone());
        board.announce(&located, "a remote derive", vec!["apps".into()]);
        let listed = board.list();
        assert_eq!(listed.len(), 2, "locating an unknown peer adds nobody");
        assert!(listed[0].address.is_none());
        let text = serde_json::to_string(&listed[0]).unwrap();
        assert!(!text.contains("address"), "{text}");
        assert_eq!(listed[1].address.as_ref(), Some(&address));
        board.detach(&unlocated);
        board.detach(&located);
        let gone = &board.list()[0];
        assert!(!gone.attached);
        assert_eq!(gone.address.as_ref(), Some(&address));
        let back: Peer = serde_json::from_str(&serde_json::to_string(gone).unwrap()).unwrap();
        assert_eq!(&back, gone);
    }

    /// A process that has no address (its machine has no name) leaves its row unlocated; one
    /// that has one is located as `locate` would.
    #[test]
    fn locating_with_no_address_leaves_the_row_as_it_is() {
        let board = PeerBoard::new();
        let peer = board.attach(Transport::Stdio);
        board.locate_known(&peer, None);
        assert!(board.list()[0].address.is_none());
        let address = PeerAddress::from_env(|_| None, Some(9), "mac").unwrap();
        board.locate_known(&peer, Some(address.clone()));
        assert_eq!(board.list()[0].address.as_ref(), Some(&address));
        assert_eq!(PeerAddress::from_env(|_| None, Some(9), "  "), None);
    }

    /// The address a bridge carries is put into `initialize` params once: a client that
    /// already carried one keeps its own, and params that are not an object are left alone.
    #[test]
    fn with_address_stamps_initialize_params_once() {
        let mine = PeerAddress::from_env(|_| None, Some(3), "mac").unwrap();
        let theirs = PeerAddress::from_env(|_| None, Some(4), "other").unwrap();
        let mut init = serde_json::json!({ "method": "initialize", "params": {} });
        with_address(&mut init, &theirs);
        with_address(&mut init, &mine);
        assert_eq!(PeerAddress::from_initialize(&init["params"]), Some(theirs));
        let mut odd = serde_json::json!({ "method": "initialize", "params": [1] });
        with_address(&mut odd, &mine);
        assert_eq!(odd["params"], serde_json::json!([1]));
        let mut bare = serde_json::json!({ "method": "initialize" });
        with_address(&mut bare, &mine);
        assert!(bare.get("params").is_none());
        let wrong = serde_json::json!({ "_meta": { "dev.majordomus/address": "a string" } });
        assert!(PeerAddress::from_initialize(&wrong).is_none());
    }

    /// The machine's own address is derived from this process, never empty.
    #[test]
    fn this_process_has_an_address() {
        let a = PeerAddress::of_this_process().expect("a host");
        assert!(!a.host.is_empty());
        assert!(a.pid.is_some(), "a test runs under some parent");
    }

    /// An address names only what it knows: with no provider or no session there is no mesh
    /// session to join, and its line leaves out the provider, the pid and the socket it lacks.
    #[test]
    fn an_address_without_a_provider_session_pid_or_socket_says_only_what_it_has() {
        let bare = PeerAddress {
            provider: None,
            host: "mac".into(),
            pid: None,
            session: Some("s1".into()),
            socket: None,
        };
        assert_eq!(bare.mesh_session(), None, "no provider, no mesh session");
        assert_eq!(bare.line(), "on mac");
        let sessionless = PeerAddress {
            provider: Some("claude-code".into()),
            session: None,
            ..bare.clone()
        };
        assert_eq!(
            sessionless.mesh_session(),
            None,
            "no session, no mesh session"
        );
        assert_eq!(sessionless.line(), "claude-code on mac");
    }

    /// An `initialize` carries an address only under `_meta["dev.majordomus/address"]`: no
    /// `_meta`, or a `_meta` without the key, is no address; and a `_meta` that is not an
    /// object is left as it is rather than replaced.
    #[test]
    fn an_address_is_read_and_written_only_under_its_meta_key() {
        assert!(PeerAddress::from_initialize(&serde_json::json!({})).is_none());
        assert!(
            PeerAddress::from_initialize(&serde_json::json!({ "_meta": { "other": 1 } })).is_none()
        );
        let mine = PeerAddress::from_env(|_| None, Some(3), "mac").unwrap();
        let mut odd = serde_json::json!({ "method": "initialize", "params": { "_meta": 5 } });
        with_address(&mut odd, &mine);
        assert_eq!(odd["params"]["_meta"], serde_json::json!(5));
        assert!(PeerAddress::from_initialize(&odd["params"]).is_none());
    }

    /// A board is now read back off the wire: `peers.list` gathers a sibling checkout's
    /// board from that checkout's own server, and `serde` parses the answer into these
    /// types. Every shape a board can serialise must therefore parse again — including the
    /// two nothing had ever read back before the gather existed: a peer that has attached
    /// and not yet announced (no `announcement`), and a client that sent no `title`. Both
    /// are skipped when absent, and a field that is skipped must also be defaulted, or one
    /// silent peer makes an entire sibling board unreadable and the answer `complete:
    /// false` — which is the failure this decision exists to remove, arriving by another
    /// door. Caught in review of ADR 0044, before it ever ran.
    #[test]
    fn a_board_survives_the_wire_including_a_peer_that_said_nothing() {
        let board = PeerBoard::new();
        let quiet = board.attach(Transport::Http);
        let listed = board.list();
        let text = serde_json::to_string(&listed[0]).expect("a peer serialises");
        assert!(
            !text.contains("announcement"),
            "a peer that said nothing carries no announcement: {text}"
        );
        assert!(
            !text.contains("title"),
            "and no title, because its client sent none: {text}"
        );
        let back: Peer = serde_json::from_str(&text).expect("a silent peer must read back");
        assert_eq!(back, listed[0]);
        assert!(
            back.checkout.is_none(),
            "a board does not know which checkout it is the board of"
        );

        // and the shape a peer that has said everything has
        board.announce(&quiet, "the ordering rule", vec!["apps".into()]);
        let spoken = board.list().remove(0);
        let text = serde_json::to_string(&spoken).unwrap();
        assert_eq!(serde_json::from_str::<Peer>(&text).unwrap(), spoken);

        // the whole answer, as a sibling would send it and the gather would read it
        let whole = serde_json::json!({ "count": 1, "peers": board.list() });
        let peers: Vec<Peer> = serde_json::from_value(whole["peers"].clone())
            .expect("the array the gather reads out of a sibling's answer");
        assert_eq!(peers, board.list());
    }

    fn board_with(claims: &[(&str, &[&str])]) -> (PeerBoard, Vec<PeerId>) {
        let board = PeerBoard::new();
        let mut ids = Vec::new();
        for (intent, scope) in claims {
            let id = board.attach(Transport::Http);
            board.announce(&id, intent, scope.iter().map(|s| s.to_string()).collect());
            ids.push(id);
        }
        (board, ids)
    }

    #[test]
    fn a_claim_meets_one_that_contains_it_and_not_one_that_merely_starts_the_same() {
        assert!(claims_meet("apps", "apps/majordomus-cli/src/order.rs"));
        assert!(claims_meet("apps/majordomus-cli/src/order.rs", "apps"));
        assert!(claims_meet("docs", "docs"));
        assert!(
            !claims_meet("app", "apps"),
            "a claim is a path, not a string prefix"
        );
        assert!(!claims_meet(
            "apps/majordomus-cli/src/order.rs",
            "apps/majordomus-cli/src/peers.rs"
        ));
        assert!(!claims_meet("", "apps"), "nothing claimed meets nothing");
        assert!(!claims_meet("  ", "apps"));
    }

    #[test]
    fn a_trailing_slash_is_the_same_claim() {
        assert!(claims_meet("docs/", "docs"));
        assert!(claims_meet("docs", "docs/"));
        assert!(claims_meet("apps/", "apps/majordomus-cli"));
    }

    #[test]
    fn announcing_over_another_peers_ground_says_whose_it_is() {
        let (board, ids) = board_with(&[("the ordering rule", &["apps/majordomus-cli/src"])]);
        let mine = board.attach(Transport::Http);
        let answer = board
            .announce(
                &mine,
                "the release model",
                vec!["apps/majordomus-cli/src/release".into()],
            )
            .expect("the peer is attached");

        assert_eq!(answer.overlaps.len(), 1);
        let hit = &answer.overlaps[0];
        assert_eq!(hit.peer, ids[0]);
        assert_eq!(hit.intent, "the ordering rule");
        assert!(hit.attached);
        assert_eq!(hit.paths.len(), 1);
        assert_eq!(hit.paths[0].yours, "apps/majordomus-cli/src/release");
        assert_eq!(hit.paths[0].theirs, "apps/majordomus-cli/src");
    }

    #[test]
    fn a_peer_that_claims_ground_nobody_holds_is_told_it_is_alone() {
        let (board, _) = board_with(&[("the ordering rule", &["apps/majordomus-cli/src"])]);
        let mine = board.attach(Transport::Http);
        let answer = board
            .announce(&mine, "the site", vec!["site/templates".into()])
            .unwrap();
        assert!(answer.overlaps.is_empty(), "{:?}", answer.overlaps);
    }

    #[test]
    fn an_overlap_names_every_pair_of_paths_that_meet_and_no_others() {
        let (board, _) = board_with(&[("theirs", &["docs", "site", "test/cases"])]);
        let mine = board.attach(Transport::Http);
        let answer = board
            .announce(
                &mine,
                "mine",
                vec!["docs/MCP.md".into(), "apps".into(), "site".into()],
            )
            .unwrap();
        let pairs: Vec<(String, String)> = answer.overlaps[0]
            .paths
            .iter()
            .map(|p| (p.yours.clone(), p.theirs.clone()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("docs/MCP.md".to_string(), "docs".to_string()),
                ("site".to_string(), "site".to_string()),
            ],
            "apps meets nothing they claimed, and test/cases meets nothing I claimed"
        );
    }

    #[test]
    fn an_announcement_outlives_the_connection_that_made_it() {
        // The defect this exists for: a session that reconnects used to vanish from the
        // board with everything it had said, and nobody — including the session itself —
        // was told. What it said it was working on is a fact about the repository.
        let board = PeerBoard::new();
        let first = board.attach(Transport::Http);
        board.announce(&first, "the ordering rule", vec!["apps".into()]);
        board.detach(&first);

        let listed = board.list();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].attached, "it is listed as gone, not as present");
        assert_eq!(
            listed[0].announcement.as_ref().unwrap().intent,
            "the ordering rule"
        );
        assert_eq!(board.len(), 0, "the lifecycle counts who is here now");

        // and the ground it claimed is still defended
        let second = board.attach(Transport::Http);
        let answer = board
            .announce(
                &second,
                "something else",
                vec!["apps/majordomus-cli".into()],
            )
            .unwrap();
        assert_eq!(answer.overlaps.len(), 1);
        assert!(
            !answer.overlaps[0].attached,
            "the reader is told the holder is gone"
        );
    }

    #[test]
    fn a_peer_that_said_nothing_leaves_nothing_behind() {
        let board = PeerBoard::new();
        let quiet = board.attach(Transport::Http);
        board.detach(&quiet);
        assert!(board.list().is_empty(), "a connection is not news");
    }

    /// Progress is recorded for a peer on the board alone: a late request of one that left
    /// without a word puts nothing back and gives nobody's claims anything to live by (I3990).
    #[test]
    fn progress_of_a_peer_no_longer_on_the_board_records_nothing() {
        let board = PeerBoard::new();
        let gone = board.attach(Transport::Http);
        board.detach(&gone);
        board.progress(&gone);
        assert!(board.progressed_at(&gone).is_none());
        assert!(board.list().is_empty(), "progress brings nobody back");
    }

    #[test]
    fn a_returning_peer_that_announces_again_is_attached_once_more() {
        let board = PeerBoard::new();
        let id = board.attach(Transport::Http);
        board.announce(&id, "first", vec!["apps".into()]);
        board.detach(&id);
        assert!(!board.list()[0].attached);
        board.announce(&id, "second", vec!["apps".into()]);
        assert!(board.list()[0].attached, "it spoke, so it is here");
        assert_eq!(board.len(), 1);
    }

    #[test]
    fn the_board_keeps_a_bounded_number_of_departed_peers() {
        let board = PeerBoard::new();
        for i in 0..RETAINED + 8 {
            let id = board.attach(Transport::Http);
            board.announce(&id, &format!("intent {i}"), vec!["apps".into()]);
            board.detach(&id);
        }
        assert_eq!(
            board.list().len(),
            RETAINED,
            "a server that ran all day is not a museum"
        );
        let kept: Vec<String> = board
            .list()
            .iter()
            .filter_map(|p| p.announcement.as_ref().map(|a| a.intent.clone()))
            .collect();
        assert!(
            kept.contains(&format!("intent {}", RETAINED + 7)),
            "the newest is kept"
        );
        assert!(
            !kept.contains(&"intent 0".to_string()),
            "the oldest is dropped"
        );
    }

    #[test]
    fn an_attached_peer_is_never_dropped_to_make_room() {
        let board = PeerBoard::new();
        let live = board.attach(Transport::Http);
        board.announce(&live, "still working", vec!["apps".into()]);
        for i in 0..RETAINED + 4 {
            let id = board.attach(Transport::Http);
            board.announce(&id, &format!("gone {i}"), vec!["site".into()]);
            board.detach(&id);
        }
        assert!(
            board.list().iter().any(|p| p.id == live && p.attached),
            "the live session was evicted by departed ones"
        );
        assert_eq!(board.len(), 1);
    }

    #[test]
    fn every_colliding_pair_is_reported_once_by_the_board() {
        let (board, _) = board_with(&[
            ("a", &["apps/majordomus-cli/src"]),
            ("b", &["apps/majordomus-cli/src/release"]),
            ("c", &["site"]),
        ]);
        let overlaps = board.overlaps();
        assert_eq!(
            overlaps.len(),
            1,
            "one pair meets, and it is named once: {overlaps:?}"
        );
        assert_eq!(
            overlaps[0].intent, "a",
            "the pair is reported against the later peer"
        );
    }

    #[test]
    fn announcing_as_a_peer_that_is_not_on_the_board_answers_nothing() {
        let board = PeerBoard::new();
        assert!(board.announce(&PeerId::new(99), "hello", vec![]).is_none());
    }

    /// One MCP session is not always one piece of work. A client that fans work out to
    /// subagents shares its session with them, so they arrive here as one peer; before named
    /// claims each announcement replaced the last, and the board ended up describing
    /// whichever worker spoke most recently while the rest of the scope silently stopped
    /// being claimed. This is that failure, and its absence.
    #[test]
    fn a_peer_holds_every_claim_it_names() {
        let board = PeerBoard::new();
        let fleet = board.attach(Transport::Http);

        board.announce(&fleet, "the whole mandate", vec!["docs".into()]);
        board.announce_claim(
            &fleet,
            Some("worker-a"),
            "the guard",
            vec![".claude".into()],
        );
        let third = board
            .announce_claim(&fleet, Some("worker-b"), "the cockpit", vec!["site".into()])
            .unwrap();

        assert_eq!(
            third.peer.claims.len(),
            3,
            "three claims, not the newest one"
        );
        let intents: Vec<&str> = third
            .peer
            .claims
            .iter()
            .map(|c| c.intent.as_str())
            .collect();
        assert_eq!(
            intents,
            vec!["the whole mandate", "the guard", "the cockpit"],
            "the unnamed claim first, then the named ones in name order"
        );
        assert_eq!(
            third.peer.claims[0].name, None,
            "the unnamed claim is unnamed"
        );
        assert_eq!(third.peer.claims[1].name.as_deref(), Some("worker-a"));

        // and every one of them is still ground another peer is warned off
        let other = board.attach(Transport::Http);
        let answer = board
            .announce(
                &other,
                "unrelated",
                vec![".claude/hooks".into(), "site".into()],
            )
            .unwrap();
        let met: Vec<&str> = answer.overlaps.iter().map(|o| o.intent.as_str()).collect();
        assert_eq!(
            met,
            vec!["the guard", "the cockpit"],
            "a claim of a peer is an overlap whichever of its claims it is"
        );
    }

    /// Announcing under a name the peer already used is an update, not a second claim — and
    /// when the update is narrower the peer is told which ground it just stopped holding,
    /// because nobody would otherwise ever see it happen.
    #[test]
    fn re_announcing_a_name_updates_it_and_says_what_it_released() {
        let board = PeerBoard::new();
        let peer = board.attach(Transport::Http);
        board.announce_claim(
            &peer,
            Some("worker-a"),
            "the guard",
            vec![".claude".into(), "scripts/ci".into()],
        );
        let again = board
            .announce_claim(
                &peer,
                Some("worker-a"),
                "the guard, narrowed",
                vec![".claude".into()],
            )
            .unwrap();

        assert_eq!(
            again.peer.claims.len(),
            1,
            "the same name is the same claim"
        );
        assert_eq!(again.peer.claims[0].intent, "the guard, narrowed");
        assert_eq!(
            again.released,
            vec!["scripts/ci".to_string()],
            "the path it stopped claiming is named at the moment it stops"
        );

        // widening releases nothing, and neither does re-stating the same scope
        let wider = board
            .announce_claim(
                &peer,
                Some("worker-a"),
                "the guard, wider",
                vec![".claude".into(), "scripts/ci".into()],
            )
            .unwrap();
        assert!(wider.released.is_empty());
        let same = board
            .announce_claim(
                &peer,
                Some("worker-a"),
                "the guard, wider",
                vec![".claude".into(), "scripts/ci".into()],
            )
            .unwrap();
        assert!(
            same.released.is_empty(),
            "announcing the same thing releases nothing"
        );

        // a claim inside the one it replaces is not a release: the ground is still held
        let inside = board
            .announce_claim(
                &peer,
                Some("worker-a"),
                "deeper",
                vec![".claude/hooks".into()],
            )
            .unwrap();
        assert_eq!(
            inside.released,
            vec!["scripts/ci".to_string()],
            ".claude is still covered by .claude/hooks; scripts/ci is not covered by anything"
        );
    }

    /// A peer that announced anything at all is kept on the board when its session ends —
    /// including one whose only claims are named ones, which the departure test's unnamed
    /// announcement would not have caught.
    #[test]
    fn a_peer_with_only_named_claims_outlives_its_session() {
        let board = PeerBoard::new();
        let peer = board.attach(Transport::Http);
        board.announce_claim(&peer, Some("worker-a"), "the guard", vec![".claude".into()]);
        board.detach(&peer);
        let listed = board.list();
        assert_eq!(
            listed.len(),
            1,
            "what it said it was working on outlives the socket"
        );
        assert!(!listed[0].attached);
        assert_eq!(listed[0].claims.len(), 1);
        assert_eq!(listed[0].claims[0].name.as_deref(), Some("worker-a"));
    }

    /// The one-line summary an `initialize` hands a new client names every claim, so a client
    /// arriving into a fleet of fanned-out workers sees all of them and not just the last.
    #[test]
    fn the_summary_names_every_claim() {
        let board = PeerBoard::new();
        let peer = board.attach(Transport::Http);
        board.announce(&peer, "the whole mandate", vec![]);
        board.announce_claim(&peer, Some("worker-a"), "the guard", vec![]);
        let line = board.summary();
        assert!(line.contains("the whole mandate"), "{line}");
        assert!(line.contains("worker-a: the guard"), "{line}");
    }

    /// The board measured on 2026-10-22 — five peers, twenty claims, intents of several
    /// hundred characters — made a 6 kB line, and a client cut the instructions inside it.
    /// However large the board, the line stays within its bound, every peer that does not
    /// fit is counted rather than dropped, and the reader is pointed at the full answer.
    #[test]
    fn the_summary_stays_bounded_however_large_the_board() {
        let board = PeerBoard::new();
        let long = "ID BLOCK TAKEN by a seat for a mission whose intent runs on and on ".repeat(6);
        // a claim's name is the peer's own words too: a long one must not cost the line
        let named = format!("a-claim-name-that-goes-on-{}", "x".repeat(200));
        for _ in 0..12 {
            let peer = board.attach(Transport::Http);
            for c in 0..5 {
                board.announce_claim(&peer, Some(&format!("{named}-{c}")), &long, vec![]);
            }
        }
        let line = board.summary();
        assert!(
            !line.contains(&named),
            "a claim name is cut, never carried whole: {line}"
        );
        let room = SUMMARY_LINE + "; 12 more peer(s), every claim in full: majordomus_peers".len();
        assert!(
            line.chars().count() <= room,
            "{} chars: {line}",
            line.chars().count()
        );
        assert!(line.starts_with("p1 "), "the first peer is named: {line}");
        assert!(
            line.contains("2 more |") || line.contains("2 more)"),
            "{line}"
        );
        assert!(
            line.contains("more peer(s), every claim in full: majordomus_peers"),
            "{line}"
        );
        assert!(
            !line.contains(&long),
            "an intent is cut, never carried whole: {line}"
        );
    }

    /// A client that re-attaches on a timer and announces the same named claim keeps one
    /// row, not one per reconnect, so the departed slots stay free for the sessions that
    /// really left; another session using the same claim name, and a departed slot that
    /// said more, are kept (I4227).
    #[test]
    fn a_departed_peer_that_a_later_announce_repeats_is_not_kept() {
        let bridge = |board: &PeerBoard| {
            let p = board.attach(Transport::Http);
            board.identify(
                &p,
                ClientInfo::from_initialize(&serde_json::json!({
                    "clientInfo": { "name": "codex-chatgpt-mesh-coordinator", "version": "1" }
                })),
            );
            p
        };
        let board = PeerBoard::new();
        let left = board.attach(Transport::Stdio);
        board.announce(&left, "a session that really left", vec!["docs".into()]);
        board.detach(&left);
        let said_more = bridge(&board);
        board.announce(&said_more, "the bridge's own note", vec![]);
        board.announce_claim(&said_more, Some("chatgpt-bridge"), "relay", vec![]);
        board.detach(&said_more);
        let elsewhere = bridge(&board);
        board.locate(
            &elsewhere,
            PeerAddress::from_env(|_| None, Some(4242), "lundra").unwrap(),
        );
        board.announce_claim(&elsewhere, Some("chatgpt-bridge"), "relay", vec![]);
        board.detach(&elsewhere);
        for _ in 0..RETAINED + 4 {
            let again = bridge(&board);
            board.announce_claim(&again, Some("chatgpt-bridge"), "relay", vec![]);
            board.detach(&again);
        }
        let now = bridge(&board);
        board.announce_claim(&now, Some("chatgpt-bridge"), "relay", vec![]);
        let listed = board.list();
        let intents: Vec<&str> = listed
            .iter()
            .flat_map(|p| p.claims.iter().map(|c| c.intent.as_str()))
            .collect();
        assert!(
            intents.contains(&"a session that really left"),
            "the departure that matters is still retained: {intents:?}"
        );
        assert!(intents.contains(&"the bridge's own note"), "{intents:?}");
        let bridges: Vec<&Peer> = listed
            .iter()
            .filter(|p| p.client.name == "codex-chatgpt-mesh-coordinator")
            .collect();
        assert_eq!(
            bridges.len(),
            3,
            "the slot that said more, the other address, and the attached one: {bridges:?}"
        );
        assert!(bridges.iter().any(|p| p.address.is_some() && !p.attached));
        assert_eq!(bridges.iter().filter(|p| p.attached).count(), 1);
    }

    /// An id the board no longer holds drops nothing: an announce that raced its own detach
    /// leaves every retained departure where it was (I4227).
    #[test]
    fn an_id_the_board_does_not_hold_drops_no_departure() {
        let board = PeerBoard::new();
        let left = board.attach(Transport::Stdio);
        board.announce_claim(&left, Some("relay"), "a session that left", vec![]);
        board.detach(&left);
        board.drop_repeated_departures(&PeerId::new(99));
        let listed = board.list();
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert!(!listed[0].attached, "{listed:?}");
    }

    /// A process table the test edits between reads, counting how often it was read.
    #[derive(Clone, Default)]
    struct Fake(std::sync::Arc<(Mutex<Vec<Proc>>, AtomicU64)>);

    impl Fake {
        fn set(&self, rows: &[(u32, u32, u64)]) {
            *self.0 .0.lock().unwrap() = rows
                .iter()
                .map(|&(pid, ppid, cpu_ms)| Proc { pid, ppid, cpu_ms })
                .collect();
        }
        fn reads(&self) -> u64 {
            self.0 .1.load(Ordering::SeqCst)
        }
    }

    impl ProcessTable for Fake {
        fn snapshot(&self) -> Option<Vec<Proc>> {
            self.0 .1.fetch_add(1, Ordering::SeqCst);
            Some(self.0 .0.lock().unwrap().clone())
        }
    }

    /// A board over `fake` with one local peer whose client is pid 10.
    fn watched(fake: &Fake, host: &str, every: Duration) -> (PeerBoard, PeerId) {
        let board = PeerBoard::with_probe(fake.clone(), "mac", every, Duration::from_secs(600));
        let id = board.attach(Transport::Http);
        board.locate(
            &id,
            PeerAddress::from_env(|_| None, Some(10), host).unwrap(),
        );
        (board, id)
    }

    /// A peer whose tree grows between samples, with stale progress, is busy and silent.
    #[test]
    fn a_growing_tree_with_no_progress_is_busy_silent() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100)]);
        let (board, id) = watched(&fake, "mac", Duration::ZERO);
        let first = board.list();
        assert_eq!(
            first[0].standing,
            Standing::Unobserved,
            "one sample shows neither activity nor quiet"
        );
        assert_eq!(first[0].activity_seconds_ago, None);
        fake.set(&[(10, 1, 100), (11, 10, 5)]); // a descendant started
        let listed = board.list();
        assert_eq!(listed[0].standing, Standing::BusySilent, "{listed:?}");
        fake.set(&[(10, 1, 100), (11, 10, 900)]); // accumulated CPU grew
        assert_eq!(board.list()[0].standing, Standing::BusySilent);
        board.progress(&id);
        assert_eq!(board.get(&id).unwrap().standing, Standing::Working);
    }

    /// Nothing moved since the baseline, and progress is stale or absent: idle, the only
    /// standing that may be called stalled.
    #[test]
    fn a_quiet_tree_with_no_progress_is_idle() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100), (11, 10, 5)]);
        let (board, _) = watched(&fake, "mac", Duration::ZERO);
        board.list();
        let listed = board.list();
        assert_eq!(listed[0].standing, Standing::Idle, "{listed:?}");
        assert!(listed[0].activity_seconds_ago.is_some());
    }

    /// Progress alone is working, whatever the tree does.
    #[test]
    fn recent_progress_is_working() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100)]);
        let (board, id) = watched(&fake, "mac", Duration::ZERO);
        board.progress(&id);
        assert_eq!(board.list()[0].standing, Standing::Working);
    }

    /// A peer on another host is never probed: its pid means nothing here. The reading is
    /// absent, not zero, and the table is not even read.
    #[test]
    fn a_remote_peer_is_unobserved() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100)]);
        let (board, _) = watched(&fake, "lundra", Duration::ZERO);
        let listed = board.list();
        assert_eq!(listed[0].activity_seconds_ago, None);
        assert_eq!(listed[0].standing, Standing::Unobserved);
        assert_eq!(fake.reads(), 0);
        let stranger = board.attach_remote(Transport::Http);
        board.locate(
            &stranger,
            PeerAddress::from_env(|_| None, Some(10), "mac").unwrap(),
        );
        assert_eq!(
            board.list()[1].standing,
            Standing::Unobserved,
            "a stranger's session"
        );
        assert_eq!(fake.reads(), 0);
    }

    /// A pid the table does not hold (the client exited) and a peer with no pid are not
    /// observed; a recycled pid does not inherit the old baseline.
    #[test]
    fn a_vanished_process_or_no_pid_is_unobserved() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100)]);
        let (board, _) = watched(&fake, "mac", Duration::ZERO);
        let nopid = board.attach(Transport::Http);
        let mut a = PeerAddress::from_env(|_| None, Some(1), "mac").unwrap();
        a.pid = None;
        board.locate(&nopid, a);
        board.list();
        fake.set(&[(1, 0, 1)]);
        let listed = board.list();
        assert_eq!(
            listed[0].activity_seconds_ago, None,
            "the process is gone: {listed:?}"
        );
        assert_eq!(listed[0].standing, Standing::Unobserved);
        assert_eq!(listed[1].activity_seconds_ago, None);
    }

    /// A process table that cannot be read leaves every peer unobserved, never idle.
    #[test]
    fn an_unreadable_table_observes_nobody() {
        struct Unreadable;
        impl ProcessTable for Unreadable {
            fn snapshot(&self) -> Option<Vec<Proc>> {
                None
            }
        }
        let board =
            PeerBoard::with_probe(Unreadable, "mac", Duration::ZERO, Duration::from_secs(600));
        let id = board.attach(Transport::Http);
        board.locate(
            &id,
            PeerAddress::from_env(|_| None, Some(10), "mac").unwrap(),
        );
        let listed = board.list();
        assert_eq!(listed[0].standing, Standing::Unobserved, "{listed:?}");
        assert_eq!(listed[0].activity_seconds_ago, None);
    }

    /// One snapshot serves every due peer, and a peer sampled within the interval is not
    /// sampled again: a listing is not a poll of the process table.
    #[test]
    fn sampling_is_throttled_and_shared() {
        let fake = Fake::default();
        fake.set(&[(10, 1, 100), (20, 1, 100)]);
        let (board, _) = watched(&fake, "mac", Duration::from_secs(3600));
        let second = board.attach(Transport::Http);
        board.locate(
            &second,
            PeerAddress::from_env(|_| None, Some(20), "mac").unwrap(),
        );
        board.list();
        assert_eq!(fake.reads(), 1, "two due peers, one snapshot");
        board.list();
        board.list();
        assert_eq!(fake.reads(), 1, "inside the interval nothing is read");
    }

    /// `ps` output is parsed in every time format, and the table of this machine is real.
    #[test]
    fn the_real_table_lists_this_process() {
        let rows = PsTable.snapshot().expect("ps runs");
        let me = std::process::id();
        assert!(rows.iter().any(|p| p.pid == me));
        assert!(tree_of(&rows, me).is_some());
        assert_eq!(
            parse_ps(
                "x y z
12 3 4:05
"
            )
            .len(),
            1,
            "a bad line is skipped"
        );
    }
}
