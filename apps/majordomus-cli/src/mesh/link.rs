//! The link protocol: what two runtimes say to become linked, and what they exchange once
//! they are. Discovery ([`super::protocol`]) proves that a key exists somewhere; a link
//! proves that the key is answering *now*, serves the *same repository*, speaks a
//! *compatible protocol*, and is *trusted* — and only then does anything cooperative
//! travel.
//!
//! Two exchanges, both request–answer, both signed end to end:
//!
//! 1. **Hello → Welcome.** The dialer presents its [`RuntimeCard`] (key, runtime,
//!    instance, repository, version, features, endpoints), a fresh nonce and its supported
//!    protocol range, signed. The answerer verifies the signature, freshness and nonce
//!    (a replayed hello is refused), negotiates the protocol, refuses another repository,
//!    itself, or an untrusted key — each with a typed [`RefusalCode`] — and otherwise
//!    answers with its own card, a link id, its marks, and the dialer's nonce, signed. The
//!    dialer verifies all of it and applies the same checks the other way. Mutual:
//!    neither side is linked on the other's word alone.
//! 2. **Sync ↔ Sync.** The dialer sends its marks and the events the answerer lacks,
//!    under the link id with a rising counter, signed; the answerer ingests, answers with
//!    its marks and the events the dialer lacks, signed. One round is one heartbeat and
//!    one full replication step in both directions, so a link works even when only one
//!    side can reach the other.
//!
//! Every message is a [`Signed`] body: canonical JSON under a per-message domain
//! separator, so a signature over one message kind can never be replayed as another.
//! Discovery never grants any of this: a refused hello is recorded, visible, and links
//! nothing (`project.mesh-cooperation-is-authenticated`).
//!
//! ```
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::link::{negotiate, sign, verify_signed, Domain};
//!
//! let node = NodeIdentity::ephemeral().unwrap();
//! let signed = sign(&node, Domain::Hello, serde_json::json!({"hello": 1}));
//! assert!(verify_signed(&node.public.public_key, Domain::Hello, &signed));
//! assert!(!verify_signed(&node.public.public_key, Domain::Welcome, &signed), "domains do not cross");
//! assert_eq!(negotiate(1, 3), Some(1));
//! assert_eq!(negotiate(2, 3), None);
//! ```

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::identity::{node_id_of_key, verify, NodeIdentity};
use super::journal::{canonical_json, IngestReport, Marks, MeshEvent, StreamId};

/// The oldest link protocol version this executable speaks.
pub const LINK_PROTOCOL_MIN: u32 = 1;

/// The newest link protocol version this executable speaks.
pub const LINK_PROTOCOL_MAX: u32 = 1;

/// The route a hello is posted to.
pub const HELLO_PATH: &str = "/api/v1/mesh/link/hello";

/// The route a sync round is posted to.
pub const SYNC_PATH: &str = "/api/v1/mesh/link/sync";

/// What this executable's links can carry. A peer lacking a feature is told so with
/// [`RefusalCode::FeatureUnsupported`] when an operation needs it of that peer.
pub const FEATURES: &[&str] = &["sessions", "claims", "handovers", "reviews"];

/// The largest link message, serialized, in bytes: under the HTTP server's one-megabyte
/// body bound, so the protocol refuses before the transport has to.
pub const MAX_LINK_MESSAGE: usize = 900 * 1024;

/// The bytes of events one sync message carries at most; the rest follow next round. Never
/// more than [`MAX_LINK_MESSAGE`] leaves once the rest of the message is serialized: the
/// marks of a journal at its stream bounds weigh hundreds of kilobytes (I2139).
pub const SYNC_EVENT_BUDGET: usize = 600 * 1024;

/// How far a hello's or welcome's timestamp may sit from the reader's clock.
pub const MAX_LINK_SKEW_SECONDS: u64 = super::protocol::MAX_CLOCK_SKEW_SECONDS;

/// One request's bound.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// The largest link reply a dialer reads, as compact JSON: one message under
/// [`MAX_LINK_MESSAGE`] inside the `{"signed":…}` of a [`LinkReply`]. The answerer builds
/// its welcome and sync answer under [`MAX_LINK_MESSAGE`], so a reply over this is one no
/// runtime of this protocol sends, and it is refused before a byte of it is parsed rather
/// than read up to the HTTP client's general bound of 32 MiB (I2704). The shared server
/// pretty-prints what it answers, and its whitespace is not counted: the dialer holds the
/// reply without it.
///
/// ```
/// use majordomus_cli::mesh::link::{MAX_LINK_MESSAGE, MAX_LINK_REPLY};
///
/// assert_eq!(MAX_LINK_REPLY, MAX_LINK_MESSAGE + r#"{"signed":}"#.len());
/// ```
pub const MAX_LINK_REPLY: usize = MAX_LINK_MESSAGE + r#"{"signed":}"#.len();

/// How long a dialer waits for a whole link reply. [`REQUEST_TIMEOUT`] bounds the silence
/// between two reads; this bounds a peer that is never silent and never done, which would
/// otherwise hold the dialer one byte at a time for as long as it liked (I2704).
pub const LINK_REPLY_WITHIN: Duration = Duration::from_secs(20);

/// The message kinds, each its own signing domain. The domain is mixed into the bytes a
/// signature covers, so a signature made over one kind of message cannot be presented as
/// another: a captured welcome cannot be replayed as a sync answer even though both are
/// signed by the same key.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{sign, verify_signed, Domain};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let hello = sign(&node, Domain::Hello, serde_json::json!({ "proto_min": 1 }));
/// assert!(verify_signed(&node.public.public_key, Domain::Hello, &hello));
/// for other in [Domain::Welcome, Domain::SyncRequest, Domain::SyncAnswer] {
///     assert!(!verify_signed(&node.public.public_key, other, &hello), "domains do not cross");
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    /// A dialer's hello.
    Hello,
    /// An answerer's welcome.
    Welcome,
    /// A dialer's sync round.
    SyncRequest,
    /// An answerer's sync answer.
    SyncAnswer,
}

impl Domain {
    fn prefix(self) -> &'static [u8] {
        match self {
            Domain::Hello => b"majordomus-mesh-link-hello/v1\n",
            Domain::Welcome => b"majordomus-mesh-link-welcome/v1\n",
            Domain::SyncRequest => b"majordomus-mesh-link-sync-request/v1\n",
            Domain::SyncAnswer => b"majordomus-mesh-link-sync-answer/v1\n",
        }
    }
}

/// A signed message: a JSON body and the Ed25519 signature over its canonical bytes under
/// the message's domain. The body stays JSON so that fields a newer peer adds survive
/// verification here unchanged.
///
/// Keeping the body as JSON rather than as the bytes that were signed is what makes the
/// protocol extensible: a field a newer peer added is carried through verification
/// untouched, because the signature is checked over the canonical form of whatever is
/// there rather than over a shape this version knows.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{sign, verify_signed, Domain, Signed};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let signed: Signed = sign(&node, Domain::SyncRequest, serde_json::json!({ "b": 2, "a": 1 }));
/// assert_eq!(signed.sig.len(), 128, "hex Ed25519");
///
/// // key order is not content, so a round trip through JSON still verifies
/// let wire = serde_json::to_string(&signed).unwrap();
/// let back: Signed = serde_json::from_str(&wire).unwrap();
/// assert!(verify_signed(&node.public.public_key, Domain::SyncRequest, &back));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Signed {
    /// The message.
    pub body: Value,
    /// Hex Ed25519 over the domain and the canonical JSON of `body`.
    pub sig: String,
}

/// Sign `body` as a message of `domain`. The signature is taken over the domain separator
/// followed by the canonical JSON of the body, so two peers that serialize the same facts
/// in different key orders still agree about what was signed, and nothing signed for one
/// exchange verifies as part of another.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{sign, verify_signed, Domain};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let signed = sign(&node, Domain::Welcome, serde_json::json!({ "link": "abc" }));
/// assert!(verify_signed(&node.public.public_key, Domain::Welcome, &signed));
///
/// // the body travels as given; the signature is what is derived
/// assert_eq!(signed.body["link"], "abc");
/// ```
pub fn sign(identity: &NodeIdentity, domain: Domain, body: Value) -> Signed {
    let mut bytes = domain.prefix().to_vec();
    bytes.extend(canonical_json(&body));
    Signed {
        sig: identity.sign(&bytes),
        body,
    }
}

