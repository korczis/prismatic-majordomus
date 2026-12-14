//! The boundary walk (ADR 0256, rule `project.remote-callers-are-denied-by-default`).
//!
//! What a caller could name is derived here, never typed: every route of the registry, every
//! surface of the web topology, every screen and panel of the UI, every page of the
//! Cockpit's navigation, every MCP method, tool and resource, and every resource asked again
//! through `/api/v1/object` and `/cockpit/object`. Each is asked as a stranger (another host,
//! no token), as this machine, and as a holder of the token, and the answers are held to the
//! allowlist and to each capability's own policy.

use std::sync::Arc;

use serde_json::{json, Value};

use super::{Access, RemoteCallers, RemoteReads};
use crate::capability::builtin::Empty;
use crate::capability::model::{Exposure, Stability};
use crate::capability::{CapabilityError, CapabilityRegistry, Context, HttpMethod};
use crate::http::mcp::McpEndpoint;
use crate::http::{Request, Router};
use crate::mcp::Surface;
use crate::synthetic::SyntheticRepository;
use crate::{capability, capability::Executable};

/// The token of the routers built here: 32 bytes, the shortest accepted.
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// A caller on another host: an address from the documentation range.
const STRANGER: &str = "203.0.113.9";

/// ADR 0256's allowlist: what a caller on another host reaches with no credential.
const ALLOWLIST: &[&str] = &[
    "health.live",
    "health.ready",
    "mesh.link.hello",
    "mesh.link.sync",
    "mesh.register",
];

/// One way a stranger arrives: what it is, the gate, the address and the headers it sends.
type Arrival<'a> = (&'a str, Access, &'a str, &'a [(&'a str, &'a str)]);

/// One request of the inventory: what it is, in words, and the request.
struct Asked {
    what: String,
    req: Request,
}

/// Every request a caller could make of a router serving `ctx`, derived from what the
/// process serves.
fn inventory(ctx: &Context) -> Vec<Asked> {
    let mut out = Vec::new();
    let mut ask = |what: String, req: Request| out.push(Asked { what, req });
    // every route of the registry, with its own method
    for c in ctx.registry.iter() {
        if let Some(http) = &c.exposure.http {
            ask(
                format!("route {} {} ({})", http.method.as_str(), http.path, c.id),
                Request::bind(http.method, &http.path, &json!({})),
            );
        }
    }
    // every surface the web topology mounts, read and posted to, and a path under each
    for s in &ctx.web.surfaces {
        let mount = s.mount.as_str();
        for method in ["GET", "POST"] {
            ask(
                format!("surface {} {method} {mount}", s.id),
                Request::parse_target(method, mount, Vec::new()),
            );
        }
        let under = format!("{}/anything", mount.trim_end_matches('/'));
        ask(
            format!("under surface {} GET {under}", s.id),
            Request::parse_target("GET", &under, Vec::new()),
        );
    }
    // every screen and panel of the UI
    for route in crate::ui::SCREENS
        .iter()
        .map(|s| s.route)
        .chain(crate::ui::PANELS.iter().copied())
    {
        ask(
            format!("ui {route}"),
            Request::parse_target("GET", route, Vec::new()),
        );
    }
    // every page the Cockpit's navigation links
    for section in crate::cockpit::nav::build(ctx, crate::cockpit::PREFIX).sections() {
        for item in &section.items {
            ask(
                format!("cockpit {}", item.href),
                Request::parse_target("GET", &item.href, Vec::new()),
            );
        }
    }
    // every MCP method, every tool and every resource, over HTTP
    let rpc = |method: &str, params: Value| {
        Request::bind(
            HttpMethod::Post,
            "/mcp",
            &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
        )
    };
    for method in crate::mcp::protocol::METHODS {
        ask(format!("mcp {method}"), rpc(method, json!({})));
    }
    let surface = Surface::new(Arc::new(ctx.clone()));
    for tool in surface.tools().iter() {
        ask(
            format!("mcp tool {}", tool.name),
            rpc("tools/call", json!({ "name": tool.name, "arguments": {} })),
        );
    }
    for resource in surface.resources().iter() {
        ask(
            format!("mcp resource {}", resource.uri),
            rpc("resources/read", json!({ "uri": resource.uri })),
        );
        ask(
            format!("object {}", resource.uri),
            Request::bind(
                HttpMethod::Get,
                "/api/v1/object",
                &json!({ "uri": resource.uri }),
            ),
        );
        ask(
            format!("cockpit object {}", resource.uri),
            Request::bind(
                HttpMethod::Get,
                "/cockpit/object",
                &json!({ "uri": resource.uri }),
            ),
        );
    }
    out
}

