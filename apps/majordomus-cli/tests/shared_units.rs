//! The shared server's parts, in process and without a child: the peer board, the lease,
//! the `/mcp` endpoint and its sessions, the bridge's HTTP client against a real loopback
//! socket, the protocol's session resumption, and the stdio loop's edge cases.

mod common;

use std::io::Write;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use common::Fixture;
use majordomus_cli::http::mcp::{McpEndpoint, SESSION_HEADER};
use majordomus_cli::http::server;
use majordomus_cli::http::{Request, Router};
use majordomus_cli::lease::{self, Role};
use majordomus_cli::mcp::bridge::{self, Bridge, BridgeError};
use majordomus_cli::mcp::{stdio, Server, Surface};
use majordomus_cli::peers::{ClientInfo, PeerBoard, Transport};
use majordomus_cli::Repository;
use serde_json::{json, Value};

fn init() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "unit", "version": "0", "title": "Unit" } } })
}

/// A shared server's router and endpoint over a fixture, bound on a free loopback port.
fn bound(f: &Fixture) -> (server::Running, Arc<McpEndpoint>) {
    let app = common::load_app(f);
    let b = server::bind("127.0.0.1", 0).unwrap();
    let endpoint = Arc::new(McpEndpoint::new(app.context.clone(), "test", b.url()));
    let router = Router::new(app.context.clone(), "test").with_mcp(endpoint.clone());
    (b.start(router), endpoint)
}

#[test]
fn the_peer_board_identifies_touches_announces_and_summarises() {
    let board = PeerBoard::new();
    assert!(board.is_empty());
    let a = board.attach(Transport::Stdio);
    let b = board.attach(Transport::Http);
    assert_eq!(board.get(&a).unwrap().client, ClientInfo::unknown());
    board.identify(&a, ClientInfo::from_initialize(&init()["params"]));
    let peer = board.get(&a).unwrap();
    assert_eq!(peer.client.name, "unit");
    assert_eq!(peer.client.title.as_deref(), Some("Unit"));
    assert!(peer.connected_at.ends_with('Z'));
    board.touch(&b);
    assert_eq!(board.get(&b).unwrap().last_seen_seconds_ago, 0);
    let announced = board
        .announce(&b, "writing docs", vec!["docs".into()])
        .unwrap();
    assert_eq!(
        announced.peer.announcement.as_ref().unwrap().intent,
        "writing docs"
    );
    assert!(
        announced.overlaps.is_empty(),
        "nobody else claimed docs: {:?}",
        announced.overlaps
    );
    let summary = board.summary();
    assert!(summary.contains("p1 unit (Stdio)"), "{summary}");
    assert!(
        summary.contains("p2 (not initialized) (Http: writing docs)"),
        "{summary}"
    );
    let ghost = board.attach(Transport::Http);
    board.detach(&ghost);
    board.identify(&ghost, ClientInfo::unknown()); // a detached id: a no-op
    assert!(board.announce(&ghost, "x", vec![]).is_none());
    assert_eq!(board.len(), 2);
    board.detach(&a);
    board.detach(&b);
    // a peer that said nothing leaves the board with its connection; one that announced
    // stays readable and is no longer counted, so the next worker can still avoid its claim
    assert_eq!(board.len(), 0);
    let kept = board.list();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!kept[0].attached);
    assert!(board.summary().contains("p2"), "{}", board.summary());
    assert_eq!(
        ClientInfo::from_initialize(&json!({ "clientInfo": { "name": "  " } })),
        ClientInfo::unknown()
    );
}