/// Whether `signed` is a message of `domain` signed by `public_key`. Three things have to
/// hold at once — the right key, the right domain, and an untouched body — and this
/// answers about all three with one boolean, because a link has no use for the difference:
/// any of them failing means the message does not come from the peer it claims to.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{sign, verify_signed, Domain};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let impostor = NodeIdentity::ephemeral().unwrap();
/// let mut signed = sign(&node, Domain::Hello, serde_json::json!({ "a": 1, "b": 2 }));
/// assert!(verify_signed(&node.public.public_key, Domain::Hello, &signed));
///
/// // another key did not sign it, and a reordered body is the same body
/// assert!(!verify_signed(&impostor.public.public_key, Domain::Hello, &signed));
/// signed.body = serde_json::json!({ "b": 2, "a": 1 });
/// assert!(verify_signed(&node.public.public_key, Domain::Hello, &signed));
///
/// // an edited one is not
/// signed.body = serde_json::json!({ "b": 3, "a": 1 });
/// assert!(!verify_signed(&node.public.public_key, Domain::Hello, &signed));
/// ```
pub fn verify_signed(public_key: &str, domain: Domain, signed: &Signed) -> bool {
    let mut bytes = domain.prefix().to_vec();
    bytes.extend(canonical_json(&signed.body));
    verify(public_key, &bytes, &signed.sig)
}

/// The version both sides speak: the highest in the intersection of their ranges, or
/// `None` when the ranges do not meet.
///
/// Taking the highest common version is what lets two executables of different ages link
/// without either being told about the other: each states the range it speaks and the
/// newest both understand wins. An inverted range is no range, so a peer that states
/// nonsense is refused rather than accommodated.
///
/// ```
/// use majordomus_cli::mesh::link::{negotiate, LINK_PROTOCOL_MAX, LINK_PROTOCOL_MIN};
///
/// assert_eq!(negotiate(LINK_PROTOCOL_MIN, LINK_PROTOCOL_MAX), Some(LINK_PROTOCOL_MAX));
/// assert_eq!(negotiate(0, 99), Some(LINK_PROTOCOL_MAX), "the newest both speak");
/// assert_eq!(negotiate(LINK_PROTOCOL_MAX + 1, LINK_PROTOCOL_MAX + 3), None, "no overlap");
/// assert_eq!(negotiate(3, 2), None, "an inverted range is no range");
/// ```
pub fn negotiate(theirs_min: u32, theirs_max: u32) -> Option<u32> {
    let low = theirs_min.max(LINK_PROTOCOL_MIN);
    let high = theirs_max.min(LINK_PROTOCOL_MAX);
    (theirs_min <= theirs_max && low <= high).then_some(high)
}

/// What a runtime says about itself on a link: public facts only. The card carries no
/// claim a peer has to take on faith — the node id is derived from the key rather than
/// stated, so a card cannot name a node it cannot sign for, and everything else is either
/// checkable (the repository, the protocol) or advisory (the name, the endpoints).
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{RuntimeCard, FEATURES};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let card = RuntimeCard {
///     pk: node.public.public_key.clone(),
///     runtime: "00000000000000aa".into(),
///     instance: node.public.instance_id.as_str().into(),
///     repo: "r".repeat(32),
///     name: "laptop".into(),
///     version: "0.7.0".into(),
///     features: FEATURES.iter().map(|f| f.to_string()).collect(),
///     endpoints: vec!["10.0.0.2:8742".into()],
/// };
/// assert!(card.check().is_ok());
/// assert_eq!(card.runtime_key().unwrap(), format!("{}-00000000000000aa", node.public.node_id));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuntimeCard {
    /// The node's Ed25519 public key, hex.
    pub pk: String,
    /// The runtime slot, 16 hex.
    pub runtime: String,
    /// This run of the runtime, 16 hex.
    pub instance: String,
    /// The mesh repository id.
    pub repo: String,
    /// The node's display name.
    #[serde(default)]
    pub name: String,
    /// The executable version.
    #[serde(default)]
    pub version: String,
    /// The link features this runtime carries.
    #[serde(default)]
    pub features: Vec<String>,
    /// Where this runtime answers, `host:port`.
    #[serde(default)]
    pub endpoints: Vec<String>,
}

impl RuntimeCard {
    /// The stream this card's runtime writes, when the card is well-formed. The node half
    /// is derived from the key the card carries rather than read from a field, which is
    /// what makes a stream id unforgeable: to write under a stream a runtime must hold the
    /// key that stream is derived from. `None` is the answer for a card whose key, runtime
    /// or instance is not of the right shape — there is no stream for such a card to write.
    ///
    /// ```
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::RuntimeCard;
    /// # let node = NodeIdentity::ephemeral().unwrap();
    /// # let card = RuntimeCard {
    /// #     pk: node.public.public_key.clone(),
    /// #     runtime: "00000000000000aa".into(),
    /// #     instance: node.public.instance_id.as_str().into(),
    /// #     repo: "r".repeat(32),
    /// #     name: String::new(),
    /// #     version: String::new(),
    /// #     features: vec![],
    /// #     endpoints: vec![],
    /// # };
    /// let stream = card.stream().unwrap();
    /// assert!(stream.as_str().starts_with(node.public.node_id.as_str()), "derived from the key");
    ///
    /// // a runtime slot that is not 16 hex is not a runtime slot
    /// let malformed = RuntimeCard { runtime: "zz".into(), ..card };
    /// assert!(malformed.stream().is_none());
    /// ```
    pub fn stream(&self) -> Option<StreamId> {
        let node = node_id_of_key(&self.pk)?;
        StreamId::new(node.as_str(), &self.runtime, &self.instance)
    }

    /// `<node>-<runtime>`, when the card is well-formed: the key the peer table is kept
    /// under. It deliberately drops the instance the stream carries, so that a runtime
    /// which restarts is recognised as the same peer rather than accumulating an entry per
    /// run — the instance is how a restart is noticed, not who the peer is.
    ///
    /// ```
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::RuntimeCard;
    /// # let node = NodeIdentity::ephemeral().unwrap();
    /// # let card = RuntimeCard {
    /// #     pk: node.public.public_key.clone(),
    /// #     runtime: "00000000000000aa".into(),
    /// #     instance: node.public.instance_id.as_str().into(),
    /// #     repo: "r".repeat(32),
    /// #     name: String::new(),
    /// #     version: String::new(),
    /// #     features: vec![],
    /// #     endpoints: vec![],
    /// # };
    /// let restarted = RuntimeCard { instance: "0123456789abcdef".into(), ..card.clone() };
    /// assert_eq!(card.runtime_key(), restarted.runtime_key(), "a restart is the same peer");
    /// assert_ne!(card.stream(), restarted.stream(), "and a different run of it");
    /// ```
    pub fn runtime_key(&self) -> Option<String> {
        self.stream().map(|s| s.runtime_key())
    }

    /// Whether the card's runtime carries `feature`. Features are how two executables of
    /// different ages tell each other what they can do after the protocol version has been
    /// agreed: an operation that needs something the peer does not carry is refused with
    /// [`RefusalCode::FeatureUnsupported`], naming the feature, instead of failing
    /// somewhere further in.
    ///
    /// ```
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::{RuntimeCard, FEATURES};
    /// # let node = NodeIdentity::ephemeral().unwrap();
    /// # let card = RuntimeCard {
    /// #     pk: node.public.public_key.clone(),
    /// #     runtime: "00000000000000aa".into(),
    /// #     instance: node.public.instance_id.as_str().into(),
    /// #     repo: "r".repeat(32),
    /// #     name: String::new(),
    /// #     version: String::new(),
    /// #     features: FEATURES.iter().map(|f| f.to_string()).collect(),
    /// #     endpoints: vec![],
    /// # };
    /// assert!(card.supports("reviews"));
    /// assert!(!card.supports("teleport"), "an unknown word is not a capability");
    /// ```
    pub fn supports(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }

