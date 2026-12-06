//! Two runtimes with no direct path cooperate through a hub both trust (I3189, ADR 0202).
//!
//! Every runtime here refuses every inbound request: its link transport reaches nobody, so
//! neither can dial the other, and the only way anything travels is the relay — the dialer
//! posts its signed frame to the hub, the answerer polls the hub for it and posts its signed
//! reply back. The hub is in this process for the protocol tests and a real `majordomus
//! serve` for the HTTP one; the handshake, the signatures, the admission and the fold are the
//! ones every link takes.
//!
//! What is proven, one test each:
//!
//! - Hello and Sync complete through the relay, claims and handovers cross both ways, a
//!   released claim stops being held on the other side, and both ends say the link is relayed
//!   (`test_mesh_relay_links_two_undialable_nodes`);
//! - a hub refuses a key its declaration does not list, as a sender and as a poller, and
//!   queues nothing for it;
//! - a relay refuses frames beyond its bound and says which bound and when to retry;
//! - the skew window and the single-use nonce hold under the polling delay;
//! - the relay routes of a real server carry a link over HTTP, and refuse an unlisted key there.
//!
//! The milestone criterion `an-authorised-node-connects-from-anywhere#relay-when-no-direct-path`
//! names this file as its test.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
use majordomus_cli::mesh::cooperation::{
    CheckoutFacts, Cooperation, CooperationSetup, LinkPath, LinkState,
};
use majordomus_cli::mesh::hub_relay::{
    relay_endpoint, sign_relay, HttpRelayNet, Limits, RelayAck, RelayClient, RelayClientState,
    RelayDomain, RelayFrame, RelayHub, RelayNet, RelayPoll, RelayPollAnswer, RelayRefusalCode,
    RelaySend, RelaySendAnswer,
};
use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::journal::{ClaimMode, HandoverBody, SessionInfo};
use majordomus_cli::mesh::link::{
    fresh_token, LinkReply, LinkTransport, RefusalCode, Signed, HELLO_PATH,
};
use majordomus_cli::mesh::registry::MeshRegistry;
use majordomus_cli::mesh::repository::of_root_commits;
use majordomus_cli::mesh::trust::TrustPolicy;

/// A link transport that reaches nobody: every runtime here is undialable.
struct Unreachable;

impl LinkTransport for Unreachable {
    fn post(&self, endpoint: &str, _: &str, _: &Signed) -> Result<LinkReply, String> {
        Err(format!("{endpoint}: no direct path"))
    }
}

/// The hub in this process, reached as a relay is reached over HTTP: the keys it admits are
/// the hub's declaration's, and each call is one request.
struct InProcess {
    hub: Arc<RelayHub>,
    allow: Vec<String>,
    /// How long a poll is held back before it reaches the hub: the polling delay.
    delay: Mutex<Duration>,
    /// Every frame sent, as it left its sender: what someone on the path could capture.
    seen: Mutex<Vec<RelaySend>>,
}

impl RelayNet for InProcess {
    fn send(&self, _: &str, request: &RelaySend) -> Result<RelaySendAnswer, String> {
        self.seen.lock().unwrap().push(request.clone());
        Ok(self.hub.send(request, &self.allow))
    }

    fn poll(&self, _: &str, poll: &Signed) -> Result<RelayPollAnswer, String> {
        let delay = *self.delay.lock().unwrap();
        std::thread::sleep(delay);
        Ok(self.hub.poll(poll, &self.allow))
    }

    fn answer(&self, _: &str, answer: &Signed) -> Result<RelayAck, String> {
        Ok(self.hub.answer(answer, &self.allow))
    }
}

const HUB: &str = "https://hub.example";

