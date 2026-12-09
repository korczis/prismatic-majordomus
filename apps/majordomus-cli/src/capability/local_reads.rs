//! The contract of ADR 0220 decision 4, walked from the registry: a caller on another host
//! reads the repository and liveness, and nothing of what works or runs on this machine.
//!
//! Two walks, so that nothing is listed by hand. The first takes every capability declared
//! local-only and asks for it on every path a caller has. The second puts a word into the
//! peer board, the mesh journal and the execution store, reads every public capability and
//! every page — on this machine first, so that whatever is remembered is remembered — and
//! finds that word in no answer given to another host. A capability, a projection or a page
//! added tomorrow is walked with no edit here.

use std::sync::Arc;

use serde_json::{json, Value};

use super::{BenchmarkPolicy, CaseContext, Context, Effect};
use crate::http::{Request, Router};
use crate::mcp::protocol::Server;
use crate::mcp::Surface;

const REMOTE: &str = "203.0.113.9";
const LOCAL: &str = "127.0.0.1";
/// The word only a caller on this machine may be answered with.
const WORD: &str = "zq-working-state";

fn fixture() -> (crate::synthetic::SyntheticRepository, Arc<Context>) {
    let repo = crate::synthetic::SyntheticRepository::small().expect("a synthetic repository");
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(repo.root())
        .status()
        .expect("git");
    assert!(git.success());
    let ctx = repo.context().expect("a context");
    (repo, ctx)
}

fn ask(router: &Router, from: &str, req: Request) -> (u16, String) {
    let response = router.handle(&req.with_remote(Some(from.parse().expect("an address"))));
    (response.status, response.body.text().to_string())
}

/// One JSON-RPC request, as the transport hands it over after reading the caller's address.
fn rpc(server: &mut Server, remote: bool, method: &str, params: Value) -> Value {
    server.set_remote(remote);
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    server
        .handle(message)
        .expect("a request is answered")
        .into_value()
}

/// Whether an answer of any transport is the refusal `forbidden`.
fn forbidden(answer: &Value) -> bool {
    answer["error"]["code"] == json!("forbidden")
        || answer["error"]["code"] == json!(-32003)
        || answer["result"]["_meta"]["majordomus"]["error"]["code"] == json!("forbidden")
}

/// Every path `id` has for a caller `from`, with what it answered.
fn paths(
    ctx: &Arc<Context>,
    router: &Router,
    server: &mut Server,
    id: &str,
    remote: bool,
) -> Vec<(String, Value)> {
    let from = if remote { REMOTE } else { LOCAL };
    let c = ctx.registry.get(id).expect("a capability");
    let http = |req: Request| {
        let (_, body) = ask(router, from, req);
        serde_json::from_str(&body).unwrap_or(Value::Null)
    };
    let mut out = Vec::new();
    if let Some(h) = &c.exposure.http {
        out.push((
            format!("{} {}", h.method.as_str(), h.path),
            http(Request::bind(h.method, &h.path, &json!({}))),
        ));
    }
    let mcp = c.exposure.mcp.as_ref();
    if let Some(tool) = mcp.and_then(|m| m.tool.as_deref()) {
        let params = json!({ "name": tool, "arguments": {} });
        out.push((tool.into(), rpc(server, remote, "tools/call", params)));
    }
    if let Some(resource) = mcp.and_then(|m| m.resource.as_ref()) {
        let input = json!({ "uri": resource.uri });
        let get = ctx.registry.get("objects.get").expect("objects.get");
        let h = get.exposure.http.as_ref().expect("its route");
        let tool = get.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref());
        out.push((
            format!("{} {}", h.path, resource.uri),
            http(Request::bind(h.method, &h.path, &input)),
        ));
        let params = json!({ "name": tool.expect("its tool"), "arguments": input });
        out.push((
            format!("objects.get {}", resource.uri),
            rpc(server, remote, "tools/call", params),
        ));
        out.push((
            format!("resources/read {}", resource.uri),
            rpc(server, remote, "resources/read", input),
        ));
    }
    out
}