    /// Refuse an out-of-bounds card: a key that does not parse, ids of the wrong shape,
    /// oversized text.
    ///
    /// Every field of a card was written by somebody else, so each is bounded before any
    /// of it is stored or shown. The bounds are small on purpose — a name, a version, a
    /// handful of features and endpoints — because nothing legitimate needs more, and a
    /// card is the first thing a stranger gets to put into this process.
    ///
    /// ```
    /// # use majordomus_cli::mesh::identity::NodeIdentity;
    /// # use majordomus_cli::mesh::link::RuntimeCard;
    /// # let node = NodeIdentity::ephemeral().unwrap();
    /// # let card = RuntimeCard {
    /// #     pk: node.public.public_key.clone(),
    /// #     runtime: "00000000000000aa".into(),
    /// #     instance: node.public.instance_id.as_str().into(),
    /// #     repo: "r".repeat(32),
    /// #     name: String::new(),
    /// #     version: String::new(),
    /// #     features: vec![],
    /// #     endpoints: vec!["10.0.0.2:8742".into()],
    /// # };
    /// assert!(card.check().is_ok());
    /// assert!(RuntimeCard { repo: String::new(), ..card.clone() }.check().is_err());
    /// assert!(RuntimeCard { name: "n".repeat(500), ..card.clone() }.check().is_err());
    /// assert!(
    ///     RuntimeCard { endpoints: vec!["no-port".into()], ..card }.check().is_err(),
    ///     "an endpoint without a port is not somewhere to dial",
    /// );
    /// ```
    pub fn check(&self) -> Result<(), String> {
        if self.stream().is_none() {
            return Err("the key, runtime or instance is not well-formed".into());
        }
        if self.repo.is_empty() || self.repo.len() > 64 {
            return Err("the repository id is empty or oversized".into());
        }
        if self.name.len() > 64
            || self.version.len() > 32
            || self.features.len() > 16
            || self.features.iter().any(|f| f.len() > 32)
            || self.endpoints.len() > super::protocol::MAX_ENDPOINTS
            || self
                .endpoints
                .iter()
                .any(|e| e.len() > 64 || !e.contains(':'))
        {
            return Err("a field of the card is out of bounds".into());
        }
        Ok(())
    }
}

/// A dialer's hello: everything the answerer needs to decide whether to link, in one
/// signed message. The nonce makes the exchange unrepeatable — the welcome must echo it,
/// and a nonce is never accepted twice — and the timestamp makes it unstorable, since a
/// hello captured today cannot be presented tomorrow. The protocol range is stated rather
/// than assumed, so two executables of different ages find their common version here and
/// nowhere else.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{fresh_token, sign, verify_signed, Domain, Hello,
///     RuntimeCard, LINK_PROTOCOL_MAX, LINK_PROTOCOL_MIN};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let hello = Hello {
///     proto_min: LINK_PROTOCOL_MIN,
///     proto_max: LINK_PROTOCOL_MAX,
///     card: RuntimeCard {
///         pk: node.public.public_key.clone(),
///         runtime: "00000000000000aa".into(),
///         instance: node.public.instance_id.as_str().into(),
///         repo: "r".repeat(32),
///         name: String::new(),
///         version: String::new(),
///         features: vec![],
///         endpoints: vec![],
///     },
///     nonce: fresh_token(),
///     ts: 1_700_000_000,
///     to: None,
/// };
/// assert_eq!(hello.nonce.len(), 32, "32 hex of fresh entropy, echoed by the welcome");
///
/// let signed = sign(&node, Domain::Hello, serde_json::to_value(&hello).unwrap());
/// assert!(verify_signed(&node.public.public_key, Domain::Hello, &signed));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Hello {
    /// The oldest link protocol the dialer speaks.
    pub proto_min: u32,
    /// The newest link protocol the dialer speaks.
    pub proto_max: u32,
    /// The dialer.
    pub card: RuntimeCard,
    /// 32 hex of fresh entropy: the welcome must echo it, and it is never accepted twice.
    pub nonce: String,
    /// The dialer's clock, seconds since the Unix epoch.
    pub ts: u64,
    /// The runtime key of the runtime this hello is addressed to, when the dialer knows it:
    /// inside the signed bytes, so a hello captured on its way to one runtime is refused as
    /// `misaddressed` by every other. Absent from a dialer that does not know whom it dials
    /// (a seed, a first contact) and from releases before it existed; such a hello is still
    /// accepted, and only an addressed one carries the protection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// An answerer's welcome: the mirror of the hello, plus the two things that make the link
/// usable. The link id is what the dialer syncs under afterwards, and the marks let the
/// very first sync carry exactly the events the answerer lacks instead of a round spent
/// discovering that. The echoed nonce is what binds this welcome to that hello: without
/// it, a welcome kept from an earlier exchange would answer a hello it never saw.
///
/// ```
/// use std::collections::BTreeMap;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{fresh_token, sign, verify_signed, Domain, RuntimeCard,
///     Welcome, LINK_PROTOCOL_MAX};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let nonce = fresh_token();
/// let welcome = Welcome {
///     proto: LINK_PROTOCOL_MAX,
///     link: fresh_token(),
///     card: RuntimeCard {
///         pk: node.public.public_key.clone(),
///         runtime: "00000000000000aa".into(),
///         instance: node.public.instance_id.as_str().into(),
///         repo: "r".repeat(32),
///         name: String::new(),
///         version: String::new(),
///         features: vec![],
///         endpoints: vec![],
///     },
///     nonce: nonce.clone(),
///     ts: 1_700_000_000,
///     marks: BTreeMap::new(),
///     heartbeat_seconds: 5,
///     expiry_seconds: 30,
/// };
/// assert_eq!(welcome.nonce, nonce, "this welcome answers that hello and no other");
/// assert!(welcome.marks.is_empty(), "a runtime that has written nothing has nothing to mark");
///
/// let signed = sign(&node, Domain::Welcome, serde_json::to_value(&welcome).unwrap());
/// assert!(verify_signed(&node.public.public_key, Domain::Welcome, &signed));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Welcome {
    /// The negotiated protocol version.
    pub proto: u32,
    /// The link id the dialer syncs under.
    pub link: String,
    /// The answerer.
    pub card: RuntimeCard,
    /// The hello's nonce, echoed: this welcome answers that hello and no other.
    pub nonce: String,
    /// The answerer's clock.
    pub ts: u64,
    /// The answerer's marks, so the first sync carries exactly what it lacks.
    pub marks: Marks,
    /// The answerer's heartbeat, informational.
    pub heartbeat_seconds: u64,
    /// The answerer's expiry, informational.
    pub expiry_seconds: u64,
}

/// A dialer's sync round: what this runtime holds, and what it believes the answerer
/// lacks. Sending the events rather than asking for them is what makes one heartbeat a
/// full replication step in both directions, so replication keeps working when only one
/// side can open a connection. The counter refuses a replayed round and the instance
/// refuses a stale one: a restarted dialer carries a new instance and must say hello
/// again rather than resume a link the answerer no longer has.
///
/// ```
/// use std::collections::BTreeMap;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{fresh_token, sign, verify_signed, Domain, SyncRequest};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let link = fresh_token();
/// let round = SyncRequest {
///     link: link.clone(),
///     counter: 1,
///     instance: node.public.instance_id.as_str().into(),
///     marks: BTreeMap::new(),
///     events: vec![],
/// };
/// let next = SyncRequest { counter: round.counter + 1, ..round.clone() };
/// assert!(next.counter > round.counter, "a round at or below the last accepted is a replay");
/// assert_eq!(next.link, link, "every round of one link travels under its id");
///
/// let signed = sign(&node, Domain::SyncRequest, serde_json::to_value(&next).unwrap());
/// assert!(verify_signed(&node.public.public_key, Domain::SyncRequest, &signed));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SyncRequest {
    /// The link id the welcome gave.
    pub link: String,
    /// Rising per link: a request at or below the last accepted counter is a replay.
    pub counter: u64,
    /// The dialer's instance: a different one is a restarted runtime that must say hello.
    pub instance: String,
    /// The dialer's marks.
    pub marks: Marks,
    /// The events the answerer lacks, by the answerer's last marks.
    pub events: Vec<MeshEvent>,
}

/// An answerer's sync answer: the other half of the round. Its marks are taken *after*
/// ingesting the request's events, so the dialer learns in one exchange both what arrived
/// and what it is still missing. The report travels with it because a silently dropped
/// event is the failure mode this protocol most needs to make visible: a peer that refuses
/// what it is sent says so, with reasons and numbers, rather than staying quietly behind.
///
/// ```
/// use std::collections::BTreeMap;
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::journal::IngestReport;
/// use majordomus_cli::mesh::link::{fresh_token, sign, verify_signed, Domain, SyncAnswer};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let answer = SyncAnswer {
///     link: fresh_token(),
///     counter: 7,
///     marks: BTreeMap::new(),
///     events: vec![],
///     report: IngestReport::default(),
/// };
/// assert_eq!(answer.counter, 7, "the request's counter, echoed");
/// assert_eq!(answer.report.rejected_total(), 0, "nothing was refused this round");
///
/// let signed = sign(&node, Domain::SyncAnswer, serde_json::to_value(&answer).unwrap());
/// assert!(verify_signed(&node.public.public_key, Domain::SyncAnswer, &signed));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SyncAnswer {
    /// The link id.
    pub link: String,
    /// The request's counter, echoed.
    pub counter: u64,
    /// The answerer's marks, after ingesting the request's events.
    pub marks: Marks,
    /// The events the dialer lacks, by the request's marks.
    pub events: Vec<MeshEvent>,
    /// What ingesting the request's events did.
    pub report: IngestReport,
}

