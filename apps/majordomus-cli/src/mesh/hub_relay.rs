//! The relay: two runtimes with no direct path link through a hub both of them trust (I3189,
//! ADR 0202). A link is request–answer and the dialer opens it ([`super::link`]), so a runtime
//! nobody can dial — behind a NAT, on a network that blocks inbound, or bound to loopback —
//! could only ever be a dialer. The relay gives it a reverse channel without a new transport:
//!
//! ```text
//! dialer A                     hub H (trusted by both)                answerer B
//!    │  POST relay/send {to: B, path, message signed by A}  │                │
//!    │ ───────────────────────────────────────────────────▶ │ queue[B] ◀──── │ POST relay/poll (signed by B)
//!    │                                                      │ ─────────────▶ │ the frame
//!    │                                                      │ ◀───────────── │ POST relay/answer (signed by B)
//!    │ ◀─────────────────── the reply B signed ──────────── │                │
//! ```
//!
//! The hub carries frames; it never authors one. What travels is the link's own hello, welcome,
//! sync request and sync answer, each signed end to end by the key of the runtime that wrote
//! it, so a hub can withhold or delay a frame and can forge none: the dialer verifies the
//! answerer's welcome and every sync answer exactly as it does on a direct link, and the
//! answerer runs the same handshake checks — signature, skew, single-use nonce, recipient,
//! repository, trust — on a relayed hello as on one that arrived on its own socket.
//!
//! The hub admits a frame, a poll and an answer only from a key its own declaration lists in
//! `trust.allow`: the sender proves its key with the link message's own signature, the poller
//! and the answerer with a signature under this module's domains. A relay is never an open
//! relay, whatever the trust policy, and a stranger learns nothing from it but a refusal.
//!
//! Everything is bounded, because the hub that matters runs on a free 0.4 instance (ADR 0220):
//! the mailboxes, the mailboxes of one machine, the frames and bytes one mailbox holds, the
//! bytes held in all, the senders waiting at once, and the frames and bytes one relayed link
//! carries per minute ([`Limits`]). A frame over a bound is refused with the bound named and a
//! time to retry, and no frame waits longer than [`Limits::send_wait`]. The hub reaches no
//! one: the answerer polls out over the hub's own HTTP(S) ingress, which is all a platform such
//! as Gigalixir offers, and the hub dials nothing.
//!
//! The whole exchange, in one process:
//!
//! ```
//! use std::sync::Arc;
//! use majordomus_cli::mesh::hub_relay::{sign_relay, RelayDomain, RelayHub, RelayPoll, RelaySend};
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::link::{fresh_token, sign, Domain, SYNC_PATH};
//!
//! let (a, b) = (NodeIdentity::ephemeral().unwrap(), NodeIdentity::ephemeral().unwrap());
//! let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
//! let hub = Arc::new(RelayHub::new());
//! let b_key = format!("{}-{}", b.public.node_id, "00000000000000bb");
//!
//! // B opens its mailbox by polling; nothing waits for it yet
//! let poll = |nonce: String| sign_relay(&b, RelayDomain::Poll, serde_json::to_value(RelayPoll {
//!     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
//!     ts: majordomus_cli::mesh::protocol::now(), nonce, dialable: false, wait_ms: 0,
//! }).unwrap());
//! assert!(hub.poll(&poll(fresh_token()), &allow).frames.is_empty());
//!
//! // A sends a frame for B; the hub queues it, and B's next poll takes it
//! let message = sign(&a, Domain::SyncRequest, serde_json::json!({"link": "l", "counter": 1}));
//! let send = RelaySend { from: a.public.public_key.clone(), to: b_key.clone(),
//!     path: SYNC_PATH.into(), message };
//! let sender = { let hub = Arc::clone(&hub); let allow = allow.clone();
//!     std::thread::spawn(move || hub.send(&send, &allow)) };
//! let mut frames = vec![];
//! while frames.is_empty() { frames = hub.poll(&poll(fresh_token()), &allow).frames; }
//! assert_eq!(frames[0].from, a.public.public_key, "the hub names who sent it, and signs nothing");
//! # use majordomus_cli::mesh::hub_relay::RelayAnswer;
//! # use majordomus_cli::mesh::link::{LinkReply, RefusalCode};
//! # let answer = sign_relay(&b, RelayDomain::Answer, serde_json::to_value(RelayAnswer {
//! #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(), id: frames[0].id.clone(),
//! #     reply: LinkReply::refused(RefusalCode::UnknownLink, "say hello"),
//! #     ts: majordomus_cli::mesh::protocol::now() }).unwrap());
//! # assert!(hub.answer(&answer, &allow).accepted);
//! # let reply = sender.join().unwrap().reply.unwrap();
//! # assert_eq!(reply.refusal.unwrap().code, RefusalCode::UnknownLink);
//! ```

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::identity::{node_id_of_key, verify, NodeIdentity};
use super::journal::canonical_json;
use super::link::{
    fresh_token, verify_signed, Domain, Hello, LinkReply, Signed, HELLO_PATH, MAX_LINK_MESSAGE,
    MAX_LINK_REPLY, MAX_LINK_SKEW_SECONDS, SYNC_PATH,
};

/// The route a dialer posts a frame for another runtime to.
pub const RELAY_SEND_PATH: &str = "/api/v1/mesh/relay/send";

/// The route a runtime polls its mailbox on.
pub const RELAY_POLL_PATH: &str = "/api/v1/mesh/relay/poll";

/// The route a runtime posts its reply to a relayed frame to.
pub const RELAY_ANSWER_PATH: &str = "/api/v1/mesh/relay/answer";

/// The capability a runtime advertises while a relay holds a mailbox for it: what tells a
/// dialer that this runtime answers through a relay, and so is worth a relayed dial even when
/// none of its own addresses can be reached.
pub const RELAY_CAPABILITY: &str = "relay";

/// The scheme of a relayed endpoint: `relay:<runtime key>@<hub>`.
pub const RELAY_SCHEME: &str = "relay:";

/// How many frames one poll hands over at most.
const FRAMES_PER_POLL: usize = 4;

/// The bounds of a hub. The defaults are the hosted hub's: a free 0.4 instance holds every
/// one of them at once with room to spare, and none lets a trusted but misbehaving node take
/// the relay from the others.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::Limits;
/// use majordomus_cli::mesh::link::MAX_LINK_MESSAGE;
///
/// let limits = Limits::default();
/// assert!(limits.bytes_per_mailbox >= MAX_LINK_MESSAGE, "one frame of the largest size fits");
/// assert!(limits.byte_budget <= 16 * 1024 * 1024, "the relay holds a bounded few megabytes");
/// assert!(limits.send_wait < majordomus_cli::mesh::link::LINK_REPLY_WITHIN, "a sender hears first");
/// ```
#[derive(Debug, Clone)]
pub struct Limits {
    /// How long a sender waits for the answerer's reply before it is told `timeout`.
    pub send_wait: Duration,
    /// How long a poll waits for a frame before it answers with none.
    pub poll_wait: Duration,
    /// How long a mailbox nobody polls is kept.
    pub mailbox_idle: Duration,
    /// The most mailboxes.
    pub mailboxes: usize,
    /// The most mailboxes of one machine.
    pub mailboxes_per_node: usize,
    /// The most frames queued for one mailbox.
    pub frames_per_mailbox: usize,
    /// The most bytes queued for one mailbox.
    pub bytes_per_mailbox: usize,
    /// The most bytes the relay holds in all: queued frames and replies not yet collected.
    pub byte_budget: usize,
    /// The most senders waiting at once.
    pub waiting_sends: usize,
    /// The most relayed links metered at once.
    pub links: usize,
    /// The most frames one relayed link carries per window.
    pub frames_per_link: u32,
    /// The most bytes one relayed link carries per window.
    pub bytes_per_link: usize,
    /// The window the per-link bounds are counted over.
    pub link_window: Duration,
    /// The most poll nonces remembered.
    pub nonces: usize,
    /// What a refusal over a capacity bound tells the caller to wait.
    pub retry_after: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            send_wait: Duration::from_secs(15),
            poll_wait: Duration::from_secs(20),
            mailbox_idle: Duration::from_secs(60),
            mailboxes: 24,
            mailboxes_per_node: 4,
            frames_per_mailbox: 8,
            bytes_per_mailbox: 2 * 1024 * 1024,
            byte_budget: 8 * 1024 * 1024,
            waiting_sends: 16,
            links: 32,
            frames_per_link: 30,
            bytes_per_link: 4 * 1024 * 1024,
            link_window: Duration::from_secs(60),
            nonces: 4096,
            retry_after: Duration::from_secs(60),
        }
    }
}

// ---------------------------------------------------------------- the wire

/// A frame a dialer asks the hub to carry: the link message, its path, who wrote it and the
/// runtime it is for. `from` is checked against the message's own signature, so the hub
/// admits the sender on the strength of the link's end-to-end authentication alone.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, SYNC_PATH};
/// # let (a, b) = (NodeIdentity::ephemeral().unwrap(), NodeIdentity::ephemeral().unwrap());
/// # let b_key = format!("{}-00000000000000bb", b.public.node_id);
/// # let message = sign(&a, Domain::SyncRequest,
/// #     serde_json::json!({"link": "l", "counter": 1}));
/// // a frame from a key the hub does not list is refused before it is queued
/// let send = RelaySend {
///     from: a.public.public_key.clone(), to: b_key, path: SYNC_PATH.into(), message,
/// };
/// let refusal = RelayHub::new().send(&send, &[b.public.public_key.clone()]).refusal.unwrap();
/// assert_eq!(refusal.code, RelayRefusalCode::Untrusted);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelaySend {
    /// The sender's public key (hex): the key that signed `message`.
    pub from: String,
    /// The runtime key (`<node>-<runtime>`) of the runtime the frame is for.
    pub to: String,
    /// The link route the message belongs to: the hello's or the sync's.
    pub path: String,
    /// The link message, signed by `from`.
    pub message: Signed,
}

/// Why the relay turned a frame, a poll or an answer down. Distinct from the link's
/// [`super::link::RefusalCode`]: a relay refusal is the hub's decision about carrying a
/// frame, never the answerer's about linking, and a dialer tries its next endpoint on it.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::RelayRefusalCode;
/// assert_eq!(serde_json::to_value(RelayRefusalCode::NoMailbox).unwrap(), "no_mailbox");
/// assert_eq!(RelayRefusalCode::Bound.as_str(), "bound");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RelayRefusalCode {
    /// Not the shape of the request.
    Malformed,
    /// The signature does not verify against the key the request names.
    Signature,
    /// The key is not in the hub's `trust.allow`.
    Untrusted,
    /// The timestamp is outside the skew window.
    Stale,
    /// A poll nonce already seen.
    Replay,
    /// A bound of the relay is full; the detail names which and the refusal says when to retry.
    Bound,
    /// No runtime of that key polls this relay.
    NoMailbox,
    /// The answerer did not reply within the sender's wait.
    Timeout,
    /// An answer for a frame the relay is not waiting on for that runtime.
    UnknownFrame,
    /// The relay is not running here.
    NotActive,
}

impl RelayRefusalCode {
    /// The code's wire word, the one every surface prints.
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::RelayRefusalCode;
    /// assert_eq!(RelayRefusalCode::UnknownFrame.as_str(), "unknown_frame");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            RelayRefusalCode::Malformed => "malformed",
            RelayRefusalCode::Signature => "signature",
            RelayRefusalCode::Untrusted => "untrusted",
            RelayRefusalCode::Stale => "stale",
            RelayRefusalCode::Replay => "replay",
            RelayRefusalCode::Bound => "bound",
            RelayRefusalCode::NoMailbox => "no_mailbox",
            RelayRefusalCode::Timeout => "timeout",
            RelayRefusalCode::UnknownFrame => "unknown_frame",
            RelayRefusalCode::NotActive => "not_active",
        }
    }
}

/// A relay refusal: the code, the reason in words, and when a capacity refusal may be retried.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{RelayRefusal, RelayRefusalCode};
/// let r = RelayRefusal::new(RelayRefusalCode::Untrusted, "not listed");
/// assert_eq!(r.to_string(), "untrusted: not listed");
/// assert_eq!(r.retry_after_ms, None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayRefusal {
    /// The rule that refused.
    pub code: RelayRefusalCode,
    /// Why, in words.
    pub detail: String,
    /// When a capacity refusal may be retried, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

impl RelayRefusal {
    /// A refusal with no retry hint.
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::{RelayRefusal, RelayRefusalCode};
    /// let r = RelayRefusal::new(RelayRefusalCode::NoMailbox, "nobody polls for aa-bb");
    /// assert_eq!(r.to_string(), "no_mailbox: nobody polls for aa-bb");
    /// assert_eq!(r.retry_after_ms, None, "only a capacity refusal says when to retry");
    /// ```
    pub fn new(code: RelayRefusalCode, detail: impl Into<String>) -> Self {
        RelayRefusal {
            code,
            detail: detail.into(),
            retry_after_ms: None,
        }
    }

    fn retry(mut self, after: Duration) -> Self {
        self.retry_after_ms = Some(after.as_millis() as u64);
        self
    }
}

impl std::fmt::Display for RelayRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.detail)
    }
}

/// What a send answers: the answerer's reply, carried unopened, or the relay's refusal.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, SYNC_PATH};
/// # let (a, b) = (NodeIdentity::ephemeral().unwrap(), NodeIdentity::ephemeral().unwrap());
/// # let b_key = format!("{}-00000000000000bb", b.public.node_id);
/// # let message = sign(&a, Domain::SyncRequest,
/// #     serde_json::json!({"link": "l", "counter": 1}));
/// // a listed sender, and nobody polls for the runtime it names: no reply, and the reason
/// let allow = vec![a.public.public_key.clone()];
/// let send = RelaySend {
///     from: a.public.public_key.clone(), to: b_key, path: SYNC_PATH.into(), message,
/// };
/// let answer: RelaySendAnswer = RelayHub::new().send(&send, &allow);
/// assert!(answer.reply.is_none());
/// assert_eq!(answer.refusal.unwrap().code, RelayRefusalCode::NoMailbox);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelaySendAnswer {
    /// The answerer's reply, as it wrote it: its signed welcome or sync answer, or its refusal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<LinkReply>,
    /// The relay's refusal, when it did not carry the frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<RelayRefusal>,
}