/// `req` from `address`, with `headers` added.
fn from(address: &str, req: &Request, headers: &[(&str, &str)]) -> Request {
    let mut all = req.headers.clone();
    all.extend(headers.iter().map(|(n, v)| (n.to_string(), v.to_string())));
    req.clone()
        .with_headers(all)
        .with_remote(Some(address.parse().expect("an address")))
}

/// What a stranger reached: the capabilities whose route answered it, and every other
/// request of the inventory that was answered anything but the gate's 401.
fn strangers_reach(
    router: &Router,
    ctx: &Context,
    address: &str,
    headers: &[(&str, &str)],
) -> (Vec<String>, Vec<String>) {
    // a set: one capability may be named by several requests of the inventory
    let mut open = std::collections::BTreeSet::new();
    let mut leaked = Vec::new();
    for asked in inventory(ctx) {
        let r = router.handle(&from(address, &asked.req, headers));
        if r.status == 401 {
            let body: Value = serde_json::from_str(&r.body.text()).unwrap_or(Value::Null);
            assert_eq!(body["error"]["code"], "unauthorized", "{}", asked.what);
            assert!(
                body["error"]["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("another host")),
                "{}: a 401 says why: {body}",
                asked.what
            );
            continue;
        }
        let capability = HttpMethod::parse(&asked.req.method)
            .and_then(|m| ctx.registry.by_http(m, &asked.req.path));
        match capability {
            Some(c) => {
                open.insert(c.id.as_str().to_string());
            }
            None => leaked.push(format!("{} answered {}", asked.what, r.status)),
        }
    }
    (open.into_iter().collect(), leaked)
}

/// A router over `ctx` with every surface this process can serve, judged by `access`.
fn router(ctx: &Arc<Context>, access: Access) -> Router {
    Router::new(Arc::clone(ctx), "test")
        .with_access(access)
        .with_mcp(Arc::new(McpEndpoint::new(
            Arc::clone(ctx),
            "test",
            "http://127.0.0.1:0".into(),
        )))
        .with_cockpit(None)
        .with_ui(None)
}

fn with_token() -> Access {
    Access::with_token(Some(TOKEN)).expect("a token of the minimum length")
}

/// The inventory is the whole of what is served: a walk over a handful of paths would prove
/// nothing about the rest.
#[test]
fn the_inventory_covers_every_kind_of_surface() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = repo.context().expect("a context");
    let walked = inventory(&ctx);
    for kind in [
        "route ",
        "surface ",
        "ui ",
        "cockpit ",
        "mcp initialize",
        "mcp tools/call",
        "mcp resources/read",
        "mcp tool ",
        "mcp resource ",
        "object ",
    ] {
        assert!(
            walked.iter().any(|a| a.what.starts_with(kind)),
            "the inventory holds no {kind}"
        );
    }
    let routes = ctx
        .registry
        .iter()
        .filter(|c| c.exposure.http.is_some())
        .count();
    assert!(walked.len() > routes, "{} requests", walked.len());
}

/// A stranger reaches the allowlist and nothing else, from every kind of address, whether
/// the router holds a token it does not present or none at all, and whether the request came
/// straight or through a proxy on this machine that said so.
#[test]
fn the_boundary_admits_a_stranger_only_the_allowlist() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = repo.context().expect("a context");
    let forwarded = [("X-Forwarded-For", STRANGER)];
    let cases: [Arrival; 5] = [
        ("no token configured", Access::default(), STRANGER, &[]),
        ("a token not presented", with_token(), "192.168.100.30", &[]),
        (
            "a wrong token",
            with_token(),
            "2001:db8::1",
            &[("Authorization", "Bearer wrong")],
        ),
        (
            "a proxy on this machine",
            with_token(),
            "127.0.0.1",
            &forwarded,
        ),
        (
            "behind an ingress, from loopback",
            Access::declared(
                Some(TOKEN),
                &RemoteCallers {
                    reads: RemoteReads::Token,
                    reason: Some("test".into()),
                },
                true,
            )
            .expect("behind an ingress the token is ignored"),
            "127.0.0.1",
            &[("Authorization", &*format!("Bearer {TOKEN}"))],
        ),
    ];
    for (case, access, address, headers) in cases {
        let router = router(&ctx, access);
        let (open, leaked) = strangers_reach(&router, &ctx, address, headers);
        assert_eq!(open, ALLOWLIST, "{case}: what a stranger reaches");
        assert!(leaked.is_empty(), "{case}: {leaked:#?}");
    }
}