/// Why a link message was turned down. Every refusal is typed, counted and shown: a mesh
/// that refuses a peer says which rule did, instead of dropping a socket.
///
/// The codes are the diagnosis a person needs when two runtimes will not link, and they
/// are deliberately distinct where the remedies differ: `Untrusted` is a key to add,
/// `RepositoryMismatch` is two different repositories, `SelfLink` is a configuration that
/// dials its own endpoint, and `UnknownLink` is not a failure at all but an instruction to
/// say hello again.
///
/// ```
/// use majordomus_cli::mesh::link::RefusalCode;
///
/// // the wire word is the code's identity across surfaces, and it is stable
/// assert_eq!(RefusalCode::RepositoryMismatch.as_str(), "repository_mismatch");
/// assert_eq!(
///     serde_json::to_value(RefusalCode::Untrusted).unwrap(),
///     serde_json::json!("untrusted"),
/// );
/// assert_ne!(RefusalCode::Untrusted, RefusalCode::RepositoryMismatch);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    /// Not the shape of the message.
    Malformed,
    /// Over [`MAX_LINK_MESSAGE`].
    Oversized,
    /// The protocol ranges do not meet.
    ProtocolUnsupported,
    /// The signature does not verify.
    Signature,
    /// The timestamp is outside the skew window.
    Stale,
    /// A nonce or a counter already seen.
    Replay,
    /// The peer serves another repository: the isolation rule.
    RepositoryMismatch,
    /// The peer's key is not trusted by this runtime's policy: discovery is not trust.
    Untrusted,
    /// The peer is this very runtime.
    SelfLink,
    /// This runtime's cooperation is not active.
    NotActive,
    /// The link id is unknown here: the answerer restarted or expired the link; say hello.
    UnknownLink,
    /// A bound of this runtime is full.
    Capacity,
    /// The peer lacks a feature the operation needs.
    FeatureUnsupported,
    /// A hello addressed to another runtime: captured on its way there and replayed here.
    Misaddressed,
}

impl RefusalCode {
    /// The code's wire word: the snake-case spelling every surface uses, so a refusal
    /// reads the same in a log line, a JSON answer and a peer's counters. It is written
    /// out here rather than derived from the variant name, because the word is protocol
    /// and renaming a variant must not silently change what another runtime reads.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::RefusalCode;
    ///
    /// assert_eq!(RefusalCode::ProtocolUnsupported.as_str(), "protocol_unsupported");
    /// assert_eq!(RefusalCode::SelfLink.as_str(), "self_link");
    /// assert_eq!(
    ///     serde_json::to_value(RefusalCode::SelfLink).unwrap(),
    ///     serde_json::json!(RefusalCode::SelfLink.as_str()),
    ///     "one spelling, whichever surface prints it",
    /// );
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            RefusalCode::Malformed => "malformed",
            RefusalCode::Oversized => "oversized",
            RefusalCode::ProtocolUnsupported => "protocol_unsupported",
            RefusalCode::Signature => "signature",
            RefusalCode::Stale => "stale",
            RefusalCode::Replay => "replay",
            RefusalCode::RepositoryMismatch => "repository_mismatch",
            RefusalCode::Untrusted => "untrusted",
            RefusalCode::SelfLink => "self_link",
            RefusalCode::NotActive => "not_active",
            RefusalCode::UnknownLink => "unknown_link",
            RefusalCode::Capacity => "capacity",
            RefusalCode::FeatureUnsupported => "feature_unsupported",
            RefusalCode::Misaddressed => "misaddressed",
        }
    }
}

/// A refusal: the code, the reason in words, and the protocol range of the refuser so a
/// version mismatch is diagnosable from either end.
///
/// Carrying the refuser's protocol range in every refusal, not only in the one about
/// protocols, is what makes a version problem visible from the side that has the log: the
/// dialer sees what the answerer speaks without anyone having to read the other machine.
///
/// ```
/// use majordomus_cli::mesh::link::{LinkRefusal, RefusalCode, LINK_PROTOCOL_MAX};
///
/// let refusal = LinkRefusal::new(RefusalCode::Untrusted, "the key is not in the allowlist");
/// assert_eq!(refusal.code, RefusalCode::Untrusted);
/// assert_eq!(refusal.proto_max, LINK_PROTOCOL_MAX);
/// assert_eq!(refusal.to_string(), "untrusted: the key is not in the allowlist");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LinkRefusal {
    /// The rule that refused.
    pub code: RefusalCode,
    /// Why, in words.
    pub detail: String,
    /// The refuser's oldest protocol.
    pub proto_min: u32,
    /// The refuser's newest protocol.
    pub proto_max: u32,
}

impl LinkRefusal {
    /// A refusal with this executable's protocol range. Every refusal is built here rather
    /// than by hand, so that no call site can forget the range and leave the other end
    /// guessing whether it was turned down over a version or over a rule.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::{LinkRefusal, RefusalCode, LINK_PROTOCOL_MAX,
    ///     LINK_PROTOCOL_MIN};
    ///
    /// let refusal = LinkRefusal::new(RefusalCode::Capacity, "256 peers already linked");
    /// assert_eq!((refusal.proto_min, refusal.proto_max), (LINK_PROTOCOL_MIN, LINK_PROTOCOL_MAX));
    /// assert_eq!(refusal.detail, "256 peers already linked");
    /// ```
    pub fn new(code: RefusalCode, detail: impl Into<String>) -> Self {
        LinkRefusal {
            code,
            detail: detail.into(),
            proto_min: LINK_PROTOCOL_MIN,
            proto_max: LINK_PROTOCOL_MAX,
        }
    }
}

impl std::fmt::Display for LinkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.detail)
    }
}

/// What a hello or a sync answers over the wire: a signed message or a refusal. Both are
/// successful replies — the transport carries them the same way and neither is an error —
/// because a refusal is a decision this protocol wants recorded and shown, and an answer
/// that arrived as an HTTP failure would be indistinguishable from a peer that is down.
///
/// ```
/// use majordomus_cli::mesh::identity::NodeIdentity;
/// use majordomus_cli::mesh::link::{sign, Domain, LinkReply, RefusalCode};
///
/// let node = NodeIdentity::ephemeral().unwrap();
/// let accepted = LinkReply::accepted(sign(&node, Domain::Welcome, serde_json::json!({})));
/// assert!(accepted.signed.is_some() && accepted.refusal.is_none());
///
/// let refused = LinkReply::refused(RefusalCode::SelfLink, "this runtime dialled itself");
/// assert!(refused.signed.is_none());
/// assert_eq!(refused.refusal.unwrap().code, RefusalCode::SelfLink);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkReply {
    /// The signed welcome or sync answer, when accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed: Option<Signed>,
    /// The refusal, when not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<LinkRefusal>,
}

impl LinkReply {
    /// An accepted reply: the signed welcome or sync answer, and no refusal. The two
    /// halves are built through these constructors rather than by filling the struct in,
    /// so a reply can never be both at once or neither, which is the one shape a reader
    /// would have no sensible way to act on.
    ///
    /// ```
    /// use majordomus_cli::mesh::identity::NodeIdentity;
    /// use majordomus_cli::mesh::link::{sign, Domain, LinkReply};
    ///
    /// let node = NodeIdentity::ephemeral().unwrap();
    /// let reply = LinkReply::accepted(sign(&node, Domain::SyncAnswer, serde_json::json!({})));
    /// assert!(reply.refusal.is_none(), "an acceptance refuses nothing");
    /// assert!(reply.signed.unwrap().sig.len() == 128);
    /// ```
    pub fn accepted(signed: Signed) -> Self {
        LinkReply {
            signed: Some(signed),
            refusal: None,
        }
    }

    /// A refused reply: the typed code that turned the message down, the reason in words,
    /// and nothing signed. The detail is for the person reading a log and the code is for
    /// the peer deciding what to do next — retry, say hello again, or stop dialling.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::{LinkReply, RefusalCode};
    ///
    /// let reply = LinkReply::refused(RefusalCode::UnknownLink, "say hello again");
    /// assert!(reply.signed.is_none(), "a refusal signs nothing");
    /// let refusal = reply.refusal.unwrap();
    /// assert_eq!(refusal.code, RefusalCode::UnknownLink);
    /// assert_eq!(refusal.detail, "say hello again");
    /// ```
    pub fn refused(code: RefusalCode, detail: impl Into<String>) -> Self {
        LinkReply {
            signed: None,
            refusal: Some(LinkRefusal::new(code, detail)),
        }
    }
}