impl RelaySendAnswer {
    fn refused(refusal: RelayRefusal) -> Self {
        RelaySendAnswer {
            reply: None,
            refusal: Some(refusal),
        }
    }
}

/// A poll, signed by the polling runtime under [`RelayDomain::Poll`]: who polls, for which of
/// its runtimes, when, with a single-use nonce, and how long it is willing to wait.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// let hub = RelayHub::new();
/// let first = poll(false);
/// assert!(hub.poll(&first, &allow).refusal.is_none(), "a listed key opens its mailbox");
/// let again = hub.poll(&first, &allow).refusal.unwrap();
/// assert_eq!(again.code, RelayRefusalCode::Replay, "a RelayPoll nonce is single-use");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayPoll {
    /// The poller's public key (hex).
    pub pk: String,
    /// The runtime slot (16 hex) the mailbox is for.
    pub runtime: String,
    /// The poller's clock, seconds since the Unix epoch.
    pub ts: u64,
    /// 32 hex, never accepted twice.
    pub nonce: String,
    /// Whether any other machine can dial this runtime directly: a runtime that cannot is
    /// given a mailbox before one that can, when the relay is full.
    #[serde(default)]
    pub dialable: bool,
    /// How long the poller waits for a frame, in milliseconds; the relay waits at most its own
    /// [`Limits::poll_wait`].
    #[serde(default)]
    pub wait_ms: u64,
}

/// One frame handed to the runtime it is for.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// # use majordomus_cli::mesh::link::{sign, Domain, SYNC_PATH};
/// # use std::sync::Arc;
/// let a = NodeIdentity::ephemeral().unwrap();
/// let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
/// let hub = Arc::new(RelayHub::new());
/// assert!(hub.poll(&poll(false), &allow).frames.is_empty());
/// let message = sign(&a, Domain::SyncRequest, serde_json::json!({"link": "l", "counter": 1}));
/// let send = RelaySend { from: a.public.public_key.clone(),
///     to: format!("{}-00000000000000bb", b.public.node_id), path: SYNC_PATH.into(), message };
/// let sender = { let (hub, allow) = (Arc::clone(&hub), allow.clone());
///     std::thread::spawn(move || hub.send(&send, &allow)) };
/// let mut frames: Vec<RelayFrame> = vec![];
/// while frames.is_empty() { frames = hub.poll(&poll(false), &allow).frames; }
/// assert_eq!(frames[0].path, SYNC_PATH);
/// assert_eq!(frames[0].message.body["link"], "l", "the message, exactly as its sender signed it");
/// # drop(sender);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelayFrame {
    /// The relay's id of the frame, which the answer names.
    pub id: String,
    /// The sender's public key, as the relay verified it.
    pub from: String,
    /// The link route the message belongs to.
    pub path: String,
    /// The link message, exactly as the sender signed it.
    pub message: Signed,
}

/// What a poll answers: the frames waiting, or the relay's refusal.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// let answer: RelayPollAnswer = RelayHub::new().poll(&poll(false), &allow);
/// assert!(answer.refusal.is_none() && answer.frames.is_empty(), "admitted, nothing waits yet");
/// let stranger = RelayHub::new().poll(&poll(false), &[]);
/// assert_eq!(stranger.refusal.unwrap().code, RelayRefusalCode::Untrusted);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelayPollAnswer {
    /// The frames for the polling runtime, oldest first.
    #[serde(default)]
    pub frames: Vec<RelayFrame>,
    /// The relay's refusal, when it did not admit the poll.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<RelayRefusal>,
}

impl RelayPollAnswer {
    fn refused(refusal: RelayRefusal) -> Self {
        RelayPollAnswer {
            frames: Vec::new(),
            refusal: Some(refusal),
        }
    }
}

/// A reply to a relayed frame, signed by the answering runtime under [`RelayDomain::Answer`].
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// # use majordomus_cli::mesh::link::{LinkReply, RefusalCode};
/// let answer = sign_relay(&b, RelayDomain::Answer, serde_json::to_value(RelayAnswer {
///     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(), id: fresh_token(),
///     reply: LinkReply::refused(RefusalCode::UnknownLink, "say hello"),
///     ts: majordomus_cli::mesh::protocol::now() }).unwrap());
/// // a reply for a frame the relay never handed this runtime goes nowhere
/// let ack = RelayHub::new().answer(&answer, &allow);
/// assert_eq!(ack.refusal.unwrap().code, RelayRefusalCode::UnknownFrame);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelayAnswer {
    /// The answerer's public key (hex).
    pub pk: String,
    /// The answerer's runtime slot.
    pub runtime: String,
    /// The frame this answers.
    pub id: String,
    /// The link reply, carried back to the sender unopened.
    pub reply: LinkReply,
    /// The answerer's clock.
    pub ts: u64,
}

/// What an answer is told: delivered to the waiting sender, or refused.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// # use majordomus_cli::mesh::link::{LinkReply, RefusalCode};
/// let answer = sign_relay(&b, RelayDomain::Answer, serde_json::to_value(RelayAnswer {
///     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(), id: fresh_token(),
///     reply: LinkReply::refused(RefusalCode::UnknownLink, "say hello"),
///     ts: majordomus_cli::mesh::protocol::now() }).unwrap());
/// let ack: RelayAck = RelayHub::new().answer(&answer, &[]);
/// assert!(!ack.accepted);
/// assert_eq!(ack.refusal.unwrap().code, RelayRefusalCode::Untrusted, "an unlisted answerer");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayAck {
    /// Whether the reply was handed to the sender.
    pub accepted: bool,
    /// The relay's refusal, when not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<RelayRefusal>,
}

impl RelayAck {
    fn refused(refusal: RelayRefusal) -> Self {
        RelayAck {
            accepted: false,
            refusal: Some(refusal),
        }
    }
}

// ---------------------------------------------------------------- signing

/// The two messages this module signs itself. Each is its own domain, distinct from every
/// link domain, so a signed poll can never be presented as a hello or an answer, nor the
/// reverse.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{sign_relay, verify_relay, RelayDomain};
/// use majordomus_cli::mesh::identity::NodeIdentity;
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let poll = sign_relay(&node, RelayDomain::Poll, serde_json::json!({"n": 1}));
/// assert!(verify_relay(&node.public.public_key, RelayDomain::Poll, &poll));
/// assert!(!verify_relay(&node.public.public_key, RelayDomain::Answer, &poll), "domains do not cross");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayDomain {
    /// A runtime's poll of its mailbox.
    Poll,
    /// A runtime's reply to a relayed frame.
    Answer,
}

impl RelayDomain {
    fn prefix(self) -> &'static [u8] {
        match self {
            RelayDomain::Poll => b"majordomus-mesh-relay-poll/v1\n",
            RelayDomain::Answer => b"majordomus-mesh-relay-answer/v1\n",
        }
    }
}

/// Sign `body` under `domain`: the domain separator, then the canonical JSON of the body.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{sign_relay, verify_relay, RelayDomain};
/// use majordomus_cli::mesh::identity::NodeIdentity;
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let poll = sign_relay(&node, RelayDomain::Poll, serde_json::json!({"n": 1}));
/// assert_eq!(poll.body["n"], 1, "the body travels as it was given");
/// assert!(verify_relay(&node.public.public_key, RelayDomain::Poll, &poll));
/// ```
pub fn sign_relay(identity: &NodeIdentity, domain: RelayDomain, body: Value) -> Signed {
    let mut bytes = domain.prefix().to_vec();
    bytes.extend(canonical_json(&body));
    Signed {
        sig: identity.sign(&bytes),
        body,
    }
}

/// Whether `signed` is a message of `domain` signed by `public_key`.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{sign_relay, verify_relay, RelayDomain};
/// use majordomus_cli::mesh::identity::NodeIdentity;
///
/// let (node, other) = (NodeIdentity::ephemeral().unwrap(), NodeIdentity::ephemeral().unwrap());
/// let mut poll = sign_relay(&node, RelayDomain::Poll, serde_json::json!({"n": 1}));
/// assert!(verify_relay(&node.public.public_key, RelayDomain::Poll, &poll));
/// assert!(!verify_relay(&other.public.public_key, RelayDomain::Poll, &poll), "another key");
/// assert!(!verify_relay(&node.public.public_key, RelayDomain::Answer, &poll), "another domain");
/// poll.body["n"] = 2.into();
/// assert!(!verify_relay(&node.public.public_key, RelayDomain::Poll, &poll), "an altered body");
/// ```
pub fn verify_relay(public_key: &str, domain: RelayDomain, signed: &Signed) -> bool {
    let mut bytes = domain.prefix().to_vec();
    bytes.extend(canonical_json(&signed.body));
    verify(public_key, &bytes, &signed.sig)
}

// ---------------------------------------------------------------- endpoints

/// The relayed endpoint that reaches `to` through `hub`.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{parse_relay_endpoint, relay_endpoint};
/// let e = relay_endpoint("https://hub.example", "aa-bb");
/// assert_eq!(e, "relay:aa-bb@https://hub.example");
/// assert_eq!(parse_relay_endpoint(&e), Some(("https://hub.example", "aa-bb")));
/// assert_eq!(parse_relay_endpoint("10.0.0.1:8741"), None, "a direct endpoint is not relayed");
/// assert_eq!(parse_relay_endpoint("relay:no-hub"), None);
/// ```
pub fn relay_endpoint(hub: &str, to: &str) -> String {
    format!("{RELAY_SCHEME}{to}@{hub}")
}

/// The hub and the runtime key of a relayed endpoint, or `None` for a direct one.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::parse_relay_endpoint;
/// assert_eq!(parse_relay_endpoint("relay:aa-bb@https://hub.example"),
///     Some(("https://hub.example", "aa-bb")));
/// assert_eq!(parse_relay_endpoint("10.0.0.1:8741"), None, "a direct endpoint is not relayed");
/// assert_eq!(parse_relay_endpoint("relay:no-hub"), None);
/// ```
pub fn parse_relay_endpoint(endpoint: &str) -> Option<(&str, &str)> {
    let (to, hub) = endpoint.strip_prefix(RELAY_SCHEME)?.split_once('@')?;
    (!to.is_empty() && !hub.is_empty()).then_some((hub, to))
}

/// The relays of a declaration: its rendezvous endpoints reached over TLS, each once, without
/// the ones this node itself advertises. A cleartext hub is a private one, reached on a path
/// that is direct already; the relay is for the path from anywhere, and a frame crosses a
/// public network only inside TLS (ADR 0220).
///
/// ```
/// use majordomus_cli::mesh::hub_relay::relay_hubs;
/// let declared = vec!["http://10.0.0.1:8791".to_string(), "https://hub.example".into(),
///     "https://hub.example/".into()];
/// assert_eq!(relay_hubs(&declared, &[]), ["https://hub.example"]);
/// assert!(relay_hubs(&declared, &["https://hub.example".into()]).is_empty(), "not itself");
/// ```
pub fn relay_hubs(endpoints: &[String], own: &[String]) -> Vec<String> {
    let mut hubs: Vec<String> = Vec::new();
    for endpoint in endpoints {
        let hub = endpoint.trim_end_matches('/').to_string();
        if hub.starts_with("https://")
            && !own.iter().any(|o| o.trim_end_matches('/') == hub)
            && !hubs.contains(&hub)
        {
            hubs.push(hub);
        }
    }
    hubs
}

fn runtime_slot(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn runtime_key_shape(text: &str) -> bool {
    text.split_once('-').is_some_and(|(node, rt)| {
        node.len() == 32
            && node
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && runtime_slot(rt)
    })
}

fn nonce_shape(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn json_len<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |b| b.len())
}

// ---------------------------------------------------------------- the hub

struct Mailbox {
    node: String,
    dialable: bool,
    created: Instant,
    last_poll: Instant,
    polling: bool,
}

struct Pending {
    to: String,
    frame: RelayFrame,
    bytes: usize,
    delivered: bool,
    reply: Option<(LinkReply, usize)>,
}

struct Meter {
    since: Instant,
    frames: u32,
    bytes: usize,
}

#[derive(Default)]
struct HubState {
    mailboxes: BTreeMap<String, Mailbox>,
    pending: BTreeMap<String, Pending>,
    order: VecDeque<String>,
    links: BTreeMap<(String, String), Meter>,
    nonces: BTreeMap<(String, String), Instant>,
    held: usize,
    waiting_sends: usize,
    counters: HubCounters,
}

impl HubState {
    fn refuse(&mut self, refusal: RelayRefusal) -> RelayRefusal {
        *self
            .counters
            .refused
            .entry(refusal.code.as_str().to_string())
            .or_default() += 1;
        refusal
    }

    fn drop_frames_of(&mut self, key: &str) {
        let ids: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, p)| p.to == key)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            if let Some(p) = self.pending.remove(&id) {
                self.held -= p.bytes + p.reply.as_ref().map_or(0, |(_, b)| *b);
            }
        }
        self.order.retain(|id| self.pending.contains_key(id));
    }

    fn prune(&mut self, now: Instant, limits: &Limits) {
        self.nonces.retain(|_, expires| *expires > now);
        let idle: Vec<String> = self
            .mailboxes
            .iter()
            .filter(|(_, m)| !m.polling && now.duration_since(m.last_poll) > limits.mailbox_idle)
            .map(|(k, _)| k.clone())
            .collect();
        for key in idle {
            self.mailboxes.remove(&key);
            self.drop_frames_of(&key);
        }
        self.links
            .retain(|_, m| now.duration_since(m.since) <= limits.link_window * 2);
    }

    /// Room for a new mailbox of `node`: the global and per-machine bounds, a runtime nobody
    /// can dial displacing one that can be dialed when either is full.
    fn admit(&mut self, node: &str, dialable: bool, limits: &Limits) -> bool {
        let of_node = self.mailboxes.values().filter(|m| m.node == node).count();
        let full_node = of_node >= limits.mailboxes_per_node;
        let full = self.mailboxes.len() >= limits.mailboxes;
        if !full_node && !full {
            return true;
        }
        if dialable {
            return false;
        }
        let victim = self
            .mailboxes
            .iter()
            .filter(|(_, m)| m.dialable && !m.polling && (!full_node || m.node == node))
            .min_by_key(|(_, m)| m.created)
            .map(|(k, _)| k.clone());
        match victim {
            Some(key) => {
                self.mailboxes.remove(&key);
                self.drop_frames_of(&key);
                true
            }
            None => false,
        }
    }
}

