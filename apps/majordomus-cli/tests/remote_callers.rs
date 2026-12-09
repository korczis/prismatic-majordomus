//! A caller on another host reads, and changes nothing it cannot authenticate (ADR 0126).
//!
//! On 2026-10-09 three servers on the owner's MacBook listened on every interface: the
//! mesh hub on 8791 and two servers of the primary checkout, bound there by
//! `MAJORDOMUS_HTTP_HOST=0.0.0.0`. The only guard on a state-changing request was the
//! `Origin` check, which stops a browser and nothing else. Any host on the LAN or the
//! tailnet could transition a plan record, run any capability through
//! `executions.start`, or post a mesh claim that this node then signed with its own trusted
//! key and replicated to every runtime of the repository.
//!
//! The rule these tests hold: a request from an address that is not loopback runs a
//! capability only when the capability reads, or when its input is a signed message the
//! handler verifies. It is decided once, from the capability's declared execution policy,
//! and every transport that knows the caller's address asks the same question.

mod common;

use std::net::{IpAddr, UdpSocket};
use std::sync::Arc;

use common::Fixture;
use majordomus_cli::capability::{CapabilityKind, Effect};
use majordomus_cli::http::mcp::McpEndpoint;
use majordomus_cli::http::{server, Request, Router};
use serde_json::{json, Value};

const LAN: &str = "192.168.100.30";
const TAILNET: &str = "100.92.246.32";

fn router(f: &Fixture) -> (majordomus_cli::app::App, Router, Arc<McpEndpoint>) {
    let app = common::load_app(f);
    let endpoint = Arc::new(McpEndpoint::new(
        app.context.clone(),
        "test",
        "http://127.0.0.1:0".into(),
    ));
    let router = Router::new(app.context.clone(), "test").with_mcp(Arc::clone(&endpoint));
    (app, router, endpoint)
}

fn from(address: &str, req: Request) -> Request {
    req.with_remote(Some(address.parse::<IpAddr>().unwrap()))
}

fn body(response: &majordomus_cli::http::router::Response) -> Value {
    serde_json::from_str(&response.body.text()).unwrap_or(Value::Null)
}

#[test]
fn every_route_that_changes_something_is_refused_to_another_host() {
    let f = Fixture::new();
    let (app, router, _) = router(&f);
    let mut refused = 0;
    for c in app.registry().iter() {
        let Some(http) = &c.exposure.http else {
            continue;
        };
        if c.execution.admits_remote() {
            continue;
        }
        for address in [LAN, TAILNET, "::ffff:10.0.0.2"] {
            let req = from(address, Request::bind(http.method, &http.path, &json!({})));
            let response = router.handle(&req);
            assert_eq!(
                response.status,
                403,
                "{} {} from {address} must be refused before it runs: {}",
                c.id,
                http.path,
                response.body.text()
            );
            assert_eq!(
                body(&response)["error"]["code"],
                json!("forbidden"),
                "{}",
                c.id
            );
        }
        refused += 1;
    }
    // the four the incident named, so that a registry change which silently made them
    // remote-admissible fails here by name and not only by count
    for path in [
        "/api/v1/plan/transition",
        "/api/v1/executions/start",
        "/api/v1/mesh/claims",
        "/api/v1/mesh/handovers/consume",
    ] {
        let c = app
            .registry()
            .iter()
            .find(|c| c.exposure.http.as_ref().is_some_and(|h| h.path == path))
            .unwrap_or_else(|| panic!("{path} is a route"));
        assert!(
            !c.execution.admits_remote(),
            "{path} must not admit a remote caller"
        );
    }
    assert!(
        refused >= 20,
        "only {refused} routes were refused; the registry has more writers than that"
    );
}

#[test]
fn the_entry_that_can_start_a_writer_is_announced_as_one() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let start = app
        .registry()
        .iter()
        .find(|c| c.id.as_str() == "executions.start")
        .expect("executions.start is a capability");
    // a local client asks before a tool that writes; it must ask before this one too
    assert_eq!(start.execution.effect, Effect::RepositoryMutation);
    assert!(start.execution.hints().destructive);
}

#[test]
fn a_remote_caller_still_reads() {
    let f = Fixture::new();
    let (app, router, _) = router(&f);
    let c = app
        .registry()
        .iter()
        .find(|c| c.id.as_str() == "repository.info")
        .expect("repository.info is a capability");
    assert_eq!(c.execution.effect, Effect::Read);
    let http = c
        .exposure
        .http
        .as_ref()
        .expect("repository.info has a route");
    let response = router.handle(&from(
        LAN,
        Request::bind(http.method, &http.path, &json!({})),
    ));
    assert_eq!(response.status, 200, "{}", response.body.text());
}