/// How a link message reaches a peer. The domain above never names a socket: the HTTP
/// adapter is the one the shared server answers, and a test can put two runtimes in one
/// process behind another adapter without changing a line of protocol.
///
/// One method is the whole contract, which is what keeps the protocol testable: the
/// authenticity of a link comes from the signatures inside the messages, never from the
/// channel, so an implementation owes nothing but delivery.
///
/// ```
/// use majordomus_cli::mesh::link::{LinkReply, LinkTransport, RefusalCode, Signed, HELLO_PATH};
///
/// // an adapter that reaches nobody is still a transport; it refuses nothing, it fails
/// struct Unplugged;
/// impl LinkTransport for Unplugged {
///     fn post(&self, endpoint: &str, _path: &str, _message: &Signed) -> Result<LinkReply, String> {
///         Err(format!("{endpoint}: no network here"))
///     }
/// }
///
/// let signed = Signed { body: serde_json::json!({}), sig: String::new() };
/// let error = Unplugged.post("10.0.0.2:8742", HELLO_PATH, &signed).unwrap_err();
/// assert!(error.contains("10.0.0.2:8742"), "a failure names where it was going");
///
/// // a refusal, by contrast, is a reply that arrived
/// let refusal = LinkReply::refused(RefusalCode::Untrusted, "not in the allowlist");
/// assert!(refusal.refusal.is_some());
/// ```
pub trait LinkTransport: Send + Sync {
    /// Post `message` to `path` at `endpoint` (`host:port`) and return the peer's reply.
    /// `Err` is a transport failure — unreachable, timed out, not a reply — never a
    /// refusal; a refusal is an `Ok` reply that says so.
    ///
    /// The distinction is what the caller acts on: a transport failure is a peer to back
    /// off from and try again later, while a refusal is a decision that will be made the
    /// same way next time and is recorded instead of retried.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::{HttpTransport, LinkTransport, Signed, HELLO_PATH};
    ///
    /// let signed = Signed { body: serde_json::json!({}), sig: String::new() };
    /// // port 9 discards: unreachable is a transport failure, not a refusal
    /// let error = HttpTransport.post("127.0.0.1:9", HELLO_PATH, &signed).unwrap_err();
    /// assert!(error.contains("127.0.0.1:9"), "{error}");
    /// ```
    fn post(&self, endpoint: &str, path: &str, message: &Signed) -> Result<LinkReply, String>;
}

/// The transport the shared server answers: HTTP/1.1 through the crate's one minimal client
/// (ADR 0032: no HTTP client dependency). An `https://` seed is reached over TLS with its
/// certificate verified; anything else is cleartext, which the client sends only to a
/// loopback, private or overlay address (ADR 0220). The protocol provides authenticity.
///
/// It refuses an oversized message before opening a socket, so the bound the protocol
/// states is enforced by the sender too and a peer is never asked to read something it
/// would have to refuse. An endpoint may be written with or without a scheme, because a
/// person writing a seed should not have to know which. The reply is read the same way in
/// reverse: at most [`MAX_LINK_REPLY`] of it is held, and all of it within
/// [`LINK_REPLY_WITHIN`]; past either, the post fails as a transport failure that names the
/// bound, and nothing of the reply is parsed.
///
/// ```
/// use majordomus_cli::mesh::link::{HttpTransport, LinkTransport, Signed, MAX_LINK_MESSAGE,
///     SYNC_PATH};
///
/// let oversized = Signed { body: serde_json::json!("x".repeat(MAX_LINK_MESSAGE)), sig: String::new() };
/// let error = HttpTransport.post("127.0.0.1:9", SYNC_PATH, &oversized).unwrap_err();
/// assert!(error.contains("exceeds"), "refused before the socket: {error}");
/// ```
pub struct HttpTransport;

impl LinkTransport for HttpTransport {
    fn post(&self, endpoint: &str, path: &str, message: &Signed) -> Result<LinkReply, String> {
        let body = serde_json::to_string(message).map_err(|e| e.to_string())?;
        if body.len() > MAX_LINK_MESSAGE {
            return Err(format!(
                "a link message of {} bytes exceeds {MAX_LINK_MESSAGE}",
                body.len()
            ));
        }
        let base = if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
            endpoint.to_string()
        } else {
            format!("http://{endpoint}")
        };
        let reply = crate::mcp::bridge::request_json_within(
            &base,
            "POST",
            path,
            &[("Content-Type", "application/json")],
            Some(&body),
            crate::mcp::bridge::ReplyBound {
                bytes: MAX_LINK_REPLY,
                idle: REQUEST_TIMEOUT,
                within: LINK_REPLY_WITHIN,
            },
        )
        .map_err(|e| format!("{base}{path}: {e}"))?;
        if reply.status != 200 {
            return Err(format!("{base}{path}: status {}", reply.status));
        }
        serde_json::from_str(&reply.body)
            .map_err(|e| format!("{base}{path}: not a link reply: {e}"))
    }
}

/// 32 hex characters of OS entropy: nonces and link ids. Both uses need unpredictability
/// rather than uniqueness alone — a guessable nonce would let a captured hello be answered
/// in advance, and a guessable link id would let a stranger sync under somebody else's
/// link. When the OS has no entropy to give, a clock-derived value keeps the link working
/// and the replay caches still refuse exact repeats.
///
/// ```
/// use majordomus_cli::mesh::link::fresh_token;
///
/// let (a, b) = (fresh_token(), fresh_token());
/// assert_eq!(a.len(), 32);
/// assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
/// assert_ne!(a, b, "a token is fresh, not a counter");
/// ```
pub fn fresh_token() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        // Without entropy a nonce is guessable; a clock-derived fallback keeps the link
        // working and the replay cache still refuses exact repeats.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        bytes = nanos.to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- the path a link takes (I3187)

/// How many dial attempts one link's path record keeps, newest last.
pub const PATH_ATTEMPTS: usize = 8;

/// How many failed attempts in a row move a link off the endpoint it chose: the hysteresis
/// that keeps a path from flapping between two endpoints that both answer most of the time.
pub const PATH_HYSTERESIS: usize = 2;

/// Where an endpoint candidate came from, in the order of confidence a dialer gives it when
/// nothing has been measured: a declared seed or an endpoint the caller named, then the
/// discovery providers by how directly they saw the node (`super::registry::MeshSource`).
///
/// ```
/// use majordomus_cli::mesh::link::source_rank;
///
/// assert!(source_rank("seed") < source_rank("udp_multicast"));
/// assert!(source_rank("udp_multicast") < source_rank("rendezvous"));
/// assert_eq!(source_rank("anything else"), source_rank("synthetic"));
/// ```
pub fn source_rank(source: &str) -> i64 {
    match source {
        "seed" | "given" => 0,
        "udp_multicast" => 1,
        "tailscale" => 2,
        "rendezvous" => 3,
        "udp_broadcast" => 4,
        _ => 5,
    }
}

/// One endpoint a link may be dialed at: an expiring observation with the source that
/// produced it, never a property of the peer (ADR 0202). A declared seed or an endpoint the
/// caller named has no expiry; a discovered one expires with the observation that carried it,
/// and an expired candidate is never dialed.
///
/// ```
/// use majordomus_cli::mesh::link::Candidate;
///
/// let seen = Candidate::observed("192.0.2.7:8791", "udp_multicast", "192.0.2.7", 1_000, Some(60));
/// assert_eq!(seen.observed_at, "1970-01-01T00:16:40Z");
/// assert_eq!(seen.expires_at.as_deref(), Some("1970-01-01T00:17:40Z"));
/// assert!(seen.live(1_059) && !seen.live(1_060), "it expires on the second it says");
/// assert!(Candidate::declared("192.0.2.8:8791", "seed").live(u64::MAX), "a seed does not expire");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Candidate {
    /// The endpoint, `host:port` or a URL.
    pub endpoint: String,
    /// What produced it: `seed`, `given`, or the discovery source (`udp_multicast`,
    /// `rendezvous`, `tailscale`, ...).
    pub source: String,
    /// The network path the observation came through — a sender address, a hub — when one
    /// was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// When it was observed, RFC 3339.
    pub observed_at: String,
    /// When it stops being dialed, RFC 3339; absent for a declared endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
}