/// This machine is answered as before: no request of the inventory meets the gate. A route
/// is asked with a method no route serves, so the gate's decision is shown without running
/// every handler of the registry.
#[test]
fn this_machine_meets_no_gate() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = repo.context().expect("a context");
    let router = router(&ctx, with_token());
    for asked in inventory(&ctx) {
        let req = if asked.what.starts_with("route ") {
            Request::parse_target("PUT", &asked.req.path, Vec::new())
        } else {
            asked.req.clone()
        };
        for address in ["127.0.0.1", "::1"] {
            let r = router.handle(&from(address, &req, &[]));
            assert_ne!(
                r.status,
                401,
                "{} from {address}: {}",
                asked.what,
                r.body.text()
            );
        }
    }
    // and a request built in this process has no peer at all
    let r = router.handle(&Request::parse_target(
        "GET",
        "/api/v1/repository",
        Vec::new(),
    ));
    assert_eq!(r.status, 200, "{}", r.body.text());
}

/// Behind the gate, a holder of the token is refused every capability its policy keeps from
/// a caller beyond loopback, by every path that reaches one: its route, its tool, its
/// resource, `/api/v1/object`, a capability asked in-process and a screen's source.
#[test]
fn a_token_holder_reads_no_local_only_capability_through_any_surface() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = repo.context().expect("a context");
    let router = router(&ctx, with_token());
    let bearer = format!("Bearer {TOKEN}");
    let holder = [("Authorization", bearer.as_str())];
    let surface = Surface::new(Arc::clone(&ctx));
    let remote = ctx.for_remote();
    let forbidden = |what: &str, e: &str| {
        assert!(
            e.contains("only to a caller on this machine") || e.contains("changes something"),
            "{what}: {e}"
        );
    };
    let mut refused = Vec::new();
    for c in ctx.registry.iter().filter(|c| !c.execution.admits_remote()) {
        let id = c.id.as_str();
        if let Some(http) = &c.exposure.http {
            let r = router.handle(&from(
                STRANGER,
                &Request::bind(http.method, &http.path, &json!({})),
                &holder,
            ));
            assert_eq!(r.status, 403, "{id}: {}", r.body.text());
            forbidden(id, &r.body.text());
        }
        if let Some(tool) = c.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref()) {
            match surface.call_from(tool, &json!({}), &crate::capability::Caller::Remote) {
                Ok(crate::mcp::surface::ToolOutcome::Refused { code, reason }) => {
                    assert_eq!(code, "forbidden", "{id}");
                    forbidden(id, &reason);
                }
                other => panic!("{id}: tool {tool} answered a caller on another host: {other:?}"),
            }
        }
        match remote.execute(id, json!({})) {
            Err(CapabilityError::Forbidden(e)) => forbidden(id, &e),
            other => panic!("{id} answered in-process for a caller on another host: {other:?}"),
        }
        let leaked: &'static str = Box::leak(id.to_string().into_boxed_str());
        let answer = crate::ui::source::ask_input(&remote, leaked, json!({}));
        match &answer.value {
            Err(e) => forbidden(id, e),
            Ok(v) => panic!("{id}: a screen read it for a caller on another host: {v}"),
        }
        refused.push(id.to_string());
    }
    for named in [
        "blackboard.snapshot",
        "observatory.capture",
        "observatory.events",
        "executions.list",
        "mesh.status",
    ] {
        assert!(
            refused.iter().any(|r| r == named),
            "{named} is refused: {refused:?}"
        );
    }
    // every resource whose capability is local-only, by MCP and by the object routes
    let mut resources = 0;
    for resource in surface.resources().iter() {
        let Some((c, _)) = ctx.registry.by_mcp_uri(&resource.uri) else {
            continue;
        };
        if c.execution.admits_remote() {
            continue;
        }
        match surface.read_from(&resource.uri, &crate::capability::Caller::Remote) {
            Err(crate::mcp::surface::SurfaceError::Forbidden(e)) => forbidden(&resource.uri, &e),
            Err(e) => panic!("{}: {e}", resource.uri),
            Ok(_) => panic!("{} was read by a caller on another host", resource.uri),
        }
        assert!(
            surface
                .read_from(&resource.uri, &crate::capability::Caller::Local)
                .is_ok(),
            "{}",
            resource.uri
        );
        let object = router.handle(&from(
            STRANGER,
            &Request::bind(
                HttpMethod::Get,
                "/api/v1/object",
                &json!({ "uri": resource.uri }),
            ),
            &holder,
        ));
        assert_eq!(
            object.status,
            403,
            "{}: {}",
            resource.uri,
            object.body.text()
        );
        resources += 1;
    }
    assert!(
        resources >= 2,
        "majordomus://mesh and majordomus://executions at least"
    );
    // the MCP protocol answers resources/read for a session from another host the same way
    let mut session = crate::mcp::Server::new(Surface::new(Arc::clone(&ctx)), "test");
    session.set_caller(crate::capability::Caller::Remote);
    let answer = session.handle(json!({
        "jsonrpc": "2.0", "id": 7, "method": "resources/read",
        "params": { "uri": "majordomus://mesh" }
    }));
    let text = answer
        .map(|r| r.into_value().to_string())
        .unwrap_or_default();
    assert!(text.contains("forbidden"), "{text}");
}