#[test]
fn the_same_write_from_loopback_is_not_refused() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let announce = |address: &str| {
        router.handle(&from(
            address,
            Request::bind(
                majordomus_cli::capability::HttpMethod::Post,
                "/api/v1/peers/announce",
                &json!({ "intent": "x" }),
            ),
        ))
    };
    // no MCP session behind a plain HTTP call, so the handler refuses on its own terms;
    // what matters is that it was reached, and that the remote one was not
    let local = announce("127.0.0.1");
    assert_ne!(local.status, 403, "{}", local.body.text());
    let v6 = announce("::1");
    assert_ne!(v6.status, 403, "{}", v6.body.text());
    assert_eq!(announce(LAN).status, 403);
}

#[test]
fn a_signed_link_message_from_another_host_reaches_its_handler() {
    let f = Fixture::new();
    let (app, router, _) = router(&f);
    let signed: Vec<_> = app
        .registry()
        .iter()
        .filter(|c| c.execution.signed_input)
        .collect();
    let ids: Vec<&str> = signed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        ["mesh.link.hello", "mesh.link.sync", "mesh.register"],
        "a signed input is declared by exactly the handlers that verify one"
    );
    for c in signed {
        assert_eq!(c.kind, CapabilityKind::Command, "{}", c.id);
        assert_eq!(
            c.execution.effect,
            Effect::ProcessState,
            "{}: a signature never admits a write to the repository",
            c.id
        );
        let http = c
            .exposure
            .http
            .as_ref()
            .expect("a link handler has a route");
        let response = router.handle(&from(
            LAN,
            Request::bind(http.method, &http.path, &json!({ "body": {}, "sig": "" })),
        ));
        assert_ne!(
            response.status,
            403,
            "{} is admitted by its signature, not refused by the caller's address: {}",
            c.id,
            response.body.text()
        );
    }
}

fn mcp(
    endpoint: &McpEndpoint,
    address: &str,
    session: Option<&str>,
    message: Value,
) -> (u16, Value, Option<String>) {
    let mut req = Request::parse_target("POST", "/mcp", message.to_string().into_bytes());
    if let Some(id) = session {
        req = req.with_headers(vec![("Mcp-Session-Id".into(), id.into())]);
    }
    let response = endpoint.handle(&from(address, req));
    let id = response
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("mcp-session-id"))
        .map(|(_, v)| v.clone());
    (response.status, body(&response), id)
}

fn call(id: u64, tool: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })
}

#[test]
fn an_mcp_session_is_judged_by_where_each_message_comes_from() {
    let f = Fixture::new();
    let (_, _, endpoint) = router(&f);
    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": { "name": "unit", "version": "0" } }
    });
    // a remote client may open a session and read
    let (status, _, session) = mcp(&endpoint, LAN, None, init);
    assert_eq!(status, 200);
    let session = session.expect("a session id");
    let (_, read, _) = mcp(
        &endpoint,
        LAN,
        Some(&session),
        call(2, "majordomus_repository", json!({})),
    );
    assert_eq!(read["result"]["isError"], json!(false), "{read}");

    // and is refused a tool that changes something, with the word HTTP answers
    let (_, write, _) = mcp(
        &endpoint,
        LAN,
        Some(&session),
        call(3, "majordomus_announce", json!({ "intent": "x" })),
    );
    assert_eq!(write["result"]["isError"], json!(true), "{write}");
    assert_eq!(
        write["result"]["_meta"]["majordomus"]["error"]["code"],
        json!("forbidden"),
        "{write}"
    );

    // the session id is a name, not a proof: the same session from loopback is this machine
    let (_, local, _) = mcp(
        &endpoint,
        "127.0.0.1",
        Some(&session),
        call(4, "majordomus_announce", json!({ "intent": "x" })),
    );
    assert_eq!(local["result"]["isError"], json!(false), "{local}");

    // and a remote message after it is refused again: nothing is remembered from the last one
    let (_, again, _) = mcp(
        &endpoint,
        TAILNET,
        Some(&session),
        call(5, "majordomus_announce", json!({ "intent": "y" })),
    );
    assert_eq!(
        again["result"]["_meta"]["majordomus"]["error"]["code"],
        json!("forbidden"),
        "{again}"
    );
}