/// One undialable runtime: its own key, a transport that reaches nobody, and the relay.
fn runtime(
    identity: Arc<NodeIdentity>,
    slot: &str,
    allow: &[String],
    net: Arc<dyn RelayNet>,
    hub: &str,
) -> Arc<Cooperation> {
    let c = Cooperation::new(CooperationSetup {
        identity: Arc::clone(&identity),
        runtime: slot.into(),
        repository: of_root_commits(&["root".into()]),
        // loopback alone: no other machine can dial it, and it says so to the relay
        endpoints: vec!["127.0.0.1:1".into()],
        version: "test".into(),
        config: CooperationConfig {
            heartbeat_seconds: 1,
            expiry_seconds: 30,
            ..CooperationConfig::default()
        },
        trust: TrustConfig {
            policy: TrustPolicy::DenyUnknown,
            allow: allow.to_vec(),
        },
        journal_path: None,
        registry: Arc::new(MeshRegistry::new()),
        transport: Arc::new(Unreachable),
        board: None,
        checkout: CheckoutFacts::default(),
    })
    .unwrap();
    let client = RelayClient::new(identity, slot, vec![hub.to_string()], net, None);
    c.use_relay(Arc::new(client), true);
    c
}

/// Answer the frames waiting for `c` at the hub until `done` says stop: what the poll thread
/// of a started runtime does, run here where the test can see it.
fn answering(c: &Arc<Cooperation>, client: Arc<RelayClient>, done: Arc<AtomicBool>) {
    let c = Arc::clone(c);
    std::thread::spawn(move || {
        while !done.load(Ordering::SeqCst) {
            let _ = client.poll_once(HUB, Duration::from_millis(200), &|frame| {
                c.accept_relayed(HUB, frame)
            });
        }
    });
}

struct Pair {
    a: Arc<Cooperation>,
    b: Arc<Cooperation>,
    b_key: String,
    hub: Arc<RelayHub>,
    net: Arc<InProcess>,
    done: Arc<AtomicBool>,
}

impl Drop for Pair {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
    }
}

fn pair_with(limits: Limits) -> Pair {
    let (ia, ib) = (
        Arc::new(NodeIdentity::ephemeral().unwrap()),
        Arc::new(NodeIdentity::ephemeral().unwrap()),
    );
    let allow = vec![ia.public.public_key.clone(), ib.public.public_key.clone()];
    let hub = Arc::new(RelayHub::with_limits(limits));
    let net = Arc::new(InProcess {
        hub: Arc::clone(&hub),
        allow: allow.clone(),
        delay: Mutex::new(Duration::ZERO),
        seen: Mutex::new(Vec::new()),
    });
    let b_identity = Arc::clone(&ib);
    let a = runtime(ia, "00000000000000aa", &allow, net.clone(), HUB);
    let b = runtime(ib, "00000000000000bb", &allow, net.clone(), HUB);
    let b_key = b.runtime_key().to_string();
    let done = Arc::new(AtomicBool::new(false));
    // B's poller, with its own client: B answers through the relay and nothing else
    let b_client = Arc::new(RelayClient::new(
        b_identity,
        "00000000000000bb",
        vec![HUB.into()],
        net.clone(),
        None,
    ));
    answering(&b, b_client, Arc::clone(&done));
    // the mailbox opens on B's first poll
    let deadline = Instant::now() + Duration::from_secs(10);
    while hub.status().mailboxes.is_empty() {
        assert!(Instant::now() < deadline, "B never polled the relay");
        std::thread::sleep(Duration::from_millis(20));
    }
    Pair {
        a,
        b,
        b_key,
        hub,
        net,
        done,
    }
}

fn pair() -> Pair {
    pair_with(Limits::default())
}

/// A handover carrying `body` and nothing else.
fn handover(body: &str) -> HandoverBody {
    HandoverBody {
        id: HandoverBody::digest_of(body),
        task: None,
        issue: None,
        milestone: None,
        branch: None,
        head: None,
        created_at: None,
        name: None,
        body: body.into(),
    }
}

/// Sync `rounds` times, beating first, so both journals carry what the other lacks.
fn rounds(p: &Pair, n: usize) {
    for _ in 0..n {
        p.a.journal().beat_own();
        p.b.journal().beat_own();
        p.a.sync_with(&p.b_key).expect("a relayed round");
    }
}

