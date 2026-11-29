//! Property-based guarantees over generated inputs, driven by the registry: for every
//! executable, one strategy (its input type's benchmark cases widened with domain values)
//! feeds every property. Cache semantics (off, cold and warm agree; a hit runs no
//! handler), canonical input normalisation (key order never matters), transport
//! equivalence (direct, HTTP and MCP answer the same data for the same input, or fail
//! the same way), projection determinism (two registries over one repository project the
//! same bytes), and duplicate detection (any composition that repeats an id is refused,
//! naming both parties). No property names a capability.

mod common;

use std::sync::Arc;

use majordomus_cli::bench::BenchmarkProjection;
use majordomus_cli::capability::executor::canonical_json;
use majordomus_cli::capability::{
    builtin, CachePolicy, CapabilityError, CapabilityKind, CapabilityRegistry, CaseContext,
    Context, Provenance, RegistryError,
};
use majordomus_cli::http::{openapi, Request, Router};
use majordomus_cli::mcp::{Server, Surface};
use majordomus_cli::peers::Transport;
use majordomus_cli::perf::COUNTERS;
use majordomus_cli::synthetic::{Shape, SyntheticRepository};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseResult, TestRunner};
use serde_json::{json, Map, Value};

/// One context shared by the properties of this file: a synthetic repository of a fixed
/// shape (the properties concern the executor and the projections, not the layer), made a
/// git work tree as every checkout is. A `Checkout`-cached capability is keyed by the
/// checkout's git fingerprint and, where git cannot give one, is never cached (I4827); the
/// cache property would otherwise judge such a capability outside the only place it caches.
fn shared() -> Arc<Context> {
    static CTX: std::sync::OnceLock<(SyntheticRepository, Arc<Context>)> =
        std::sync::OnceLock::new();
    CTX.get_or_init(|| {
        let repo = SyntheticRepository::new(Shape {
            rules: 12,
            prompts: 2,
            documents: 4,
            body_lines: 6,
        })
        .expect("synthetic repository");
        work_tree(repo.root());
        let ctx = repo.context().expect("context");
        (repo, ctx)
    })
    .1
    .clone()
}

/// Make `root` a git work tree that leaves `.ai/local/` out, as a checkout's own ignore
/// rules do: what this process writes there is no change of the checkout.
fn work_tree(root: &std::path::Path) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["init", "-q"])
        .status()
        .expect("git runs");
    assert!(status.success(), "git init {}", root.display());
    let exclude = root.join(".git/info/exclude");
    let mut text = std::fs::read_to_string(&exclude).unwrap_or_default();
    text.push_str("\n.ai/local/\n");
    std::fs::create_dir_all(exclude.parent().expect("a parent")).expect("the info directory");
    std::fs::write(&exclude, text).expect("the exclude file");
}

/// The counters are process-wide and the context is shared; the properties take turns.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A strategy over inputs of one executable: its benchmark cases, plus domain values for
/// the fields the shipped input types have (`query`, `kind`, `limit`, `uri`, `id`, `tag`,
/// `exposure`, `intent`, `scope`), plus shuffled key order.
fn input_strategy(ctx: &Arc<Context>, id: &str) -> BoxedStrategy<Value> {
    let cases: Vec<Value> = ctx
        .registry
        .cases(id)
        .map(|p| {
            p(&CaseContext { index: &ctx.index })
                .into_iter()
                .map(|c| c.input)
                .collect()
        })
        .unwrap_or_default();
    let kinds: Vec<String> = ctx.index.kinds().keys().map(|k| k.to_string()).collect();
    let uris: Vec<String> = ctx.index.objects.iter().map(|o| o.uri.clone()).collect();
    let ids: Vec<String> = ctx.registry.iter().map(|c| c.id.to_string()).collect();
    let (props, _) = ctx.registry.get(id).expect("executable").input.properties();
    let names: Vec<String> = props.into_iter().map(|(n, _)| n).collect();
    let field = move |name: String| -> BoxedStrategy<Option<Value>> {
        let kinds = kinds.clone();
        let uris = uris.clone();
        let ids = ids.clone();
        match name.as_str() {
            "query" => prop_oneof![
                3 => "[a-z]{1,8}".prop_map(Value::from),
                1 => Just(Value::from("rule")),
                1 => Just(Value::from("  ")),
            ]
            .prop_map(Some)
            .boxed(),
            "kind" => prop_oneof![
                2 => Just(None),
                2 => proptest::sample::select(kinds).prop_map(|k| Some(Value::from(k))),
                1 => "[a-z]{2,6}".prop_map(|k| Some(Value::from(k))),
            ]
            .boxed(),
            "limit" => prop_oneof![2 => Just(None), 3 => (0u64..300).prop_map(|l| Some(Value::from(l)))].boxed(),
            "uri" => prop_oneof![
                3 => proptest::sample::select(uris).prop_map(|u| Some(Value::from(u))),
                1 => "majordomus://[a-z]{3,6}/[a-z]{1,5}".prop_map(|u| Some(Value::from(u))),
            ]
            .boxed(),
            "id" => prop_oneof![
                3 => proptest::sample::select(ids).prop_map(|i| Some(Value::from(i))),
                1 => "[a-z]{2,5}\\.[a-z]{1,5}".prop_map(|i| Some(Value::from(i))),
            ]
            .boxed(),
            "tag" => prop_oneof![2 => Just(None), 1 => Just(Some(Value::from("synthetic"))), 1 => "[a-z]{1,5}".prop_map(|t| Some(Value::from(t)))].boxed(),
            "exposure" => prop_oneof![2 => Just(None), 1 => proptest::sample::select(vec!["mcp", "http", "cli"]).prop_map(|e| Some(Value::from(e)))].boxed(),
            "intent" => "[a-z ]{1,20}".prop_map(|t| Some(Value::from(t))).boxed(),
            "scope" => proptest::collection::vec("[a-z/]{1,10}", 0..3).prop_map(|s| Some(json!(s))).boxed(),
            _ => Just(None).boxed(),
        }
    };
    let generated = names
        .iter()
        .map(|n| {
            field(n.clone()).prop_map({
                let n = n.clone();
                move |v| (n.clone(), v)
            })
        })
        .collect::<Vec<_>>();
    let generated = generated.prop_map(|pairs| {
        let mut m = Map::new();
        for (k, v) in pairs {
            if let Some(v) = v {
                m.insert(k, v);
            }
        }
        Value::Object(m)
    });
    let strategy: BoxedStrategy<Value> = if cases.is_empty() {
        generated.boxed()
    } else {
        prop_oneof![1 => proptest::sample::select(cases), 3 => generated].boxed()
    };
    // key order never matters: sometimes reverse it
    (strategy, any::<bool>())
        .prop_map(|(v, reverse)| match (v, reverse) {
            (Value::Object(m), true) => {
                let mut r = Map::new();
                for (k, v) in m.iter().rev() {
                    r.insert(k.clone(), v.clone());
                }
                Value::Object(r)
            }
            (v, _) => v,
        })
        .boxed()
}

