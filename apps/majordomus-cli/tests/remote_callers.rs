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
//!
//! On 2026-12-12 the hosted hub showed that "a remote caller reads" was itself the defect:
//! its provider scaled it to zero because anonymous internet callers read /mcp, /api/v1,
//! /ui and /cockpit. So there are two layers now (I5155). A caller beyond this machine's local
//! network without the access token reaches only the health routes and the signed mesh
//! routes; one that presents the token, and one on the local network (loopback, RFC 1918,
//! link-local, IPv6 unique local; owner decision 2026-12-19, "LAN allowed, outside refused"),
//! is held to the rule above, and still writes nothing. The caller is judged by the socket's
//! peer address, never by a forwarding header. The tests of the second layer send the token,
//! through [`from`]; the first layer's are [`stranger`]'s.

mod common;

use std::net::{IpAddr, UdpSocket};
use std::sync::Arc;

use common::Fixture;
use majordomus_cli::capability::{CapabilityKind, Effect};
use majordomus_cli::http::access::{is_local_network, Access};
use majordomus_cli::http::mcp::McpEndpoint;
use majordomus_cli::http::{server, Request, Router};
use serde_json::{json, Value};

const LAN: &str = "192.168.100.30";
const TAILNET: &str = "100.92.246.32";
/// An address beyond every local network: a documentation address (RFC 5737).
const PUBLIC: &str = "203.0.113.9";
/// The access token of the routers these tests build: 32 bytes, the shortest accepted.
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

fn router(f: &Fixture) -> (majordomus_cli::app::App, Router, Arc<McpEndpoint>) {
    let app = common::load_app(f);
    let endpoint = Arc::new(McpEndpoint::new(
        app.context.clone(),
        "test",
        "http://127.0.0.1:0".into(),
    ));
    let router = Router::new(app.context.clone(), "test")
        .with_access(Access::with_token(Some(TOKEN)).expect("a token of the minimum length"))
        .with_mcp(Arc::clone(&endpoint));
    (app, router, endpoint)
}

/// `req` from `address`, presenting the access token: the second layer's caller.
fn from(address: &str, req: Request) -> Request {
    let mut headers = req.headers.clone();
    headers.push(("Authorization".into(), format!("Bearer {TOKEN}")));
    req.with_headers(headers)
        .with_remote(Some(address.parse::<IpAddr>().unwrap()))
}