/// Every capability declared local-only is refused to a caller on another host by every
/// projection it has and by every way a handler or a page asks for it; one with a resource,
/// which reads with no input, answers this machine on each of them.
#[test]
fn every_local_only_read_is_refused_on_every_path() {
    let (_repo, ctx) = fixture();
    let router = Router::new(Arc::clone(&ctx), "test");
    let mut server = Server::new(Surface::new(Arc::clone(&ctx)), "test");
    let local_only: Vec<String> = ctx
        .registry
        .iter()
        .filter(|c| c.execution.local_only)
        .map(|c| c.id.to_string())
        .collect();
    let remote = ctx.seen_from(true);
    let mut with_a_resource = 0;
    for id in &local_only {
        for (path, answer) in paths(&ctx, &router, &mut server, id, true) {
            assert!(
                forbidden(&answer),
                "{id} answered another host on {path}: {answer}"
            );
        }
        for (way, refused) in [
            ("execute", remote.execute(id, json!({}))),
            ("execute_observed", remote.execute_observed(id, json!({}))),
        ] {
            let e = refused.expect_err(way);
            assert_eq!(e.code(), "forbidden", "{id} {way}");
            assert!(e.to_string().contains("only a caller on this machine"));
        }
        let read = remote.read(id, json!({})).value.expect_err("a page's read");
        assert!(read.starts_with("forbidden"), "{id}: {read}");
        let c = ctx.registry.get(id).expect("a capability");
        assert!(ctx.admit(c).is_ok(), "{id} is refused to this machine");
        if c.exposure
            .mcp
            .as_ref()
            .is_some_and(|m| m.resource.is_some())
        {
            with_a_resource += 1;
            for (path, answer) in paths(&ctx, &router, &mut server, id, false) {
                let answered = answer.is_object()
                    && answer.get("error").is_none()
                    && answer["result"]["isError"] != json!(true);
                assert!(answered, "{id} refused this machine on {path}: {answer}");
            }
        }
    }
    assert!(
        with_a_resource > 0,
        "no local-only read is a resource: {local_only:?}"
    );
    for id in [
        "blackboard.snapshot",
        "brief.session",
        "episodes.list",
        "guard.edit",
        "observatory.capture",
        "observatory.events",
        "proceed.plan",
        "proceed.step",
        "worktree.liveness",
    ] {
        assert!(
            local_only.iter().any(|l| l == id),
            "{id} answers from what works on this machine and is not local-only"
        );
    }
}

/// [`WORD`] as a worker's announcement, a mesh claim that names an issue, and an execution.
fn populate(ctx: &Context) {
    let peer = ctx.peers.attach(crate::peers::Transport::Http);
    ctx.peers
        .announce(&peer, WORD, vec![WORD.into()])
        .expect("announced");
    let cooperation = crate::mesh::testing::cooperation();
    let session = crate::mesh::journal::SessionInfo {
        session: WORD.into(),
        client: "test".into(),
        ..Default::default()
    };
    cooperation
        .claim(
            &session,
            vec![WORD.into()],
            Some(WORD.into()),
            crate::mesh::journal::ClaimMode::Exclusive,
            Some("I0001".into()),
        )
        .expect("claimed");
    crate::mesh::testing::attach(ctx, cooperation);
    ctx.executions.store().create(
        crate::execution::ExecutionId::fresh(),
        WORD,
        WORD,
        json!({ "label": WORD }),
        true,
        crate::execution::Actor::of(crate::execution::ActorKind::Internal),
        crate::execution::RepositoryRef {
            name: "fixture".into(),
            id: "fixture".into(),
            branch: None,
        },
    );
}