/// Every executable of the shared context with its strategy.
fn executables() -> Vec<(String, BoxedStrategy<Value>)> {
    let ctx = shared();
    ctx.registry
        .iter()
        .filter(|c| c.kind.is_executable())
        .map(|c| (c.id.to_string(), input_strategy(&ctx, c.id.as_str())))
        .collect()
}

/// What a property did with each capability it selected, by id: how many cases each
/// executed, and how each that failed failed. A failure is kept rather than raised at once,
/// so that one run names every capability that breaks the property, each with its minimal
/// input, instead of the first of them in registry order.
#[derive(Debug, Default)]
struct Executed {
    cases: std::collections::BTreeMap<String, u32>,
    failed: std::collections::BTreeMap<String, String>,
}

/// The most of one failure's message a refusal quotes: an answer can be a whole board.
const FAILURE_QUOTE: usize = 3000;

/// Runs `test` over `strategy` for one capability, with a runner of its own.
///
/// A runner is not reusable across capabilities: proptest's `TestRunner::run` loops while
/// its `successes` are below `config.cases` and resets them only when the runner is built,
/// so one runner reused in a property's loop spends its whole budget on the first
/// capability and returns at once, having run nothing, for every later one (I4827). The
/// count of executions (shrinking steps included) is recorded under `id`, and so is the
/// failure, with its minimal input, when the property does not hold for it.
fn run_for(
    config: &Config,
    id: &str,
    strategy: &BoxedStrategy<Value>,
    executed: &mut Executed,
    test: impl Fn(Value) -> TestCaseResult,
) {
    let count = std::cell::Cell::new(0u32);
    let outcome = TestRunner::new(config.clone()).run(strategy, |input| {
        count.set(count.get() + 1);
        test(input)
    });
    if let Err(e) = outcome {
        let text: String = e.to_string().chars().take(FAILURE_QUOTE).collect();
        executed.failed.insert(id.to_string(), text);
    }
    executed.cases.insert(id.to_string(), count.get());
}

/// Refuses a property that a capability it selected broke, naming every one with how it
/// failed, or in which a capability it selected executed no case, naming each one; and says
/// on stderr how the cases were spread.
fn every_selected_ran(property: &str, executed: &Executed) {
    assert!(
        !executed.cases.is_empty(),
        "{property} selected no capability"
    );
    assert!(
        executed.failed.is_empty(),
        "{property}: {} of {} selected capabilities break it: {}\n\n{}",
        executed.failed.len(),
        executed.cases.len(),
        executed
            .failed
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", "),
        executed
            .failed
            .iter()
            .map(|(id, why)| format!("{id}: {why}"))
            .collect::<Vec<_>>()
            .join("\n\n")
    );
    let starved: Vec<&str> = executed
        .cases
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(id, _)| id.as_str())
        .collect();
    assert!(
        starved.is_empty(),
        "{property}: {} of {} selected capabilities executed no case: {}",
        starved.len(),
        executed.cases.len(),
        starved.join(", ")
    );
    let total: u64 = executed.cases.values().map(|n| u64::from(*n)).sum();
    let least = executed.cases.values().min().copied().unwrap_or(0);
    eprintln!(
        "{property}: {} capabilities, {total} executions, the least {least}",
        executed.cases.len()
    );
}

/// Errors compared by class, not by message.
fn class(e: &CapabilityError) -> &'static str {
    match e {
        CapabilityError::InvalidInput(_) => "invalid_input",
        CapabilityError::NotFound(_) => "not_found",
        CapabilityError::Refused(_) => "refused",
        CapabilityError::Internal(_) => "internal",
        CapabilityError::Forbidden(_) => "forbidden",
        CapabilityError::Conflict(_) => "conflict",
    }
}

/// `perf.counters` answers live numbers; every other output is a pure function of the
/// input and the repository.
fn deterministic(id: &str) -> bool {
    id != "perf.counters" && id != "peers.list" && id != "peers.announce"
}