/// On a server bound beyond loopback — the public hub of ADR 0220 above all — whoever sends
/// `initialize` gets a session, a board row and an MCP server held for ninety seconds. A
/// caller on another host still reads (ADR 0126), but the sessions such callers hold are
/// bounded, the session a stranger opened is marked as one so that the journal this node
/// signs never carries it, and what it says about itself is clipped to a row (I4927).
#[test]
fn sessions_from_other_hosts_are_bounded_marked_and_clipped() {
    use majordomus_cli::http::mcp::MAX_REMOTE_SESSIONS;
    use majordomus_cli::peers::{CLIENT_NAME_MAX, CLIENT_TITLE_MAX};

    let f = Fixture::new();
    let (app, _, endpoint) = router(&f);
    let strangers = || {
        let board = &app.context.peers;
        board
            .list()
            .iter()
            .filter(|p| board.is_remote(&p.id))
            .count()
    };
    let init = |name: &str| {
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": { "name": name, "version": "0",
                                        "title": "t".repeat(10_000) } }
        })
    };

    let long = "n".repeat(10_000);
    let (status, opened, first) = mcp(&endpoint, LAN, None, init(&long));
    assert_eq!(status, 200);
    let told = opened["result"]["instructions"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(!told.is_empty(), "{opened}");
    assert!(
        !told.contains("Attached here") && !told.contains("on this checkout's board"),
        "a stranger is told nothing of who works here: {told}"
    );
    assert!(
        first.is_some(),
        "a remote caller still opens a session and reads"
    );
    let row = app
        .context
        .peers
        .list()
        .pop()
        .expect("the session is on the board");
    assert!(
        app.context.peers.is_remote(&row.id),
        "and it is marked as a stranger's"
    );
    assert!(
        row.client.name.len() <= CLIENT_NAME_MAX,
        "{}",
        row.client.name.len()
    );
    assert!(row.client.title.as_deref().unwrap_or("").len() <= CLIENT_TITLE_MAX);

    for i in 1..MAX_REMOTE_SESSIONS {
        let (status, _, _) = mcp(&endpoint, TAILNET, None, init(&format!("c{i}")));
        assert_eq!(status, 200, "session {i} is inside the bound");
    }
    assert_eq!(strangers(), MAX_REMOTE_SESSIONS);

    let (status, refused, none) = mcp(&endpoint, LAN, None, init("one too many"));
    assert_eq!(status, 503, "{refused}");
    assert_eq!(
        refused["error"]["code"],
        json!("too_many_sessions"),
        "{refused}"
    );
    assert!(none.is_none(), "a refused initialize opens nothing");
    assert_eq!(strangers(), MAX_REMOTE_SESSIONS);

    // this machine is never refused for what strangers hold, and is not one of them
    let (status, local_opened, local) = mcp(&endpoint, "127.0.0.1", None, init("local"));
    assert_eq!(status, 200);
    assert!(local.is_some());
    let board_line = local_opened["result"]["instructions"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(board_line.contains("Attached here"), "{board_line}");
    assert!(
        !board_line.contains(" c1 (") && !board_line.contains(" nnn"),
        "a stranger's chosen name never reaches this machine's agents: {board_line}"
    );
    let mine = app
        .context
        .peers
        .list()
        .into_iter()
        .find(|p| p.client.name == "local")
        .expect("the local session's row");
    assert!(!app.context.peers.is_remote(&mine.id));
    assert_eq!(strangers(), MAX_REMOTE_SESSIONS);

    // a stranger's sessions are forgotten like any other, and the bound frees with them
    endpoint.reap_idle(
        std::time::Duration::ZERO,
        std::time::Duration::from_secs(900),
    );
    assert_eq!(strangers(), 0);
    let (status, _, _) = mcp(&endpoint, LAN, None, init("after the reap"));
    assert_eq!(status, 200);
}

/// What a stranger says about itself is cut to text a row can show: every control character
/// and every invisible formatting character a caller could use to reorder or hide what a
/// local reader sees is dropped, one of each kind here, and a name of nothing visible is no
/// name at all (I4927).
#[test]
fn a_strangers_client_info_keeps_only_what_a_row_can_show() {
    use majordomus_cli::peers::ClientInfo;

    let hidden = [
        '\u{7}', '\u{200b}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2060}', '\u{2064}',
        '\u{2066}', '\u{2069}', '\u{feff}',
    ];
    let mut name = String::from("a");
    for c in hidden {
        name.push(c);
        name.push('b');
    }
    let info = ClientInfo::from_initialize(&json!({
        "clientInfo": { "name": name, "version": "1\u{202e}2", "title": "t\u{feff}u" }
    }));
    assert_eq!(info.name, format!("a{}", "b".repeat(hidden.len())));
    assert_eq!(info.version, "12");
    assert_eq!(info.title.as_deref(), Some("tu"));

    let blank: String = hidden.iter().collect();
    let none = ClientInfo::from_initialize(&json!({ "clientInfo": { "name": blank } }));
    assert_eq!(none, ClientInfo::unknown());
}

/// An address of this machine that is not loopback: the source address the kernel would use
/// to reach a documentation-only address. Connecting a UDP socket sends nothing.
fn own_non_loopback_address() -> IpAddr {
    let socket = UdpSocket::bind("0.0.0.0:0").expect("a UDP socket");
    socket
        .connect("192.0.2.1:9")
        .expect("this machine has a route off loopback; the socket test needs one");
    let ip = socket.local_addr().expect("a local address").ip();
    assert!(
        !ip.is_loopback() && !ip.is_unspecified(),
        "{ip} is not an address off loopback"
    );
    ip
}

#[test]
fn the_socket_says_where_a_request_came_from() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let bound = server::bind("0.0.0.0", 0).expect("a free port on every interface");
    let port = bound
        .address()
        .rsplit(':')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .expect("the bound port");
    let running = bound.start(router);
    let post = |host: String| {
        majordomus_cli::mcp::bridge::request(
            &format!("http://{host}:{port}"),
            "POST",
            "/api/v1/peers/announce",
            &[("content-type", "application/json")],
            Some(r#"{"intent":"x"}"#),
            std::time::Duration::from_secs(10),
        )
        .expect("the server answers")
    };
    let remote = post(own_non_loopback_address().to_string());
    let local = post("127.0.0.1".into());
    running.stop();
    assert_eq!(remote.status, 403, "{}", remote.body);
    assert_ne!(local.status, 403, "{}", local.body);
}

#[test]
fn a_loopback_request_under_a_foreign_host_name_reads_nothing() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let get = |from: &str, host: Option<&str>| {
        let mut req = Request::bind(
            majordomus_cli::capability::HttpMethod::Get,
            "/api/v1/repository",
            &json!({}),
        );
        if let Some(h) = host {
            req = req.with_headers(vec![("Host".into(), h.into())]);
        }
        router.handle(&self::from(from, req))
    };
    // a rebinding page: this machine's browser, the page's own domain
    let rebound = get("127.0.0.1", Some("attacker.example:8741"));
    assert_eq!(rebound.status, 403, "{}", rebound.body.text());
    assert_eq!(body(&rebound)["error"]["code"], json!("forbidden"));
    // the same machine under its own names and addresses, and a program that names no host
    for host in [
        Some("127.0.0.1:8741"),
        Some("localhost:8741"),
        Some("[::1]:8741"),
        None,
    ] {
        assert_eq!(get("127.0.0.1", host).status, 200, "{host:?}");
    }
    // another host may name this machine as it knows it; ADR 0126 already lets it only read
    assert_eq!(get(LAN, Some("macbook.local:57547")).status, 200);
}