#[test]
fn the_lease_is_held_probed_published_and_released() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).unwrap();
    let path = lease::lease_path(&repo);
    assert!(path.ends_with(".ai/local/state/mcp/server.json"));
    let Role::Server(held) = lease::elect(&repo).unwrap() else {
        panic!("nobody holds the lease yet")
    };
    assert_eq!(held.root(), f.root());
    assert!(path.exists());
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["schema"], "majordomus-mcp-lease/v1");
    assert!(doc["url"].is_null(), "no URL before the server is bound");

    let (running, _endpoint) = bound(&f);
    let url = running.url();
    assert!(
        !lease::probe(&url, std::path::Path::new("/somewhere/else")),
        "another root is not this server"
    );
    assert!(lease::probe(&url, &f.root()));
    held.publish(&url).unwrap();
    match lease::elect(&repo).unwrap() {
        Role::Peer { url: seen } => assert_eq!(seen, url),
        Role::Server(_) => panic!("a published, answering lease makes the next process a peer"),
    }
    // a file that is no longer this process's is left alone on release
    let mine = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, mine.replace("\"token\":\"", "\"token\":\"other-")).unwrap();
    held.release();
    assert!(
        path.exists(),
        "a lease another process wrote is not removed"
    );
    std::fs::remove_file(&path).unwrap();
    running.stop();

    // an abandoned lease: no URL, and older than the bind grace
    std::fs::write(
        &path,
        json!({ "schema": "majordomus-mcp-lease/v1", "token": "x", "root": f.root(), "url": null })
            .to_string(),
    )
    .unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
    let role = lease::elect(&repo).unwrap();
    assert!(
        matches!(role, Role::Server(_)),
        "an abandoned lease is taken over"
    );
    drop(role);
    assert!(!path.exists(), "dropping the lease removes the file");
}

/// The regression this exists for: a server held the lease for four and a half hours while
/// its own binary was rebuilt under it, and every client that attached got answers from the
/// code it had loaded before the rebuild. The lease recorded a pid, and the pid was alive,
/// so nothing objected. Answering is not the same as being current.
#[test]
fn a_server_whose_binary_was_replaced_loses_the_lease() {
    let f = Fixture::new();
    let repo = Repository::discover(&f.root()).unwrap();
    let path = lease::lease_path(&repo);
    let Role::Server(held) = lease::elect(&repo).unwrap() else {
        panic!("nobody holds the lease yet")
    };
    let (running, _endpoint) = bound(&f);
    let url = running.url();
    held.publish(&url).unwrap();

    let published: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        published["executable"]["path"],
        json!(std::env::current_exe().unwrap()),
        "the lease records the executable it was started from"
    );

    // the control: an answering server whose binary is untouched is attached to
    match lease::elect(&repo).unwrap() {
        Role::Peer { url: seen } => assert_eq!(seen, url),
        Role::Server(_) => panic!("an intact, answering lease makes the next process a peer"),
    }

    // the same server, still answering, but the file it was started from is now a
    // different file: the lease is taken over rather than joined
    let mut replaced = published.clone();
    replaced["executable"]["mtime"] = json!(published["executable"]["mtime"].as_u64().unwrap() + 1);
    std::fs::write(&path, replaced.to_string()).unwrap();
    let role = lease::elect(&repo).unwrap();
    assert!(
        matches!(role, Role::Server(_)),
        "a server running code that is no longer on disk loses the lease, even though it answers"
    );
    drop(role);

    // a lease naming some other executable — a release install beside a debug build —
    // makes no claim: two legitimate binaries must not fight over the lease
    let mut elsewhere = published.clone();
    elsewhere["executable"]["path"] = json!("/nowhere/majordomus");
    std::fs::write(&path, elsewhere.to_string()).unwrap();
    match lease::elect(&repo).unwrap() {
        Role::Peer { url: seen } => assert_eq!(seen, url),
        Role::Server(_) => panic!("a lease naming another executable is left alone"),
    }

    // and a lease that records no executable at all — one written by a server older than
    // this field — is judged exactly as it was before
    let mut silent = published.clone();
    silent["executable"] = Value::Null;
    std::fs::write(&path, silent.to_string()).unwrap();
    match lease::elect(&repo).unwrap() {
        Role::Peer { url: seen } => assert_eq!(seen, url),
        Role::Server(_) => panic!("a lease predating the executable field is still joinable"),
    }

    std::fs::remove_file(&path).unwrap();
    running.stop();
}

