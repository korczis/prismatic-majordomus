//! A hosted hub dials no loopback, link-local, private or metadata address, whatever a
//! trusted envelope advertises (I4933). A signed advertisement is a claim, not an
//! authorisation: a compromised trusted key must not make the hub post inside its provider.
//!
//! No test here opens a connection to a public or a metadata address, and none names a
//! real host: the refused dials go to loopback or to reserved and unused addresses and are
//! refused before a socket opens, so a regression could send no real host a signed post;
//! the metadata and public addresses are judged without being dialed.

use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

use majordomus_cli::mcp::bridge::Reach;
use majordomus_cli::mesh::config::{CooperationConfig, TrustConfig};
use majordomus_cli::mesh::cooperation::{CheckoutFacts, Cooperation, CooperationSetup};
use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::link::HttpTransport;
use majordomus_cli::mesh::protocol::{advertise, encode, parse};
use majordomus_cli::mesh::registry::{MeshRegistry, MeshSource};
use majordomus_cli::mesh::repository::of_root_commits;
use majordomus_cli::mesh::{TrustPolicy, TrustState};

/// An obviously fake deployment secret: what makes a node a hosted hub.
const FAKE_HUB_SEED: &str = "0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f";

/// A cooperation over `identity` that speaks real HTTP, trusting `allow`.
fn cooperation(identity: NodeIdentity, allow: Vec<String>) -> Arc<Cooperation> {
    Cooperation::new(CooperationSetup {
        identity: Arc::new(identity),
        runtime: "00000000000000a1".into(),
        repository: of_root_commits(&["root".into()]),
        endpoints: vec!["127.0.0.1:9".into()],
        version: "test".into(),
        config: CooperationConfig::default(),
        trust: TrustConfig {
            policy: TrustPolicy::DenyUnknown,
            allow,
        },
        journal_path: None,
        registry: Arc::new(MeshRegistry::new()),
        transport: Arc::new(HttpTransport),
        board: None,
        checkout: CheckoutFacts::default(),
    })
    .unwrap()
}

#[test]
fn outbound_private_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let local = listener.local_addr().unwrap().to_string();

    // each advertised by its own trusted peer, signed, verified and recorded as discovery
    // would record it
    let registry = MeshRegistry::new();
    let mut allow = Vec::new();
    let advertised = [
        (local.clone(), "127.0.0.1 is a loopback address"),
        (
            "169.254.0.1:80".to_string(),
            "169.254.0.1 is a link-local address",
        ),
        (
            "10.255.255.254:8742".to_string(),
            "10.255.255.254 is a private address (RFC 1918)",
        ),
        (
            "100.64.0.1:8742".to_string(),
            "100.64.0.1 is a shared address (100.64.0.0/10)",
        ),
        (
            "[fd00::1]:8742".to_string(),
            "fd00::1 is a unique-local address (fc00::/7)",
        ),
    ];
    for (endpoint, _) in &advertised {
        let peer = NodeIdentity::ephemeral().unwrap();
        let envelope = advertise(&peer, 1, std::slice::from_ref(endpoint), &[], &[], "test");
        let verified = parse(&encode(&envelope).unwrap()).expect("a signed envelope verifies");
        assert!(registry.observe(
            &verified.adv,
            verified.adv.node_id().unwrap(),
            TrustState::Trusted("allowlist".into()),
            MeshSource::Synthetic,
            "test",
            serde_json::to_value(&verified).unwrap(),
        ));
        allow.push(peer.public.public_key.clone());
    }
    let records = registry.list();
    assert_eq!(records.len(), advertised.len());

    let hub = cooperation(
        NodeIdentity::from_seed_hex(FAKE_HUB_SEED, "FAKE_HUB_SEED").unwrap(),
        allow.clone(),
    );
    for (endpoint, rule) in &advertised {
        let record = records
            .iter()
            .find(|r| r.endpoints.contains(endpoint))
            .expect("the trusted record advertises the endpoint");
        assert!(record.trust.is_trusted(), "{:?}", record.trust);
        let started = Instant::now();
        let error = hub
            .dial(&record.endpoints)
            .expect_err("a hosted hub does not dial a private address")
            .to_string();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "refused at once, not timed out: {:?}",
            started.elapsed()
        );
        assert!(
            error.contains(&format!("http://{endpoint}")),
            "names the endpoint: {error}"
        );
        assert!(error.contains(rule), "names the rule: {error}");
        assert!(
            error.contains("a hosted hub dials public addresses only"),
            "{error}"
        );
    }
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "the listener saw no connection"
    );

    // the metadata address, judged without dialing it: a regression must not post there
    let metadata = "169.254.169.254".parse().unwrap();
    assert_eq!(
        hub_reach().refuses(metadata),
        Some("the cloud metadata address")
    );

    // control: the hub's reach admits a public address, judged without dialing it
    let public = "203.0.113.5".parse().unwrap();
    assert_eq!(hub_reach().refuses(public), None);

    // control: a node that is not a hosted hub does reach the listener
    listener.set_nonblocking(false).unwrap();
    let seen = std::thread::spawn(move || listener.accept().is_ok());
    let node = cooperation(NodeIdentity::ephemeral().unwrap(), allow);
    let _ = node.dial(&[local]);
    assert!(seen.join().unwrap(), "a node's dial reached the listener");
}

/// The reach of a hosted hub's key.
fn hub_reach() -> Reach {
    let reach = NodeIdentity::from_seed_hex(FAKE_HUB_SEED, "FAKE_HUB_SEED")
        .unwrap()
        .reach();
    assert_eq!(reach, Reach::PublicOnly);
    reach
}