#[test]
fn the_api_page_runs_only_the_scripts_it_ships() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let page = router.handle(&Request::bind(
        majordomus_cli::capability::HttpMethod::Get,
        "/swagger",
        &json!({}),
    ));
    assert_eq!(page.status, 200);
    let policy = page
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-security-policy"))
        .map(|(_, v)| v.clone())
        .expect("a Content-Security-Policy");
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert!(!policy.contains("unsafe-eval"), "{policy}");
    let html = page.body.text();
    assert_eq!(
        html.matches("integrity=\"sha384-").count(),
        2,
        "both CDN files are pinned by hash"
    );
}

// ---------------------------------------------------------------- through an ingress (ADR 0249)
//
// `tailscale serve` and `cloudflared` run on the deployment's machine and connect to the
// origin from 127.0.0.1. Judged by its peer address alone, every caller they carry would be
// this machine and could reach every writer above (critique the-mesh-is-operated-from-any-
// device, finding a-proxied-caller-is-judged-loopback). These tests put a real loopback proxy
// in front of the server and send writes through it.

const EXTERNAL: &str = "https://hub.example.invalid";
const EXTERNAL_HOST: &str = "hub.example.invalid";

/// A declared ingress whose loopback door is a port that was free a moment ago.
fn tailnet_ingress() -> majordomus_cli::deploy::Ingress {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free loopback port")
        .port();
    serde_json::from_value(json!({
        "name": "tailnet",
        "provider": "tailscale_serve",
        "external_url": EXTERNAL,
        "visibility": "tailnet",
        "auth": "tailnet_identity",
        "origin_port": port.max(1024),
    }))
    .expect("an ingress")
}