/// Whether the transport property asks this capability: a deterministic one that is not a
/// command. A command changes state, so two calls cannot be required to agree; the kind is
/// the registry's own, so a command is left out without being named, and the property
/// writes nothing into the repository the other properties share.
fn transported(c: &majordomus_cli::capability::Capability) -> bool {
    c.kind != CapabilityKind::Command && deterministic(c.id.as_str())
}

/// The fields of an otherwise deterministic answer that are a reading of the clock, of this
/// process or of the host, as JSON pointers whose `*` segment is every element of an array
/// and whose `[key=value]` segment is the elements whose `key` is `value`, by capability;
/// every other field of them, and every field of every other capability, is compared. A
/// stopgap kept here until the capability itself declares them (I4833).
fn volatile(id: &str) -> &'static [&'static str] {
    match id {
        // the time of the sync, kept out of the board's own digest (board.rs VOLATILE)
        "board.snapshot" => &["/documents/meta/syncedAt"],
        // when it was read, and each worker's age since its board last heard from it
        "blackboard.snapshot" => &["/at", "/workers/*/last_seen_seconds_ago"],
        // when the preflight was generated (SystemTime::now())
        "environment.preflight" => &["/generated_at"],
        // when the environment report was generated (SystemTime::now())
        "environment.status" => &["/generated_at"],
        // when the uncommitted work was observed
        "worktree.uncommitted" => &["/observed_at"],
        // when the brief was read
        "brief.session" => &["/at"],
        // this process's own instance, drawn when the process starts its mesh identity
        "mesh.identity" => &["/identity/instance_id"],
        // when the observation was recorded
        "observatory.capture" => &["/recorded_at"],
        // the ephemeral port the host assigned to the UDP bind probe
        "mesh.doctor" => &["/checks/[check=udp]/detail"],
        _ => &[],
    }
}

/// The JSON pointers at which `a` and `b` differ: a field one has and the other lacks, an
/// array of another length, or a different leaf. What a refusal names, instead of two
/// answers that can be a whole board each.
fn differences(a: &Value, b: &Value) -> Vec<String> {
    fn walk(a: &Value, b: &Value, at: String, out: &mut Vec<String>) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                    let here = format!("{at}/{key}");
                    match (x.get(key), y.get(key)) {
                        (Some(p), Some(q)) => walk(p, q, here, out),
                        _ => out.push(here),
                    }
                }
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    walk(p, q, format!("{at}/{i}"), out);
                }
            }
            _ if a != b => out.push(if at.is_empty() { "/".into() } else { at }),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(a, b, String::new(), &mut out);
    out
}

/// `value` without the volatile fields `id` declares; a declared field that is absent is
/// left absent, so the comparison still sees a field one side has and the other lacks.
fn comparable(id: &str, value: &Value) -> Value {
    fn remove(value: &mut Value, path: &[&str]) {
        match (path, value) {
            ([field], Value::Object(m)) => {
                m.remove(*field);
            }
            (["*", rest @ ..], Value::Array(items)) => {
                for item in items {
                    remove(item, rest);
                }
            }
            ([selector, rest @ ..], Value::Array(items)) if selector.starts_with('[') => {
                let (key, wanted) = selector
                    .trim_matches(|c| c == '[' || c == ']')
                    .split_once('=')
                    .expect("a selector is [key=value]");
                for item in items {
                    if item.get(key).and_then(Value::as_str) == Some(wanted) {
                        remove(item, rest);
                    }
                }
            }
            ([key, rest @ ..], Value::Object(m)) => {
                if let Some(inner) = m.get_mut(*key) {
                    remove(inner, rest);
                }
            }
            _ => {}
        }
    }
    let mut value = value.clone();
    for pointer in volatile(id) {
        let path: Vec<&str> = pointer.split('/').skip(1).collect();
        remove(&mut value, &path);
    }
    value
}

/// The cases the cache and transport properties run against every capability they select.
/// They were 48 and 32 for one runner shared by the whole loop, which only the first
/// capability ever received (I4827). Given to every capability, 48 and 32 took the binary
/// from 10 s to 428 s (lundra, 55 and 189 capabilities, 3 executions a case); 12 and 8 keep
/// every capability asked several inputs and the binary bounded.
const CACHE_CASES: u32 = 12;
const TRANSPORT_CASES: u32 = 8;

#[test]
fn cache_off_cold_and_warm_agree_and_a_hit_runs_no_handler() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = shared();
    let config = Config {
        cases: CACHE_CASES,
        ..Default::default()
    };
    let mut executed = Executed::default();
    for (id, strategy) in executables() {
        if !ctx.registry.get(&id).unwrap().cache.is_enabled() {
            continue;
        }
        let ctx2 = Arc::clone(&ctx);
        run_for(&config, &id, &strategy, &mut executed, |input| {
            let uncached = Arc::new(Context::new(ctx2.index.clone(), ctx2.registry.clone()));
            let off = uncached.execute(&id, input.clone());
            ctx2.executor.clear();
            let cold = ctx2.execute(&id, input.clone());
            let before = COUNTERS.snapshot();
            let warm = ctx2.execute(&id, input.clone());
            let after = COUNTERS.snapshot();
            match (&off, &cold, &warm) {
                (Ok(a), Ok(b), Ok(c)) => {
                    prop_assert_eq!(a, b, "{}: cold equals off", id);
                    prop_assert_eq!(b, c, "{}: warm equals cold", id);
                    prop_assert_eq!(
                        after.handler_invocations,
                        before.handler_invocations,
                        "{}: a hit runs no handler",
                        id
                    );
                    prop_assert_eq!(after.cache_hits, before.cache_hits + 1);
                }
                (Err(a), Err(b), Err(c)) => {
                    prop_assert_eq!(class(a), class(b));
                    prop_assert_eq!(class(b), class(c));
                    prop_assert_eq!(
                        after.handler_invocations,
                        before.handler_invocations + 1,
                        "{}: an error is never cached",
                        id
                    );
                }
                other => prop_assert!(false, "{}: mixed outcomes {:?}", id, other),
            }
            Ok(())
        });
    }
    every_selected_ran("cache", &executed);
}