/// No public read and no page gives a caller on another host what a peer announced, what the
/// mesh holds claimed or what runs here, and none does so because this machine asked first.
#[test]
fn no_public_read_or_page_carries_the_working_state_to_another_host() {
    let (_repo, ctx) = fixture();
    populate(&ctx);
    let remote = ctx.seen_from(true);
    let cases = CaseContext { index: &ctx.index };
    let mut told_here = Vec::new();
    for c in ctx.registry.iter() {
        let measured = matches!(
            c.benchmark,
            BenchmarkPolicy::Required | BenchmarkPolicy::RequiredWhen { .. }
        );
        if !c.execution.admits_remote() || c.execution.effect != Effect::Read || !measured {
            continue;
        }
        let Some(provider) = ctx.registry.cases(c.id.as_str()) else {
            continue;
        };
        for case in provider(&cases) {
            let id = c.id.as_str();
            let here = ctx.execute(id, case.input.clone());
            if here.is_ok_and(|v| v.to_string().contains(WORD)) {
                told_here.push(id.to_string());
            }
            let there = match remote.execute(id, case.input) {
                Ok(v) => v.to_string(),
                Err(e) => e.to_string(),
            };
            assert!(
                !there.contains(WORD),
                "{id} ({}) tells another host: {there}",
                case.name
            );
        }
    }
    assert!(
        told_here.iter().any(|id| id == "intent_realization.work"),
        "the walk reads nothing that carries the word on this machine: {told_here:?}"
    );

    let router = Router::new(Arc::clone(&ctx), "test")
        .with_ui(None)
        .with_cockpit(None);
    let routes = crate::ui::SCREENS
        .iter()
        .map(|s| s.route)
        .chain(crate::ui::PANELS.iter().copied())
        .chain(crate::cockpit::static_routes().into_iter().map(|(r, _)| r));
    let mut drawn_here = Vec::new();
    for route in routes {
        let page = || Request::parse_target("GET", route, Vec::new());
        let (_, here) = ask(&router, LOCAL, page());
        if here.contains(WORD) {
            drawn_here.push(route);
        }
        let (status, there) = ask(&router, REMOTE, page());
        assert!(!there.contains(WORD), "{route} shows another host: {there}");
        let refused_whole = Router::LOCAL_ONLY_PAGES.contains(&route);
        assert_eq!(status == 403, refused_whole, "{route} answered {status}");
    }
    for route in ["/ui/command", "/ui/peers", "/cockpit/executions"] {
        assert!(
            drawn_here.contains(&route),
            "{route} does not show this machine its own state: {drawn_here:?}"
        );
    }
}

/// The joined reads say that a part was withheld; they do not answer as though it were empty.
#[test]
fn a_public_read_says_what_it_withheld() {
    let (_repo, ctx) = fixture();
    populate(&ctx);
    let work = |ctx: &Context| {
        ctx.execute("intent_realization.work", json!({}))
            .expect("the work")
            .to_string()
    };
    assert!(work(&ctx).contains(WORD));
    assert!(!work(&ctx).contains("peer_claims_withheld"));
    let there = work(&ctx.seen_from(true));
    assert!(!there.contains(WORD) && there.contains("peer_claims_withheld"));
    assert!(there.contains(super::handler::WITHHELD));
}

/// A page's remembered reading is kept per caller: what this machine read is not handed to
/// another host, and a refusal another host met is not handed to this machine.
#[test]
fn a_remembered_reading_belongs_to_where_it_was_asked_from() {
    let (_repo, ctx) = fixture();
    let remote = ctx.seen_from(true);
    let ask = |c: &Context| c.read("executions.list", json!({})).value;
    assert!(ask(&remote).is_err());
    assert!(ask(&ctx).is_ok());
    assert!(ask(&remote).is_err());
    // the repository moves, as a write of this process moves it, and the caller that notices
    // is on another host: this machine's reading is still taken as this machine's
    ctx.executor.count_write();
    assert!(remote.read("repository.info", json!({})).value.is_ok());
    assert!(ask(&ctx).is_ok());
}