/// What a hub has carried and refused since it started.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// let hub = RelayHub::new();
/// assert!(hub.poll(&poll(false), &allow).refusal.is_none());
/// assert!(hub.poll(&poll(false), &[]).refusal.is_some());
/// let counters: HubCounters = hub.status().counters;
/// assert_eq!(counters.polls, 1, "only the admitted poll");
/// assert_eq!(counters.refused["untrusted"], 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HubCounters {
    /// Frames delivered and answered.
    pub relayed: u64,
    /// Bytes of those frames and their replies.
    pub relayed_bytes: u64,
    /// Polls admitted.
    pub polls: u64,
    /// Refusals, by code.
    pub refused: BTreeMap<String, u64>,
}

/// One mailbox, as `mesh status` shows it.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// let hub = RelayHub::new();
/// assert!(hub.poll(&poll(false), &allow).refusal.is_none());
/// let mailbox: MailboxView = hub.status().mailboxes.remove(0);
/// assert_eq!(mailbox.runtime, format!("{}-00000000000000bb", b.public.node_id));
/// assert!(!mailbox.dialable, "as the poll said");
/// assert_eq!(mailbox.queued, 0);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MailboxView {
    /// The runtime key the mailbox is for.
    pub runtime: String,
    /// Whether that runtime said another machine can dial it.
    pub dialable: bool,
    /// Frames waiting for it.
    pub queued: usize,
    /// Milliseconds since it last polled.
    pub idle_ms: u64,
}

/// A hub's relay, as `mesh status` shows it: who holds a mailbox, what is held against the
/// budget, and what has been carried and refused.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{Limits, RelayHub, RelayHubStatus};
/// let status: RelayHubStatus = RelayHub::new().status();
/// assert!(status.mailboxes.is_empty());
/// assert_eq!((status.held_bytes, status.waiting_sends), (0, 0));
/// assert_eq!(status.byte_budget, Limits::default().byte_budget, "the budget it holds against");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelayHubStatus {
    /// The mailboxes, by runtime key.
    pub mailboxes: Vec<MailboxView>,
    /// Relayed links metered in the current window.
    pub links: usize,
    /// Bytes held now: frames queued and replies not yet collected.
    pub held_bytes: usize,
    /// The most bytes it holds.
    pub byte_budget: usize,
    /// Senders waiting now.
    pub waiting_sends: usize,
    /// What it has carried and refused.
    pub counters: HubCounters,
}

/// The hub's half: mailboxes keyed by runtime, frames waiting in them, and the senders waiting
/// on their replies — all under one lock, every wait bounded, every collection bounded.
///
/// Every server holds one: relay is a role a trusted peer holds (ADR 0202), and a hub with no
/// poller relays nothing. The keys it admits are passed in on each call (`allow`), so a
/// declaration that changes under a running server changes what the relay admits at once.
///
/// ```
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::fresh_token;
/// # let b = NodeIdentity::ephemeral().unwrap();
/// # let allow = vec![b.public.public_key.clone()];
/// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
/// #     serde_json::to_value(RelayPoll {
/// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
/// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
/// # }).unwrap());
/// let hub = RelayHub::new();
/// // the keys it admits are the caller's on each call: listed, admitted; not, refused
/// assert!(hub.poll(&poll(false), &allow).refusal.is_none());
/// assert_eq!(hub.poll(&poll(false), &[]).refusal.unwrap().code, RelayRefusalCode::Untrusted);
/// assert_eq!(hub.status().mailboxes.len(), 1);
/// ```
pub struct RelayHub {
    limits: Limits,
    state: Mutex<HubState>,
    changed: Condvar,
}

impl Default for RelayHub {
    fn default() -> Self {
        Self::new()
    }
}

impl RelayHub {
    /// A hub with the default [`Limits`].
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::{Limits, RelayHub};
    /// let status = RelayHub::new().status();
    /// assert_eq!(status.byte_budget, Limits::default().byte_budget);
    /// assert!(status.mailboxes.is_empty(), "a hub with no poller relays nothing");
    /// ```
    pub fn new() -> Self {
        Self::with_limits(Limits::default())
    }

    /// A hub with its own bounds: what a test shortens to see a bound refuse.
    ///
    /// ```
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::fresh_token;
    /// # let b = NodeIdentity::ephemeral().unwrap();
    /// # let allow = vec![b.public.public_key.clone()];
    /// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
    /// #     serde_json::to_value(RelayPoll {
    /// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
    /// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
    /// # }).unwrap());
    /// // one mailbox in all: a second runtime that can be dialed directly gets none
    /// let hub = RelayHub::with_limits(Limits { mailboxes: 1, ..Limits::default() });
    /// assert!(hub.poll(&poll(true), &allow).refusal.is_none());
    /// let c = NodeIdentity::ephemeral().unwrap();
    /// let full = hub.poll(&sign_relay(&c, RelayDomain::Poll, serde_json::to_value(RelayPoll {
    ///     pk: c.public.public_key.clone(), runtime: "00000000000000cc".into(),
    ///     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable: true,
    ///     wait_ms: 0,
    /// }).unwrap()), &[c.public.public_key.clone()]).refusal.unwrap();
    /// assert_eq!(full.code, RelayRefusalCode::Bound);
    /// assert!(full.retry_after_ms.is_some(), "a full relay says when to ask again");
    /// ```
    pub fn with_limits(limits: Limits) -> Self {
        RelayHub {
            limits,
            state: Mutex::new(HubState::default()),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Carry `request` to the runtime it names and wait for that runtime's reply, at most
    /// [`Limits::send_wait`]. Refused, typed, when the sender is not listed in `allow` or its
    /// message is not its own, when no runtime of that key polls here, and when a bound is
    /// full.
    ///
    /// ```
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, SYNC_PATH};
    /// # let (a, b) = (NodeIdentity::ephemeral().unwrap(), NodeIdentity::ephemeral().unwrap());
    /// # let b_key = format!("{}-00000000000000bb", b.public.node_id);
    /// # let message = sign(&a, Domain::SyncRequest,
    /// #     serde_json::json!({"link": "l", "counter": 1}));
    /// let hub = RelayHub::new();
    /// let send = RelaySend {
    ///     from: a.public.public_key.clone(), to: b_key, path: SYNC_PATH.into(), message,
    /// };
    /// let unlisted = hub.send(&send, &[]).refusal.unwrap();
    /// assert_eq!(unlisted.code, RelayRefusalCode::Untrusted);
    /// let nobody = hub.send(&send, &[a.public.public_key.clone()]).refusal.unwrap();
    /// assert_eq!(nobody.code, RelayRefusalCode::NoMailbox, "nobody polls for that runtime");
    /// let mut other = send.clone();
    /// other.path = "/api/v1/journal".into();
    /// assert_eq!(hub.send(&other, &[]).refusal.unwrap().code, RelayRefusalCode::Malformed);
    /// ```
    pub fn send(&self, request: &RelaySend, allow: &[String]) -> RelaySendAnswer {
        let bytes = json_len(&request.message);
        let checked = self.check_send(request, allow, bytes);
        let mut state = self.lock();
        if let Err(refusal) = checked {
            return RelaySendAnswer::refused(state.refuse(refusal));
        }
        let now = Instant::now();
        state.prune(now, &self.limits);
        if let Err(refusal) = self.room_for(&mut state, request, bytes, now) {
            return RelaySendAnswer::refused(state.refuse(refusal));
        }
        let id = fresh_token();
        let meter = state
            .links
            .get_mut(&(request.from.clone(), request.to.clone()))
            .expect("metered by room_for");
        meter.frames += 1;
        meter.bytes += bytes;
        state.held += bytes;
        state.waiting_sends += 1;
        state.order.push_back(id.clone());
        state.pending.insert(
            id.clone(),
            Pending {
                to: request.to.clone(),
                frame: RelayFrame {
                    id: id.clone(),
                    from: request.from.clone(),
                    path: request.path.clone(),
                    message: request.message.clone(),
                },
                bytes,
                delivered: false,
                reply: None,
            },
        );
        self.changed.notify_all();
        let deadline = now + self.limits.send_wait;
        let outcome: Result<Pending, RelayRefusal> = loop {
            match state.pending.get(&id) {
                None => {
                    break Err(RelayRefusal::new(
                        RelayRefusalCode::NoMailbox,
                        format!("{} stopped polling this relay", request.to),
                    ))
                }
                Some(p) if p.reply.is_some() => {
                    break Ok(state.pending.remove(&id).expect("present above"))
                }
                Some(_) => {}
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break Err(RelayRefusal::new(
                    RelayRefusalCode::Timeout,
                    format!(
                        "{} did not answer within {} ms",
                        request.to,
                        self.limits.send_wait.as_millis()
                    ),
                ));
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        };
        state.waiting_sends -= 1;
        state.order.retain(|o| o != &id);
        match outcome {
            Ok(pending) => {
                let (reply, reply_bytes) = pending.reply.expect("answered");
                state.held -= pending.bytes + reply_bytes;
                state.counters.relayed += 1;
                state.counters.relayed_bytes += (pending.bytes + reply_bytes) as u64;
                RelaySendAnswer {
                    reply: Some(reply),
                    refusal: None,
                }
            }
            Err(refusal) => {
                if let Some(p) = state.pending.remove(&id) {
                    state.held -= p.bytes;
                }
                RelaySendAnswer::refused(state.refuse(refusal))
            }
        }
    }

    /// What a send must be before the relay looks at its state: a frame within the link
    /// bound, for a link route, addressed to a runtime key, from a listed key whose signature
    /// the message carries — and a hello that names its sender and its recipient as the frame
    /// does.
    fn check_send(
        &self,
        request: &RelaySend,
        allow: &[String],
        bytes: usize,
    ) -> Result<(), RelayRefusal> {
        if bytes > MAX_LINK_MESSAGE {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!("a frame of {bytes} bytes exceeds the link bound of {MAX_LINK_MESSAGE}"),
            ));
        }
        let domain = match request.path.as_str() {
            HELLO_PATH => Domain::Hello,
            SYNC_PATH => Domain::SyncRequest,
            other => {
                return Err(RelayRefusal::new(
                    RelayRefusalCode::Malformed,
                    format!("{other} is not a link route the relay carries"),
                ))
            }
        };
        if !runtime_key_shape(&request.to) {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Malformed,
                "the recipient is not a runtime key (<node>-<runtime>)",
            ));
        }
        if !allow.iter().any(|k| k == &request.from) {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Untrusted,
                "the sender's key is not in this relay's trust.allow: a relay carries frames of listed keys only",
            ));
        }
        if !verify_signed(&request.from, domain, &request.message) {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Signature,
                "the message is not signed by the key the frame names",
            ));
        }
        if domain == Domain::Hello {
            let hello: Hello =
                serde_json::from_value(request.message.body.clone()).map_err(|e| {
                    RelayRefusal::new(RelayRefusalCode::Malformed, format!("not a hello: {e}"))
                })?;
            if hello.card.pk != request.from
                || hello.to.as_deref().is_some_and(|to| to != request.to)
            {
                return Err(RelayRefusal::new(
                    RelayRefusalCode::Malformed,
                    "the hello names another sender or another recipient than the frame",
                ));
            }
        }
        Ok(())
    }

    /// Whether the relay has room for one more frame of `bytes` on the link `request` names:
    /// a mailbox for the recipient, and every bound — the link's frames and bytes in its window,
    /// the links metered, the senders waiting, the mailbox's frames and bytes, the whole budget.
    fn room_for(
        &self,
        state: &mut HubState,
        request: &RelaySend,
        bytes: usize,
        now: Instant,
    ) -> Result<(), RelayRefusal> {
        let limits = &self.limits;
        if !state.mailboxes.contains_key(&request.to) {
            return Err(RelayRefusal::new(
                RelayRefusalCode::NoMailbox,
                format!("no runtime {} polls this relay", request.to),
            ));
        }
        let link = (request.from.clone(), request.to.clone());
        if !state.links.contains_key(&link) && state.links.len() >= limits.links {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!("the relay meters {} links, its bound", limits.links),
            )
            .retry(limits.retry_after));
        }
        let meter = state.links.entry(link).or_insert(Meter {
            since: now,
            frames: 0,
            bytes: 0,
        });
        if now.duration_since(meter.since) >= limits.link_window {
            *meter = Meter {
                since: now,
                frames: 0,
                bytes: 0,
            };
        }
        if meter.frames >= limits.frames_per_link || meter.bytes + bytes > limits.bytes_per_link {
            let left = limits
                .link_window
                .saturating_sub(now.duration_since(meter.since));
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!(
                    "this relayed link carried {} frames and {} bytes in its window; its bound is {} frames and {} bytes per {} s",
                    meter.frames,
                    meter.bytes,
                    limits.frames_per_link,
                    limits.bytes_per_link,
                    limits.link_window.as_secs()
                ),
            )
            .retry(left));
        }
        if state.waiting_sends >= limits.waiting_sends {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!("{} senders wait already, the bound", limits.waiting_sends),
            )
            .retry(limits.retry_after));
        }
        let (queued, queued_bytes) = state
            .pending
            .values()
            .filter(|p| p.to == request.to && !p.delivered)
            .fold((0, 0), |(n, b), p| (n + 1, b + p.bytes));
        if queued >= limits.frames_per_mailbox || queued_bytes + bytes > limits.bytes_per_mailbox {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!(
                    "the mailbox of {} holds {queued} frames and {queued_bytes} bytes; its bound is {} frames and {} bytes",
                    request.to, limits.frames_per_mailbox, limits.bytes_per_mailbox
                ),
            )
            .retry(limits.retry_after));
        }
        if state.held + bytes > limits.byte_budget {
            return Err(RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!(
                    "the relay holds {} of its {} bytes",
                    state.held, limits.byte_budget
                ),
            )
            .retry(limits.retry_after));
        }
        Ok(())
    }

    /// Answer a poll: admit the poller's key, signature, clock and nonce; open or refresh its
    /// mailbox; hand over the frames waiting in it, or wait for one at most the poll's own wait
    /// and [`Limits::poll_wait`].
    ///
    /// ```
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::fresh_token;
    /// # let b = NodeIdentity::ephemeral().unwrap();
    /// # let allow = vec![b.public.public_key.clone()];
    /// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
    /// #     serde_json::to_value(RelayPoll {
    /// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
    /// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
    /// # }).unwrap());
    /// let hub = RelayHub::new();
    /// let first = poll(false);
    /// assert!(hub.poll(&first, &allow).refusal.is_none());
    /// assert_eq!(hub.poll(&first, &allow).refusal.unwrap().code, RelayRefusalCode::Replay);
    /// let mut forged = poll(false);
    /// forged.body["dialable"] = true.into();
    /// assert_eq!(hub.poll(&forged, &allow).refusal.unwrap().code, RelayRefusalCode::Signature);
    /// ```
    pub fn poll(&self, signed: &Signed, allow: &[String]) -> RelayPollAnswer {
        let poll: RelayPoll = match serde_json::from_value(signed.body.clone()) {
            Ok(p) => p,
            Err(e) => {
                let refusal =
                    RelayRefusal::new(RelayRefusalCode::Malformed, format!("not a poll: {e}"));
                return RelayPollAnswer::refused(self.lock().refuse(refusal));
            }
        };
        let checked = admit_signed(
            &poll.pk,
            poll.ts,
            allow,
            verify_relay(&poll.pk, RelayDomain::Poll, signed),
        )
        .and_then(|node| {
            if runtime_slot(&poll.runtime) && nonce_shape(&poll.nonce) {
                Ok(node)
            } else {
                Err(RelayRefusal::new(
                    RelayRefusalCode::Malformed,
                    "the runtime is not 16 hex or the nonce not 32 hex",
                ))
            }
        });
        let mut state = self.lock();
        let node = match checked {
            Ok(node) => node,
            Err(refusal) => return RelayPollAnswer::refused(state.refuse(refusal)),
        };
        let now = Instant::now();
        state.prune(now, &self.limits);
        let seen = (poll.pk.clone(), poll.nonce.clone());
        if state.nonces.contains_key(&seen) {
            let refusal = RelayRefusal::new(RelayRefusalCode::Replay, "that poll nonce was used");
            return RelayPollAnswer::refused(state.refuse(refusal));
        }
        if state.nonces.len() >= self.limits.nonces {
            let refusal = RelayRefusal::new(
                RelayRefusalCode::Bound,
                format!(
                    "the relay remembers {} poll nonces, its bound",
                    self.limits.nonces
                ),
            )
            .retry(self.limits.retry_after);
            return RelayPollAnswer::refused(state.refuse(refusal));
        }
        state
            .nonces
            .insert(seen, now + Duration::from_secs(2 * MAX_LINK_SKEW_SECONDS));
        let key = format!("{node}-{}", poll.runtime);
        if !state.mailboxes.contains_key(&key) {
            if !state.admit(&node, poll.dialable, &self.limits) {
                let refusal = RelayRefusal::new(
                    RelayRefusalCode::Bound,
                    format!(
                        "the relay holds {} mailboxes, at most {} of one machine",
                        self.limits.mailboxes, self.limits.mailboxes_per_node
                    ),
                )
                .retry(self.limits.retry_after);
                return RelayPollAnswer::refused(state.refuse(refusal));
            }
            state.mailboxes.insert(
                key.clone(),
                Mailbox {
                    node: node.clone(),
                    dialable: poll.dialable,
                    created: now,
                    last_poll: now,
                    polling: false,
                },
            );
        }
        state.counters.polls += 1;
        // A second poll of a mailbox already being waited on answers at once: one waiter per
        // mailbox, so the polls waiting are bounded by the mailboxes.
        let wait = {
            let mailbox = state.mailboxes.get_mut(&key).expect("admitted above");
            mailbox.dialable = poll.dialable;
            mailbox.last_poll = now;
            let wait = if mailbox.polling {
                Duration::ZERO
            } else {
                Duration::from_millis(poll.wait_ms).min(self.limits.poll_wait)
            };
            // only a poll that waits holds the mailbox: one that answers at once leaves it free
            mailbox.polling |= !wait.is_zero();
            wait
        };
        let waiting = !wait.is_zero();
        let deadline = now + wait;
        let frames = loop {
            let frames = take_frames(&mut state, &key);
            let left = deadline.saturating_duration_since(Instant::now());
            if !frames.is_empty() || left.is_zero() || !state.mailboxes.contains_key(&key) {
                break frames;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        };
        if let Some(mailbox) = state.mailboxes.get_mut(&key) {
            mailbox.last_poll = Instant::now();
            if waiting {
                mailbox.polling = false;
            }
        }
        RelayPollAnswer {
            frames,
            refusal: None,
        }
    }

    /// Hand an answerer's reply to the sender waiting on it: the answer must be signed by a
    /// listed key, fresh, within the reply bound, and for a frame delivered to that very
    /// runtime and still waited on.
    ///
    /// ```
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::fresh_token;
    /// # let b = NodeIdentity::ephemeral().unwrap();
    /// # let allow = vec![b.public.public_key.clone()];
    /// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
    /// #     serde_json::to_value(RelayPoll {
    /// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
    /// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
    /// # }).unwrap());
    /// # use majordomus_cli::mesh::link::{LinkReply, RefusalCode};
    /// let hub = RelayHub::new();
    /// assert!(hub.poll(&poll(false), &allow).refusal.is_none());
    /// let answer = sign_relay(&b, RelayDomain::Answer, serde_json::to_value(RelayAnswer {
    ///     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(), id: fresh_token(),
    ///     reply: LinkReply::refused(RefusalCode::UnknownLink, "say hello"),
    ///     ts: majordomus_cli::mesh::protocol::now() }).unwrap());
    /// let ack = hub.answer(&answer, &allow);
    /// assert!(!ack.accepted, "no sender waits on that frame");
    /// assert_eq!(ack.refusal.unwrap().code, RelayRefusalCode::UnknownFrame);
    /// ```
    pub fn answer(&self, signed: &Signed, allow: &[String]) -> RelayAck {
        let answer: RelayAnswer = match serde_json::from_value(signed.body.clone()) {
            Ok(a) => a,
            Err(e) => {
                let refusal =
                    RelayRefusal::new(RelayRefusalCode::Malformed, format!("not an answer: {e}"));
                return RelayAck::refused(self.lock().refuse(refusal));
            }
        };
        let reply_bytes = json_len(&answer.reply);
        let checked = admit_signed(
            &answer.pk,
            answer.ts,
            allow,
            verify_relay(&answer.pk, RelayDomain::Answer, signed),
        )
        .and_then(|node| {
            if reply_bytes > MAX_LINK_REPLY {
                Err(RelayRefusal::new(
                    RelayRefusalCode::Bound,
                    format!(
                        "a reply of {reply_bytes} bytes exceeds the link bound of {MAX_LINK_REPLY}"
                    ),
                ))
            } else {
                Ok(node)
            }
        });
        let mut state = self.lock();
        let node = match checked {
            Ok(node) => node,
            Err(refusal) => return RelayAck::refused(state.refuse(refusal)),
        };
        let key = format!("{node}-{}", answer.runtime);
        let over = state.held + reply_bytes > self.limits.byte_budget;
        let budget = (state.held, self.limits.byte_budget);
        let refusal = match state.pending.get_mut(&answer.id) {
            Some(p) if p.to == key && p.delivered && p.reply.is_none() => {
                if over {
                    Some(RelayRefusal::new(
                        RelayRefusalCode::Bound,
                        format!("the relay holds {} of its {} bytes", budget.0, budget.1),
                    ))
                } else {
                    p.reply = Some((answer.reply, reply_bytes));
                    None
                }
            }
            _ => Some(RelayRefusal::new(
                RelayRefusalCode::UnknownFrame,
                "the relay waits on no such frame for this runtime: its sender gave up, or it was never this runtime's",
            )),
        };
        match refusal {
            Some(refusal) => RelayAck::refused(state.refuse(refusal)),
            None => {
                state.held += reply_bytes;
                self.changed.notify_all();
                RelayAck {
                    accepted: true,
                    refusal: None,
                }
            }
        }
    }

    /// The relay as `mesh status` shows it.
    ///
    /// ```
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::fresh_token;
    /// # let b = NodeIdentity::ephemeral().unwrap();
    /// # let allow = vec![b.public.public_key.clone()];
    /// # let poll = |dialable: bool| sign_relay(&b, RelayDomain::Poll,
    /// #     serde_json::to_value(RelayPoll {
    /// #     pk: b.public.public_key.clone(), runtime: "00000000000000bb".into(),
    /// #     ts: majordomus_cli::mesh::protocol::now(), nonce: fresh_token(), dialable, wait_ms: 0,
    /// # }).unwrap());
    /// let hub = RelayHub::new();
    /// assert!(hub.status().mailboxes.is_empty());
    /// assert!(hub.poll(&poll(true), &allow).refusal.is_none());
    /// let status = hub.status();
    /// assert_eq!(status.mailboxes.len(), 1);
    /// assert!(status.mailboxes[0].dialable);
    /// assert_eq!(status.counters.polls, 1);
    /// ```
    pub fn status(&self) -> RelayHubStatus {
        let mut state = self.lock();
        let now = Instant::now();
        state.prune(now, &self.limits);
        let mailboxes = state
            .mailboxes
            .iter()
            .map(|(key, m)| MailboxView {
                runtime: key.clone(),
                dialable: m.dialable,
                queued: state
                    .pending
                    .values()
                    .filter(|p| &p.to == key && !p.delivered)
                    .count(),
                idle_ms: now.duration_since(m.last_poll).as_millis() as u64,
            })
            .collect();
        RelayHubStatus {
            mailboxes,
            links: state.links.len(),
            held_bytes: state.held,
            byte_budget: self.limits.byte_budget,
            waiting_sends: state.waiting_sends,
            counters: state.counters.clone(),
        }
    }
}