/// A declared ingress and its door, bound. The port was free when it was picked, and a test
/// running beside this one can take it before the bind: then a fresh one is picked.
fn bound_door() -> (majordomus_cli::deploy::Ingress, server::Bound) {
    for _ in 0..20 {
        let ingress = tailnet_ingress();
        if let Ok(door) = server::bind_ingress(&ingress) {
            return (ingress, door);
        }
    }
    panic!("no free loopback port for the ingress door in 20 tries");
}

/// A proxy as tailscale serve and cloudflared are: it accepts on a loopback port of its own
/// and relays every connection, byte for byte, to `origin` from 127.0.0.1. Its port.
fn loopback_proxy(origin: std::net::SocketAddr) -> u16 {
    use std::net::{TcpListener, TcpStream};
    let listener = TcpListener::bind("127.0.0.1:0").expect("a proxy port");
    let port = listener.local_addr().expect("its address").port();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(upstream) = TcpStream::connect(origin) else {
                continue;
            };
            let (mut c_read, mut u_write) =
                (client.try_clone().unwrap(), upstream.try_clone().unwrap());
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut c_read, &mut u_write);
                let _ = u_write.shutdown(std::net::Shutdown::Write);
            });
            let (mut u_read, mut c_write) = (upstream, client);
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut u_read, &mut c_write);
                let _ = c_write.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    port
}

/// One HTTP/1.1 request written by hand to `127.0.0.1:port`, so that every header — `Host`
/// above all — is the one a proxy would relay. The status and the body.
fn raw(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).expect("the proxy accepts");
    s.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).expect("the request is written");
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let status = out
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {out:?}"));
    let body = out
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

fn address_of(bound: &server::Running) -> std::net::SocketAddr {
    bound.address().parse().expect("a socket address")
}

/// The acceptance of I3196 on the wire: a write sent through a loopback proxy to the
/// ingress door is refused like any other remote write, with the proxy's forwarded headers
/// and the edge's asserted identity or without either (fail closed); a read still answers; a
/// host outside the ingress is refused before any surface; and a proxy pointed at the listen
/// port instead is judged remote by the headers it adds.
#[test]
fn a_write_through_a_loopback_proxy_is_refused() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let (ingress, door) = bound_door();
    let door = door.start(router.clone());
    assert_eq!(door.address(), ingress.origin_address());
    let main = server::bind("127.0.0.1", 0)
        .expect("a listen port")
        .start(router);
    let through_door = loopback_proxy(address_of(&door));
    let through_main = loopback_proxy(address_of(&main));

    // what tailscale serve adds, the owner's tailnet identity included
    let tailscale = [
        ("Host", EXTERNAL_HOST),
        ("X-Forwarded-For", "100.92.246.32"),
        ("X-Forwarded-Proto", "https"),
        ("X-Forwarded-Host", EXTERNAL_HOST),
        ("Tailscale-User-Login", "owner@example.invalid"),
    ];
    let bare = [("Host", EXTERNAL_HOST)];
    let access = [
        ("Host", EXTERNAL_HOST),
        ("Cf-Access-Jwt-Assertion", "eyJ.signed.by-the-edge"),
    ];
    let mut outcomes = Vec::new();
    for route in [
        "plan/transition",
        "executions/start",
        "mesh/claims",
        "peers/announce",
    ] {
        for headers in [&tailscale[..], &bare[..], &access[..]] {
            let (status, text) = raw(
                through_door,
                "POST",
                &format!("/api/v1/{route}"),
                headers,
                "{}",
            );
            outcomes.push((route, headers.len(), status, text));
        }
    }
    // a read through the door answers: the ingress makes a caller remote, not a stranger
    let read = raw(through_door, "GET", "/api/v1/repository", &bare, "");
    // a host outside the ingress is refused before any surface, reads included
    let foreign = raw(
        through_door,
        "GET",
        "/api/v1/repository",
        &[("Host", "evil.example.invalid")],
        "",
    );
    // a browser page served through the ingress keeps its own origin, and only that one
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"phone","version":"0"}}}"#;
    let own_origin = raw(
        through_door,
        "POST",
        "/mcp",
        &[("Host", EXTERNAL_HOST), ("Origin", EXTERNAL)],
        init,
    );
    let other_origin = raw(
        through_door,
        "POST",
        "/mcp",
        &[
            ("Host", EXTERNAL_HOST),
            ("Origin", "https://evil.example.invalid"),
        ],
        init,
    );
    // a proxy pointed at the listen port, as a misconfiguration would: its headers say so
    let misdirected = raw(
        through_main,
        "POST",
        "/api/v1/plan/transition",
        &[("Host", "127.0.0.1"), ("X-Forwarded-For", "100.92.246.32")],
        "{}",
    );
    let local = raw(
        through_main,
        "POST",
        "/api/v1/plan/transition",
        &[("Host", "127.0.0.1")],
        "{}",
    );
    door.stop();
    main.stop();

    for (route, n, status, text) in &outcomes {
        assert_eq!(
            *status, 403,
            "POST {route} through the ingress ({n} headers) ran: {text}"
        );
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        assert_eq!(v["error"]["code"], json!("forbidden"), "{route}: {text}");
    }
    assert_eq!(read.0, 200, "{}", read.1);
    assert_eq!(foreign.0, 403, "{}", foreign.1);
    assert!(foreign.1.contains("ingress 'tailnet'"), "{}", foreign.1);
    assert_eq!(own_origin.0, 200, "{}", own_origin.1);
    assert_eq!(other_origin.0, 403, "{}", other_origin.1);
    assert!(other_origin.1.contains("from origin"), "{}", other_origin.1);
    assert_eq!(misdirected.0, 403, "{}", misdirected.1);
    assert_ne!(
        local.0, 403,
        "a loopback caller with no proxy is this machine: {}",
        local.1
    );
}