/// Readiness tells a platform it is ready and which build answers, and a caller on another
/// host nothing of the mesh.
#[test]
fn readiness_tells_a_remote_caller_nothing_of_the_mesh() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = repo.context().expect("a context");
    let remote = crate::capability::builtin::health::readiness_report(&ctx.for_remote());
    assert!(remote.mesh.is_none());
    assert!(remote.capabilities > 0);
}

/// `dummy.unlisted`: a read nobody added to the allowlist.
fn unlisted() -> Executable {
    capability! {
        id: "dummy.unlisted", title: "Unlisted", description: "A route added later.",
        input: Empty, output: Value,
        stability: Stability::Experimental,
        exposure: Exposure { mcp: None, http: crate::capability::builtin::get("/api/v1/dummy/unlisted"), cli: None },
        tags: [],
        handler: answer,
    }
}

/// `dummy.self_opened`: a command that opens itself to strangers by declaring a signed input,
/// without the allowlist changing.
fn self_opened() -> Executable {
    capability! {
        id: "dummy.self_opened", kind: crate::capability::CapabilityKind::Command,
        title: "Self-opened", description: "Opens itself.",
        input: Empty, output: Value,
        stability: Stability::Experimental,
        exposure: Exposure { mcp: None, http: crate::capability::builtin::post("/api/v1/dummy/opened"), cli: None },
        tags: [],
        handler: answer,
    }
    .authenticates_its_input()
}

/// `dummy.local`: what only this machine reads.
fn local() -> Executable {
    capability! {
        id: "dummy.local", title: "Local", description: "This machine's state.",
        input: Empty, output: Value,
        stability: Stability::Experimental,
        exposure: Exposure::default(),
        tags: [],
        handler: secret,
    }
    .reads_only_locally()
}

/// `dummy.embeds`: a read any caller may make, which embeds `dummy.local` when it may.
fn embeds() -> Executable {
    capability! {
        id: "dummy.embeds", title: "Embeds", description: "Embeds what it may read.",
        input: Empty, output: Value,
        stability: Stability::Experimental,
        exposure: Exposure::default(),
        tags: [],
        handler: embedding,
    }
}

fn answer(_: &Context, _: Empty) -> Result<Value, CapabilityError> {
    Ok(json!({ "answered": true }))
}