#[test]
fn test_mesh_relay_links_two_undialable_nodes() {
    let p = pair();
    // no direct path either way: the transport of each reaches nobody
    let direct = p.a.dial(&["127.0.0.1:1".into()]);
    assert!(direct.is_err(), "A cannot dial B directly");

    // Hello → Welcome through the relay
    let key =
        p.a.dial(&[relay_endpoint(HUB, &p.b_key)])
            .expect("B welcomes A through the relay");
    assert_eq!(
        key, p.b_key,
        "the link is keyed by the peer's runtime, whatever the path"
    );

    // claims and handovers both ways
    let sa = SessionInfo::named("sa", "cli");
    let sb = SessionInfo::named("sb", "cli");
    let a_claim =
        p.a.claim(&sa, vec!["apps".into()], None, ClaimMode::Exclusive, None)
            .unwrap();
    p.b.claim(&sb, vec!["docs".into()], None, ClaimMode::Exclusive, None)
        .unwrap();
    p.a.publish_handover(handover("# Objective\nfrom A\n"))
        .unwrap();
    p.b.publish_handover(handover("# Objective\nfrom B\n"))
        .unwrap();
    rounds(&p, 3);
    for side in [&p.a, &p.b] {
        let state = side.state();
        assert_eq!(state.claims.len(), 2, "both claims on both sides");
        assert_eq!(state.handovers.len(), 2, "both handovers on both sides");
    }
    assert_eq!(
        p.a.state().digest,
        p.b.state().digest,
        "one state, two undialable runtimes"
    );

    // a claim released on one side is no longer held on the other
    p.a.release(&a_claim.key).unwrap();
    rounds(&p, 2);
    let on_b = p.b.state();
    let released = on_b
        .claims
        .iter()
        .find(|c| c.key == a_claim.key)
        .expect("the claim is known on B");
    assert!(!released.state.is_live(), "released on A, not held on B");

    // both ends say the link is relayed, and through which hub
    let a_view = &p.a.peers()[0];
    assert_eq!(a_view.path, LinkPath::Relay);
    assert_eq!(a_view.relay.as_deref(), Some(HUB));
    assert_eq!(a_view.state, LinkState::Connected);
    let b_view = &p.b.peers()[0];
    assert_eq!(
        b_view.path,
        LinkPath::Relay,
        "the answerer knows its peer comes through a relay"
    );
    assert_eq!(b_view.relay.as_deref(), Some(HUB));
    let check = majordomus_cli::mesh::doctor::relay_check(&p.b.relay_status(), &p.b.peers());
    assert!(
        check.ok && check.detail.contains("1 link(s) through a relay"),
        "{}",
        check.detail
    );

    // the hub carried frames and holds nothing once they are answered
    let status = p.hub.status();
    assert!(status.counters.relayed >= 6, "{status:?}");
    assert_eq!(
        status.held_bytes, 0,
        "nothing held after the replies were collected"
    );
    assert_eq!(status.waiting_sends, 0);
}

#[test]
fn a_relay_hub_refuses_an_untrusted_key() {
    let p = pair();
    let stranger = Arc::new(NodeIdentity::ephemeral().unwrap());
    let c = runtime(
        Arc::clone(&stranger),
        "00000000000000cc",
        &[],
        p.net.clone(),
        HUB,
    );
    // as a sender: the frame is refused by the hub, and the dial fails naming the rule
    let refused = c.dial(&[relay_endpoint(HUB, &p.b_key)]).unwrap_err();
    assert!(refused.to_string().contains("untrusted"), "{refused}");
    // as a poller: no mailbox is opened for it
    let poll = sign_relay(
        &stranger,
        RelayDomain::Poll,
        serde_json::to_value(RelayPoll {
            pk: stranger.public.public_key.clone(),
            runtime: "00000000000000cc".into(),
            ts: majordomus_cli::mesh::protocol::now(),
            nonce: fresh_token(),
            dialable: false,
            wait_ms: 0,
        })
        .unwrap(),
    );
    let answer = p.hub.poll(&poll, &p.net.allow);
    assert_eq!(answer.refusal.unwrap().code, RelayRefusalCode::Untrusted);
    let status = p.hub.status();
    assert_eq!(status.mailboxes.len(), 1, "B's alone");
    assert_eq!(status.counters.refused.get("untrusted"), Some(&2));
    assert!(p.b.peers().is_empty(), "nothing reached B");
}