#[test]
fn the_endpoint_opens_reaps_and_closes_sessions() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let endpoint = McpEndpoint::new(app.context.clone(), "test", "http://127.0.0.1:1".into());
    assert_eq!(endpoint.url(), "http://127.0.0.1:1");
    let post = |body: &str, session: Option<&str>| {
        let mut req = Request::parse_target("POST", "/mcp", body.as_bytes().to_vec());
        if let Some(s) = session {
            req = req.with_headers(vec![(SESSION_HEADER.to_string(), s.to_string())]);
        }
        endpoint.handle(&req)
    };
    let opened = post(&init().to_string(), None);
    assert_eq!(opened.status, 200);
    let session = opened
        .headers
        .iter()
        .find(|(k, _)| k == SESSION_HEADER)
        .map(|(_, v)| v.clone())
        .unwrap();
    assert_eq!(app.context.peers.len(), 1);
    assert_eq!(app.context.peers.list()[0].client.name, "unit");
    let batch = post(
        &json!([{ "jsonrpc": "2.0", "method": "notifications/initialized" }, { "jsonrpc": "2.0", "id": 2, "method": "ping" }]).to_string(),
        Some(&session),
    );
    assert_eq!(batch.status, 200);
    let v: Value = serde_json::from_str(&batch.body.text()).unwrap();
    assert_eq!(
        v.as_array().unwrap().len(),
        1,
        "a batch answers with a batch of its requests"
    );
    let missing = endpoint.handle(&Request::parse_target("DELETE", "/mcp", vec![]));
    assert_eq!(missing.status, 400);
    let unknown = endpoint.handle(
        &Request::parse_target("DELETE", "/mcp", vec![])
            .with_headers(vec![(SESSION_HEADER.into(), "nope".into())]),
    );
    assert_eq!(unknown.status, 404);
    let put = endpoint.handle(&Request::parse_target("PUT", "/mcp", vec![]));
    assert_eq!(put.status, 405);
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(
        endpoint
            .reap_idle(Duration::from_secs(60), Duration::from_secs(60))
            .len(),
        0
    );
    // An episode this connection is carrying, so that the reaper's OTHER clock is exercised
    // here rather than left to a constant nobody can move. Fifteen minutes is the real
    // grace and no test may wait it out, which is exactly why `reap_idle` takes both bounds
    // (ADR 0103): a reaper wired to a constant is a reaper nothing proves.
    let peer = app.context.peers.list()[0].id.clone();
    app.context
        .episodes
        .attach(&peer, "unit-episode", "generic");
    assert_eq!(app.context.episodes.list().len(), 1);

    let gone = endpoint.reap_idle(Duration::ZERO, Duration::ZERO);
    assert_eq!(gone.len(), 1, "an idle session expires");
    assert_eq!(endpoint.active(), 0);
    assert!(app.context.peers.is_empty(), "its peer is gone with it");
    assert!(
        app.context.episodes.list().is_empty(),
        "and the episode it was carrying is closed, not left open for ever"
    );
    let after = post(
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }).to_string(),
        Some(&session),
    );
    assert_eq!(after.status, 404);
    let again = post(&init().to_string(), None);
    assert_eq!(again.status, 200);
    // the new connection carries an episode when the server stops: stopping is the last
    // moment anything can close it, so it is closed then rather than left open for ever
    let peer = app.context.peers.list()[0].id.clone();
    app.context
        .episodes
        .attach(&peer, "unit-episode-at-stop", "generic");
    assert_eq!(app.context.episodes.list().len(), 1);
    endpoint.close_all();
    assert_eq!(endpoint.active(), 0);
    assert!(
        app.context.episodes.list().is_empty(),
        "a stopping server closes every episode it still holds"
    );
    assert!(format!("{endpoint:?}").contains("McpEndpoint"));
}