/// The checks a poll and an answer share: a listed key, a signature that verifies against it,
/// and a clock within the skew. The node id of the key on success.
fn admit_signed(
    pk: &str,
    ts: u64,
    allow: &[String],
    signature_holds: bool,
) -> Result<String, RelayRefusal> {
    if !allow.iter().any(|k| k == pk) {
        return Err(RelayRefusal::new(
            RelayRefusalCode::Untrusted,
            "the key is not in this relay's trust.allow",
        ));
    }
    let Some(node) = node_id_of_key(pk).filter(|_| signature_holds) else {
        return Err(RelayRefusal::new(
            RelayRefusalCode::Signature,
            "the signature does not verify against the key the message names",
        ));
    };
    if ts.abs_diff(super::protocol::now()) > MAX_LINK_SKEW_SECONDS {
        return Err(RelayRefusal::new(
            RelayRefusalCode::Stale,
            "the clock is outside the skew window",
        ));
    }
    Ok(node.as_str().to_string())
}

/// The frames waiting for `key`, oldest first, at most [`FRAMES_PER_POLL`] and one link reply's
/// worth of bytes, marked delivered.
fn take_frames(state: &mut HubState, key: &str) -> Vec<RelayFrame> {
    let mut frames = Vec::new();
    let mut bytes = 0;
    for id in &state.order {
        let Some(p) = state.pending.get_mut(id) else {
            continue;
        };
        if p.to != key || p.delivered {
            continue;
        }
        if !frames.is_empty()
            && (frames.len() >= FRAMES_PER_POLL || bytes + p.bytes > MAX_LINK_REPLY)
        {
            break;
        }
        p.delivered = true;
        bytes += p.bytes;
        frames.push(p.frame.clone());
    }
    frames
}

// ---------------------------------------------------------------- the node's half

/// How a runtime reaches a relay: three posts. The HTTP adapter is what a server uses; a test
/// puts the hub in the same process behind another adapter without changing a line of the
/// relay.
///
/// ```
/// # use std::sync::Arc;
/// # use std::time::Duration;
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
/// # struct Local(Arc<RelayHub>, Vec<String>);
/// # impl RelayNet for Local {
/// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
/// #         Ok(self.0.send(r, &self.1)) }
/// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
/// #         Ok(self.0.poll(p, &self.1)) }
/// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
/// #         Ok(self.0.answer(a, &self.1)) }
/// # }
/// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
/// # let hub = Arc::new(RelayHub::new());
/// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
/// #     Arc::new(Local(Arc::clone(&hub), allow)) };
/// # let listed = vec![b.public.public_key.clone()];
/// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
/// // a RelayNet that reaches a hub in this process: what a test puts in place of HTTP
/// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
///     vec!["https://hub.example".into()], net(listed), None);
/// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
/// assert_eq!(hub.status().mailboxes.len(), 1);
/// ```
pub trait RelayNet: Send + Sync {
    /// Post a frame and wait for the answerer's reply. `Err` is a transport failure.
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::{HttpRelayNet, RelayNet, RelaySend};
    /// use majordomus_cli::mesh::link::Signed;
    ///
    /// let request = RelaySend { from: "aa".into(), to: "aa-bb".into(), path: "/x".into(),
    ///     message: Signed { body: serde_json::json!({}), sig: String::new() } };
    /// // port 9 discards: no relay answered, so this is Err, never a relay refusal
    /// let error = HttpRelayNet.send("http://127.0.0.1:9", &request).unwrap_err();
    /// assert!(error.contains("127.0.0.1:9"), "{error}");
    /// ```
    fn send(&self, hub: &str, request: &RelaySend) -> Result<RelaySendAnswer, String>;
    /// Poll this runtime's mailbox: the relay waits up to the poll's own wait for a frame, so
    /// the call may block that long. `Err` is a transport failure; a refusal is an `Ok` answer.
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::{HttpRelayNet, RelayNet};
    /// use majordomus_cli::mesh::link::Signed;
    ///
    /// let poll = Signed { body: serde_json::json!({}), sig: String::new() };
    /// let error = HttpRelayNet.poll("http://127.0.0.1:9", &poll).unwrap_err();
    /// assert!(error.contains("/api/v1/mesh/relay/poll"), "{error}");
    /// ```
    fn poll(&self, hub: &str, poll: &Signed) -> Result<RelayPollAnswer, String>;
    /// Post a reply to a relayed frame.
    ///
    /// ```
    /// use majordomus_cli::mesh::hub_relay::{HttpRelayNet, RelayNet};
    /// use majordomus_cli::mesh::link::Signed;
    ///
    /// let answer = Signed { body: serde_json::json!({}), sig: String::new() };
    /// let error = HttpRelayNet.answer("http://127.0.0.1:9", &answer).unwrap_err();
    /// assert!(error.contains("/api/v1/mesh/relay/answer"), "{error}");
    /// ```
    fn answer(&self, hub: &str, answer: &Signed) -> Result<RelayAck, String>;
}