fn secret(_: &Context, _: Empty) -> Result<Value, CapabilityError> {
    Ok(json!("this machine's secret"))
}

fn embedding(ctx: &Context, _: Empty) -> Result<Value, CapabilityError> {
    Ok(json!({ "embedded": ctx.execute("dummy.local", json!({})).ok() }))
}

/// The registry this process serves, with `extra` beside it.
fn context_with(repo: &SyntheticRepository, extra: Vec<Executable>) -> Arc<Context> {
    let index = repo.index().expect("an index");
    let registry = CapabilityRegistry::builder()
        .with_modules(crate::capability::builtin::modules())
        .with_builtin(extra)
        .with_index(&index)
        .build()
        .expect("a registry");
    Arc::new(Context::new(Arc::new(index), Arc::new(registry)))
}

/// A route added to the registry that nobody allowlisted is refused a stranger by default,
/// and a capability that opens itself is caught by the walk: the allowlist test fails.
#[test]
fn a_route_nobody_allowlisted_is_refused_and_one_that_opens_itself_fails_the_walk() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = context_with(&repo, vec![unlisted(), self_opened()]);
    let router = router(&ctx, with_token());
    let r = router.handle(&from(
        STRANGER,
        &Request::parse_target("GET", "/api/v1/dummy/unlisted", Vec::new()),
        &[],
    ));
    assert_eq!(r.status, 401, "{}", r.body.text());
    // the same route answers this machine, and a holder of the token
    let local = router.handle(&from(
        "127.0.0.1",
        &Request::parse_target("GET", "/api/v1/dummy/unlisted", Vec::new()),
        &[],
    ));
    assert_eq!(local.status, 200, "{}", local.body.text());
    let (open, leaked) = strangers_reach(&router, &ctx, STRANGER, &[]);
    assert!(leaked.is_empty(), "{leaked:#?}");
    assert_ne!(
        open, ALLOWLIST,
        "the walk must fail when a capability opens itself"
    );
    assert!(open.iter().any(|o| o == "dummy.self_opened"), "{open:?}");
    assert!(!open.iter().any(|o| o == "dummy.unlisted"), "{open:?}");
}

/// A capability that embeds what only this machine reads embeds it for this machine alone:
/// the answer made for a caller on another host is computed as that caller and never read
/// from the cache a local call filled, through the executor or a screen's reading.
#[test]
fn an_answer_made_for_this_machine_never_reaches_a_caller_on_another_host() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = context_with(&repo, vec![local(), embeds()]);
    let mine = ctx
        .execute("dummy.embeds", json!({}))
        .expect("this machine reads it");
    assert_eq!(mine["embedded"], json!("this machine's secret"));
    let theirs = ctx
        .for_remote()
        .execute("dummy.embeds", json!({}))
        .expect("a caller on another host reads the rest");
    assert_eq!(theirs["embedded"], Value::Null, "{theirs}");
    let read = crate::capability::readings::read(
        &ctx.for_remote(),
        "dummy.embeds",
        json!({}),
        crate::capability::readings::Patience::WAIT,
    );
    assert_eq!(read.value.expect("read")["embedded"], Value::Null);
    assert!(matches!(
        ctx.for_remote().execute("dummy.local", json!({})),
        Err(CapabilityError::Forbidden(_))
    ));
    assert!(ctx.for_remote().is_remote() && !ctx.is_remote());
    // an id the registry does not hold is the executor's to answer, for any caller
    assert!(matches!(
        ctx.for_remote().execute("dummy.nothing", json!({})),
        Err(CapabilityError::NotFound(_))
    ));
}

/// The opening of remote reads is the policy's, read with the process's own environment:
/// behind an ingress nothing is opened, and with nothing declared nothing is.
#[test]
fn the_declaration_decides_and_an_ingress_closes() {
    let declared = Access::from_declaration(&RemoteCallers::default(), true)
        .expect("behind an ingress there is nothing to refuse");
    assert!(!declared.configured());
    let open = RemoteCallers {
        reads: RemoteReads::Token,
        reason: Some("test".into()),
    };
    assert!(!Access::declared(None, &open, false).unwrap().configured());
    let err = Access::declared(Some(TOKEN), &RemoteCallers::default(), false).unwrap_err();
    assert!(err.contains("remote_callers.reads"), "{err}");
    let silent = RemoteCallers {
        reads: RemoteReads::Token,
        reason: None,
    };
    assert!(Access::declared(Some(TOKEN), &silent, false)
        .unwrap_err()
        .contains("without a reason"));
}