impl Candidate {
    /// A candidate a person declared (`seed`) or a caller named (`given`): observed now,
    /// never expiring.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::Candidate;
    ///
    /// let seed = Candidate::declared("192.0.2.8:8791", "seed");
    /// assert_eq!(seed.source, "seed");
    /// assert!(seed.expires_at.is_none() && seed.via.is_none());
    /// ```
    pub fn declared(endpoint: &str, source: &str) -> Self {
        Candidate {
            endpoint: endpoint.to_string(),
            source: source.to_string(),
            via: None,
            observed_at: unix_rfc3339(super::protocol::now()),
            expires_at: None,
        }
    }

    /// A candidate a discovery source observed at `observed` (unix seconds) through `via`,
    /// dialed for `ttl` seconds from then. An empty `via` records no path.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::Candidate;
    ///
    /// let hub = Candidate::observed("192.0.2.9:8791", "rendezvous", "", 0, Some(900));
    /// assert_eq!(hub.via, None);
    /// assert_eq!(hub.expires_at.as_deref(), Some("1970-01-01T00:15:00Z"));
    /// ```
    pub fn observed(
        endpoint: &str,
        source: &str,
        via: &str,
        observed: u64,
        ttl: Option<u64>,
    ) -> Self {
        Candidate {
            endpoint: endpoint.to_string(),
            source: source.to_string(),
            via: (!via.is_empty()).then(|| via.to_string()),
            observed_at: unix_rfc3339(observed),
            expires_at: ttl.map(|t| unix_rfc3339(observed.saturating_add(t))),
        }
    }

    /// Whether it may still be dialed at `now` (unix seconds). An expiry that does not parse
    /// is expired: a candidate whose age cannot be told is not trusted to be current.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::Candidate;
    ///
    /// let seen = Candidate::observed("192.0.2.7:8791", "udp_multicast", "", 100, Some(10));
    /// assert!(seen.live(109));
    /// assert!(!seen.live(110));
    /// let garbled = Candidate { expires_at: Some("soon".into()), ..seen };
    /// assert!(!garbled.live(0));
    /// ```
    pub fn live(&self, now: u64) -> bool {
        match &self.expires_at {
            None => true,
            Some(at) => crate::peers::parse_rfc3339(at).is_some_and(|e| now < e),
        }
    }
}

fn unix_rfc3339(secs: u64) -> String {
    crate::peers::rfc3339(std::time::UNIX_EPOCH + Duration::from_secs(secs))
}

/// What one dial attempt at one endpoint came to.
///
/// ```
/// use majordomus_cli::mesh::link::AttemptOutcome;
///
/// assert_eq!(serde_json::to_value(AttemptOutcome::Unreachable).unwrap(), "unreachable");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttemptOutcome {
    /// The peer welcomed the hello: the link stands on this endpoint.
    Linked,
    /// Nothing answered, or the transport failed.
    Unreachable,
    /// Something answered and the link was refused (the detail names the code).
    Refused,
}

/// One dial attempt: the endpoint, the outcome, how long it took and when.
///
/// ```
/// use majordomus_cli::mesh::link::{AttemptOutcome, DialAttempt};
///
/// let attempt = DialAttempt { endpoint: "192.0.2.1:8791".into(), outcome: AttemptOutcome::Linked,
///     latency_ms: 4, at: "2026-12-05T10:00:00Z".into(), detail: None };
/// let json = serde_json::to_value(&attempt).unwrap();
/// assert_eq!(json["outcome"], "linked");
/// assert!(json.get("detail").is_none(), "no detail, no field");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DialAttempt {
    /// The endpoint dialed.
    pub endpoint: String,
    /// What it came to.
    pub outcome: AttemptOutcome,
    /// Milliseconds from the hello sent to the answer or the failure.
    pub latency_ms: u64,
    /// When, RFC 3339.
    pub at: String,
    /// The failure or the refusal, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The rule that put an endpoint first, as `mesh peers` names it.
///
/// ```
/// use majordomus_cli::mesh::link::PathRule;
///
/// assert_eq!(serde_json::to_value(PathRule::Kept).unwrap(), "kept");
/// assert_eq!(serde_json::to_value(PathRule::Unreached).unwrap(), "unreached");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathRule {
    /// The peer dials this runtime; this runtime chose no path.
    Inbound,
    /// One live candidate: there was nothing to choose between.
    Only,
    /// The endpoint chosen before still answers: kept, whatever else got faster (hysteresis).
    Kept,
    /// The endpoint with the fastest successful attempt.
    Measured,
    /// Nothing measured: the most direct source first ([`source_rank`]).
    Ranked,
    /// The first choice failed and a later candidate answered.
    Fallback,
    /// No candidate answered, or none was live.
    Unreached,
}

/// Per link, the endpoint candidates the discovery providers produced, the dial attempts
/// with their outcome and latency, the endpoint chosen and the rule that chose it. A local
/// observation of this runtime: it is never a journal event and never part of the folded
/// state, so the state digest does not move with it.
///
/// ```
/// use majordomus_cli::mesh::link::{Connectivity, PathRule};
///
/// let inbound = Connectivity::inbound();
/// assert_eq!(inbound.rule, PathRule::Inbound);
/// assert!(inbound.chosen.is_none() && inbound.candidates.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Connectivity {
    /// The live candidates, in the order they were tried in.
    pub candidates: Vec<Candidate>,
    /// Candidates offered and not dialed because they had expired.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expired: Vec<Candidate>,
    /// The newest dial attempts, at most [`PATH_ATTEMPTS`], oldest first.
    pub attempts: Vec<DialAttempt>,
    /// The endpoint the link stands on, when one answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    /// The rule that chose it.
    pub rule: PathRule,
    /// Why, in words.
    pub reason: String,
    /// When the path was last decided, RFC 3339.
    pub decided_at: String,
}

impl Connectivity {
    /// The path record of a link the peer dialed: this runtime tried nothing.
    ///
    /// ```
    /// use majordomus_cli::mesh::link::Connectivity;
    ///
    /// assert_eq!(Connectivity::inbound().reason, "the peer dials this runtime");
    /// ```
    pub fn inbound() -> Self {
        Connectivity {
            candidates: Vec::new(),
            expired: Vec::new(),
            attempts: Vec::new(),
            chosen: None,
            rule: PathRule::Inbound,
            reason: "the peer dials this runtime".into(),
            decided_at: unix_rfc3339(super::protocol::now()),
        }
    }

    /// Whether `endpoint`'s newest [`PATH_HYSTERESIS`] attempts all failed.
    fn failing(&self, endpoint: &str) -> bool {
        let mut newest = self
            .attempts
            .iter()
            .rev()
            .filter(|a| a.endpoint == endpoint)
            .take(PATH_HYSTERESIS)
            .peekable();
        newest.peek().is_some()
            && newest
                .filter(|a| a.outcome != AttemptOutcome::Linked)
                .count()
                == PATH_HYSTERESIS
    }

    /// The latency of `endpoint`'s newest successful attempt, when it has one.
    fn measured(&self, endpoint: &str) -> Option<u64> {
        self.attempts
            .iter()
            .rev()
            .find(|a| a.endpoint == endpoint && a.outcome == AttemptOutcome::Linked)
            .map(|a| a.latency_ms)
    }
}

/// The order a dialer tries a link's candidates in, and the rule that set it.
///
/// ```
/// use majordomus_cli::mesh::link::{plan_path, Candidate, PathPlan, PathRule};
///
/// let plan: PathPlan = plan_path(&[Candidate::declared("192.0.2.1:8791", "seed")], None, 0);
/// assert_eq!(plan.rule, PathRule::Only);
/// assert_eq!(plan.order.len(), 1);
/// assert!(plan.expired.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPlan {
    /// The live candidates, first to try first; one per endpoint.
    pub order: Vec<Candidate>,
    /// The candidates left out because they had expired.
    pub expired: Vec<Candidate>,
    /// The rule that put the first one first.
    pub rule: PathRule,
    /// Why, in words.
    pub reason: String,
}

struct Placed {
    candidate: Candidate,
    rank: i64,
    position: String,
}

impl crate::order::Ordered for Placed {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain("", &self.position).ranked(self.rank)
    }
}