/// The relay over HTTP(S), through the crate's one minimal client (ADR 0032): an `https://`
/// hub over TLS with its certificate verified, a cleartext one only on a private or overlay
/// address. Every wait is the relay's own plus a margin, never unbounded.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::{HttpRelayNet, RelayNet};
/// use majordomus_cli::mesh::link::Signed;
///
/// let poll = Signed { body: serde_json::json!({}), sig: String::new() };
/// // port 9 discards: an unreachable relay is a transport failure that names it
/// let error = HttpRelayNet.poll("http://127.0.0.1:9", &poll).unwrap_err();
/// assert!(error.contains("127.0.0.1:9"), "{error}");
/// ```
pub struct HttpRelayNet;

impl HttpRelayNet {
    fn post<T: serde::de::DeserializeOwned>(
        hub: &str,
        path: &str,
        body: &str,
        wait: Duration,
    ) -> Result<T, String> {
        let bound = crate::mcp::bridge::ReplyBound {
            bytes: MAX_LINK_REPLY + 64 * 1024,
            idle: wait + Duration::from_secs(5),
            within: wait + Duration::from_secs(10),
        };
        let reply = crate::mcp::bridge::request_json_within(
            hub,
            "POST",
            path,
            &[("Content-Type", "application/json")],
            Some(body),
            bound,
        )
        .map_err(|e| format!("{hub}{path}: {e}"))?;
        if reply.status != 200 {
            return Err(format!("{hub}{path}: status {}", reply.status));
        }
        serde_json::from_str(&reply.body)
            .map_err(|e| format!("{hub}{path}: not a relay answer: {e}"))
    }
}

impl RelayNet for HttpRelayNet {
    fn send(&self, hub: &str, request: &RelaySend) -> Result<RelaySendAnswer, String> {
        let body = serde_json::to_string(request).map_err(|e| e.to_string())?;
        Self::post(hub, RELAY_SEND_PATH, &body, Limits::default().send_wait)
    }

    fn poll(&self, hub: &str, poll: &Signed) -> Result<RelayPollAnswer, String> {
        let body = serde_json::to_string(poll).map_err(|e| e.to_string())?;
        Self::post(hub, RELAY_POLL_PATH, &body, Limits::default().poll_wait)
    }

    fn answer(&self, hub: &str, answer: &Signed) -> Result<RelayAck, String> {
        let body = serde_json::to_string(answer).map_err(|e| e.to_string())?;
        Self::post(hub, RELAY_ANSWER_PATH, &body, Duration::from_secs(5))
    }
}

/// Where a runtime stands with one relay.
///
/// ```
/// # use std::sync::Arc;
/// # use std::time::Duration;
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
/// # struct Local(Arc<RelayHub>, Vec<String>);
/// # impl RelayNet for Local {
/// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
/// #         Ok(self.0.send(r, &self.1)) }
/// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
/// #         Ok(self.0.poll(p, &self.1)) }
/// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
/// #         Ok(self.0.answer(a, &self.1)) }
/// # }
/// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
/// # let hub = Arc::new(RelayHub::new());
/// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
/// #     Arc::new(Local(Arc::clone(&hub), allow)) };
/// # let listed = vec![b.public.public_key.clone()];
/// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
/// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
///     vec!["https://hub.example".into()], net(vec![]), None);
/// assert_eq!(client.status()[0].state, RelayClientState::Connecting);
/// assert!(client.poll_once("https://hub.example", Duration::ZERO, &nobody).is_err());
/// assert_eq!(client.status()[0].state, RelayClientState::Refused, "an unlisted key");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RelayClientState {
    /// Not polled yet.
    Connecting,
    /// The relay holds a mailbox for this runtime, and its last poll was answered.
    Polling,
    /// The relay refused the last poll; `detail` says why.
    Refused,
    /// The last poll did not reach the relay.
    Unreachable,
}

/// One relay as this runtime sees it: whether it holds a mailbox here, and what it carried.
///
/// ```
/// # use std::sync::Arc;
/// # use std::time::Duration;
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
/// # struct Local(Arc<RelayHub>, Vec<String>);
/// # impl RelayNet for Local {
/// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
/// #         Ok(self.0.send(r, &self.1)) }
/// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
/// #         Ok(self.0.poll(p, &self.1)) }
/// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
/// #         Ok(self.0.answer(a, &self.1)) }
/// # }
/// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
/// # let hub = Arc::new(RelayHub::new());
/// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
/// #     Arc::new(Local(Arc::clone(&hub), allow)) };
/// # let listed = vec![b.public.public_key.clone()];
/// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
/// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
///     vec!["https://hub.example".into()], net(listed), None);
/// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
/// let link: RelayHubLink = client.status().remove(0);
/// assert_eq!(link.hub, "https://hub.example");
/// assert_eq!(link.state, RelayClientState::Polling);
/// assert_eq!((link.polls, link.frames, link.sent), (1, 0, 0));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RelayHubLink {
    /// The relay's URL.
    pub hub: String,
    /// Where this runtime stands with it.
    pub state: RelayClientState,
    /// The last refusal or failure, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Polls answered.
    pub polls: u64,
    /// Frames received through it and answered.
    pub frames: u64,
    /// Frames sent through it whose reply came back.
    pub sent: u64,
}

/// The node's half: polls its mailbox at each relay, answers the frames it is handed through
/// the link's own handlers, and sends this runtime's frames for runtimes reached through a
/// relay. One per cooperating runtime; its statuses are what `mesh doctor` reports.
///
/// ```
/// # use std::sync::Arc;
/// # use std::time::Duration;
/// # use majordomus_cli::mesh::hub_relay::*;
/// # use majordomus_cli::mesh::identity::NodeIdentity;
/// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
/// # struct Local(Arc<RelayHub>, Vec<String>);
/// # impl RelayNet for Local {
/// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
/// #         Ok(self.0.send(r, &self.1)) }
/// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
/// #         Ok(self.0.poll(p, &self.1)) }
/// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
/// #         Ok(self.0.answer(a, &self.1)) }
/// # }
/// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
/// # let hub = Arc::new(RelayHub::new());
/// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
/// #     Arc::new(Local(Arc::clone(&hub), allow)) };
/// # let listed = vec![b.public.public_key.clone()];
/// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
/// # use std::sync::atomic::{AtomicBool, Ordering};
/// // the client tells whoever advertises for it when a relay starts holding its mailbox
/// let advertised = Arc::new(AtomicBool::new(false));
/// let flag = Arc::clone(&advertised);
/// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
///     vec!["https://hub.example".into()], net(listed),
///     Some(Arc::new(move |on| flag.store(on, Ordering::SeqCst))));
/// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
/// assert!(client.reachable() && advertised.load(Ordering::SeqCst));
/// ```
pub struct RelayClient {
    identity: Arc<NodeIdentity>,
    runtime: String,
    hubs: Vec<String>,
    net: Arc<dyn RelayNet>,
    dialable: AtomicBool,
    links: Mutex<BTreeMap<String, RelayHubLink>>,
    cooling: Mutex<BTreeMap<String, Instant>>,
    advertise: Option<Arc<dyn Fn(bool) + Send + Sync>>,
}

impl RelayClient {
    /// A client of `hubs` for one runtime. `advertise` is told whether any relay holds a
    /// mailbox for this runtime, so that the runtime advertises [`RELAY_CAPABILITY`] exactly
    /// while it can be reached that way.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use majordomus_cli::mesh::hub_relay::{HttpRelayNet, RelayClient, RelayClientState};
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    ///
    /// let hubs = vec!["https://a.example".into(), "https://b.example".into()];
    /// let client = RelayClient::new(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "00000000000000bb", hubs, Arc::new(HttpRelayNet), None);
    /// let status = client.status();
    /// assert_eq!(status.len(), 2, "one link per relay, in declaration order");
    /// assert!(status.iter().all(|l| l.state == RelayClientState::Connecting));
    /// assert!(!client.reachable(), "nothing polled yet");
    /// ```
    pub fn new(
        identity: Arc<NodeIdentity>,
        runtime: &str,
        hubs: Vec<String>,
        net: Arc<dyn RelayNet>,
        advertise: Option<Arc<dyn Fn(bool) + Send + Sync>>,
    ) -> Self {
        let links = hubs
            .iter()
            .map(|hub| {
                (
                    hub.clone(),
                    RelayHubLink {
                        hub: hub.clone(),
                        state: RelayClientState::Connecting,
                        detail: None,
                        polls: 0,
                        frames: 0,
                        sent: 0,
                    },
                )
            })
            .collect();
        RelayClient {
            identity,
            runtime: runtime.to_string(),
            hubs,
            net,
            dialable: AtomicBool::new(true),
            links: Mutex::new(links),
            cooling: Mutex::new(BTreeMap::new()),
            advertise,
        }
    }

    /// The relays this runtime polls and sends through, in declaration order: fixed for the
    /// client's life, so a declaration that names other relays builds another client.
    pub fn hubs(&self) -> &[String] {
        &self.hubs
    }

    /// Say whether another machine can dial this runtime directly: what each poll tells the
    /// relay, which serves a runtime nobody can dial first.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use std::time::Duration;
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
    /// # struct Local(Arc<RelayHub>, Vec<String>);
    /// # impl RelayNet for Local {
    /// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
    /// #         Ok(self.0.send(r, &self.1)) }
    /// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
    /// #         Ok(self.0.poll(p, &self.1)) }
    /// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
    /// #         Ok(self.0.answer(a, &self.1)) }
    /// # }
    /// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let hub = Arc::new(RelayHub::new());
    /// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
    /// #     Arc::new(Local(Arc::clone(&hub), allow)) };
    /// # let listed = vec![b.public.public_key.clone()];
    /// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
    /// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
    ///     vec!["https://hub.example".into()], net(listed), None);
    /// client.set_dialable(false);
    /// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
    /// assert!(!hub.status().mailboxes[0].dialable, "the relay is told, and serves it first");
    /// ```
    pub fn set_dialable(&self, dialable: bool) {
        self.dialable.store(dialable, Ordering::Relaxed);
    }

    /// Every relay as this runtime sees it, in declaration order.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use std::time::Duration;
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
    /// # struct Local(Arc<RelayHub>, Vec<String>);
    /// # impl RelayNet for Local {
    /// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
    /// #         Ok(self.0.send(r, &self.1)) }
    /// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
    /// #         Ok(self.0.poll(p, &self.1)) }
    /// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
    /// #         Ok(self.0.answer(a, &self.1)) }
    /// # }
    /// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let hub = Arc::new(RelayHub::new());
    /// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
    /// #     Arc::new(Local(Arc::clone(&hub), allow)) };
    /// # let listed = vec![b.public.public_key.clone()];
    /// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
    /// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
    ///     vec!["https://hub.example".into()], net(vec![]), None);
    /// assert!(client.poll_once("https://hub.example", Duration::ZERO, &nobody).is_err());
    /// let link = &client.status()[0];
    /// assert_eq!(link.state, RelayClientState::Refused);
    /// assert!(link.detail.as_deref().unwrap().contains("untrusted"), "{link:?}");
    /// ```
    pub fn status(&self) -> Vec<RelayHubLink> {
        let links = self.links.lock().unwrap_or_else(|p| p.into_inner());
        self.hubs
            .iter()
            .filter_map(|hub| links.get(hub).cloned())
            .collect()
    }

    /// Whether any relay holds a mailbox for this runtime now.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use std::time::Duration;
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
    /// # struct Local(Arc<RelayHub>, Vec<String>);
    /// # impl RelayNet for Local {
    /// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
    /// #         Ok(self.0.send(r, &self.1)) }
    /// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
    /// #         Ok(self.0.poll(p, &self.1)) }
    /// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
    /// #         Ok(self.0.answer(a, &self.1)) }
    /// # }
    /// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let hub = Arc::new(RelayHub::new());
    /// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
    /// #     Arc::new(Local(Arc::clone(&hub), allow)) };
    /// # let listed = vec![b.public.public_key.clone()];
    /// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
    /// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
    ///     vec!["https://hub.example".into()], net(listed), None);
    /// assert!(!client.reachable());
    /// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
    /// assert!(client.reachable(), "the relay holds a mailbox for it now");
    /// ```
    pub fn reachable(&self) -> bool {
        self.status()
            .iter()
            .any(|l| l.state == RelayClientState::Polling)
    }

    fn record(&self, hub: &str, change: impl FnOnce(&mut RelayHubLink)) {
        let before = self.reachable();
        {
            let mut links = self.links.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(link) = links.get_mut(hub) {
                change(link);
            }
        }
        let after = self.reachable();
        if before != after {
            if let Some(advertise) = &self.advertise {
                advertise(after);
            }
        }
    }

    fn cooling_until(&self, hub: &str) -> Option<Instant> {
        let cooling = self.cooling.lock().unwrap_or_else(|p| p.into_inner());
        cooling.get(hub).copied().filter(|t| *t > Instant::now())
    }

    fn cool(&self, hub: &str, refusal: &RelayRefusal) {
        if let Some(ms) = refusal.retry_after_ms {
            let until = Instant::now() + Duration::from_millis(ms);
            self.cooling
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(hub.to_string(), until);
        }
    }

    /// Send a link message to `to` through `hub` and return the answerer's reply. A relay
    /// refusal is a transport failure here — the relay did not carry the frame, and the
    /// dialer tries its next endpoint — that names the relay and its rule; a relay that said
    /// when to retry is not asked again before then.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use std::time::Duration;
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
    /// # struct Local(Arc<RelayHub>, Vec<String>);
    /// # impl RelayNet for Local {
    /// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
    /// #         Ok(self.0.send(r, &self.1)) }
    /// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
    /// #         Ok(self.0.poll(p, &self.1)) }
    /// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
    /// #         Ok(self.0.answer(a, &self.1)) }
    /// # }
    /// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let hub = Arc::new(RelayHub::new());
    /// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
    /// #     Arc::new(Local(Arc::clone(&hub), allow)) };
    /// # let listed = vec![b.public.public_key.clone()];
    /// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
    /// let a = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// let client = RelayClient::new(Arc::clone(&a), "00000000000000aa",
    ///     vec!["https://hub.example".into()], net(vec![a.public.public_key.clone()]), None);
    /// let message = sign(&a, Domain::SyncRequest, serde_json::json!({"link": "l", "counter": 1}));
    /// let to = format!("{}-00000000000000bb", b.public.node_id);
    /// // nobody polls for `to`: the relay did not carry it, and the error names the relay and why
    /// let error = client.send("https://hub.example", &to, SYNC_PATH, &message).unwrap_err();
    /// assert!(error.starts_with("relay https://hub.example: no_mailbox"), "{error}");
    /// ```
    pub fn send(
        &self,
        hub: &str,
        to: &str,
        path: &str,
        message: &Signed,
    ) -> Result<LinkReply, String> {
        if self.cooling_until(hub).is_some() {
            return Err(format!(
                "relay {hub}: bound: cooling down after its last refusal"
            ));
        }
        let request = RelaySend {
            from: self.identity.public.public_key.clone(),
            to: to.to_string(),
            path: path.to_string(),
            message: message.clone(),
        };
        let answer = self.net.send(hub, &request)?;
        match (answer.reply, answer.refusal) {
            (Some(reply), _) => {
                self.record(hub, |l| l.sent += 1);
                Ok(reply)
            }
            (None, Some(refusal)) => {
                self.cool(hub, &refusal);
                Err(format!("relay {hub}: {refusal}"))
            }
            (None, None) => Err(format!("relay {hub}: an empty answer")),
        }
    }

