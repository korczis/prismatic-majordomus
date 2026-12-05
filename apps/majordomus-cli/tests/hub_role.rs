//! A hosted hub runs the hub's work only (I4931): its HTTP routes, the registry,
//! `mesh.register` and the links its trusted callers open. Multicast, broadcast, the tailnet
//! probe and rendezvous at a private or overlay address reach nothing from a hosting
//! provider's network, so a hub starts none of them, and `mesh.status` names its role and
//! every provider it skipped with the reason.
//!
//! Nothing here dials a host: the hosted shape starts no provider at all, and the node's
//! plan is built and never started.

use std::sync::Arc;

use majordomus_cli::mesh::config::MeshConfig;
use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::manager::{MeshRole, MeshRuntime, ProviderPlan, RoleChoice};
use majordomus_cli::metadata::yaml::parse_mapping;

/// This repository's own mesh declaration: the one the hosted hub reads in production.
fn the_declaration() -> MeshConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.ai/repo/mesh/majordomus.yaml");
    let text = std::fs::read_to_string(&path).unwrap();
    let metadata = serde_json::Value::Object(parse_mapping(&text).unwrap());
    MeshConfig::from_metadata(&metadata, "majordomus.yaml").unwrap()
}

/// The URL the hosted hub advertises: the declaration's one `https://` rendezvous.
fn the_hubs_url(config: &MeshConfig) -> String {
    config
        .rendezvous
        .endpoints
        .iter()
        .find(|e| e.starts_with("https://"))
        .expect("the declaration lists the hosted hub")
        .clone()
}

/// The hosted shape, started: the hub role over this repository's declaration, with its key
/// listed, starts exactly no provider — no multicast listener, no broadcast, no tailnet
/// probe, no rendezvous thread — and its status names the role and every skipped piece of
/// work with a reason. The node's plan for the same declaration starts every provider it
/// asks for, so the difference is the role's and nothing else.
#[test]
fn hub_role_providers() {
    let mut config = the_declaration();
    // an obviously fake deployment secret: what makes a node a hosted hub
    let identity = Arc::new(NodeIdentity::from_seed_hex(&"4a".repeat(32), "TEST_SEED").unwrap());
    config.trust.allow = vec![identity.public.public_key.clone()];
    let own = the_hubs_url(&config);

    let role = RoleChoice::of_server(Some("gigalixir"), Some("TEST_SEED"));
    assert_eq!(role.role, MeshRole::Hub);
    let mesh = MeshRuntime::new();
    mesh.activate_in_role(
        &config,
        Arc::clone(&identity),
        "00000000000000b1",
        vec![own.clone()],
        vec!["root".into()],
        "test",
        &role,
    )
    .unwrap();
    let status = mesh.status();
    assert!(status.active, "{:?}", status.reason);
    assert!(
        status.providers.is_empty(),
        "a hosted hub starts no provider: {:?}",
        status.providers
    );
    let named = status.role.clone().expect("an active mesh names its role");
    assert_eq!(named.role, MeshRole::Hub);
    assert!(named.because.unwrap().contains("gigalixir"));

    // every rendezvous the declaration lists is skipped: the LAN and tailnet hubs, and the
    // hub's own address
    let skipped_rendezvous: Vec<&str> = status
        .skipped
        .iter()
        .filter(|s| s.id == "rendezvous")
        .filter_map(|s| s.endpoint.as_deref())
        .collect();
    assert_eq!(skipped_rendezvous, config.rendezvous.endpoints);
    for skip in &status.skipped {
        let endpoint = skip.endpoint.as_deref().unwrap_or_default();
        let expected = if endpoint.starts_with("http://192.168.") {
            "a private address (RFC 1918)"
        } else if endpoint.starts_with("http://100.") {
            "a tailnet or carrier-grade NAT address (100.64.0.0/10)"
        } else if endpoint == own {
            "this hub's own advertised endpoint"
        } else {
            "a hosted hub"
        };
        assert!(skip.reason.contains(expected), "{skip:?}");
    }
    let others: Vec<&str> = status
        .skipped
        .iter()
        .filter(|s| s.id != "rendezvous")
        .map(|s| s.id.as_str())
        .collect();
    let mut expected = Vec::new();
    if config.multicast.enabled {
        expected.push("udp_multicast");
    }
    if config.tailscale.enabled {
        expected.push("tailscale");
    }
    expected.extend(["board_projection", "build_cache_offer"]);
    assert_eq!(others, expected);

    // the status as every surface serves it carries the role and the skipped list
    let served = serde_json::to_value(&status).unwrap();
    assert_eq!(served["role"]["role"], "hub");
    assert_eq!(
        served["skipped"].as_array().unwrap().len(),
        status.skipped.len()
    );
    mesh.stop();

    // the node's plan for the same declaration: every provider it asks for, nothing skipped
    let node = ProviderPlan::of(&config, MeshRole::Node, &[]);
    let ids: Vec<&str> = node.providers.iter().map(|p| p.id()).collect();
    let mut asked = Vec::new();
    if config.multicast.enabled {
        asked.push("udp_multicast");
    }
    asked.push("rendezvous");
    if config.tailscale.enabled {
        asked.push("tailscale");
    }
    assert_eq!(ids, asked);
    assert!(node.skipped.is_empty());
}