/// Order a link's candidates for a dial at `now` (unix seconds), given the path record of
/// its previous dial. Expired candidates are left out and never dialed. Of the live ones,
/// one per endpoint (the most direct source wins):
///
/// - the endpoint chosen before goes first while its newest [`PATH_HYSTERESIS`] attempts
///   have not all failed (`kept`);
/// - otherwise endpoints with a successful attempt go first, fastest first (`measured`);
/// - otherwise by source, the most direct first, in the order offered (`ranked`);
/// - an endpoint whose newest attempts all failed goes last, whatever its rank.
///
/// ```
/// use majordomus_cli::mesh::link::{plan_path, Candidate, PathRule};
///
/// let stale = Candidate::observed("192.0.2.1:8791", "udp_multicast", "", 0, Some(10));
/// let hub = Candidate::observed("192.0.2.2:8791", "rendezvous", "", 100, Some(900));
/// let lan = Candidate::observed("192.0.2.3:8791", "udp_multicast", "", 100, Some(900));
/// let plan = plan_path(&[stale, hub, lan], None, 200);
/// assert_eq!(plan.expired.len(), 1, "the expired candidate is left out");
/// assert_eq!(plan.order[0].endpoint, "192.0.2.3:8791", "the most direct source first");
/// assert_eq!(plan.rule, PathRule::Ranked);
/// ```
pub fn plan_path(candidates: &[Candidate], previous: Option<&Connectivity>, now: u64) -> PathPlan {
    let mut expired = Vec::new();
    let mut live: Vec<Candidate> = Vec::new();
    for candidate in candidates {
        if !candidate.live(now) {
            expired.push(candidate.clone());
            continue;
        }
        match live.iter_mut().find(|c| c.endpoint == candidate.endpoint) {
            Some(held) if source_rank(&candidate.source) < source_rank(&held.source) => {
                *held = candidate.clone();
            }
            Some(_) => {}
            None => live.push(candidate.clone()),
        }
    }
    let kept = previous
        .and_then(|p| p.chosen.as_deref())
        .filter(|chosen| live.iter().any(|c| c.endpoint == *chosen))
        .filter(|chosen| !previous.is_some_and(|p| p.failing(chosen)))
        .map(str::to_string);
    let mut placed: Vec<Placed> = live
        .into_iter()
        .enumerate()
        .map(|(i, candidate)| {
            let failing = previous.is_some_and(|p| p.failing(&candidate.endpoint));
            let measured = previous.and_then(|p| p.measured(&candidate.endpoint));
            let rank = if kept.as_deref() == Some(candidate.endpoint.as_str()) {
                -1
            } else if failing {
                3_000_000_000 + source_rank(&candidate.source)
            } else if let Some(ms) = measured {
                i64::try_from(ms.min(999_999_999)).unwrap_or(999_999_999)
            } else {
                1_000_000_000 + source_rank(&candidate.source)
            };
            Placed {
                candidate,
                rank,
                position: format!("{i:06}"),
            }
        })
        .collect();
    crate::order::canonical(&mut placed);
    let first = placed.first().map(|p| (p.candidate.clone(), p.rank));
    let (rule, reason) = match first {
        None if expired.is_empty() => (PathRule::Unreached, "no candidate was offered".into()),
        None => (
            PathRule::Unreached,
            format!("every candidate had expired ({})", expired.len()),
        ),
        Some((c, _)) if placed.len() == 1 => (
            PathRule::Only,
            format!("{} is the one live candidate ({})", c.endpoint, c.source),
        ),
        Some((c, -1)) => (
            PathRule::Kept,
            format!(
                "{} was chosen before and has not failed {PATH_HYSTERESIS} times in a row",
                c.endpoint
            ),
        ),
        Some((c, rank)) if rank < 1_000_000_000 => (
            PathRule::Measured,
            format!("{} answered fastest before ({rank} ms)", c.endpoint),
        ),
        Some((c, _)) => (
            PathRule::Ranked,
            format!(
                "{} comes from the most direct source ({})",
                c.endpoint, c.source
            ),
        ),
    };
    PathPlan {
        order: placed.into_iter().map(|p| p.candidate).collect(),
        expired,
        rule,
        reason,
    }
}