    /// One poll of `hub`: open or refresh this runtime's mailbox, and answer every frame it
    /// hands over with `answer` — the link's own handlers — posting each reply back signed.
    /// Returns how many frames were answered; `Err` names why the poll did not succeed, and
    /// when the relay said how long to wait, that wait.
    ///
    /// ```
    /// # use std::sync::Arc;
    /// # use std::time::Duration;
    /// # use majordomus_cli::mesh::hub_relay::*;
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode, Signed, SYNC_PATH};
    /// # struct Local(Arc<RelayHub>, Vec<String>);
    /// # impl RelayNet for Local {
    /// #     fn send(&self, _: &str, r: &RelaySend) -> Result<RelaySendAnswer, String> {
    /// #         Ok(self.0.send(r, &self.1)) }
    /// #     fn poll(&self, _: &str, p: &Signed) -> Result<RelayPollAnswer, String> {
    /// #         Ok(self.0.poll(p, &self.1)) }
    /// #     fn answer(&self, _: &str, a: &Signed) -> Result<RelayAck, String> {
    /// #         Ok(self.0.answer(a, &self.1)) }
    /// # }
    /// # let b = Arc::new(NodeIdentity::ephemeral().unwrap());
    /// # let hub = Arc::new(RelayHub::new());
    /// # let net = |allow: Vec<String>| -> Arc<dyn RelayNet> {
    /// #     Arc::new(Local(Arc::clone(&hub), allow)) };
    /// # let listed = vec![b.public.public_key.clone()];
    /// # let nobody = |_: &RelayFrame| LinkReply::refused(RefusalCode::UnknownLink, "say hello");
    /// let client = RelayClient::new(Arc::clone(&b), "00000000000000bb",
    ///     vec!["https://hub.example".into()], net(listed), None);
    /// assert_eq!(client.poll_once("https://hub.example", Duration::ZERO, &nobody), Ok(0));
    /// assert_eq!(client.status()[0].polls, 1);
    /// let stranger = RelayClient::new(Arc::new(NodeIdentity::ephemeral().unwrap()),
    ///     "00000000000000cc", vec!["https://hub.example".into()], net(vec![]), None);
    /// let polled = stranger.poll_once("https://hub.example", Duration::ZERO, &nobody);
    /// let (error, _) = polled.unwrap_err();
    /// assert!(error.contains("untrusted"), "{error}");
    /// ```
    pub fn poll_once(
        &self,
        hub: &str,
        wait: Duration,
        answer: &dyn Fn(&RelayFrame) -> LinkReply,
    ) -> Result<usize, (String, Option<Duration>)> {
        if let Some(until) = self.cooling_until(hub) {
            return Err((
                format!("relay {hub}: cooling down after its last refusal"),
                Some(until.saturating_duration_since(Instant::now())),
            ));
        }
        let body = RelayPoll {
            pk: self.identity.public.public_key.clone(),
            runtime: self.runtime.clone(),
            ts: super::protocol::now(),
            nonce: fresh_token(),
            dialable: self.dialable.load(Ordering::Relaxed),
            wait_ms: wait.as_millis() as u64,
        };
        let signed = sign_relay(
            &self.identity,
            RelayDomain::Poll,
            serde_json::to_value(&body).expect("a poll serializes"),
        );
        let polled = match self.net.poll(hub, &signed) {
            Ok(polled) => polled,
            Err(e) => {
                self.record(hub, |l| {
                    l.state = RelayClientState::Unreachable;
                    l.detail = Some(e.clone());
                });
                return Err((e, None));
            }
        };
        if let Some(refusal) = polled.refusal {
            self.cool(hub, &refusal);
            let detail = format!("relay {hub}: {refusal}");
            self.record(hub, |l| {
                l.state = RelayClientState::Refused;
                l.detail = Some(detail.clone());
            });
            return Err((detail, refusal.retry_after_ms.map(Duration::from_millis)));
        }
        self.record(hub, |l| {
            l.state = RelayClientState::Polling;
            l.detail = None;
            l.polls += 1;
        });
        let mut answered = 0;
        for frame in &polled.frames {
            let reply = answer(frame);
            let body = RelayAnswer {
                pk: self.identity.public.public_key.clone(),
                runtime: self.runtime.clone(),
                id: frame.id.clone(),
                reply,
                ts: super::protocol::now(),
            };
            let signed = sign_relay(
                &self.identity,
                RelayDomain::Answer,
                serde_json::to_value(&body).expect("an answer serializes"),
            );
            match self.net.answer(hub, &signed) {
                Ok(ack) if ack.accepted => answered += 1,
                Ok(ack) => {
                    tracing::debug!(hub, refusal = ?ack.refusal, "a relayed reply was not taken")
                }
                Err(e) => {
                    tracing::debug!(hub, error = %e, "a relayed reply did not reach the relay")
                }
            }
        }
        self.record(hub, |l| l.frames += answered as u64);
        Ok(answered)
    }
}

/// The variable that says which paths a runtime takes to other machines: `direct`, `relay`,
/// or both (the default, and what an empty or unknown value means). `relay` alone keeps a
/// runtime off other machines' own addresses, as a network that blocks them would; `direct`
/// alone neither polls nor dials a relay.
pub const PATHS_VARIABLE: &str = "MAJORDOMUS_MESH_PATHS";

/// Which paths `value` of [`PATHS_VARIABLE`] allows, as `(direct, relay)`.
///
/// ```
/// use majordomus_cli::mesh::hub_relay::paths_from;
/// assert_eq!(paths_from(None), (true, true));
/// assert_eq!(paths_from(Some("relay")), (false, true));
/// assert_eq!(paths_from(Some("direct")), (true, false));
/// assert_eq!(paths_from(Some(" direct , relay ")), (true, true));
/// assert_eq!(paths_from(Some("carrier-pigeon")), (true, true), "nothing known: both");
/// ```
pub fn paths_from(value: Option<&str>) -> (bool, bool) {
    let words: Vec<&str> = value
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|w| *w == "direct" || *w == "relay")
        .collect();
    if words.is_empty() {
        return (true, true);
    }
    (words.contains(&"direct"), words.contains(&"relay"))
}