// I5177: a principal an edge delivered is decided by its grant, in the one place every call
// reaches (`Context::admits`), whichever transport brought it and however deep it is nested.

/// `dummy.write`: a command, routed over HTTP and offered as an MCP tool.
fn write() -> Executable {
    capability! {
        id: "dummy.write", kind: crate::capability::CapabilityKind::Command,
        title: "Write", description: "Changes something.",
        input: Empty, output: Value,
        stability: Stability::Experimental,
        exposure: Exposure {
            mcp: Some(crate::capability::model::McpExposure {
                tool: Some("majordomus_dummy_write".into()),
                resource: None,
            }),
            http: crate::capability::builtin::post("/api/v1/dummy/write"),
            cli: None,
        },
        tags: [],
        handler: answer,
    }
}

fn granted(ctx: &Context, principal: &str, ids: &[&str]) -> Context {
    use crate::capability::{Caller, Grant};
    ctx.for_authority(&Caller::Granted(Arc::new(Grant::new(
        principal,
        ids.iter().copied(),
    ))))
}

/// Through the executor: a granted principal reads what a caller on another host reads,
/// runs what its grant names, and nothing else, nested calls included; and what one grant
/// was answered never reaches another from the cache.
#[test]
fn a_granted_principal_runs_its_grant_and_nothing_else_however_deep_the_call() {
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = context_with(&repo, vec![local(), embeds(), write()]);
    let owner = granted(&ctx, "owner", &["dummy.write", "dummy.local"]);
    let reader = granted(&ctx, "reader", &[]);
    assert!(
        owner.is_remote() && reader.is_remote(),
        "never this machine"
    );
    // the wider grant first, so a shared cache entry would hand it to the narrower one
    let wide = owner.execute("dummy.embeds", json!({})).expect("a read");
    assert_eq!(wide["embedded"], json!("this machine's secret"), "{wide}");
    let narrow = reader.execute("dummy.embeds", json!({})).expect("a read");
    assert_eq!(
        narrow["embedded"],
        Value::Null,
        "nested and ungranted: {narrow}"
    );
    let remote = ctx.for_remote().execute("dummy.embeds", json!({})).unwrap();
    assert_eq!(remote["embedded"], Value::Null, "{remote}");
    // a mutation the grant names runs; one it does not is refused, naming the principal
    assert_eq!(
        owner.execute("dummy.write", json!({})).unwrap()["answered"],
        true
    );
    match reader.execute("dummy.write", json!({})) {
        Err(CapabilityError::Forbidden(m)) => {
            assert!(m.contains("not granted to 'reader'"), "{m}")
        }
        other => panic!("a mutation outside the grant ran: {other:?}"),
    }
    assert!(matches!(
        reader.execute("dummy.local", json!({})),
        Err(CapabilityError::Forbidden(_))
    ));
    assert!(owner.execute("dummy.local", json!({})).is_ok());
    // what the registry does not hold is the executor's to answer, for every caller
    assert!(matches!(
        reader.execute("dummy.nothing", json!({})),
        Err(CapabilityError::NotFound(_))
    ));
}