#[test]
fn a_relay_refuses_frames_beyond_its_bound_and_says_so() {
    let p = pair_with(Limits {
        frames_per_link: 3,
        ..Limits::default()
    });
    let key = p.a.dial(&[relay_endpoint(HUB, &p.b_key)]).unwrap();
    p.a.sync_with(&key).unwrap();
    p.a.sync_with(&key).unwrap();
    let over = p.a.sync_with(&key).unwrap_err().to_string();
    assert!(over.contains("bound"), "{over}");
    assert!(over.contains("3 frames"), "the bound is named: {over}");
    let status = p.hub.status();
    assert_eq!(status.counters.refused.get("bound"), Some(&1));
    // and a client that was told when to retry does not ask before then
    let again = p.a.sync_with(&key).unwrap_err().to_string();
    assert!(again.contains("cooling down"), "{again}");
    assert_eq!(
        p.hub.status().counters.refused.get("bound"),
        Some(&1),
        "not asked again"
    );
}

#[test]
fn the_skew_window_and_single_use_nonce_hold_under_the_polling_delay() {
    let p = pair();
    // every poll of B now waits two seconds before it reaches the hub
    *p.net.delay.lock().unwrap() = Duration::from_secs(2);
    let key =
        p.a.dial(&[relay_endpoint(HUB, &p.b_key)])
            .expect("a hello two seconds late is inside the skew window");
    p.a.sync_with(&key).expect("and so is a sync round");
    *p.net.delay.lock().unwrap() = Duration::ZERO;

    // the hello captured on its way is refused by B when the relay carries it again: the
    // relay cannot make a used nonce fresh
    let hello = p.net.seen.lock().unwrap()[0].clone();
    assert_eq!(hello.path, HELLO_PATH);
    let again = p.hub.send(&hello, &p.net.allow);
    let reply = again
        .reply
        .expect("the relay carried it; the answerer decided");
    assert_eq!(reply.refusal.unwrap().code, RefusalCode::Replay);

    // a frame on a route that is not a link's is refused by the answerer, typed
    let stray = p.b.accept_relayed(
        HUB,
        &RelayFrame {
            id: "x".into(),
            from: String::new(),
            path: "/elsewhere".into(),
            message: Signed {
                body: serde_json::json!({}),
                sig: String::new(),
            },
        },
    );
    assert_eq!(stray.refusal.unwrap().code, RefusalCode::Malformed);

    // a poll replayed is refused by the hub: its nonce is single-use
    let ib = NodeIdentity::ephemeral().unwrap();
    let allow = vec![ib.public.public_key.clone()];
    let hub = RelayHub::new();
    let poll = sign_relay(
        &ib,
        RelayDomain::Poll,
        serde_json::to_value(RelayPoll {
            pk: ib.public.public_key.clone(),
            runtime: "00000000000000dd".into(),
            ts: majordomus_cli::mesh::protocol::now(),
            nonce: fresh_token(),
            dialable: true,
            wait_ms: 0,
        })
        .unwrap(),
    );
    assert!(hub.poll(&poll, &allow).refusal.is_none());
    assert_eq!(
        hub.poll(&poll, &allow).refusal.unwrap().code,
        RelayRefusalCode::Replay
    );
}

// ---------------------------------------------------------------- over real HTTP