#[test]
fn canonical_json_is_invariant_under_key_order_and_round_trips() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // proptest's default: 256 cases, or PROPTEST_CASES
    let config = Config::default();
    let mut executed = Executed::default();
    for (id, strategy) in executables() {
        run_for(&config, &id, &strategy, &mut executed, |input| {
            let Value::Object(m) = &input else {
                return Ok(());
            };
            let mut reversed = Map::new();
            for (k, v) in m.iter().rev() {
                reversed.insert(k.clone(), v.clone());
            }
            prop_assert_eq!(
                canonical_json(&input),
                canonical_json(&Value::Object(reversed))
            );
            let back: Value = serde_json::from_str(&canonical_json(&input)).unwrap();
            prop_assert_eq!(back, input);
            Ok(())
        });
    }
    every_selected_ran("canonical json", &executed);
}

#[test]
fn direct_http_and_mcp_answer_the_same_data_or_fail_the_same_way() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = shared();
    let router = Router::new(Arc::clone(&ctx), "test");
    let surface = Surface::new(Arc::clone(&ctx));
    let peer = ctx.peers.attach(Transport::Stdio);
    let mcp = std::cell::RefCell::new(Server::new(surface.for_peer(peer.clone()), "test"));
    let direct_ctx = Arc::new(ctx.for_caller(peer));
    let config = Config {
        cases: TRANSPORT_CASES,
        ..Default::default()
    };
    let mut executed = Executed::default();
    for (id, strategy) in executables() {
        let c = ctx.registry.get(&id).unwrap().clone();
        if !transported(&c) {
            continue;
        }
        let tool = c.exposure.mcp.as_ref().and_then(|m| m.tool.clone());
        let route = c.exposure.http.clone();
        run_for(&config, &id, &strategy, &mut executed, |input| {
            let direct = direct_ctx.execute(&id, input.clone());
            if let Some(tool) = &tool {
                let frame = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": input } });
                let answer = mcp
                    .borrow_mut()
                    .handle(frame)
                    .expect("a response")
                    .into_value();
                match &direct {
                    Ok(v) => {
                        prop_assert!(answer["result"]["isError"] == false, "{}: {}", id, answer);
                        let apart = differences(
                            &comparable(&id, &answer["result"]["structuredContent"]),
                            &comparable(&id, v),
                        );
                        prop_assert!(
                            apart.is_empty(),
                            "{}: MCP equals direct; they differ at {:?}",
                            id,
                            apart
                        );
                    }
                    Err(CapabilityError::Internal(_)) => {
                        prop_assert!(answer.get("error").is_some())
                    }
                    Err(e) => {
                        prop_assert!(
                            answer["result"]["isError"] == true,
                            "{}: a refusal is a result with isError",
                            id
                        );
                        // the category is the error's own word, not a sentence to parse
                        prop_assert_eq!(
                            &answer["result"]["_meta"]["majordomus"]["error"]["code"],
                            &json!(e.code()),
                            "{}: MCP names the category {}",
                            id,
                            answer
                        );
                        prop_assert!(
                                answer["result"].get("structuredContent").is_none(),
                                "{}: a refusal carries no structuredContent, the output schema describes a success", id
                            );
                    }
                }
            }
            if let Some(route) = &route {
                if route.method == majordomus_cli::capability::HttpMethod::Get {
                    let query: Vec<String> = input
                        .as_object()
                        .map(|m| {
                            m.iter()
                                .filter(|(_, v)| !v.is_null())
                                .map(|(k, v)| {
                                    let text = match v {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    };
                                    format!("{}={}", encode(k), encode(&text))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let target = if query.is_empty() {
                        route.path.clone()
                    } else {
                        format!("{}?{}", route.path, query.join("&"))
                    };
                    let response = router.handle(&Request::parse_target("GET", &target, vec![]));
                    // a plain HTTP request carries no caller, so it is compared with the
                    // direct call without one; MCP's peer is the caller of `direct`
                    let anonymous = ctx.execute(&id, input.clone());
                    match &anonymous {
                        Ok(v) => {
                            prop_assert_eq!(
                                response.status,
                                200,
                                "{} {}: {}",
                                id,
                                target,
                                response.body
                            );
                            let body: Value = serde_json::from_str(&response.body.text()).unwrap();
                            let apart = differences(&comparable(&id, &body), &comparable(&id, v));
                            prop_assert!(
                                apart.is_empty(),
                                "{}: HTTP equals direct; they differ at {:?}",
                                id,
                                apart
                            );
                        }
                        Err(e) => {
                            let expected = match e {
                                CapabilityError::InvalidInput(_) => 400,
                                CapabilityError::NotFound(_) => 404,
                                CapabilityError::Refused(_) => 422,
                                CapabilityError::Internal(_) => 500,
                                CapabilityError::Forbidden(_) => 403,
                                CapabilityError::Conflict(_) => 409,
                            };
                            prop_assert_eq!(
                                response.status,
                                expected,
                                "{} {}: {}",
                                id,
                                target,
                                response.body
                            );
                            // and the word HTTP answers is the one MCP carries
                            let body: Value = serde_json::from_str(&response.body.text()).unwrap();
                            prop_assert_eq!(
                                &body["error"]["code"],
                                &json!(e.code()),
                                "{} {}: {}",
                                id,
                                target,
                                response.body
                            );
                        }
                    }
                }
            }
            Ok(())
        });
    }
    every_selected_ran("transport", &executed);
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b':'
            | b'@' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[test]
fn projections_of_one_repository_are_deterministic_across_registries() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let repo = SyntheticRepository::small().unwrap();
    let a = repo.context().unwrap();
    let b = repo.context().unwrap();
    assert_eq!(a.registry.fingerprint(), b.registry.fingerprint());
    // without examples: the examples are the repository's own benchmark cases, and this
    // is about the builtin projections
    assert_eq!(
        openapi::document(&a.registry, "t", None).unwrap(),
        openapi::document(&b.registry, "t", None).unwrap()
    );
    assert_eq!(
        *Surface::new(a.clone()).tools_json(),
        *Surface::new(b.clone()).tools_json()
    );
    assert_eq!(
        *Surface::new(a.clone()).resources_json(),
        *Surface::new(b.clone()).resources_json()
    );
    assert_eq!(
        BenchmarkProjection::from_context(&a),
        BenchmarkProjection::from_context(&b)
    );
    let ga =
        majordomus_cli::generate::context_artifacts(&a, "t", majordomus_cli::generate::Target::ALL)
            .unwrap();
    let gb =
        majordomus_cli::generate::context_artifacts(&b, "t", majordomus_cli::generate::Target::ALL)
            .unwrap();
    assert_eq!(ga, gb);
    // a change to the repository moves the fingerprint and the resource listing, and
    // nothing of the builtin projections
    repo.touch_rule(0, "An extra line.").unwrap();
    let c = repo.context().unwrap();
    assert_ne!(c.registry.fingerprint(), a.registry.fingerprint());
    assert_eq!(
        openapi::document(&c.registry, "t", None).unwrap(),
        openapi::document(&a.registry, "t", None).unwrap()
    );
    assert_eq!(
        *Surface::new(c.clone()).tools_json(),
        *Surface::new(a.clone()).tools_json()
    );
}

#[test]
fn any_composition_that_repeats_an_id_is_refused_naming_both_parties() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut runner = proptest::test_runner::TestRunner::default();
    let n = builtin::all().len();
    runner
        .run(
            &(
                proptest::collection::vec(0..n, 1..=n),
                proptest::collection::vec(0..n, 0..=n),
            ),
            |(first, second)| {
                // compose the chosen executables, some possibly twice
                let pick = |indexes: &[usize]| -> Vec<_> {
                    let mut all = builtin::all();
                    let mut chosen = Vec::new();
                    let mut sorted = indexes.to_vec();
                    sorted.sort_unstable_by(|a, b| b.cmp(a));
                    sorted.dedup();
                    for i in sorted {
                        chosen.push(all.remove(i));
                    }
                    chosen
                };
                let a = pick(&first);
                let b = pick(&second);
                let expected_duplicates: std::collections::BTreeSet<String> = a
                    .iter()
                    .filter(|x| b.iter().any(|y| y.capability.id == x.capability.id))
                    .map(|x| x.capability.id.to_string())
                    .collect();
                let result = CapabilityRegistry::builder()
                    .with_builtin(a)
                    .with_builtin(b)
                    .build();
                match result {
                    Ok(registry) => {
                        prop_assert!(expected_duplicates.is_empty());
                        prop_assert!(!registry.is_empty());
                    }
                    Err(errors) => {
                        let mut found = std::collections::BTreeSet::new();
                        for e in &errors {
                            match e {
                                RegistryError::DuplicateId { id, first, second } => {
                                    prop_assert!(
                                        first.contains("builtin") && second.contains("builtin"),
                                        "{:?}",
                                        e
                                    );
                                    found.insert(id.clone());
                                }
                                other => prop_assert!(false, "unexpected error {:?}", other),
                            }
                        }
                        prop_assert_eq!(found, expected_duplicates);
                    }
                }
                Ok(())
            },
        )
        .unwrap();
}

#[test]
fn commands_are_never_cached_and_queries_are_the_only_kind_the_cache_ever_sees() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = shared();
    for c in ctx.registry.iter() {
        if c.kind == CapabilityKind::Command {
            assert!(!c.cache.is_enabled(), "{}", c.id);
        }
        if c.kind == CapabilityKind::Resource {
            assert!(!c.cache.is_enabled(), "{}", c.id);
        }
    }
}

/// Graph invariants, over every derivation and every shape of repository the generator
/// makes. These are the guarantees a renderer relies on: a node it can look up for every
/// edge end, one node per id, and the same bytes for the same tree — which is what lets a
/// graph be cached, committed, snapshotted or diffed.
#[test]
fn every_derived_graph_holds_its_invariants_on_every_repository() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let shapes = [
        Shape {
            rules: 0,
            prompts: 0,
            documents: 0,
            body_lines: 1,
        },
        Shape {
            rules: 1,
            prompts: 1,
            documents: 1,
            body_lines: 2,
        },
        Shape {
            rules: 25,
            prompts: 4,
            documents: 9,
            body_lines: 4,
        },
    ];
    for shape in shapes {
        let repo = SyntheticRepository::new(shape).expect("synthetic repository");
        let ctx = repo.context().expect("context");
        for id in majordomus_cli::graph::ids() {
            let g = majordomus_cli::graph::derive(id, &ctx.registry, &ctx.index)
                .unwrap_or_else(|| panic!("{id} is listed and does not derive"));

            // one node per id
            let ids: std::collections::BTreeSet<&str> =
                g.nodes.iter().map(|n| n.id.as_str()).collect();
            assert_eq!(ids.len(), g.nodes.len(), "{id}: a node id appears twice");

            // every edge end is a node of this graph, and every kind is declared
            for e in &g.edges {
                assert!(
                    ids.contains(e.source.as_str()),
                    "{id}: edge from {}",
                    e.source
                );
                assert!(
                    ids.contains(e.target.as_str()),
                    "{id}: edge to {}",
                    e.target
                );
                assert!(
                    g.edge_kinds.contains_key(&e.kind),
                    "{id}: undeclared edge kind {}",
                    e.kind
                );
            }
            for n in &g.nodes {
                assert!(
                    g.node_kinds.contains_key(&n.kind),
                    "{id}: undeclared node kind {}",
                    n.kind
                );
            }

            // the metadata is the graph, counted and judged, not a second claim
            assert_eq!(g.metadata.nodes, g.nodes.len(), "{id}");
            assert_eq!(g.metadata.edges, g.edges.len(), "{id}");
            assert_eq!(
                g.metadata.acyclic,
                majordomus_cli::graph::is_acyclic(&g.nodes, &g.edges),
                "{id}"
            );
            assert!(
                g.nodes.len() <= majordomus_cli::graph::MAX_NODES,
                "{id}: past the node limit without saying so"
            );

            // sorted, so two derivations of one tree are byte-equal and a diff is readable
            let mut sorted = g.nodes.clone();
            sorted.sort();
            assert_eq!(sorted, g.nodes, "{id}: nodes are not sorted");

            // no absolute path and no clock: the same tree and executable, the same bytes
            let text = serde_json::to_string(&g).expect("a graph serialises");
            assert!(
                !text.contains(repo.root().to_str().unwrap()),
                "{id} carries the checkout path"
            );

            // derived twice from two registries over one tree: identical
            let other = repo.context().expect("a second context");
            let again = majordomus_cli::graph::derive(id, &other.registry, &other.index)
                .expect("the same graph");
            assert_eq!(again, g, "{id} is not deterministic");
        }
    }
}