/// The status line and headers a WebSocket upgrade of the live channel is answered with.
fn upgrade_head(port: u16, host: &str) -> String {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).expect("the server accepts");
    s.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .unwrap();
    write!(
        s,
        "GET /events HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .unwrap();
    let (mut head, mut byte) = (Vec::new(), [0u8; 1]);
    while !head.ends_with(b"\r\n\r\n") && s.read(&mut byte).expect("an answer") == 1 {
        head.push(byte[0]);
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// What answers only this machine stays closed through the door, on the wire: the live
/// channel's upgrade and a page of the mesh's working state, both open on the listen port.
/// And the door judges `Host` itself: a forwarded host does not excuse a foreign one.
#[test]
fn what_is_local_to_this_machine_stays_closed_through_the_door() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let door = bound_door().1.start(router.clone());
    let main = server::bind("127.0.0.1", 0)
        .expect("a listen port")
        .start(router);
    let (d, m) = (address_of(&door).port(), address_of(&main).port());

    let channel = (upgrade_head(d, EXTERNAL_HOST), upgrade_head(m, "127.0.0.1"));
    let page = (
        raw(d, "GET", "/ui/mesh", &[("Host", EXTERNAL_HOST)], ""),
        raw(m, "GET", "/ui/mesh", &[("Host", "127.0.0.1")], ""),
    );
    let read = |host: &str, forwarded: &str| {
        let headers = [("Host", host), ("X-Forwarded-Host", forwarded)];
        raw(d, "GET", "/api/v1/repository", &headers, "")
    };
    let foreign = read("other.example.invalid", EXTERNAL_HOST);
    let rewritten = read("127.0.0.1", EXTERNAL_HOST);
    door.stop();
    main.stop();

    assert!(channel.0.starts_with("HTTP/1.1 403"), "{}", channel.0);
    assert!(channel.1.starts_with("HTTP/1.1 101"), "{}", channel.1);
    assert_eq!(page.0 .0, 403, "{}", page.0 .1);
    assert!(
        page.0 .1.contains("a caller on this machine only"),
        "{}",
        page.0 .1
    );
    assert_ne!(page.1 .0, 403, "{}", page.1 .1);
    assert_eq!(foreign.0, 403, "{}", foreign.1);
    assert!(foreign.1.contains("ingress 'tailnet'"), "{}", foreign.1);
    assert_eq!(rewritten.0, 200, "{}", rewritten.1);
}

/// `serve --deployment` binds nothing for an ingress the object's own check refuses: here one
/// whose origin port is the listen port, and a public one with no authentication in front.
#[test]
fn serve_refuses_an_incoherent_ingress_before_it_binds() {
    let f = Fixture::new();
    hub_deployment(&f, 28791, "cloudflare_tunnel", "public", "none", 28791);
    let (code, _, err) = common::run_in(&f.root(), &["serve", "--deployment", "hub"], "");
    assert_eq!(code, 10, "{err}");
    for key in ["listen.ingress.0.origin_port", "listen.ingress.0.auth"] {
        assert!(err.contains(key), "{key} is not named: {err}");
    }
}

/// A port on 127.0.0.1 that was free a moment ago.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("a free loopback port")
        .port()
}