/// A request an edge delivered, signed by a trusted edge and verified by this origin: one
/// capability meets one decision over REST, MCP `tools/call` and `executions.start`, the
/// principal is never this machine, the access token's gate does not stand in for the grant,
/// and the edge's own tailnet address without a context is a stranger.
#[test]
fn one_capability_one_decision_on_every_projection_through_an_edge() {
    use crate::edge::context::{claims, Minter, TEST_SEED};
    use crate::edge::origin::OriginTrust;
    use crate::edge::{CONTEXT_HEADER, REQUEST_ID_HEADER};

    const EDGE: &str = "100.64.0.9";
    let repo = SyntheticRepository::small().expect("a repository");
    let ctx = context_with(&repo, vec![write(), local()]);
    let dir = tempfile::tempdir().unwrap();
    let minter = Minter::from_seed_hex(TEST_SEED).unwrap();
    let file = dir.path().join("trust.json");
    let mcp = ["mcp:initialize", "mcp:notifications/initialized"];
    let reads = ["repository.info", "dummy.local"];
    let owner: Vec<&str> = [&mcp[..], &reads[..], &["dummy.write", "executions.start"]].concat();
    let reader: Vec<&str> = [&mcp[..], &reads[..]].concat();
    std::fs::write(
        &file,
        json!({
            "schema": "majordomus/edge-trust/v1",
            "audience": "test-origin",
            "edges": [{ "id": "test-edge", "public_key": minter.public_hex() }],
            "grants": { "owner": owner, "reader": reader },
            "journal": dir.path().join("journal.jsonl"),
        })
        .to_string(),
    )
    .unwrap();
    let trust = OriginTrust::from_file(&file).expect("a trust file");
    let router = router(&ctx, Access::default()).with_edge_trust(Some(Arc::new(trust)));
    let seq = std::sync::atomic::AtomicU64::new(0);
    let send = |principal: &str, method: &str, target: &str, body: Value, session: Option<&str>| {
        let body = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        let mut c = claims(&format!(
            "r-{}",
            seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        c.principal = principal.into();
        c.method = method.into();
        c.target = target.into();
        c.body_sha256 = crate::edge::sha256(&body);
        let mut headers = vec![
            (CONTEXT_HEADER.to_string(), minter.mint(&c)),
            (REQUEST_ID_HEADER.to_string(), c.request_id.clone()),
            ("Content-Type".to_string(), "application/json".to_string()),
            (
                "Accept".to_string(),
                "application/json, text/event-stream".to_string(),
            ),
        ];
        if let Some(id) = session {
            headers.push(("Mcp-Session-Id".to_string(), id.to_string()));
        }
        router.handle(
            &Request::parse_target(method, target, body)
                .with_headers(headers)
                .with_remote(Some(EDGE.parse().unwrap())),
        )
    };
    // REST: a granted read answers; a mutation answers only where it is granted
    let r = send("reader", "GET", "/api/v1/repository", Value::Null, None);
    assert_eq!(r.status, 200, "{}", r.body.text());
    let r = send("reader", "POST", "/api/v1/dummy/write", json!({}), None);
    assert_eq!(r.status, 403, "{}", r.body.text());
    let r = send("owner", "POST", "/api/v1/dummy/write", json!({}), None);
    assert_eq!(r.status, 200, "{}", r.body.text());
    // executions.start: the reader's grant does not name it, and the owner's names the
    // capability it would start; neither starts what its grant does not name
    let start = json!({ "capability": "dummy.write", "input": {} });
    let r = send(
        "reader",
        "POST",
        "/api/v1/executions/start",
        start.clone(),
        None,
    );
    assert_eq!(r.status, 403, "{}", r.body.text());
    let r = send("owner", "POST", "/api/v1/executions/start", start, None);
    assert!(r.status < 300, "{}", r.body.text());
    // MCP tools/call: the same decision as the route
    let mcp_call = |principal: &str| {
        let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": { "name": "edge-test", "version": "1" } } });
        let r = send(principal, "POST", "/mcp", init, None);
        assert_eq!(r.status, 200, "{}", r.body.text());
        let session = r
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("mcp-session-id"))
            .map(|(_, v)| v.clone())
            .expect("a session");
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        send(principal, "POST", "/mcp", note, Some(&session));
        let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "majordomus_dummy_write", "arguments": {} } });
        send(principal, "POST", "/mcp", call, Some(&session))
    };
    let r = mcp_call("reader");
    assert_eq!(
        r.status,
        403,
        "the reader's grant names no such tool: {}",
        r.body.text()
    );
    let r = mcp_call("owner");
    assert_eq!(r.status, 200, "{}", r.body.text());
    assert!(
        r.body.text().contains("\"isError\":false"),
        "{}",
        r.body.text()
    );
    // the edge's own address, with no context, is a stranger: the access gate answers it
    let bare = router.handle(&from(
        EDGE,
        &Request::parse_target("GET", "/api/v1/repository", Vec::new()),
        &[],
    ));
    assert_eq!(bare.status, 401, "{}", bare.body.text());
}