/// `req` from `address`, presenting no token: the first layer's caller.
fn stranger(address: &str, req: Request) -> Request {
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
        [
            "mesh.link.hello",
            "mesh.link.relay",
            "mesh.link.sync",
            "mesh.register"
        ],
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
    let bearer = format!("Bearer {TOKEN}");
    let post = |host: String| {
        majordomus_cli::mcp::bridge::request(
            &format!("http://{host}:{port}"),
            "POST",
            "/api/v1/peers/announce",
            &[
                ("content-type", "application/json"),
                ("authorization", bearer.as_str()),
            ],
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

/// Every surface a stranger reached on the hosted hub, asked of a router with no token
/// configured and of one with a token the caller does not present: 401 both times.
const SURFACES_A_STRANGER_READ: &[(&str, &str)] = &[
    ("GET", "/"),
    ("GET", "/ui/"),
    ("GET", "/ui/peers"),
    ("GET", "/cockpit"),
    ("GET", "/cockpit/"),
    ("POST", "/mcp"),
    ("GET", "/openapi.json"),
    ("GET", "/swagger"),
    ("GET", "/api/v1/repository"),
    ("GET", "/api/v1/blackboard"),
    ("GET", "/api/v1/server"),
    ("GET", "/api/v1/no-such-route"),
];

#[test]
fn a_stranger_without_the_token_reaches_only_the_health_and_the_signed_routes() {
    let f = Fixture::new();
    let (app, with_token, _) = router(&f);
    let without_token = Router::new(app.context.clone(), "test")
        .with_mcp(Arc::new(McpEndpoint::new(
            app.context.clone(),
            "test",
            "http://127.0.0.1:0".into(),
        )))
        .with_cockpit(None)
        .with_ui(None);
    for router in [&with_token, &without_token] {
        for (method, path) in SURFACES_A_STRANGER_READ {
            for address in [TAILNET, PUBLIC, "2001:db8::1", "::ffff:203.0.113.9"] {
                let r = router.handle(&stranger(
                    address,
                    Request::parse_target(method, path, Vec::new()),
                ));
                assert_eq!(
                    r.status,
                    401,
                    "{method} {path} from {address}: {}",
                    r.body.text()
                );
                assert_eq!(body(&r)["error"]["code"], json!("unauthorized"));
                assert!(
                    r.headers
                        .iter()
                        .any(|(n, v)| n == "WWW-Authenticate" && v.starts_with("Bearer")),
                    "{method} {path}: a 401 names the scheme"
                );
            }
        }
        // every capability route: closed, but for the health and the signed mesh routes
        let mut open = Vec::new();
        for c in app.registry().iter() {
            let Some(http) = &c.exposure.http else {
                continue;
            };
            let r = router.handle(&stranger(
                PUBLIC,
                Request::bind(http.method, &http.path, &json!({})),
            ));
            if r.status == 401 {
                continue;
            }
            if c.execution.signed_input {
                assert!(
                    (400..500).contains(&r.status),
                    "{} must reject a request missing its signed envelope: {}",
                    c.id,
                    r.status
                );
            }
            open.push(c.id.as_str().to_string());
        }
        open.sort();
        assert_eq!(
            open,
            [
                "health.live",
                "health.ready",
                "mesh.link.hello",
                "mesh.link.relay",
                "mesh.link.sync",
                "mesh.register"
            ],
            "what a stranger reaches without the token"
        );
    }
    // the health a platform polls answers a stranger with 200
    let live = without_token.handle(&stranger(
        PUBLIC,
        Request::parse_target("GET", "/api/v1/live", Vec::new()),
    ));
    assert_eq!(live.status, 200, "{}", live.body.text());
}

#[test]
fn a_wrong_or_misspelled_token_is_a_stranger() {
    let f = Fixture::new();
    let (_, router, _) = router(&f);
    let read = |authorization: &str| {
        router
            .handle(&stranger(
                PUBLIC,
                Request::parse_target("GET", "/api/v1/repository", Vec::new())
                    .with_headers(vec![("Authorization".into(), authorization.into())]),
            ))
            .status
    };
    assert_eq!(read(&format!("Bearer {TOKEN}")), 200);
    assert_eq!(
        read(&format!("bearer {TOKEN}")),
        200,
        "the scheme is case-insensitive"
    );
    assert_eq!(read(&format!("Bearer {}x", &TOKEN[..31])), 401);
    assert_eq!(read(&format!("Bearer {TOKEN}0")), 401);
    assert_eq!(read(&format!("Basic {TOKEN}")), 401);
    assert_eq!(read(TOKEN), 401, "a token with no scheme");
    assert_eq!(read("Bearer "), 401);
}

#[test]
fn a_request_a_proxy_forwarded_is_another_hosts() {
    let f = Fixture::new();
    let (app, _, _) = router(&f);
    let plain = Router::new(app.context.clone(), "test");
    let hosted =
        Router::new(app.context.clone(), "test").with_access(Access::default().behind_proxy());
    let ask_from = |router: &Router, peer: &str, headers: Vec<(String, String)>, path: &str| {
        router
            .handle(&stranger(
                peer,
                Request::parse_target("GET", path, Vec::new()).with_headers(headers),
            ))
            .status
    };
    let ask = |router: &Router, headers: Vec<(String, String)>, path: &str| {
        ask_from(router, "127.0.0.1", headers, path)
    };
    // a reverse proxy on this machine: the socket says loopback, the header says otherwise
    for header in [
        "Forwarded",
        "X-Forwarded-For",
        "X-Real-IP",
        "x-forwarded-for",
    ] {
        let h = vec![(header.to_string(), "203.0.113.9".to_string())];
        assert_eq!(
            ask(&plain, h.clone(), "/api/v1/repository"),
            401,
            "{header}"
        );
        assert_eq!(
            ask(&plain, h, "/api/v1/live"),
            200,
            "{header}: liveness stays open"
        );
    }
    assert_eq!(
        ask(&plain, vec![], "/api/v1/repository"),
        200,
        "this machine itself"
    );
    // a proxy on the LAN is judged the same way: its own address admits it, its header not
    for header in ["Forwarded", "X-Forwarded-For", "X-Real-IP"] {
        let h = vec![(header.to_string(), "203.0.113.9".to_string())];
        assert_eq!(
            ask_from(&plain, LAN, h, "/api/v1/repository"),
            401,
            "{header} through a proxy on the LAN"
        );
    }
    assert_eq!(ask_from(&plain, LAN, vec![], "/api/v1/repository"), 200);
    // and a header claiming the LAN never lets a peer beyond it pass: the socket decides
    for (header, claimed) in [
        ("X-Forwarded-For", "192.168.1.20"),
        ("X-Real-IP", "10.0.0.2"),
        ("Forwarded", "for=127.0.0.1"),
        ("X-Forwarded-For", "fd00::1"),
    ] {
        let h = vec![(header.to_string(), claimed.to_string())];
        assert_eq!(
            ask_from(&plain, PUBLIC, h, "/api/v1/repository"),
            401,
            "{header}: {claimed} from {PUBLIC}"
        );
    }
    // behind a platform's proxy no peer is this machine, whatever it sends, and no private
    // address is the LAN: the platform's proxy reaches its process from one
    assert_eq!(ask(&hosted, vec![], "/api/v1/repository"), 401);
    assert_eq!(
        ask_from(&hosted, "10.0.0.5", vec![], "/api/v1/repository"),
        401
    );
    assert_eq!(ask(&hosted, vec![], "/api/v1/ready"), 200);
    // and the token still opens it
    let with_token = Router::new(app.context.clone(), "test")
        .with_access(Access::with_token(Some(TOKEN)).unwrap().behind_proxy());
    let bearer = vec![("Authorization".to_string(), format!("Bearer {TOKEN}"))];
    assert_eq!(ask(&with_token, bearer, "/api/v1/repository"), 200);
    // the live channel's upgrade is judged the same way
    let upgrade = Request::parse_target("GET", "/events", Vec::new())
        .with_headers(vec![
            ("Host".into(), "127.0.0.1:8741".into()),
            ("Connection".into(), "Upgrade".into()),
            ("Upgrade".into(), "websocket".into()),
            ("Sec-WebSocket-Version".into(), "13".into()),
            (
                "Sec-WebSocket-Key".into(),
                "dGhlIHNhbXBsZSBub25jZQ==".into(),
            ),
            ("X-Forwarded-For".into(), "203.0.113.9".into()),
        ])
        .with_remote(Some("127.0.0.1".parse().unwrap()));
    match plain.websocket(&upgrade) {
        Some(Err(r)) => assert_eq!(r.status, 403, "{}", r.body.text()),
        _ => panic!("a forwarded upgrade opened the live channel"),
    }
}

/// The owner's decision of 2026-12-19, "LAN allowed, outside refused": a caller on this
/// machine's local network reaches the server with no token, and is still another host's, so
/// it reads and writes nothing.
#[test]
fn a_caller_on_the_lan_needs_no_token_and_still_writes_nothing() {
    let f = Fixture::new();
    let (app, _, _) = router(&f);
    let without_token = Router::new(app.context.clone(), "test");
    for address in [
        LAN,
        "10.0.0.2",
        "172.16.0.5",
        "172.31.255.254",
        "169.254.10.1",
        "fd00::1",
        "fdab::7",
        "fe80::1",
        "::ffff:10.0.0.2",
    ] {
        let read = without_token.handle(&stranger(
            address,
            Request::parse_target("GET", "/api/v1/repository", Vec::new()),
        ));
        assert_eq!(read.status, 200, "{address}: {}", read.body.text());
        let write = without_token.handle(&stranger(
            address,
            Request::bind(
                majordomus_cli::capability::HttpMethod::Post,
                "/api/v1/peers/announce",
                &json!({ "intent": "x" }),
            ),
        ));
        assert_eq!(write.status, 403, "{address}: {}", write.body.text());
        assert_eq!(body(&write)["error"]["code"], json!("forbidden"));
    }
    // the edges of the private ranges: one step outside is beyond the LAN
    for address in [
        "172.15.255.255",
        "172.32.0.1",
        "192.169.0.1",
        "11.0.0.1",
        "fe00::1",
    ] {
        let r = without_token.handle(&stranger(
            address,
            Request::parse_target("GET", "/api/v1/repository", Vec::new()),
        ));
        assert_eq!(r.status, 401, "{address}: {}", r.body.text());
    }
    // the tailnet is not the LAN, on either family: its IPv6 prefix lies inside fc00::/7 and
    // still needs the token, exactly like its IPv4 range
    let (_, with_token, _) = router(&f);
    for address in [TAILNET, "fd7a:115c:a1e0::1", "fd7a:115c:a1e0:ab12::5"] {
        let read = || Request::parse_target("GET", "/api/v1/repository", Vec::new());
        let refused = without_token.handle(&stranger(address, read()));
        assert_eq!(refused.status, 401, "{address}: {}", refused.body.text());
        let refused = with_token.handle(&stranger(address, read()));
        assert_eq!(refused.status, 401, "{address}: {}", refused.body.text());
        let admitted = with_token.handle(&from(address, read()));
        assert_eq!(admitted.status, 200, "{address}: {}", admitted.body.text());
    }
}

#[test]
fn this_machine_needs_no_token() {
    let f = Fixture::new();
    let (app, _, _) = router(&f);
    let without_token = Router::new(app.context.clone(), "test");
    for address in ["127.0.0.1", "::1", "::ffff:127.0.0.1"] {
        let r = without_token.handle(&stranger(
            address,
            Request::parse_target("GET", "/api/v1/repository", Vec::new()),
        ));
        assert_eq!(r.status, 200, "{address}: {}", r.body.text());
    }
    // a request built in this process has no address, and is this machine's
    let r = without_token.handle(&Request::parse_target(
        "GET",
        "/api/v1/repository",
        Vec::new(),
    ));
    assert_eq!(r.status, 200, "{}", r.body.text());
}

#[test]
fn a_stranger_on_the_socket_gets_401_and_no_page_is_indexed() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    // the router a server started without MAJORDOMUS_HTTP_TOKEN builds
    let router = Router::new(app.context.clone(), "test");
    let bound = server::bind("0.0.0.0", 0).expect("a free port on every interface");
    let port = bound
        .address()
        .rsplit(':')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .expect("the bound port");
    let running = bound.start(router);
    let get = |host: String, path: &str, headers: &[(&str, &str)]| {
        majordomus_cli::mcp::bridge::request(
            &format!("http://{host}:{port}"),
            "GET",
            path,
            headers,
            None,
            std::time::Duration::from_secs(10),
        )
        .expect("the server answers")
    };
    let own = own_non_loopback_address();
    let remote = own.to_string();
    let read = get(remote.clone(), "/api/v1/repository", &[]);
    let live = get(remote.clone(), "/api/v1/live", &[]);
    let robots = get(remote.clone(), "/robots.txt", &[]);
    let local = get("127.0.0.1".into(), "/api/v1/repository", &[]);
    // a socket peer of this machine with a forwarding header: a proxy forwarded it, so the
    // sender is a stranger, whatever address the header claims
    let forwarded = get(
        "127.0.0.1".into(),
        "/api/v1/repository",
        &[("x-forwarded-for", "192.168.1.20")],
    );
    let forwarded_off_loopback = get(
        remote.clone(),
        "/api/v1/repository",
        &[("x-real-ip", "10.0.0.2")],
    );
    running.stop();
    // this machine's own address off loopback is judged by the socket: on the LAN (a laptop,
    // a CI runner) it reads with no token, beyond it it is a stranger
    let expected = if is_local_network(own) { 200 } else { 401 };
    assert_eq!(read.status, expected, "{own}: {}", read.body);
    assert_eq!(forwarded.status, 401, "{}", forwarded.body);
    assert_eq!(
        forwarded_off_loopback.status, 401,
        "{}",
        forwarded_off_loopback.body
    );
    assert_eq!(live.status, 200, "{}", live.body);
    assert_eq!(robots.status, 200, "{}", robots.body);
    assert_eq!(robots.body, "User-agent: *\nDisallow: /\n");
    assert_eq!(local.status, 200, "{}", local.body);
    for reply in [
        &read,
        &live,
        &robots,
        &local,
        &forwarded,
        &forwarded_off_loopback,
    ] {
        assert!(
            reply
                .headers
                .iter()
                .any(|(n, v)| n.eq_ignore_ascii_case("x-robots-tag") && v == "noindex, nofollow"),
            "every response is marked noindex: {:?}",
            reply.headers
        );
    }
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

#[test]
fn access_configuration_rejects_invalid_values_and_redacts_debug_output() {
    let access = Access::with_token(Some(TOKEN)).unwrap();
    let debug = format!("{access:?}");
    assert!(debug.contains("<set>"));
    assert!(!debug.contains(TOKEN));
    let invalid = format!("{TOKEN} space");
    assert!(Access::with_token(Some(&invalid))
        .unwrap_err()
        .contains("not printable ASCII"));
}

#[test]
fn a_short_access_value_prevents_server_startup() {
    let f = Fixture::new();
    let output = common::majordomus()
        .args(["serve", "--port", "0"])
        .current_dir(f.root())
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .env(majordomus_cli::http::access::TOKEN_ENV, "short")
        .output()
        .expect("run the fixture server");
    assert_eq!(output.status.code(), Some(13));
    let reason = String::from_utf8_lossy(&output.stderr);
    assert!(
        reason.contains("5 bytes; a token is at least 32"),
        "{reason}"
    );
}

#[test]
fn a_proxy_or_an_advertised_endpoint_requires_access_even_over_loopback() {
    use majordomus_cli::http::access::{BEHIND_PROXY_ENV, TOKEN_ENV};
    for (args, behind) in [
        (&[][..], "1"),
        (&["--advertise", "https://example.invalid"][..], "0"),
    ] {
        let f = Fixture::new();
        let server = common::Served::start_with_env(
            &f.root(),
            args,
            &[(BEHIND_PROXY_ENV, behind), (TOKEN_ENV, "")],
        );
        let (status, _, _) = server.request("GET", "/api/v1/repository", None);
        assert_eq!(status, 401, "args={args:?}, proxy={behind}");
    }
}

#[test]
fn an_unknown_method_does_not_inherit_the_health_checks_access() {
    let f = Fixture::new();
    let (app, router, _) = router(&f);
    let live = app
        .context
        .registry
        .get("health.live")
        .unwrap()
        .exposure
        .http
        .as_ref()
        .unwrap();
    let ask = |method| {
        router.handle(&stranger(
            PUBLIC,
            Request::parse_target(method, &live.path, Vec::new()),
        ))
    };
    assert_eq!(ask("GET").status, 200);
    assert_eq!(ask("BREW").status, 401);
}

#[test]
fn a_topology_that_cannot_be_served_is_explained_to_this_machine_alone() {
    use majordomus_cli::web::model::{
        Availability, Category, Mount, Surface, SurfaceKind, Topology, Visibility,
    };
    let f = Fixture::new();
    let ctx = common::load_app(&f).context;
    // a route this executable is said to answer and binds no handler to: the resolution
    // refuses the whole topology
    let mut surfaces = ctx.web.surfaces.clone();
    surfaces.push(Surface {
        id: "unbound".into(),
        title: "Unbound".into(),
        category: Category::Report,
        visibility: Visibility::Public,
        kind: SurfaceKind::NativeRoute,
        mount: Mount::parse("/unbound").expect("a mount"),
        producer: "test".into(),
        feature: None,
        artifact: None,
        index: None,
        availability: Availability::ServedOnly,
        built_from: None,
        provenance: std::collections::BTreeMap::new(),
    });
    let broken = Arc::new(ctx.with_web(Arc::new(Topology::new(surfaces))));
    let router = Router::new(broken, "test");
    assert!(router.served().is_err(), "the topology does not resolve");
    let ask = |from: Option<&str>| {
        router.handle(
            &Request::parse_target("GET", "/api/v1/repository", Vec::new())
                .with_remote(from.map(|a| a.parse().unwrap())),
        )
    };
    let stranger = ask(Some(PUBLIC));
    assert_eq!(stranger.status, 401, "{}", stranger.body.text());
    assert!(
        !stranger.body.text().contains("unbound"),
        "a stranger is not told why: {}",
        stranger.body.text()
    );
    let local = ask(None);
    assert_eq!(local.status, 500, "{}", local.body.text());
    assert!(
        local.body.text().contains("unbound"),
        "{}",
        local.body.text()
    );
}