/// `.ai/repo/deployments/hub.yaml`, listening on loopback at `listen` with one ingress named
/// `edge`, committed.
fn hub_deployment(
    f: &Fixture,
    listen: u16,
    provider: &str,
    visibility: &str,
    auth: &str,
    door: u16,
) {
    f.write(
        ".ai/repo/deployments/hub.yaml",
        &format!(
            "schema: deployment/v1\nkind: deployment\nid: hub\ntitle: The hub\napplication: hub\n\
             build:\n  package: majordomus-cli\n  binary: majordomus\n  profile: release\n  inputs: [.ai]\n\
             listen:\n  port: {listen}\n  interface: loopback\n  ingress:\n    - name: edge\n      \
             provider: {provider}\n      external_url: https://{EXTERNAL_HOST}\n      \
             visibility: {visibility}\n      auth: {auth}\n      origin_port: {door}\n\
             health:\n  liveness: /api/v1/live\n  readiness: /api/v1/ready\n\
             resources:\n  cpu_kind: shared\n  cpus: 1\n  memory_mb: 256\n\
             machines:\n  count: 1\n  min_running: 0\n  autostart: true\n  autostop: true\nregion: fra\n"
        ),
    );
    f.commit("the hub's deployment");
}

/// `serve --deployment hub` with its stdin held open, and every line it wrote to stderr up
/// to the one that says it listens, or to its exit.
fn serve_hub(f: &Fixture) -> (std::process::Child, String) {
    use std::io::BufRead;
    use std::process::Stdio;
    let mut child = common::majordomus()
        .args([
            "serve",
            "--deployment",
            "hub",
            "--idle",
            "0",
            "--discovery",
            "filesystem",
        ])
        .current_dir(f.root())
        .env("MAJORDOMUS_LOG", "info")
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn majordomus serve");
    let mut lines = std::io::BufReader::new(child.stderr.take().unwrap()).lines();
    let mut seen = String::new();
    for line in lines.by_ref() {
        let line = line.unwrap();
        seen.push_str(&line);
        seen.push('\n');
        if line.contains("listening on http://") {
            break;
        }
    }
    std::thread::spawn(move || for _ in lines {});
    (child, seen)
}

/// The executable started from a deployment with a coherent ingress binds its door beside
/// the listen address and says so; a request through the door is remote, the same write on
/// the listen port is not refused as one, and closing stdin stops both.
#[test]
fn serve_binds_the_door_a_coherent_ingress_declares() {
    let f = Fixture::new();
    // the ports were free when they were picked; a test beside this one may take one first,
    // and then the server refuses to start, which is the next test's subject, not this one's
    let (listen, door, mut child, log) = (0..5)
        .find_map(|_| {
            let (listen, door) = (free_port(), free_port());
            hub_deployment(
                &f,
                listen,
                "tailscale_serve",
                "tailnet",
                "tailnet_identity",
                door,
            );
            let (mut child, log) = serve_hub(&f);
            if log.contains("listening on http://") {
                return Some((listen, door, child, log));
            }
            let _ = child.wait();
            None
        })
        .expect("the server started from the deployment within five tries");
    assert!(
        log.contains(&format!("bound 127.0.0.1:{door}, the door of the ingress 'edge' (tailnet via tailscale_serve, auth tailnet_identity)")),
        "{log}"
    );
    assert!(
        log.contains("the address .ai/repo/deployments/hub.yaml declares"),
        "{log}"
    );
    let host = [("Host", EXTERNAL_HOST)];
    let read = raw(door, "GET", "/api/v1/repository", &host, "");
    let write = raw(door, "POST", "/api/v1/plan/transition", &host, "{}");
    let local = raw(
        listen,
        "POST",
        "/api/v1/plan/transition",
        &[("Host", "127.0.0.1")],
        "{}",
    );
    drop(child.stdin.take());
    let status = child.wait().expect("serve ends");
    assert_eq!(read.0, 200, "{}", read.1);
    assert_eq!(write.0, 403, "{}", write.1);
    assert_ne!(local.0, 403, "{}", local.1);
    assert!(status.success(), "{status:?}");
}