/// A hub registers at a public rendezvous it does not advertise itself, and skips every
/// address no provider's network reaches: loopback, RFC 1918, link-local, 100.64.0.0/10,
/// unique-local and link-local IPv6, an IPv4-mapped private address, and names only a LAN or
/// a tailnet resolves. Broadcast, asked for, is skipped too. No provider is started.
#[test]
fn a_hub_skips_every_address_no_provider_reaches() {
    let config: MeshConfig = serde_json::from_value(serde_json::json!({
        "schema": "mesh/v1", "kind": "mesh-declaration", "id": "m", "enabled": true,
        "multicast": { "enabled": false },
        "broadcast": { "mode": "auto" },
        "tailscale": { "enabled": false },
        "rendezvous": { "endpoints": [
            "http://127.0.0.1:8791",
            "http://0.0.0.0:8791",
            "http://10.0.0.1:8791",
            "http://172.16.0.1:8791",
            "http://169.254.169.254",
            "http://100.127.0.1:8791",
            "http://[::1]:8791",
            "http://[::]:8791",
            "http://[fd7a:115c:a1e0::1]:8791",
            "http://[fe80::1]:8791",
            "http://[::ffff:192.168.0.1]:8791",
            "http://localhost:8791",
            "http://mac.local:8791",
            "https://mac.tail0000.ts.net",
            "HTTPS://Hub.Example/",
            "https://other-hub.example",
            "https://[2001:db8::1]",
            "203.0.113.9:8791",
        ] },
    }))
    .unwrap();
    let plan = ProviderPlan::of(&config, MeshRole::Hub, &["https://hub.example".into()]);
    let kept: Vec<&str> = plan.providers.iter().map(|p| p.id()).collect();
    assert_eq!(kept, ["rendezvous"], "the public rendezvous still runs");
    let reasons: Vec<(String, String)> = plan
        .skipped
        .iter()
        .map(|s| {
            (
                s.endpoint.clone().unwrap_or_else(|| s.id.clone()),
                s.reason.clone(),
            )
        })
        .collect();
    let said = |endpoint: &str| {
        reasons
            .iter()
            .find(|(e, _)| e == endpoint)
            .map(|(_, r)| r.as_str())
            .unwrap_or_else(|| panic!("{endpoint} was not skipped: {reasons:?}"))
    };
    for (endpoint, class) in [
        ("http://127.0.0.1:8791", "a loopback address"),
        ("http://0.0.0.0:8791", "the unspecified address"),
        ("http://10.0.0.1:8791", "a private address (RFC 1918)"),
        ("http://172.16.0.1:8791", "a private address (RFC 1918)"),
        (
            "http://169.254.169.254",
            "a link-local address (169.254.0.0/16)",
        ),
        ("http://100.127.0.1:8791", "100.64.0.0/10"),
        ("http://[::1]:8791", "a loopback address"),
        ("http://[::]:8791", "the unspecified address"),
        (
            "http://[fd7a:115c:a1e0::1]:8791",
            "a unique-local address (fc00::/7)",
        ),
        ("http://[fe80::1]:8791", "a link-local address (fe80::/10)"),
        (
            "http://[::ffff:192.168.0.1]:8791",
            "a private address (RFC 1918)",
        ),
        ("http://localhost:8791", "a loopback name"),
        ("http://mac.local:8791", "mDNS .local"),
        ("https://mac.tail0000.ts.net", ".ts.net"),
        ("HTTPS://Hub.Example/", "this hub's own advertised endpoint"),
    ] {
        assert!(
            said(endpoint).contains(class),
            "{endpoint}: {}",
            said(endpoint)
        );
    }
    assert!(said("udp_broadcast").contains("broadcasts nothing"));
    for public in [
        "https://other-hub.example",
        "https://[2001:db8::1]",
        "203.0.113.9:8791",
    ] {
        assert!(
            reasons.iter().all(|(e, _)| e != public),
            "{public} is public and stays"
        );
    }

    // a node keeps every endpoint and the broadcast it asked for
    let node = ProviderPlan::of(&config, MeshRole::Node, &[]);
    let ids: Vec<&str> = node.providers.iter().map(|p| p.id()).collect();
    assert_eq!(ids, ["udp_broadcast", "rendezvous"]);
}

/// A server no provider hosts and whose key is its own file is a node; the status of a
/// node's active mesh names that role with no reason and skips nothing.
#[test]
fn a_node_is_what_a_server_is_by_default() {
    assert_eq!(RoleChoice::of_server(None, None).role, MeshRole::Node);
    let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    let config: MeshConfig = serde_json::from_value(serde_json::json!({
        "schema": "mesh/v1", "kind": "mesh-declaration", "id": "m", "enabled": true,
        "multicast": { "enabled": false }, "tailscale": { "enabled": false },
        "trust": { "allow": [identity.public.public_key.clone()] },
    }))
    .unwrap();
    let mesh = MeshRuntime::new();
    mesh.activate_as(
        &config,
        identity,
        "00000000000000b2",
        vec![],
        vec![],
        "test",
    )
    .unwrap();
    let status = mesh.status();
    assert_eq!(status.role, Some(RoleChoice::default()));
    assert!(status.skipped.is_empty());
    let served = serde_json::to_value(&status).unwrap();
    assert_eq!(served["role"], serde_json::json!({ "role": "node" }));
    assert!(served.get("skipped").is_none());
    mesh.stop();
    assert_eq!(
        mesh.status().role,
        None,
        "a stopped mesh has no role to name"
    );
}