/// A hub server: a checkout whose mesh declaration lists the hub's own key and the two
/// runtimes' keys, every discovery mechanism off.
fn hub_server(allow: &[String]) -> (common::Fixture, PathBuf, common::Served) {
    let fixture = common::Fixture::new();
    let state = fixture.parent().join("xdg-state");
    let hub_key = NodeIdentity::load_or_create(&state.join("majordomus").join("node.json"))
        .expect("a node identity")
        .public
        .public_key;
    let mut yaml = String::from(
        "schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\nmulticast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: deny_unknown\n  allow:\n",
    );
    yaml.push_str(&format!("    - {hub_key}\n"));
    for key in allow {
        yaml.push_str(&format!("    - {key}\n"));
    }
    // a TLS rendezvous nobody answers: the server polls it as a relay of its own (and is told
    // it is unreachable), which is how every server that declares one starts its relay client
    yaml.push_str("rendezvous:\n  endpoints:\n    - https://relay.invalid\n");
    yaml.push_str("cooperation:\n  repository: relay-hub\n");
    fixture.write(".ai/repo/mesh/majordomus.yaml", &yaml);
    let served = common::Served::start_with_env(
        &fixture.root(),
        &["--discovery", "filesystem"],
        &[("XDG_STATE_HOME", state.to_str().unwrap())],
    );
    (fixture, state, served)
}

#[test]
fn test_a_hub_relays_a_link() {
    let (ia, ib) = (
        Arc::new(NodeIdentity::ephemeral().unwrap()),
        Arc::new(NodeIdentity::ephemeral().unwrap()),
    );
    let allow = vec![ia.public.public_key.clone(), ib.public.public_key.clone()];
    let (_fixture, _state, served) = hub_server(&allow);
    let hub = format!("http://{}", served.address);
    let net: Arc<dyn RelayNet> = Arc::new(HttpRelayNet);
    let b_identity = Arc::clone(&ib);
    let a = runtime(ia, "00000000000000aa", &allow, net.clone(), &hub);
    let b = runtime(ib, "00000000000000bb", &allow, net.clone(), &hub);
    let b_key = b.runtime_key().to_string();
    let done = Arc::new(AtomicBool::new(false));
    let b_client = Arc::new(RelayClient::new(
        b_identity,
        "00000000000000bb",
        vec![hub.clone()],
        net.clone(),
        None,
    ));
    {
        let (b, client, done, hub) = (
            Arc::clone(&b),
            Arc::clone(&b_client),
            Arc::clone(&done),
            hub.clone(),
        );
        std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                let _ = client.poll_once(&hub, Duration::from_millis(500), &|frame| {
                    b.accept_relayed(&hub, frame)
                });
            }
        });
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while b_client.status()[0].state != RelayClientState::Polling {
        assert!(
            Instant::now() < deadline,
            "B never held a mailbox: {:?}",
            b_client.status()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let key = a
        .dial(&[relay_endpoint(&hub, &b_key)])
        .expect("B welcomes A through the server's relay routes");
    a.claim(
        &SessionInfo::named("sa", "cli"),
        vec!["apps".into()],
        None,
        ClaimMode::Exclusive,
        None,
    )
    .unwrap();
    for _ in 0..2 {
        a.journal().beat_own();
        a.sync_with(&key).expect("a relayed round over HTTP");
    }
    assert_eq!(
        b.state().claims.len(),
        1,
        "A's claim crossed the relay to B"
    );
    assert_eq!(a.peers()[0].path, LinkPath::Relay);

    // the server says so on its mesh status, and refuses an unlisted key over HTTP
    let (status, _, text) = served.request("GET", "/api/v1/mesh", None);
    assert_eq!(status, 200, "{text}");
    let mesh: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        mesh["relay"]["counters"]["relayed"].as_u64().unwrap() >= 3,
        "{mesh}"
    );
    // the hub's own runtime polls the relay its declaration names
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (status, _, text) = served.request("GET", "/api/v1/mesh/cooperation", None);
        assert_eq!(status, 200, "{text}");
        let cooperation: serde_json::Value = serde_json::from_str(&text).unwrap();
        if cooperation["relay"][0]["hub"] == "https://relay.invalid" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the hub's runtime never used its relay: {cooperation}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let stranger = Arc::new(NodeIdentity::ephemeral().unwrap());
    let c = runtime(stranger, "00000000000000cc", &[], net, &hub);
    let refused = c.dial(&[relay_endpoint(&hub, &b_key)]).unwrap_err();
    assert!(refused.to_string().contains("untrusted"), "{refused}");
    done.store(true, Ordering::SeqCst);
}