/// A door whose port another process holds fails the start: the server publishes no URL
/// for a deployment it cannot serve as declared.
#[test]
fn serve_fails_when_the_door_cannot_be_bound() {
    let f = Fixture::new();
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("a port to hold");
    let door = held.local_addr().unwrap().port();
    hub_deployment(
        &f,
        free_port(),
        "tailscale_serve",
        "tailnet",
        "tailnet_identity",
        door,
    );
    let (mut child, log) = serve_hub(&f);
    let status = child.wait().expect("serve ends");
    assert!(!status.success(), "{log}");
    assert!(!log.contains("listening on http://"), "{log}");
    assert!(log.contains(&format!("127.0.0.1:{door}")), "{log}");
    let second = server::bind_ingress(
        &serde_json::from_value(json!({
            "name": "edge", "provider": "tailscale_serve", "external_url": EXTERNAL,
            "visibility": "tailnet", "auth": "none", "origin_port": door,
        }))
        .unwrap(),
    );
    assert!(second.is_err(), "a held port binds no door");
    drop(held);
}

/// MCP decides per message (ADR 0126), and a message through the ingress is a remote one:
/// the session it opens reads and is refused a writer, even when the same session id was
/// opened from loopback.
#[test]
fn an_mcp_message_through_an_ingress_is_a_remote_one() {
    let f = Fixture::new();
    let (_, _, endpoint) = router(&f);
    let ingress = Arc::new(tailnet_ingress());
    let send = |session: Option<&str>, message: Value, through: bool| {
        let mut headers = vec![("Host".to_string(), EXTERNAL_HOST.to_string())];
        if let Some(id) = session {
            headers.push(("Mcp-Session-Id".into(), id.into()));
        }
        let req = Request::parse_target("POST", "/mcp", message.to_string().into_bytes())
            .with_headers(headers)
            .with_remote(Some("127.0.0.1".parse().unwrap()))
            .through(through.then(|| Arc::clone(&ingress)));
        let response = endpoint.handle(&req);
        let id = response
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("mcp-session-id"))
            .map(|(_, v)| v.clone());
        (body(&response), id)
    };
    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": { "name": "local", "version": "0" } }
    });
    let (_, session) = send(None, init, false);
    let session = session.expect("a session from loopback");
    let (write, _) = send(
        Some(&session),
        call(2, "majordomus_announce", json!({ "intent": "x" })),
        true,
    );
    assert_eq!(
        write["result"]["_meta"]["majordomus"]["error"]["code"],
        json!("forbidden"),
        "{write}"
    );
    let (read, _) = send(
        Some(&session),
        call(3, "majordomus_repository", json!({})),
        true,
    );
    assert_eq!(read["result"]["isError"], json!(false), "{read}");
}

/// A forwarded header from a proxy nobody declared is ignored: it cannot make a caller on
/// another host this machine, and on the listen address it decides no host and no origin.
#[test]
fn a_forwarded_header_from_an_undeclared_proxy_is_ignored() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let post = |headers: Vec<(String, String)>| {
        router.handle(&from(
            LAN,
            Request::bind(
                majordomus_cli::capability::HttpMethod::Post,
                "/api/v1/peers/announce",
                &json!({ "intent": "x" }),
            )
            .with_headers(headers),
        ))
    };
    let claimed_local = post(vec![
        ("X-Forwarded-For".into(), "127.0.0.1".into()),
        ("X-Real-IP".into(), "127.0.0.1".into()),
        ("Forwarded".into(), "for=127.0.0.1".into()),
    ]);
    assert_eq!(claimed_local.status, 403, "{}", claimed_local.body.text());
    // on the listen address a forwarded host is no host of this server's: a loopback page
    // naming a rebinding domain stays refused whatever the forwarded host claims
    let rebound = router.handle(&from(
        "127.0.0.1",
        Request::bind(
            majordomus_cli::capability::HttpMethod::Get,
            "/api/v1/repository",
            &json!({}),
        )
        .with_headers(vec![
            ("Host".into(), "attacker.example".into()),
            ("X-Forwarded-Host".into(), "127.0.0.1".into()),
        ]),
    ));
    assert_eq!(rebound.status, 403, "{}", rebound.body.text());
}