/// The registry graph is the executable describing itself, so it must describe all of
/// itself: every builtin capability is a node, and every projection it declares is an
/// edge. A capability added to a module reaches the graph without the derivation knowing
/// its name.
#[test]
fn the_registry_graph_holds_every_builtin_capability_and_its_projections() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = shared();
    let g = majordomus_cli::graph::derive("registry", &ctx.registry, &ctx.index)
        .expect("the registry graph");
    let node = |id: &str| g.nodes.iter().any(|n| n.id == id);
    let edge = |from: &str, to: &str| g.edges.iter().any(|e| e.source == from && e.target == to);

    for c in ctx.registry.iter() {
        if !matches!(c.provenance, Provenance::Builtin { .. }) {
            continue;
        }
        let capability = format!("capability:{}", c.id);
        assert!(node(&capability), "{} is not a node", c.id);
        assert!(
            edge(&format!("module:{}", c.module), &capability),
            "{} is not composed by its module",
            c.id
        );
        assert!(
            edge(
                &capability,
                &format!("source:{}", c.provenance.source_path())
            ),
            "{} does not name the file it was declared in",
            c.id
        );
        for (declared, projection) in [
            (c.exposure.mcp.is_some(), "projection:mcp"),
            (c.exposure.http.is_some(), "projection:http"),
            (c.exposure.cli.is_some(), "projection:cli"),
        ] {
            assert_eq!(
                edge(&capability, projection),
                declared,
                "{} and {projection} disagree",
                c.id
            );
        }
        // the Cockpit is not declared per capability — every one of them has a page — so
        // the assertion is that the edge is always there rather than that it matches an
        // exposure. A capability missing from this projection is a page that does not exist.
        assert!(
            edge(&capability, "projection:cockpit"),
            "{} has no Cockpit page in the graph the Cockpit draws",
            c.id
        );
    }
}