/// The relay client of a runtime a server starts: over the declaration's TLS rendezvous
/// endpoints ([`relay_hubs`]) less the node's own, unless [`PATHS_VARIABLE`] turns the relay
/// off or the declaration names none; it advertises [`RELAY_CAPABILITY`] on `mesh` while a
/// relay holds its mailbox. With it, whether the runtime dials direct paths too.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::mesh::config::MeshConfig;
/// use majordomus_cli::mesh::hub_relay::relay_for;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::manager::MeshRuntime;
///
/// let config: MeshConfig = serde_json::from_value(serde_json::json!({
///     "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
///     "rendezvous": { "endpoints": ["http://10.0.0.1:8791", "https://hub.example"] },
/// })).unwrap();
/// let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
/// let mesh = Arc::new(MeshRuntime::new());
/// let (client, direct) = relay_for(&config, &identity, "0000000000000001", &[], None,
///     Arc::clone(&mesh)).expect("a TLS hub is a relay");
/// assert_eq!(client.hubs(), ["https://hub.example"]);
/// assert!(direct);
/// assert!(relay_for(&config, &identity, "0000000000000001", &[], Some("direct"), mesh).is_none());
/// ```
pub fn relay_for(
    config: &super::MeshConfig,
    identity: &Arc<NodeIdentity>,
    runtime: &str,
    advertised: &[String],
    paths: Option<&str>,
    mesh: Arc<super::MeshRuntime>,
) -> Option<(Arc<RelayClient>, bool)> {
    let (direct, relay) = paths_from(paths);
    let hubs = relay_hubs(&config.rendezvous.endpoints, advertised);
    if !relay || hubs.is_empty() {
        return None;
    }
    let advertise: Arc<dyn Fn(bool) + Send + Sync> =
        Arc::new(move |on| mesh.set_capability(RELAY_CAPABILITY, on));
    let client = RelayClient::new(
        Arc::clone(identity),
        runtime,
        hubs,
        Arc::new(HttpRelayNet),
        Some(advertise),
    );
    Some((Arc::new(client), direct))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::link::{sign, LinkReply, RefusalCode, RuntimeCard};

    fn node() -> NodeIdentity {
        NodeIdentity::ephemeral().unwrap()
    }

    fn key_of(n: &NodeIdentity, slot: &str) -> String {
        format!("{}-{slot}", n.public.node_id)
    }

    fn poll_of(n: &NodeIdentity, slot: &str, dialable: bool, wait_ms: u64) -> Signed {
        sign_relay(
            n,
            RelayDomain::Poll,
            serde_json::to_value(RelayPoll {
                pk: n.public.public_key.clone(),
                runtime: slot.into(),
                ts: crate::mesh::protocol::now(),
                nonce: fresh_token(),
                dialable,
                wait_ms,
            })
            .unwrap(),
        )
    }

    fn sync_from(n: &NodeIdentity, to: &str, size: usize) -> RelaySend {
        RelaySend {
            from: n.public.public_key.clone(),
            to: to.into(),
            path: SYNC_PATH.into(),
            message: sign(
                n,
                Domain::SyncRequest,
                serde_json::json!({"link": "l", "pad": "x".repeat(size)}),
            ),
        }
    }

    fn answer_of(n: &NodeIdentity, slot: &str, id: &str, reply: LinkReply) -> Signed {
        sign_relay(
            n,
            RelayDomain::Answer,
            serde_json::to_value(RelayAnswer {
                pk: n.public.public_key.clone(),
                runtime: slot.into(),
                id: id.into(),
                reply,
                ts: crate::mesh::protocol::now(),
            })
            .unwrap(),
        )
    }

    fn quick() -> Limits {
        Limits {
            send_wait: Duration::from_millis(300),
            poll_wait: Duration::from_millis(200),
            ..Limits::default()
        }
    }

    fn code(r: &Option<RelayRefusal>) -> RelayRefusalCode {
        r.as_ref().expect("a refusal").code
    }

    /// A sender waiting on `hub` in a thread of its own.
    fn sending(
        hub: &Arc<RelayHub>,
        request: RelaySend,
        allow: &[String],
    ) -> std::thread::JoinHandle<RelaySendAnswer> {
        let (hub, allow) = (Arc::clone(hub), allow.to_vec());
        std::thread::spawn(move || hub.send(&request, &allow))
    }

    fn wait_queued(hub: &RelayHub, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while hub
            .status()
            .mailboxes
            .iter()
            .map(|m| m.queued)
            .sum::<usize>()
            < n
        {
            assert!(Instant::now() < deadline, "nothing was queued");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn every_code_has_its_word_and_a_refusal_reads_as_one() {
        use RelayRefusalCode::*;
        for c in [
            Malformed,
            Signature,
            Untrusted,
            Stale,
            Replay,
            Bound,
            NoMailbox,
            Timeout,
            UnknownFrame,
            NotActive,
        ] {
            assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
        }
        let r = RelayRefusal::new(Bound, "full").retry(Duration::from_millis(1500));
        assert_eq!(r.retry_after_ms, Some(1500));
        assert_eq!(r.to_string(), "bound: full");
    }

    #[test]
    fn endpoints_hubs_and_paths_are_read_as_written() {
        let e = relay_endpoint("https://h", "aa-bb");
        assert_eq!(parse_relay_endpoint(&e), Some(("https://h", "aa-bb")));
        assert_eq!(parse_relay_endpoint("relay:@https://h"), None);
        assert_eq!(parse_relay_endpoint("relay:aa-bb@"), None);
        assert_eq!(parse_relay_endpoint("relay:aa-bb"), None);
        assert_eq!(parse_relay_endpoint("10.0.0.1:1"), None);
        let declared = vec![
            "http://10.0.0.1:1".to_string(),
            "https://a/".into(),
            "https://a".into(),
            "https://b".into(),
        ];
        assert_eq!(relay_hubs(&declared, &["https://b/".into()]), ["https://a"]);
        assert_eq!(paths_from(None), (true, true));
        assert_eq!(paths_from(Some("")), (true, true));
        assert_eq!(paths_from(Some("relay")), (false, true));
        assert_eq!(paths_from(Some("direct")), (true, false));
        assert_eq!(paths_from(Some("direct,relay")), (true, true));
        assert_eq!(paths_from(Some("nope")), (true, true));
        assert!(runtime_key_shape(&format!(
            "{}-{}",
            "a".repeat(32),
            "b".repeat(16)
        )));
        assert!(!runtime_key_shape("a-b"));
        assert!(!runtime_key_shape(&format!(
            "{}-{}",
            "g".repeat(32),
            "b".repeat(16)
        )));
        assert!(!runtime_key_shape("nodash"));
        assert!(!runtime_slot("ABCDEF0123456789"));
        assert!(nonce_shape(&fresh_token()) && !nonce_shape("xyz"));
    }

    #[test]
    fn relay_for_follows_the_declaration_and_the_paths() {
        let config: crate::mesh::MeshConfig = serde_json::from_value(serde_json::json!({
            "schema": "mesh/v1", "kind": "mesh", "id": "m", "enabled": true,
            "rendezvous": { "endpoints": ["http://10.0.0.1:8791", "https://hub.example"] },
        }))
        .unwrap();
        let identity = Arc::new(node());
        let mesh = Arc::new(crate::mesh::MeshRuntime::new());
        let (client, direct) = relay_for(
            &config,
            &identity,
            "0000000000000001",
            &[],
            Some("relay"),
            Arc::clone(&mesh),
        )
        .unwrap();
        assert_eq!(client.hubs(), ["https://hub.example"]);
        assert!(!direct, "relay alone");
        // its advertisement reaches the mesh (inactive here, so it changes nothing)
        (client.advertise.as_ref().unwrap())(true);
        assert!(relay_for(
            &config,
            &identity,
            "0000000000000001",
            &["https://hub.example".into()],
            None,
            Arc::clone(&mesh)
        )
        .is_none());
        assert!(relay_for(
            &config,
            &identity,
            "0000000000000001",
            &[],
            Some("direct"),
            mesh
        )
        .is_none());
    }

    #[test]
    fn a_frame_is_carried_and_its_reply_comes_back_unopened() {
        let (a, b) = (node(), node());
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let hub = Arc::new(RelayHub::with_limits(quick()));
        assert!(hub
            .poll(&poll_of(&b, "00000000000000bb", false, 0), &allow)
            .refusal
            .is_none());
        let to = key_of(&b, "00000000000000bb");
        let sender = sending(&hub, sync_from(&a, &to, 10), &allow);
        wait_queued(&hub, 1);
        let polled = hub.poll(&poll_of(&b, "00000000000000bb", false, 100), &allow);
        assert_eq!(polled.frames.len(), 1);
        let reply = LinkReply::refused(RefusalCode::UnknownLink, "say hello");
        let ack = hub.answer(
            &answer_of(&b, "00000000000000bb", &polled.frames[0].id, reply.clone()),
            &allow,
        );
        assert!(ack.accepted);
        // a second answer for the same frame is not taken
        let twice = hub.answer(
            &answer_of(&b, "00000000000000bb", &polled.frames[0].id, reply.clone()),
            &allow,
        );
        assert_eq!(code(&twice.refusal), RelayRefusalCode::UnknownFrame);
        let answer = sender.join().unwrap();
        assert_eq!(answer.reply, Some(reply));
        let status = hub.status();
        assert_eq!(status.counters.relayed, 1);
        assert_eq!(status.held_bytes, 0);
        assert_eq!(status.mailboxes[0].runtime, to);
        assert!(!status.mailboxes[0].dialable);
    }

    #[test]
    fn a_send_is_refused_before_the_relay_looks_at_its_state() {
        let (a, b, stranger) = (node(), node(), node());
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let hub = RelayHub::with_limits(quick());
        let to = key_of(&b, "00000000000000bb");
        let refused = |r: RelaySend| code(&hub.send(&r, &allow).refusal);
        assert_eq!(
            refused(sync_from(&a, &to, MAX_LINK_MESSAGE)),
            RelayRefusalCode::Bound
        );
        let mut wrong_path = sync_from(&a, &to, 1);
        wrong_path.path = "/api/v1/elsewhere".into();
        assert_eq!(refused(wrong_path), RelayRefusalCode::Malformed);
        assert_eq!(
            refused(sync_from(&a, "nobody", 1)),
            RelayRefusalCode::Malformed
        );
        assert_eq!(
            refused(sync_from(&stranger, &to, 1)),
            RelayRefusalCode::Untrusted
        );
        let mut forged = sync_from(&b, &to, 1);
        forged.from = a.public.public_key.clone();
        assert_eq!(refused(forged), RelayRefusalCode::Signature);
        // a hello must be a hello, from the frame's sender, for the frame's recipient
        let not_hello = RelaySend {
            path: HELLO_PATH.into(),
            message: sign(&a, Domain::Hello, serde_json::json!({"hello": 1})),
            ..sync_from(&a, &to, 1)
        };
        assert_eq!(refused(not_hello), RelayRefusalCode::Malformed);
        let card = RuntimeCard {
            pk: a.public.public_key.clone(),
            runtime: "00000000000000aa".into(),
            instance: a.public.instance_id.as_str().into(),
            repo: "r".repeat(32),
            name: String::new(),
            version: String::new(),
            features: vec![],
            endpoints: vec![],
        };
        let hello_to = |to_field: Option<String>| Hello {
            proto_min: 1,
            proto_max: 1,
            card: card.clone(),
            nonce: fresh_token(),
            ts: crate::mesh::protocol::now(),
            to: to_field,
        };
        let misaddressed = RelaySend {
            path: HELLO_PATH.into(),
            message: sign(
                &a,
                Domain::Hello,
                serde_json::to_value(hello_to(Some("someone-else".into()))).unwrap(),
            ),
            ..sync_from(&a, &to, 1)
        };
        assert_eq!(refused(misaddressed), RelayRefusalCode::Malformed);
        // an addressed hello passes the checks and meets the empty relay
        let addressed = RelaySend {
            path: HELLO_PATH.into(),
            message: sign(
                &a,
                Domain::Hello,
                serde_json::to_value(hello_to(Some(to.clone()))).unwrap(),
            ),
            ..sync_from(&a, &to, 1)
        };
        assert_eq!(refused(addressed), RelayRefusalCode::NoMailbox);
        assert_eq!(hub.status().counters.refused.values().sum::<u64>(), 8);
    }

    #[test]
    fn every_bound_of_the_relay_refuses_and_names_itself() {
        let (a, b, c) = (node(), node(), node());
        let allow = vec![
            a.public.public_key.clone(),
            b.public.public_key.clone(),
            c.public.public_key.clone(),
        ];
        let open = |hub: &RelayHub| {
            assert!(hub
                .poll(&poll_of(&b, "00000000000000bb", true, 0), &allow)
                .refusal
                .is_none())
        };
        let to = key_of(&b, "00000000000000bb");

        // the links metered
        let hub = Arc::new(RelayHub::with_limits(Limits {
            links: 1,
            ..quick()
        }));
        open(&hub);
        assert_eq!(
            code(&hub.send(&sync_from(&a, &to, 1), &allow).refusal),
            RelayRefusalCode::Timeout
        );
        let r = hub.send(&sync_from(&c, &to, 1), &allow).refusal.unwrap();
        assert!(
            r.detail.contains("links") && r.retry_after_ms.is_some(),
            "{r:?}"
        );

        // the frames and bytes of one link per window, and the window that resets them
        let hub = Arc::new(RelayHub::with_limits(Limits {
            frames_per_link: 1,
            link_window: Duration::from_millis(400),
            ..quick()
        }));
        open(&hub);
        hub.send(&sync_from(&a, &to, 1), &allow);
        let r = hub.send(&sync_from(&a, &to, 1), &allow).refusal.unwrap();
        assert_eq!(r.code, RelayRefusalCode::Bound);
        assert!(r.detail.contains("1 frames"), "{r:?}");
        std::thread::sleep(Duration::from_millis(450));
        open(&hub);
        assert_eq!(
            code(&hub.send(&sync_from(&a, &to, 1), &allow).refusal),
            RelayRefusalCode::Timeout,
            "a new window"
        );

        // the senders waiting
        let hub = Arc::new(RelayHub::with_limits(Limits {
            waiting_sends: 1,
            ..quick()
        }));
        open(&hub);
        let first = sending(&hub, sync_from(&a, &to, 1), &allow);
        wait_queued(&hub, 1);
        let r = hub.send(&sync_from(&c, &to, 1), &allow).refusal.unwrap();
        assert!(r.detail.contains("senders"), "{r:?}");
        first.join().unwrap();

        // the frames and bytes of one mailbox
        let hub = Arc::new(RelayHub::with_limits(Limits {
            frames_per_mailbox: 1,
            ..quick()
        }));
        open(&hub);
        let first = sending(&hub, sync_from(&a, &to, 1), &allow);
        wait_queued(&hub, 1);
        let r = hub.send(&sync_from(&c, &to, 1), &allow).refusal.unwrap();
        assert!(r.detail.contains("mailbox"), "{r:?}");
        first.join().unwrap();

        // the whole budget
        let hub = Arc::new(RelayHub::with_limits(Limits {
            byte_budget: 300,
            ..quick()
        }));
        open(&hub);
        let r = hub.send(&sync_from(&a, &to, 400), &allow).refusal.unwrap();
        assert!(r.detail.contains("of its 300 bytes"), "{r:?}");
    }

    #[test]
    fn a_sender_whose_answerer_stops_polling_is_told_so() {
        let (a, b) = (node(), node());
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let hub = Arc::new(RelayHub::with_limits(Limits {
            send_wait: Duration::from_secs(5),
            mailbox_idle: Duration::from_millis(50),
            ..quick()
        }));
        hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        let to = key_of(&b, "00000000000000bb");
        let sender = sending(&hub, sync_from(&a, &to, 1), &allow);
        wait_queued(&hub, 1);
        std::thread::sleep(Duration::from_millis(80));
        // the next look at the relay prunes the idle mailbox, and the sender hears why
        let _ = hub.status();
        hub.changed.notify_all();
        let answer = sender.join().unwrap();
        assert_eq!(code(&answer.refusal), RelayRefusalCode::NoMailbox);
        assert!(hub.status().mailboxes.is_empty());
        assert_eq!(hub.status().held_bytes, 0);
    }

    #[test]
    fn a_poll_is_admitted_once_signed_fresh_and_within_the_mailboxes() {
        let (b, stranger) = (node(), node());
        let allow = vec![b.public.public_key.clone()];
        let hub = RelayHub::with_limits(quick());
        let malformed = Signed {
            body: serde_json::json!({"poll": true}),
            sig: String::new(),
        };
        assert_eq!(
            code(&hub.poll(&malformed, &allow).refusal),
            RelayRefusalCode::Malformed
        );
        assert_eq!(
            code(
                &hub.poll(&poll_of(&stranger, "00000000000000cc", true, 0), &allow)
                    .refusal
            ),
            RelayRefusalCode::Untrusted
        );
        let mut forged = poll_of(&b, "00000000000000bb", true, 0);
        forged.body["wait_ms"] = serde_json::json!(5);
        assert_eq!(
            code(&hub.poll(&forged, &allow).refusal),
            RelayRefusalCode::Signature
        );
        let stale = sign_relay(
            &b,
            RelayDomain::Poll,
            serde_json::to_value(RelayPoll {
                pk: b.public.public_key.clone(),
                runtime: "00000000000000bb".into(),
                ts: 1,
                nonce: fresh_token(),
                dialable: true,
                wait_ms: 0,
            })
            .unwrap(),
        );
        assert_eq!(
            code(&hub.poll(&stale, &allow).refusal),
            RelayRefusalCode::Stale
        );
        assert_eq!(
            code(&hub.poll(&poll_of(&b, "BB", true, 0), &allow).refusal),
            RelayRefusalCode::Malformed
        );
        let once = poll_of(&b, "00000000000000bb", true, 0);
        assert!(hub.poll(&once, &allow).refusal.is_none());
        assert_eq!(
            code(&hub.poll(&once, &allow).refusal),
            RelayRefusalCode::Replay
        );
        // the nonces remembered are bounded
        let full = RelayHub::with_limits(Limits {
            nonces: 1,
            ..quick()
        });
        assert!(full
            .poll(&poll_of(&b, "00000000000000bb", true, 0), &allow)
            .refusal
            .is_none());
        let r = full
            .poll(&poll_of(&b, "00000000000000bb", true, 0), &allow)
            .refusal
            .unwrap();
        assert!(r.detail.contains("nonces"), "{r:?}");
    }

    #[test]
    fn a_runtime_nobody_can_dial_is_given_a_mailbox_first() {
        let (n, m) = (node(), node());
        let allow = vec![n.public.public_key.clone(), m.public.public_key.clone()];
        let hub = RelayHub::with_limits(Limits {
            mailboxes: 2,
            mailboxes_per_node: 1,
            ..quick()
        });
        assert!(hub
            .poll(&poll_of(&n, "0000000000000001", true, 0), &allow)
            .refusal
            .is_none());
        // a second dialable runtime of the same machine waits its turn
        let r = hub
            .poll(&poll_of(&n, "0000000000000002", true, 0), &allow)
            .refusal
            .unwrap();
        assert!(r.detail.contains("mailboxes") && r.retry_after_ms.is_some());
        // one nobody can dial displaces the dialable one of its machine
        assert!(hub
            .poll(&poll_of(&n, "0000000000000003", false, 0), &allow)
            .refusal
            .is_none());
        let held: Vec<String> = hub
            .status()
            .mailboxes
            .into_iter()
            .map(|m| m.runtime)
            .collect();
        assert_eq!(held, [key_of(&n, "0000000000000003")]);
        // a second undialable one of that machine has nobody to displace
        assert_eq!(
            code(
                &hub.poll(&poll_of(&n, "0000000000000004", false, 0), &allow)
                    .refusal
            ),
            RelayRefusalCode::Bound
        );
        // the global bound: another machine fills it, and its undialable runtime displaces
        // the oldest dialable mailbox of any machine
        assert!(hub
            .poll(&poll_of(&m, "0000000000000005", true, 0), &allow)
            .refusal
            .is_none());
        let hub = RelayHub::with_limits(Limits {
            mailboxes: 1,
            ..quick()
        });
        assert!(hub
            .poll(&poll_of(&n, "0000000000000001", true, 0), &allow)
            .refusal
            .is_none());
        assert!(hub
            .poll(&poll_of(&m, "0000000000000002", false, 0), &allow)
            .refusal
            .is_none());
        assert_eq!(
            hub.status().mailboxes[0].runtime,
            key_of(&m, "0000000000000002")
        );
    }

    #[test]
    fn one_waiter_per_mailbox_and_a_poll_hands_over_a_bounded_batch() {
        let (a, b) = (node(), node());
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let hub = Arc::new(RelayHub::with_limits(Limits {
            send_wait: Duration::from_secs(3),
            poll_wait: Duration::from_secs(2),
            ..Limits::default()
        }));
        hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        // a poll waiting, and a second poll of the same mailbox, which answers at once
        let waiter = {
            let (hub, allow, p) = (
                Arc::clone(&hub),
                allow.clone(),
                poll_of(&b, "00000000000000bb", true, 2000),
            );
            std::thread::spawn(move || hub.poll(&p, &allow))
        };
        std::thread::sleep(Duration::from_millis(100));
        let started = Instant::now();
        let second = hub.poll(&poll_of(&b, "00000000000000bb", true, 2000), &allow);
        assert!(second.frames.is_empty() && started.elapsed() < Duration::from_millis(500));
        // the waiter wakes for the first frame
        let to = key_of(&b, "00000000000000bb");
        let s1 = sending(&hub, sync_from(&a, &to, 1), &allow);
        let woke = waiter.join().unwrap();
        assert_eq!(woke.frames.len(), 1);
        let reply = LinkReply::refused(RefusalCode::UnknownLink, "x");
        hub.answer(
            &answer_of(&b, "00000000000000bb", &woke.frames[0].id, reply.clone()),
            &allow,
        );
        s1.join().unwrap();
        // five frames queued are handed over four at a time
        let senders: Vec<_> = (0..5)
            .map(|_| sending(&hub, sync_from(&a, &to, 1), &allow))
            .collect();
        wait_queued(&hub, 5);
        let batch = hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        assert_eq!(batch.frames.len(), FRAMES_PER_POLL);
        let rest = hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        assert_eq!(rest.frames.len(), 1);
        for f in batch.frames.iter().chain(&rest.frames) {
            hub.answer(
                &answer_of(&b, "00000000000000bb", &f.id, reply.clone()),
                &allow,
            );
        }
        for s in senders {
            assert!(s.join().unwrap().reply.is_some());
        }
        // a frame larger than what one poll carries beside another waits for the next poll
        let big = MAX_LINK_REPLY / 2 + 1;
        let hub = Arc::new(RelayHub::with_limits(Limits {
            bytes_per_mailbox: 4 * MAX_LINK_REPLY,
            byte_budget: 8 * MAX_LINK_REPLY,
            bytes_per_link: 8 * MAX_LINK_REPLY,
            send_wait: Duration::from_millis(500),
            ..Limits::default()
        }));
        hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        let s1 = sending(
            &hub,
            sync_from(&a, &to, big.min(MAX_LINK_MESSAGE - 1024)),
            &allow,
        );
        let s2 = sending(
            &hub,
            sync_from(&a, &to, big.min(MAX_LINK_MESSAGE - 1024)),
            &allow,
        );
        wait_queued(&hub, 2);
        assert_eq!(
            hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow)
                .frames
                .len(),
            1
        );
        s1.join().unwrap();
        s2.join().unwrap();
    }

    #[test]
    fn an_answer_is_taken_only_for_its_own_frame_within_the_bounds() {
        let (a, b, stranger) = (node(), node(), node());
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let hub = Arc::new(RelayHub::with_limits(Limits {
            send_wait: Duration::from_secs(3),
            ..quick()
        }));
        let refused = |s: &Signed| code(&hub.answer(s, &allow).refusal);
        let malformed = Signed {
            body: serde_json::json!([]),
            sig: String::new(),
        };
        assert_eq!(refused(&malformed), RelayRefusalCode::Malformed);
        let reply = LinkReply::refused(RefusalCode::UnknownLink, "x");
        assert_eq!(
            refused(&answer_of(
                &stranger,
                "00000000000000cc",
                "f",
                reply.clone()
            )),
            RelayRefusalCode::Untrusted
        );
        let huge = LinkReply::refused(RefusalCode::UnknownLink, "x".repeat(MAX_LINK_REPLY));
        assert_eq!(
            refused(&answer_of(&b, "00000000000000bb", "f", huge)),
            RelayRefusalCode::Bound
        );
        assert_eq!(
            refused(&answer_of(&b, "00000000000000bb", "f", reply.clone())),
            RelayRefusalCode::UnknownFrame
        );
        // a frame delivered to B is not A's to answer, and an answer past the budget is refused
        hub.poll(&poll_of(&b, "00000000000000bb", true, 0), &allow);
        let to = key_of(&b, "00000000000000bb");
        let sender = sending(&hub, sync_from(&a, &to, 1), &allow);
        wait_queued(&hub, 1);
        let frame = hub
            .poll(&poll_of(&b, "00000000000000bb", true, 0), &allow)
            .frames[0]
            .clone();
        assert_eq!(
            refused(&answer_of(&a, "00000000000000bb", &frame.id, reply.clone())),
            RelayRefusalCode::UnknownFrame
        );
        hub.lock().held = hub.limits.byte_budget;
        assert_eq!(
            refused(&answer_of(&b, "00000000000000bb", &frame.id, reply.clone())),
            RelayRefusalCode::Bound
        );
        let held = hub.lock().held;
        hub.lock().held = held - hub.limits.byte_budget + json_len(&frame.message);
        assert!(
            hub.answer(&answer_of(&b, "00000000000000bb", &frame.id, reply), &allow)
                .accepted
        );
        assert!(sender.join().unwrap().reply.is_some());
    }

    /// A relay in this process, behind the client's net, with switches for its failures.
    struct Lab {
        hub: Arc<RelayHub>,
        allow: Vec<String>,
        down: AtomicBool,
        empty_sends: AtomicBool,
        refuse_answers: AtomicBool,
    }

    impl RelayNet for Lab {
        fn send(&self, _: &str, request: &RelaySend) -> Result<RelaySendAnswer, String> {
            if self.down.load(Ordering::SeqCst) {
                return Err("down".into());
            }
            if self.empty_sends.load(Ordering::SeqCst) {
                return Ok(RelaySendAnswer {
                    reply: None,
                    refusal: None,
                });
            }
            Ok(self.hub.send(request, &self.allow))
        }
        fn poll(&self, _: &str, poll: &Signed) -> Result<RelayPollAnswer, String> {
            if self.down.load(Ordering::SeqCst) {
                return Err("down".into());
            }
            Ok(self.hub.poll(poll, &self.allow))
        }
        fn answer(&self, _: &str, answer: &Signed) -> Result<RelayAck, String> {
            if self.down.load(Ordering::SeqCst) {
                return Err("down".into());
            }
            if self.refuse_answers.load(Ordering::SeqCst) {
                return Ok(RelayAck::refused(RelayRefusal::new(
                    RelayRefusalCode::UnknownFrame,
                    "x",
                )));
            }
            Ok(self.hub.answer(answer, &self.allow))
        }
    }

    #[test]
    fn a_client_polls_answers_sends_cools_down_and_advertises() {
        let (a, b) = (Arc::new(node()), Arc::new(node()));
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let lab = Arc::new(Lab {
            hub: Arc::new(RelayHub::with_limits(Limits {
                frames_per_link: 1,
                ..quick()
            })),
            allow,
            down: AtomicBool::new(false),
            empty_sends: AtomicBool::new(false),
            refuse_answers: AtomicBool::new(false),
        });
        let advertised = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&advertised);
        let hub = "https://hub.example";
        let bc = Arc::new(RelayClient::new(
            Arc::clone(&b),
            "00000000000000bb",
            vec![hub.into()],
            lab.clone(),
            Some(Arc::new(move |on| seen.lock().unwrap().push(on))),
        ));
        bc.set_dialable(false);
        let ac = RelayClient::new(
            Arc::clone(&a),
            "00000000000000aa",
            vec![hub.into()],
            lab.clone(),
            None,
        );
        assert_eq!(bc.status()[0].state, RelayClientState::Connecting);
        assert!(!bc.reachable());
        // unreachable, then polling: the advertisement follows
        lab.down.store(true, Ordering::SeqCst);
        let (why, wait) = bc
            .poll_once(hub, Duration::ZERO, &|_| unreachable!())
            .unwrap_err();
        assert!(why.contains("down") && wait.is_none());
        assert_eq!(bc.status()[0].state, RelayClientState::Unreachable);
        assert!(ac
            .send(
                hub,
                "x",
                SYNC_PATH,
                &sign(&a, Domain::SyncRequest, serde_json::json!({}))
            )
            .is_err());
        lab.down.store(false, Ordering::SeqCst);
        assert_eq!(
            bc.poll_once(hub, Duration::ZERO, &|_| unreachable!()),
            Ok(0)
        );
        assert!(bc.reachable());
        assert_eq!(*advertised.lock().unwrap(), [true]);
        // a frame sent by A is answered by B's handler and comes back
        let to = key_of(&b, "00000000000000bb");
        let message = sign(&a, Domain::SyncRequest, serde_json::json!({"link": "l"}));
        let sender = {
            let (m, to) = (message.clone(), to.clone());
            std::thread::spawn(move || ac.send(hub, &to, SYNC_PATH, &m).map(|r| (r, ac)))
        };
        wait_queued(&lab.hub, 1);
        let answered = bc
            .poll_once(hub, Duration::ZERO, &|frame| {
                assert_eq!(frame.message, message);
                LinkReply::refused(RefusalCode::UnknownLink, "say hello")
            })
            .unwrap();
        assert_eq!(answered, 1);
        let (reply, ac) = sender.join().unwrap().unwrap();
        assert_eq!(reply.refusal.unwrap().code, RefusalCode::UnknownLink);
        assert_eq!(ac.status()[0].sent, 1);
        assert_eq!(bc.status()[0].frames, 1);
        // past the link's bound: refused, named, and not asked again while cooling down
        let over = ac.send(hub, &to, SYNC_PATH, &message).unwrap_err();
        assert!(over.contains("bound"), "{over}");
        let cooling = ac.send(hub, &to, SYNC_PATH, &message).unwrap_err();
        assert!(cooling.contains("cooling down"), "{cooling}");
        // an empty answer is a failure, not a reply
        let fresh = RelayClient::new(
            Arc::clone(&a),
            "00000000000000aa",
            vec![hub.into()],
            lab.clone(),
            None,
        );
        lab.empty_sends.store(true, Ordering::SeqCst);
        assert!(fresh
            .send(hub, &to, SYNC_PATH, &message)
            .unwrap_err()
            .contains("empty"));
        lab.empty_sends.store(false, Ordering::SeqCst);
        // a reply the relay does not take is counted as unanswered
        let sender = {
            let (m, to) = (message.clone(), to.clone());
            let c = RelayClient::new(
                Arc::new(node()),
                "00000000000000ff",
                vec![hub.into()],
                lab.clone(),
                None,
            );
            std::thread::spawn(move || c.send(hub, &to, SYNC_PATH, &m))
        };
        let _ = sender.join();
        // a refused poll cools down for as long as the relay said, and stops advertising
        let stranger = RelayClient::new(
            Arc::new(node()),
            "00000000000000cc",
            vec![hub.into()],
            lab.clone(),
            None,
        );
        let (why, _) = stranger
            .poll_once(hub, Duration::ZERO, &|_| unreachable!())
            .unwrap_err();
        assert!(why.contains("untrusted"), "{why}");
        assert_eq!(stranger.status()[0].state, RelayClientState::Refused);
        let full = Arc::new(Lab {
            hub: Arc::new(RelayHub::with_limits(Limits {
                mailboxes: 0,
                ..quick()
            })),
            allow: lab.allow.clone(),
            down: AtomicBool::new(false),
            empty_sends: AtomicBool::new(false),
            refuse_answers: AtomicBool::new(false),
        });
        let advertised = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&advertised);
        let refused = RelayClient::new(
            Arc::clone(&b),
            "00000000000000bb",
            vec![hub.into()],
            full,
            Some(Arc::new(move |on| seen.lock().unwrap().push(on))),
        );
        let (_, wait) = refused
            .poll_once(hub, Duration::ZERO, &|_| unreachable!())
            .unwrap_err();
        assert!(wait.is_some(), "the relay said when to come back");
        let (why, wait) = refused
            .poll_once(hub, Duration::ZERO, &|_| unreachable!())
            .unwrap_err();
        assert!(why.contains("cooling down") && wait.is_some());
        assert!(
            advertised.lock().unwrap().is_empty(),
            "never reachable, never advertised"
        );
    }

    #[test]
    fn a_reply_the_relay_does_not_take_or_cannot_be_reached_for_is_not_counted() {
        let (a, b) = (Arc::new(node()), Arc::new(node()));
        let allow = vec![a.public.public_key.clone(), b.public.public_key.clone()];
        let lab = Arc::new(Lab {
            hub: Arc::new(RelayHub::with_limits(quick())),
            allow,
            down: AtomicBool::new(false),
            empty_sends: AtomicBool::new(false),
            refuse_answers: AtomicBool::new(true),
        });
        let hub = "https://hub.example";
        let bc = RelayClient::new(
            Arc::clone(&b),
            "00000000000000bb",
            vec![hub.into()],
            lab.clone(),
            None,
        );
        bc.poll_once(hub, Duration::ZERO, &|_| unreachable!())
            .unwrap();
        let to = key_of(&b, "00000000000000bb");
        for refuse in [true, false] {
            let request = sync_from(&a, &to, 1);
            let sender = sending(&lab.hub, request, &lab.allow);
            wait_queued(&lab.hub, 1);
            lab.refuse_answers.store(refuse, Ordering::SeqCst);
            // the relay goes down between the poll and the answer when it is not refusing
            let net = Arc::clone(&lab);
            let answered = bc
                .poll_once(hub, Duration::ZERO, &move |_| {
                    if !refuse {
                        net.down.store(true, Ordering::SeqCst);
                    }
                    LinkReply::refused(RefusalCode::UnknownLink, "x")
                })
                .unwrap();
            assert_eq!(answered, 0);
            lab.down.store(false, Ordering::SeqCst);
            assert_eq!(
                code(&sender.join().unwrap().refusal),
                RelayRefusalCode::Timeout
            );
        }
    }

    #[test]
    fn the_http_net_names_the_relay_it_could_not_use() {
        let poll = Signed {
            body: serde_json::json!({}),
            sig: String::new(),
        };
        let request = RelaySend {
            from: String::new(),
            to: String::new(),
            path: String::new(),
            message: poll.clone(),
        };
        for e in [
            HttpRelayNet
                .send("http://127.0.0.1:9", &request)
                .unwrap_err(),
            HttpRelayNet.poll("http://127.0.0.1:9", &poll).unwrap_err(),
            HttpRelayNet
                .answer("http://127.0.0.1:9", &poll)
                .unwrap_err(),
        ] {
            assert!(e.contains("127.0.0.1:9"), "{e}");
        }
        // a server that answers, but not as a relay: a status, then a body that is not one
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().take(2).enumerate() {
                use std::io::{Read, Write};
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 4096];
                let _ = stream.read(&mut buffer);
                let reply = if n == 0 {
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        let hub = format!("http://{address}");
        assert!(HttpRelayNet
            .answer(&hub, &poll)
            .unwrap_err()
            .contains("status 503"));
        assert!(HttpRelayNet
            .answer(&hub, &poll)
            .unwrap_err()
            .contains("not a relay answer"));
    }
}