#[test]
fn the_bridge_client_speaks_to_a_real_socket_and_names_every_failure() {
    let f = Fixture::new();
    let (running, endpoint) = bound(&f);
    let url = running.url();
    assert_eq!(running.address(), url.strip_prefix("http://").unwrap());

    let mut b = Bridge::new(url.clone());
    assert_eq!(b.url(), url);
    assert!(b.client().is_none());
    assert!(
        b.reinitialize().is_ok(),
        "nothing to re-send yet is not an error"
    );
    // a request before initialize: the server wants a session, the bridge reports the refusal
    let err = b
        .handle(&json!({ "jsonrpc": "2.0", "id": 9, "method": "ping" }))
        .unwrap_err();
    assert!(
        matches!(err, BridgeError::Rejected { status: 400, .. }),
        "{err}"
    );
    assert!(err.to_string().contains("rejected"));
    // a server that answered is there: nothing about this refusal calls for an election
    assert!(!err.calls_for_an_election(), "{err}");

    let answer = b.handle(&init()).unwrap().unwrap();
    assert_eq!(answer["result"]["serverInfo"]["name"], "majordomus");
    assert_eq!(b.client().unwrap().name, "unit");
    assert!(b
        .handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .unwrap()
        .is_none());
    b.heartbeat().unwrap();
    assert_eq!(endpoint.active(), 1);

    // the server forgot the session: the bridge re-initialises and answers anyway
    endpoint.close_all();
    let answer = b
        .handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }))
        .unwrap()
        .unwrap();
    assert_eq!(answer["result"], json!({}));
    assert_eq!(endpoint.active(), 1, "a new session was opened silently");

    // the raw client
    let reply = bridge::request(&url, "GET", "/", &[], None, Duration::from_secs(5)).unwrap();
    assert_eq!(reply.status, 200);
    assert!(reply
        .header("content-type")
        .unwrap()
        .starts_with("application/json"));
    assert!(reply.header("X-None").is_none());
    let v: Value = serde_json::from_str(&reply.body).unwrap();
    assert!(
        v["surfaces"]
            .as_array()
            .expect("the index lists the surfaces")
            .iter()
            .any(|s| s["id"] == "mcp" && s["path"] == "/mcp"),
        "{v}"
    );
    assert!(bridge::request(
        "http://nohost.invalid:1",
        "GET",
        "/",
        &[],
        None,
        Duration::from_secs(1)
    )
    .is_err());

    b.close();
    assert_eq!(endpoint.active(), 0, "close ends the session on the server");
    b.close(); // idempotent
    running.stop();

    // the server is gone: unreachable, and a heartbeat without a session is a no-op
    let mut dead = Bridge::new(url.clone());
    dead.heartbeat().unwrap();
    let err = dead.handle(&init()).unwrap_err();
    assert!(matches!(err, BridgeError::Unreachable { .. }), "{err}");
    assert!(err.to_string().contains("unreachable"), "{err}");
    let mut moved = Bridge::new("http://127.0.0.1:1".into());
    moved.move_to(url);
    assert!(moved.handle(&init()).is_err());
}

/// Dropping the server only asks its accept thread to end, so a caller that connected right
/// after `stop` was once accepted and then reset: the bridge said "did not answer" where
/// nothing had been sent (validate on 9e50ce2af3, `rust (3)`).
#[test]
fn a_stopped_server_refuses_the_very_next_connection() {
    let f = Fixture::new();
    for round in 0..20 {
        let (running, _endpoint) = bound(&f);
        let address: std::net::SocketAddr = running.address().parse().unwrap();
        running.stop();
        let next = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(1));
        assert!(
            next.is_err(),
            "round {round}: {address} accepted after stop"
        );
    }
}

#[test]
fn a_router_without_an_endpoint_has_no_mcp_route() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let router = Router::new(app.context.clone(), "test");
    let r = router.handle(&Request::parse_target("POST", "/mcp", b"{}".to_vec()));
    assert_eq!(r.status, 404);
    assert!(r.body.text().contains("no surface owns /mcp"), "{}", r.body);
    let index = router.handle(&Request::parse_target("GET", "/", vec![]));
    let v: Value = serde_json::from_str(&index.body.text()).unwrap();
    let ids: Vec<&str> = v["surfaces"]
        .as_array()
        .expect("the index lists the surfaces")
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    assert!(!ids.contains(&"mcp"), "{v}");
    assert!(ids.contains(&"api") && ids.contains(&"swagger"), "{v}");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let err = match server::bind("127.0.0.1", port) {
        Err(e) => e,
        Ok(_) => panic!("a taken port cannot be bound"),
    };
    assert!(
        err.to_string()
            .contains(&format!("cannot bind 127.0.0.1:{port}")),
        "{err}"
    );
    assert_eq!(err.exit_code(), 13);
    let fallback = server::bind_or_fallback("127.0.0.1", port).unwrap();
    assert_ne!(fallback.address(), format!("127.0.0.1:{port}"));
    assert!(fallback.url().starts_with("http://127.0.0.1:"));
}