/// The reason `run_for` builds a runner per capability, shown on proptest itself: one runner
/// reused across a loop gives its cases to the first strategy and none to the rest, a runner
/// each gives every one its cases, and `every_selected_ran` refuses the first, naming the
/// capabilities that ran nothing. Should proptest ever reset a runner between runs, the
/// first half fails and says so; the second half is the guarantee the properties rely on.
#[test]
fn a_runner_each_gives_every_capability_its_cases_and_a_shared_one_does_not() {
    let config = Config {
        cases: 8,
        ..Default::default()
    };
    let ids = ["a.first", "b.second", "c.third"];
    let strategy = any::<u8>().prop_map(Value::from).boxed();

    let mut shared = TestRunner::new(config.clone());
    let mut reused = Executed::default();
    for id in ids {
        let count = std::cell::Cell::new(0u32);
        shared
            .run(&strategy, |_| {
                count.set(count.get() + 1);
                Ok(())
            })
            .unwrap();
        reused.cases.insert(id.to_string(), count.get());
    }
    assert_eq!(
        reused.cases.values().copied().collect::<Vec<_>>(),
        vec![8, 0, 0],
        "a reused runner no longer starves the later runs: proptest changed"
    );
    let refusal = std::panic::catch_unwind(|| every_selected_ran("reused", &reused))
        .expect_err("a starved capability is refused");
    let message = refusal
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.contains("2 of 3") && message.contains("b.second, c.third"),
        "{message}"
    );

    let mut each = Executed::default();
    for id in ids {
        run_for(&config, id, &strategy, &mut each, |_| Ok(()));
    }
    assert!(each.cases.values().all(|n| *n == 8), "{each:?}");
    every_selected_ran("a runner each", &each);

    // a capability that breaks the property is named with how it broke, and the others
    // still receive their cases
    let mut broken = Executed::default();
    for id in ids {
        run_for(&config, id, &strategy, &mut broken, |_| {
            prop_assert!(id != "b.second", "{} does not hold", id);
            Ok(())
        });
    }
    assert_eq!(broken.cases["c.third"], 8, "{broken:?}");
    let refusal = std::panic::catch_unwind(|| every_selected_ran("broken", &broken))
        .expect_err("a broken capability is refused");
    let message = refusal
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.contains("1 of 3 selected capabilities break it: b.second")
            && message.contains("b.second does not hold")
            && message.contains("minimal failing input"),
        "{message}"
    );
}