/// The path record a dial leaves: the plan it followed, the attempts it made added to the
/// previous ones (the newest [`PATH_ATTEMPTS`] kept), and the endpoint that answered. When a
/// later candidate answered after the first failed, the rule is `fallback`; when none
/// answered, `unreached`.
///
/// ```
/// use majordomus_cli::mesh::link::*;
///
/// let a = Candidate::declared("192.0.2.1:8791", "seed");
/// let b = Candidate::declared("192.0.2.2:8791", "seed");
/// let plan = plan_path(&[a, b], None, 100);
/// let attempt = |endpoint: &str, outcome| DialAttempt {
///     endpoint: endpoint.into(), outcome, latency_ms: 3, at: "1970-01-01T00:01:40Z".into(), detail: None };
/// let record = conclude_path(&plan, None, vec![
///     attempt("192.0.2.1:8791", AttemptOutcome::Unreachable),
///     attempt("192.0.2.2:8791", AttemptOutcome::Linked),
/// ]);
/// assert_eq!(record.chosen.as_deref(), Some("192.0.2.2:8791"));
/// assert_eq!(record.rule, PathRule::Fallback);
/// ```
pub fn conclude_path(
    plan: &PathPlan,
    previous: Option<&Connectivity>,
    attempts: Vec<DialAttempt>,
) -> Connectivity {
    let chosen = attempts
        .iter()
        .find(|a| a.outcome == AttemptOutcome::Linked)
        .map(|a| a.endpoint.clone());
    let (rule, reason) = match (&chosen, plan.order.first()) {
        (Some(c), Some(first)) if *c != first.endpoint => {
            let failed: Vec<&str> = attempts
                .iter()
                .filter(|a| a.outcome != AttemptOutcome::Linked)
                .map(|a| a.endpoint.as_str())
                .collect();
            (
                PathRule::Fallback,
                format!("{c} answered after {} did not", failed.join(", ")),
            )
        }
        (Some(_), _) => (plan.rule, plan.reason.clone()),
        (None, _) if plan.order.is_empty() => (PathRule::Unreached, plan.reason.clone()),
        (None, _) => (
            PathRule::Unreached,
            format!("none of {} candidate(s) answered", plan.order.len()),
        ),
    };
    let mut kept: Vec<DialAttempt> = previous.map(|p| p.attempts.clone()).unwrap_or_default();
    kept.extend(attempts);
    let drop = kept.len().saturating_sub(PATH_ATTEMPTS);
    kept.drain(..drop);
    Connectivity {
        candidates: plan.order.clone(),
        expired: plan.expired.clone(),
        attempts: kept,
        // a dial that reached nobody chose nothing; the attempts kept above still rank the
        // endpoint that answered before ahead of the others next time
        chosen,
        rule,
        reason,
        decided_at: unix_rfc3339(super::protocol::now()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation_takes_the_highest_common_version_or_refuses() {
        assert_eq!(negotiate(1, 1), Some(1));
        assert_eq!(negotiate(0, 9), Some(LINK_PROTOCOL_MAX));
        assert_eq!(
            negotiate(LINK_PROTOCOL_MAX + 1, LINK_PROTOCOL_MAX + 3),
            None
        );
        assert_eq!(negotiate(3, 2), None, "an inverted range is no range");
    }

    #[test]
    fn a_signature_covers_the_body_and_its_domain() {
        let node = NodeIdentity::ephemeral().unwrap();
        let other = NodeIdentity::ephemeral().unwrap();
        let mut signed = sign(
            &node,
            Domain::SyncRequest,
            serde_json::json!({"b": 2, "a": 1}),
        );
        assert!(verify_signed(
            &node.public.public_key,
            Domain::SyncRequest,
            &signed
        ));
        assert!(!verify_signed(
            &other.public.public_key,
            Domain::SyncRequest,
            &signed
        ));
        assert!(!verify_signed(
            &node.public.public_key,
            Domain::SyncAnswer,
            &signed
        ));
        // Key order is not content: a reordered body still verifies.
        signed.body = serde_json::json!({"a": 1, "b": 2});
        assert!(verify_signed(
            &node.public.public_key,
            Domain::SyncRequest,
            &signed
        ));
        signed.body = serde_json::json!({"a": 1, "b": 3});
        assert!(!verify_signed(
            &node.public.public_key,
            Domain::SyncRequest,
            &signed
        ));
    }

    #[test]
    fn a_card_is_bounded_and_names_its_runtime() {
        let node = NodeIdentity::ephemeral().unwrap();
        let card = RuntimeCard {
            pk: node.public.public_key.clone(),
            runtime: "00000000000000aa".into(),
            instance: node.public.instance_id.as_str().into(),
            repo: "r".repeat(32),
            name: "n".into(),
            version: "0.7.0".into(),
            features: FEATURES.iter().map(|f| f.to_string()).collect(),
            endpoints: vec!["127.0.0.1:1".into()],
        };
        assert!(card.check().is_ok());
        assert_eq!(
            card.runtime_key().unwrap(),
            format!("{}-00000000000000aa", node.public.node_id)
        );
        assert!(card.supports("claims") && !card.supports("teleport"));
        let broken = RuntimeCard {
            runtime: "zz".into(),
            ..card.clone()
        };
        assert!(broken.check().is_err());
        let spoofed = RuntimeCard {
            pk: "00".repeat(32),
            ..card
        };
        assert_ne!(spoofed.runtime_key(), broken.runtime_key());
    }

    #[test]
    fn tokens_are_fresh_hex() {
        let (a, b) = (fresh_token(), fresh_token());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn an_unreachable_endpoint_is_a_transport_error_not_a_refusal() {
        let node = NodeIdentity::ephemeral().unwrap();
        let signed = sign(&node, Domain::Hello, serde_json::json!({}));
        let error = HttpTransport
            .post("127.0.0.1:9", HELLO_PATH, &signed)
            .unwrap_err();
        assert!(error.contains("127.0.0.1:9"), "{error}");
    }

    /// A seed written `https://` keeps its scheme (it is not read as a host named "https"),
    /// and a public address in cleartext is refused by the client before anything is sent.
    #[test]
    fn an_https_seed_keeps_its_scheme_and_a_public_cleartext_seed_is_refused() {
        let node = NodeIdentity::ephemeral().unwrap();
        let signed = sign(&node, Domain::Hello, serde_json::json!({}));
        let error = HttpTransport
            .post("https://bad..name:443", HELLO_PATH, &signed)
            .unwrap_err();
        assert!(error.starts_with("https://bad..name:443/"), "{error}");
        assert!(
            error.contains("is not a name a certificate can be checked against"),
            "{error}"
        );
        let error = HttpTransport
            .post("203.0.113.5:8742", HELLO_PATH, &signed)
            .unwrap_err();
        assert!(error.contains("203.0.113.5 is a public address"), "{error}");
        assert!(error.contains("use https://203.0.113.5:8742"), "{error}");
    }

    fn attempt(endpoint: &str, outcome: AttemptOutcome, latency_ms: u64) -> DialAttempt {
        DialAttempt {
            endpoint: endpoint.into(),
            outcome,
            latency_ms,
            at: "2026-12-05T10:00:00Z".into(),
            detail: None,
        }
    }

    fn seen(endpoint: &str, source: &str, at: u64) -> Candidate {
        Candidate::observed(endpoint, source, "", at, Some(900))
    }

    /// The evidence of I3187 (`test_a_link_names_its_path`): over three dials a link names
    /// its candidates, the attempts, the endpoint chosen and the rule — ranked first, kept
    /// while it answers although another was faster, and moved only after it failed
    /// [`PATH_HYSTERESIS`] times in a row.
    #[test]
    fn test_a_link_names_its_path() {
        let (lan, hub) = ("192.0.2.1:8791", "192.0.2.2:8791");
        let offered = [
            seen(hub, "rendezvous", 100),
            seen(lan, "udp_multicast", 100),
        ];

        // first dial: nothing measured, the most direct source first, and it answers
        let plan = plan_path(&offered, None, 200);
        assert_eq!(plan.rule, PathRule::Ranked);
        assert_eq!(plan.order[0].endpoint, lan);
        let first = conclude_path(&plan, None, vec![attempt(lan, AttemptOutcome::Linked, 40)]);
        assert_eq!(first.chosen.as_deref(), Some(lan));
        assert_eq!(first.rule, PathRule::Ranked);
        assert_eq!(first.candidates.len(), 2);

        // the hub once answered faster; the chosen endpoint is still kept (hysteresis)
        let mut faster = first.clone();
        faster
            .attempts
            .insert(0, attempt(hub, AttemptOutcome::Linked, 2));
        let plan = plan_path(&offered, Some(&faster), 300);
        assert_eq!(plan.rule, PathRule::Kept);
        assert_eq!(plan.order[0].endpoint, lan);
        assert!(plan.reason.contains("chosen before"), "{}", plan.reason);

        // one failure does not move it either
        let once = conclude_path(
            &plan,
            Some(&faster),
            vec![
                attempt(lan, AttemptOutcome::Unreachable, 5000),
                attempt(hub, AttemptOutcome::Linked, 3),
            ],
        );
        assert_eq!(
            once.rule,
            PathRule::Fallback,
            "this dial linked through the hub"
        );
        assert_eq!(once.chosen.as_deref(), Some(hub));
        assert!(
            once.reason.contains(&format!("after {lan} did not")),
            "{}",
            once.reason
        );

        // the LAN endpoint failed twice in a row: it goes last, and the hub, measured, first
        let mut twice = once.clone();
        twice.chosen = Some(lan.into());
        twice
            .attempts
            .push(attempt(lan, AttemptOutcome::Refused, 9));
        let plan = plan_path(&offered, Some(&twice), 400);
        assert_eq!(plan.rule, PathRule::Measured);
        assert_eq!(plan.order[0].endpoint, hub);
        assert_eq!(
            plan.order[1].endpoint, lan,
            "the failing endpoint is still tried, last"
        );
        assert!(plan.reason.contains("3 ms"), "{}", plan.reason);
    }

    #[test]
    fn an_expired_candidate_is_never_dialed() {
        let old = Candidate::observed("192.0.2.9:8791", "udp_multicast", "192.0.2.9", 0, Some(60));
        let plan = plan_path(&[old.clone()], None, 60);
        assert!(plan.order.is_empty(), "nothing live is ordered");
        assert_eq!(plan.expired, vec![old]);
        assert_eq!(plan.rule, PathRule::Unreached);
        assert_eq!(plan.reason, "every candidate had expired (1)");
        let record = conclude_path(&plan, None, Vec::new());
        assert_eq!(record.rule, PathRule::Unreached);
        assert_eq!(record.expired.len(), 1);
        assert!(record.chosen.is_none() && record.attempts.is_empty());

        let empty = plan_path(&[], None, 60);
        assert_eq!(empty.reason, "no candidate was offered");
        let unparsable = Candidate {
            expires_at: Some("tomorrow".into()),
            ..Candidate::declared("192.0.2.9:8791", "seed")
        };
        assert!(
            !unparsable.live(0),
            "an expiry that does not parse is expired"
        );
    }

    #[test]
    fn one_endpoint_offered_twice_is_one_candidate_from_the_most_direct_source() {
        let e = "192.0.2.4:8791";
        let plan = plan_path(
            &[
                seen(e, "rendezvous", 10),
                seen(e, "udp_multicast", 10),
                seen(e, "tailscale", 10),
            ],
            None,
            20,
        );
        assert_eq!(plan.order.len(), 1);
        assert_eq!(plan.order[0].source, "udp_multicast");
        assert_eq!(plan.rule, PathRule::Only);
        assert!(
            plan.reason
                .contains("the one live candidate (udp_multicast)"),
            "{}",
            plan.reason
        );
    }

    #[test]
    fn a_dial_that_reaches_nobody_chooses_nothing_and_keeps_the_newest_attempts() {
        let (a, b) = ("192.0.2.1:1", "192.0.2.2:1");
        let plan = plan_path(
            &[
                Candidate::declared(a, "seed"),
                Candidate::declared(b, "seed"),
            ],
            None,
            1,
        );
        assert_eq!(
            plan.order[0].endpoint, a,
            "equal sources keep the order offered"
        );
        let mut previous = conclude_path(&plan, None, vec![attempt(a, AttemptOutcome::Linked, 1)]);
        for _ in 0..PATH_ATTEMPTS {
            previous
                .attempts
                .push(attempt(b, AttemptOutcome::Unreachable, 1));
        }
        let record = conclude_path(
            &plan,
            Some(&previous),
            vec![
                attempt(a, AttemptOutcome::Unreachable, 1),
                attempt(b, AttemptOutcome::Unreachable, 1),
            ],
        );
        assert_eq!(record.rule, PathRule::Unreached);
        assert_eq!(record.reason, "none of 2 candidate(s) answered");
        assert!(record.chosen.is_none());
        assert_eq!(record.attempts.len(), PATH_ATTEMPTS, "bounded");
        assert_eq!(record.attempts.last().map(|x| x.endpoint.as_str()), Some(b));
        let json = serde_json::to_value(&record).unwrap();
        assert!(
            json.get("chosen").is_none() && json.get("expired").is_none(),
            "{json}"
        );
        assert_eq!(json["rule"], "unreached");
    }
}