/// A port another server answers on is taken whichever interface either of them names: macOS
/// lets a loopback socket and a wildcard one share a port, and the loopback one then answers
/// for both (I5386). The refusal names who answers, on every system.
#[test]
fn a_port_answered_on_another_interface_is_taken() {
    for (theirs, ours) in [
        ("0.0.0.0", "127.0.0.1"),
        ("127.0.0.1", "0.0.0.0"),
        ("127.0.0.1", "127.0.0.1"),
    ] {
        let other = TcpListener::bind((theirs, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        for refused in [
            server::bind(ours, port),
            server::bind_declared(ours, port, "a deployment"),
        ] {
            let why = match refused {
                Err(e) => e.to_string(),
                Ok(b) => panic!("{} was bound beside {theirs}:{port}", b.address()),
            };
            assert!(
                why.contains(&format!(
                    "cannot bind {ours}:{port}: another server answers at 127.0.0.1:{port}"
                )),
                "{why}"
            );
        }
        let moved = server::bind_or_fallback(ours, port).unwrap();
        assert!(!moved.address().ends_with(&format!(":{port}")));
    }
}

/// A port nobody answers on is bound as it was asked for. The number comes from UDP, so no TCP
/// socket of this process ever held it: a listener dropped here can stay open in a process
/// another test forked. That a restarted server keeps its address is `serve_lifecycle`'s.
#[test]
fn a_port_nobody_answers_is_the_askers() {
    for ours in ["127.0.0.1", "0.0.0.0"] {
        let bound = (0..50).find_map(|_| {
            let number = std::net::UdpSocket::bind((ours, 0)).unwrap();
            let port = number.local_addr().unwrap().port();
            let bound = server::bind(ours, port).ok()?;
            assert_eq!(bound.address(), format!("{ours}:{port}"));
            Some(bound)
        });
        assert!(bound.is_some(), "50 free ports of {ours} were refused");
    }
}

/// The address a deployment declares is bound and published as any other is.
#[test]
fn a_declared_address_is_bound_and_names_its_port() {
    let bound = server::bind_declared("127.0.0.1", 0, "a deployment").unwrap();
    let at: std::net::SocketAddr = bound.address().parse().unwrap();
    assert!(at.ip().is_loopback() && at.port() != 0, "{at}");
    std::net::TcpStream::connect(at).expect("the declared address answers");
}

/// Two repositories' servers on one machine, one on every interface and one on loopback, asked
/// for the same port: each published address answers for its own repository. On macOS both
/// took the port and the first one's address answered with the second one's repository, which
/// is how a client reached a server it was never given (I5386).
#[test]
fn two_servers_asked_for_one_port_each_answer_at_their_own_address() {
    let answers_for = |address: &str| -> String {
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        write!(
            stream,
            "GET /api/v1/server HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut answer = String::new();
        std::io::Read::read_to_string(&mut stream, &mut answer).unwrap();
        answer
    };
    let (first, second) = (Fixture::new(), Fixture::new());
    let serve = |f: &Fixture, b: server::Bound| {
        b.start(Router::new(common::load_app(f).context.clone(), "test"))
    };
    let one = serve(&first, server::bind("0.0.0.0", 0).unwrap());
    let port = one.address().rsplit(':').next().unwrap().to_string();
    let two = serve(
        &second,
        server::bind_or_fallback("127.0.0.1", port.parse().unwrap()).unwrap(),
    );
    let (at_one, at_two) = (
        answers_for(&format!("127.0.0.1:{port}")),
        answers_for(two.address()),
    );
    let name = |f: &Fixture| f.root().display().to_string();
    assert!(
        at_one.contains(&name(&first)) && !at_one.contains(&name(&second)),
        "the first server's address answers: {at_one}"
    );
    assert!(at_two.contains(&name(&second)), "{at_two}");
    two.stop();
    one.stop();
}

/// The same question of an IPv6 wildcard, where the machine has IPv6; a name that does not
/// resolve is refused by the bind, in its words.
#[test]
fn a_port_answered_over_ipv6_is_taken_and_an_unknown_host_is_refused() {
    if let Ok(other) = TcpListener::bind("[::1]:0") {
        let port = other.local_addr().unwrap().port();
        let why = server::bind("::", port).err().unwrap().to_string();
        assert!(
            why.contains(&format!("another server answers at [::1]:{port}")),
            "{why}"
        );
    }
    let why = server::bind("no-such-host.invalid", 9).err().unwrap();
    assert!(
        why.to_string()
            .contains("cannot bind no-such-host.invalid:9: ")
            && !why.to_string().contains("another server"),
        "{why}"
    );
}

#[test]
fn a_session_can_be_resumed_by_another_server() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let surface = Surface::new(app.context.clone());
    let peer = app.context.peers.attach(Transport::Stdio);
    let mut first = Server::new(surface.for_peer(peer.clone()), "test")
        .with_endpoint(Some("http://127.0.0.1:1".into()));
    assert!(!first.is_initialized());
    let answer = first.handle(init()).unwrap().into_value();
    let text = answer["result"]["instructions"].as_str().unwrap();
    assert!(
        text.contains("http://127.0.0.1:1/swagger") && text.contains("You are peer p1"),
        "{text}"
    );
    first.handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    assert!(first.is_initialized());
    let client = first.client().unwrap().clone();
    assert_eq!(client.name, "unit");

    let mut second = Server::new(surface.for_peer(peer.clone()), "test");
    second.resume(client);
    assert!(second.is_initialized());
    assert_eq!(second.client().unwrap().name, "unit");
    assert_eq!(app.context.peers.get(&peer).unwrap().client.name, "unit");
    assert!(
        !second.instructions().contains("http://"),
        "no endpoint, no URL"
    );
    assert_eq!(surface.peer(), None);
    assert!(format!("{:?}", surface).contains("Surface"));
}

/// What a client is told about writing is the registry's declared effects, on every surface.
///
/// The instructions every MCP client reads first once ended "Nothing here writes to the
/// repository", and the summary shared by OpenAPI, the HTTP index and the Cockpit called
/// the server "read-only", while `plan.transition` and `recover.orphans` wrote tracked files
/// over MCP and `POST`. The sentence is now measured, and this holds it to the registry in
/// both directions: every writing tool is named, and nothing else is.
#[test]
fn every_surface_names_what_writes_the_repository_and_nothing_else() {
    use majordomus_cli::capability::Effect;

    let f = Fixture::new();
    let app = common::load_app(&f);
    let registry = app.registry();
    let writers: Vec<&str> = registry
        .iter()
        .filter(|c| c.execution.effect == Effect::RepositoryMutation)
        .filter_map(|c| c.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()))
        .collect();
    assert!(
        !writers.is_empty(),
        "the fixture's registry declares no repository-writing tool, so this proves nothing"
    );

    let surface = Surface::new(app.context.clone());
    let mut server = Server::new(surface, "test");
    let answer = server.handle(init()).unwrap().into_value();
    let text = answer["result"]["instructions"].as_str().unwrap();
    assert!(!text.contains("read-only projection"), "{text}");
    assert!(!text.contains("Nothing here writes"), "{text}");
    assert!(
        text.contains(&majordomus_cli::about::writes(&writers)),
        "{text}"
    );
    for tool in registry
        .iter()
        .filter(|c| c.execution.effect != Effect::RepositoryMutation)
        .filter_map(|c| c.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()))
    {
        assert!(
            !text.contains(&format!(" {tool},")) && !text.contains(&format!(" {tool} write")),
            "{tool} does not write the repository and is named as if it did: {text}"
        );
    }

    let doc = majordomus_cli::http::openapi::document(registry, "test", None).expect("openapi");
    let description = doc["info"]["description"].as_str().unwrap_or_default();
    for false_claim in [
        "read-only projection",
        "never writes to the repository",
        "nobody can change it",
    ] {
        assert!(
            !description.contains(false_claim),
            "{false_claim}: {description}"
        );
    }
    for c in registry.iter() {
        let Some(http) = &c.exposure.http else {
            continue;
        };
        let op = &doc["paths"][&http.path][http.method.as_str().to_ascii_lowercase()];
        assert_eq!(
            op["x-majordomus-effect"],
            json!(c.execution.effect),
            "{} publishes an effect other than the one it declares",
            c.id
        );
    }
}

#[test]
fn the_stdio_loop_survives_bad_bytes_and_stops_on_a_broken_pipe() {
    let input: &[u8] = b"\xff\xfe not utf-8\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";
    let mut out = Vec::new();
    let n = stdio::serve(input, &mut out, |m| {
        Some(json!({ "jsonrpc": "2.0", "id": m["id"], "result": {} }))
    })
    .unwrap();
    assert_eq!(
        n, 1,
        "one message answered; the parse error is written but not counted"
    );
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.lines().next().unwrap().contains("not UTF-8"), "{text}");

    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let input: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n";
    let n = stdio::serve(input, Broken, |m| {
        Some(json!({ "jsonrpc": "2.0", "id": m["id"], "result": {} }))
    })
    .unwrap();
    assert_eq!(n, 0, "a gone reader ends the loop cleanly");
}