/// The transport comparison leaves out exactly the volatile fields a capability declares:
/// two answers that differ only there are equal, a difference in any other field, beside
/// it or elsewhere, is not, and a capability that declares nothing is compared whole.
#[test]
fn a_volatile_field_is_the_only_difference_the_transport_comparison_forgives() {
    let answer = |synced_at: &str, synced_by: &str, digest: &str| {
        json!({
            "digest": digest,
            "documents": { "meta": { "syncedAt": synced_at, "syncedBy": synced_by, "lanes": [] } }
        })
    };
    let a = answer("2026-11-28T23:06:36Z", "board.snapshot", "sha256:1");
    let later = answer("2026-11-28T23:06:37Z", "board.snapshot", "sha256:1");
    assert_eq!(
        comparable("board.snapshot", &a),
        comparable("board.snapshot", &later)
    );
    for other in [
        answer("2026-11-28T23:06:36Z", "someone", "sha256:1"),
        answer("2026-11-28T23:06:36Z", "board.snapshot", "sha256:2"),
        json!({ "digest": "sha256:1", "documents": { "meta": {
            "syncedAt": "2026-11-28T23:06:36Z", "syncedBy": "board.snapshot", "lanes": ["x"] } } }),
        json!({ "digest": "sha256:1", "documents": { "meta": {
            "syncedBy": "board.snapshot", "lanes": [] }, "extra": 1 } }),
    ] {
        assert_ne!(
            comparable("board.snapshot", &a),
            comparable("board.snapshot", &other),
            "{other}"
        );
    }
    assert_ne!(
        comparable("plan.next", &a),
        comparable("plan.next", &later),
        "a capability that declares no volatile field is compared whole"
    );

    // a `*` segment reaches every element, and only the field it names in each
    let board = |at: &str, seen: [u64; 2], connected: &str| {
        json!({
            "at": at,
            "workers": [
                { "key": "p1", "connected_at": connected, "last_seen_seconds_ago": seen[0] },
                { "key": "p2", "connected_at": "t0", "last_seen_seconds_ago": seen[1] }
            ]
        })
    };
    let b = board("23:33:33Z", [0, 4], "t1");
    assert_eq!(
        comparable("blackboard.snapshot", &b),
        comparable("blackboard.snapshot", &board("23:33:34Z", [1, 5], "t1"))
    );
    assert_ne!(
        comparable("blackboard.snapshot", &b),
        comparable("blackboard.snapshot", &board("23:33:33Z", [0, 4], "t2")),
        "a worker's connected_at is compared"
    );
    // a `[key=value]` segment reaches only the elements it selects
    let doctor = |udp: &str, link: &str| {
        json!({ "checks": [
            { "check": "udp", "detail": udp },
            { "check": "link", "detail": link }
        ] })
    };
    assert_eq!(
        comparable("mesh.doctor", &doctor("bind ok (0.0.0.0:5001)", "l")),
        comparable("mesh.doctor", &doctor("bind ok (0.0.0.0:6002)", "l"))
    );
    assert_ne!(
        comparable("mesh.doctor", &doctor("bind ok (0.0.0.0:5001)", "l")),
        comparable("mesh.doctor", &doctor("bind ok (0.0.0.0:5001)", "m")),
        "another check's detail is compared"
    );
    assert!(names_a_caller(&json!({ "session": { "caller": "p1" } })));
    assert!(!names_a_caller(
        &json!({ "session": { "caller": null }, "x": [1] })
    ));

    let mut fewer = b.clone();
    fewer["workers"].as_array_mut().unwrap().pop();
    assert_ne!(
        comparable("blackboard.snapshot", &b),
        comparable("blackboard.snapshot", &fewer),
        "a missing worker is a difference"
    );
}

/// Why the shared repository is a git work tree: a `Checkout`-cached capability is cached
/// only where git can fingerprint the checkout. In a plain directory its second call runs
/// the handler again and nothing is a hit; in a work tree the second call is a hit and runs
/// none. Every `Checkout` capability whose empty input succeeds is asked, none named.
#[test]
fn a_checkout_capability_is_cached_only_in_a_git_work_tree() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let plain = SyntheticRepository::small().expect("synthetic repository");
    let tree = SyntheticRepository::small().expect("synthetic repository");
    work_tree(tree.root());
    let (plain_ctx, tree_ctx) = (plain.context().unwrap(), tree.context().unwrap());
    let checkout: Vec<String> = tree_ctx
        .registry
        .iter()
        .filter(|c| matches!(c.cache, CachePolicy::Checkout { .. }))
        .filter(|c| tree_ctx.execute(c.id.as_str(), json!({})).is_ok())
        .map(|c| c.id.to_string())
        .collect();
    assert!(
        !checkout.is_empty(),
        "no Checkout capability answers an empty input"
    );
    for id in &checkout {
        for (ctx, cached) in [(&plain_ctx, false), (&tree_ctx, true)] {
            ctx.executor.clear();
            ctx.execute(id, json!({})).expect("it answered before");
            let before = COUNTERS.snapshot();
            ctx.execute(id, json!({})).expect("it answers again");
            let after = COUNTERS.snapshot();
            let ran = after.handler_invocations - before.handler_invocations;
            let hits = after.cache_hits - before.cache_hits;
            if cached {
                assert_eq!(
                    (ran, hits),
                    (0, 1),
                    "{id}: a work tree caches its second call"
                );
            } else {
                assert_eq!(
                    (ran, hits),
                    (1, 0),
                    "{id}: a plain directory caches nothing"
                );
            }
        }
    }
}

/// Whether an answer names the connection that asked: a `caller` field, at any depth, that
/// is not null.
fn names_a_caller(value: &Value) -> bool {
    match value {
        Value::Object(m) => m
            .iter()
            .any(|(k, v)| (k == "caller" && !v.is_null()) || names_a_caller(v)),
        Value::Array(items) => items.iter().any(names_a_caller),
        _ => false,
    }
}

/// Why the transport property compares HTTP with the direct call that has no caller: some
/// answers name the connection that asked, a plain HTTP request is no connection, and MCP's
/// peer is one. Every GET-routed deterministic capability whose empty input answers
/// differently for a caller and for none is found, none named, and plain HTTP answers each
/// of them as the anonymous call does.
#[test]
fn a_plain_http_request_is_answered_as_the_call_without_a_caller() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = shared();
    let router = Router::new(Arc::clone(&ctx), "test");
    let peer = ctx.peers.attach(Transport::Stdio);
    let caller = ctx.for_caller(peer);
    let mut aware = Vec::new();
    for c in ctx.registry.iter() {
        let id = c.id.to_string();
        let Some(route) = c.exposure.http.as_ref() else {
            continue;
        };
        if route.method != majordomus_cli::capability::HttpMethod::Get
            || !transported(c)
            || route.path.contains('{')
        {
            continue;
        }
        let (Ok(named), Ok(anonymous)) =
            (caller.execute(&id, json!({})), ctx.execute(&id, json!({})))
        else {
            continue;
        };
        // an answer depends on its caller when it names one, at any depth: for a caller,
        // and not without
        if !names_a_caller(&named) {
            continue;
        }
        assert!(
            !names_a_caller(&anonymous),
            "{id}: the call without a caller names one"
        );
        let response = router.handle(&Request::parse_target("GET", &route.path, vec![]));
        assert_eq!(response.status, 200, "{id}: {}", response.body);
        let body: Value = serde_json::from_str(&response.body.text()).unwrap();
        assert_eq!(
            differences(&comparable(&id, &body), &comparable(&id, &anonymous)),
            Vec::<String>::new(),
            "{id}: HTTP answers as no caller"
        );
        aware.push(id);
    }
    assert!(
        !aware.is_empty(),
        "no answer depends on its caller: the anonymous comparison is no longer needed"
    );
    eprintln!("caller-aware answers: {}", aware.join(", "));
}

/// The transport property asks queries and never commands, by the registry's own kind: of
/// the executables, every command is left out and every deterministic query is asked.
#[test]
fn the_transport_property_asks_queries_and_never_commands() {
    let ctx = shared();
    let (mut commands, mut queries) = (0, 0);
    for c in ctx.registry.iter().filter(|c| c.kind.is_executable()) {
        match c.kind {
            CapabilityKind::Command => {
                commands += 1;
                assert!(!transported(c), "{} is a command and is asked", c.id);
            }
            _ => {
                queries += 1;
                assert_eq!(transported(c), deterministic(c.id.as_str()), "{}", c.id);
            }
        }
    }
    assert!(
        commands > 0 && queries > 0,
        "{commands} commands, {queries} queries"
    );
}

/// `differences` names every place two answers part, and nothing where they agree.
#[test]
fn differences_name_the_pointers_at_which_two_answers_part() {
    let a = json!({ "at": "1", "same": [1, 2], "list": [1], "nested": { "x": 1, "y": 2 } });
    let b = json!({ "at": "2", "same": [1, 2], "list": [1, 2], "nested": { "x": 1 }, "new": 0 });
    assert_eq!(
        differences(&a, &b),
        vec!["/at", "/list", "/nested/y", "/new"],
    );
    assert!(differences(&a, &a).is_empty());
    assert_eq!(differences(&json!(1), &json!(2)), vec!["/"]);
}
