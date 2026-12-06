//! `majordomus mesh`: the terminal rendering of the mesh capabilities.
//!
//! `identity` answers in-process — the identity file is a fact of this machine, so the
//! local registry's own handler is truthful. Everything else is a fact of the *running
//! server*'s memory — the registry, the links, the journal — so the command finds this
//! checkout's server (through the same `server.status` capability `serve status` renders)
//! and asks it over HTTP. A linked worktree with no server of its own asks the repository's
//! running one, the primary's first, and says so on stderr; a missing server is an answer
//! with its reason, never an error.
//! `doctor` is both: its `runtime` check is the server's verdict on the declaration, so the
//! report is the server's when one serves this checkout, and this process's — where that
//! check reports an absence — when none does (ADR 0059). The command owns rendering and
//! nothing else: every value it prints is a capability's answer, and `--format json`
//! prints that answer unchanged for scripts.
//!
//! Exit codes: 0 answered; 10 answered with a refusal or a failed verdict (a claim
//! conflict, an unknown runtime, a failed verification, a failed doctor check) — the
//! answer is printed either way.

use std::io::Read;
use std::time::Duration;

use serde_json::{json, Value};

use crate::app::App;
use crate::capability::CapabilityError;
use crate::cli::{
    MeshArgs, MeshBuildCacheCommand, MeshBuildCacheEnsureArgs, MeshBuildCacheEnvArgs, MeshCommand,
    MeshDoctorArgs, MeshFirewallCommand, MeshHandoverCommand, MeshHubCommand, MeshQueryArgs,
    MeshReviewCommand, MeshSessionCommand, OutputFormat,
};
use crate::error::{Error, Result};

/// One bounded request to the running server. A verification runs a round with every
/// dialed peer, each bounded by the link timeout, so it gets longer.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(60);

/// The exit code of an answered refusal or failed verdict.
const EXIT_REFUSED: u8 = 10;

/// Run `majordomus mesh`.
pub fn run(args: MeshArgs) -> Result<u8> {
    match args.command {
        MeshCommand::Status(q) => ask(&q, "GET", "/api/v1/mesh", None, render_status, never),
        MeshCommand::Nodes(q) => ask(&q, "GET", "/api/v1/mesh/nodes", None, render_nodes, never),
        MeshCommand::Identity(q) => {
            in_process(q, &["mesh", "identity"], json!({}), render_identity, never)
        }
        MeshCommand::Enrol(q) => {
            in_process(q, &["mesh", "enrol"], json!({}), render_enrolment, never)
        }
        MeshCommand::Doctor(q) => doctor(q),
        // A key is a fact of this machine's toolchains and this checkout's lockfiles:
        // answered in this process, like the identity.
        MeshCommand::BuildCache(a) => match a.command {
            MeshBuildCacheCommand::Key(k) => in_process(
                k.query,
                &["mesh", "build-cache", "key"],
                json!({ "kind": k.kind }),
                render_build_cache_key,
                never,
            ),
            // it runs a command and writes outside the repository: this process, never a server
            MeshBuildCacheCommand::Ensure(e) => build_cache_ensure(e),
            MeshBuildCacheCommand::Env(e) => build_cache_env(e),
            MeshBuildCacheCommand::Provision(x) => in_process(
                x.query,
                &["mesh", "build-cache", "provision"],
                json!({ "apply": x.apply, "root": x.root }),
                render_provision,
                not_ok,
            ),
        },
        // The host firewall is a fact of this machine, like the identity: answered in
        // this process. `apply` runs a privileged host tool and is offered nowhere else.
        MeshCommand::Firewall(a) => match a.command {
            None => in_process(
                a.query,
                &["mesh", "firewall"],
                json!({ "port": a.port }),
                render_firewall,
                not_ok,
            ),
            Some(MeshFirewallCommand::Apply(x)) => in_process(
                x.query,
                &["mesh", "firewall", "apply"],
                json!({ "port": x.port }),
                render_firewall_apply,
                not_ok,
            ),
        },
        // The hub's service is a fact of this host: answered in this process, and changed
        // on the command line alone.
        MeshCommand::Hub(a) => match a.command {
            None => in_process(
                a.query,
                &["mesh", "hub"],
                json!({ "port": a.port, "root": a.root }),
                crate::mesh::hub_service::render_text,
                not_ok,
            ),
            Some(c) => {
                let (words, x) = match c {
                    MeshHubCommand::Install(x) => ("install", x),
                    MeshHubCommand::Uninstall(x) => ("uninstall", x),
                    MeshHubCommand::Update(x) => ("update", x),
                };
                in_process(
                    x.query,
                    &["mesh", "hub", words],
                    json!({ "apply": x.apply, "port": x.port, "executable": x.executable,
                            "release_base": x.release_base, "root": x.root, "retry": x.retry }),
                    crate::mesh::hub_service::render_text,
                    not_ok,
                )
            }
        },
        // A process is a fact of the machine it runs on, the board is gathered from every
        // checkout's server: answered in this process, like the identity.
        MeshCommand::Who(a) => in_process(
            a.query,
            &["mesh", "who"],
            json!({ "subject": a.subject }),
            render_who,
            |v| v["known"] != json!(true),
        ),
        MeshCommand::Peers(v) => {
            let target = viewed("/api/v1/mesh/peers", &v);
            ask(&v.query, "GET", &target, None, render_peers, never)
        }
        MeshCommand::Peer(a) => {
            let target = format!("/api/v1/mesh/peer?runtime={}", encode(&a.runtime));
            ask(&a.query, "GET", &target, None, render_peer, |v| {
                v["found"] != json!(true)
            })
        }
        MeshCommand::State(v) => {
            let target = viewed("/api/v1/mesh/state", &v);
            ask(&v.query, "GET", &target, None, render_state, never)
        }
        MeshCommand::Events(a) => {
            let target = events_target(&a);
            ask(&a.query, "GET", &target, None, render_events, never)
        }
        MeshCommand::Verify(q) => ask(
            &q,
            "POST",
            "/api/v1/mesh/verify",
            Some(json!({})),
            render_verify,
            |v| v["ok"] != json!(true),
        ),
        MeshCommand::Claim(a) => ask(
            &a.query,
            "POST",
            "/api/v1/mesh/claims",
            Some(json!({
                "session": a.session,
                "scope": a.scope,
                "intent": a.intent,
                "mode": if a.advisory { "advisory" } else { "exclusive" },
                "issue": a.issue,
                "task": a.task,
            })),
            render_written,
            never,
        ),
        MeshCommand::Allocate(a) => ask(
            &a.query,
            "POST",
            "/api/v1/plan/allocate",
            Some(json!({ "kind": a.kind, "session": a.session, "at_least": a.at_least })),
            render_allocation,
            never,
        ),
        MeshCommand::Release(a) => ask(
            &a.query,
            "POST",
            "/api/v1/mesh/claims/release",
            Some(json!({ "claim": a.claim })),
            render_written,
            never,
        ),
        MeshCommand::Beat(a) => match a.hook.as_deref() {
            Some(provider) => Ok(hook_beat(provider, &a.query, &mut std::io::stdin())),
            None => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/beats",
                Some(json!({ "session": a.session, "phase": a.phase, "pid": a.pid })),
                render_written,
                never,
            ),
        },
        MeshCommand::Session(s) => match s.command {
            MeshSessionCommand::Open(a) => {
                // read here, in the process the client started, and not by the server: the
                // client is this executable's ancestor, and the server's is somebody else
                let client = a.client_pid.as_deref().and_then(|pid| match pid {
                    "auto" => crate::mesh::cooperation::client_process(),
                    pid => pid.parse::<u32>().ok().and_then(|pid| {
                        crate::mesh::cooperation::process_facts(pid).map(|p| (pid, p.started))
                    }),
                });
                let (client_pid, client_started) = client.unzip();
                ask(
                    &a.query,
                    "POST",
                    "/api/v1/mesh/sessions",
                    Some(json!({
                        "session": a.session,
                        "client": a.client,
                        "worker": a.worker,
                        "intent": a.intent,
                        "task": a.task,
                        "issue": a.issue,
                        "milestone": a.milestone,
                        "branch": a.branch,
                        "head": a.head,
                        "client_pid": client_pid,
                        "client_started": client_started,
                    })),
                    render_written,
                    never,
                )
            }
            MeshSessionCommand::Close(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/sessions/close",
                Some(json!({ "session": a.session })),
                render_written,
                never,
            ),
        },
        MeshCommand::Handover(h) => match h.command {
            MeshHandoverCommand::Publish(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/handovers",
                Some(json!({ "path": a.path, "issue": a.issue, "milestone": a.milestone })),
                render_written,
                never,
            ),
            MeshHandoverCommand::Consume(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/handovers/consume",
                Some(json!({
                    "handover": a.handover,
                    "session": a.session,
                    "materialize": !a.no_materialize,
                })),
                render_consumed,
                never,
            ),
        },
        MeshCommand::Review(r) => match r.command {
            MeshReviewCommand::Request(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/reviews",
                Some(json!({
                    "session": a.session,
                    "subject": a.subject,
                    "scope": a.scope,
                    "issue": a.issue,
                    "reviewer": a.reviewer,
                    "body": a.body,
                })),
                render_written,
                never,
            ),
            MeshReviewCommand::Answer(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/reviews/answer",
                Some(json!({
                    "request": a.request,
                    "session": a.session,
                    "verdict": a.verdict,
                    "note": a.note,
                })),
                render_written,
                never,
            ),
            MeshReviewCommand::Withdraw(a) => ask(
                &a.query,
                "POST",
                "/api/v1/mesh/reviews/withdraw",
                Some(json!({
                    "request": a.request,
                    "session": a.session,
                    "note": a.note,
                })),
                render_written,
                never,
            ),
        },
    }
}

/// `text` cut to at most `max` characters, with an ellipsis when it was longer.
fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

fn never(_: &Value) -> bool {
    false
}

/// A report whose verdict is not `ok`.
fn not_ok(v: &Value) -> bool {
    v["ok"] != json!(true)
}

/// `mesh doctor`: the running server's report when one answers for this checkout
/// ([`choose`]), because its `runtime` check is that server's verdict on the declaration;
/// this process's otherwise. `--build-host` adds the build host's own guard (I4343). Exit
/// 10 when a check failed.
fn doctor(args: MeshDoctorArgs) -> Result<u8> {
    let serving = server_url(&args.query)?;
    doctor_through(serving, args)
}

/// [`doctor`] once the server that answers, if any, is known.
fn doctor_through(serving: Option<Serving>, args: MeshDoctorArgs) -> Result<u8> {
    let build_host = args.build_host;
    match serving {
        Some(serving) => ask_at(
            &serving.url,
            &args.query,
            "GET",
            if build_host {
                "/api/v1/mesh/doctor?build_host=true"
            } else {
                "/api/v1/mesh/doctor"
            },
            None,
            render_doctor,
            not_ok,
        ),
        None => in_process(
            args.query,
            &["mesh", "doctor"],
            json!({ "build_host": build_host }),
            render_doctor,
            not_ok,
        ),
    }
}

/// Percent-encode a query value: everything but unreserved characters.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Execute the capability the CLI path names, in this process, and render it; exit 10 when
/// `failed` says the answer is a failed verdict.
fn in_process(
    args: MeshQueryArgs,
    path: &[&str],
    input: Value,
    render: fn(&Value) -> String,
    failed: fn(&Value) -> bool,
) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let ctx = &app.context;
    let words: Vec<String> = path.iter().map(|w| w.to_string()).collect();
    let id = ctx
        .registry
        .by_cli(&words)
        .map(|c| c.id.as_str())
        .ok_or_else(|| Error::Protocol {
            reason: format!(
                "no capability is exposed as `majordomus {}`",
                path.join(" ")
            ),
        })?;
    let value = ctx.execute(id, input).map_err(map)?;
    emit(&args, &value, render);
    Ok(if failed(&value) { EXIT_REFUSED } else { 0 })
}

/// The server a mesh command asks.
#[derive(Debug, PartialEq)]
struct Serving {
    url: String,
    /// The other checkout whose server answers, when this one has none of its own.
    borrowed_from: Option<String>,
}

/// The server of this repository that answers for this checkout, from `server.status`'s
/// list of every checkout's server: this checkout's when it is ready, otherwise the
/// primary's, otherwise the first other ready one. A linked worktree is a checkout of the
/// same repository, and the mesh — the machine's identity, its links, its journal — is
/// the repository's, so a worktree without a server of its own cooperates through the
/// running one rather than reporting the mesh inactive or starting a second server.
fn choose(servers: &[Value]) -> Option<Serving> {
    let ready = |s: &&Value| s["standing"] == json!("ready") && s["lease"]["url"].is_string();
    let url = |s: &Value| s["lease"]["url"].as_str().unwrap_or_default().to_string();
    if let Some(own) = servers
        .iter()
        .filter(ready)
        .find(|s| s["this_checkout"] == json!(true))
    {
        return Some(Serving {
            url: url(own),
            borrowed_from: None,
        });
    }
    let other = servers
        .iter()
        .filter(ready)
        .find(|s| s["primary"] == json!(true))
        .or_else(|| servers.iter().find(|s| ready(s)))?;
    Some(Serving {
        url: url(other),
        borrowed_from: Some(
            other["worktree"]
                .as_str()
                .unwrap_or("another checkout")
                .to_string(),
        ),
    })
}

/// The ready server that answers for this checkout ([`choose`]), and a note on stderr when
/// it is another checkout's.
fn server_url(args: &MeshQueryArgs) -> Result<Option<Serving>> {
    let app = App::load(&args.repo)?;
    let status = app
        .context
        .execute("server.status", json!({}))
        .map_err(map)?;
    let servers = status["servers"].as_array().cloned().unwrap_or_default();
    let serving = choose(&servers);
    if let Some(Serving {
        url,
        borrowed_from: Some(worktree),
    }) = &serving
    {
        eprintln!(
            "mesh: this checkout has no running server; asking the server of {worktree} at {url} (the same repository)"
        );
    }
    Ok(serving)
}

/// Why a request cannot go through another checkout's server, when it cannot: it reads or
/// writes the files of the checkout whose server answers it. A published handover is read
/// from that checkout's `.ai/local/state/handovers/` (the latest, or the path named under
/// it), so through a borrowed server it would publish the other checkout's record; a
/// consumed handover is materialized there, so it would land in the other checkout.
fn touches_the_serving_checkout(target: &str, body: Option<&Value>) -> Option<&'static str> {
    match target {
        "/api/v1/mesh/handovers" => Some(
            "publishing through it would read that checkout's handovers, not this one's: publish from a checkout with its own running server (`majordomus serve ensure` here)",
        ),
        "/api/v1/mesh/handovers/consume"
            if body.is_some_and(|b| b["materialize"] != json!(false)) =>
        {
            Some("consuming through it would write the handover into that checkout: pass --no-materialize, or consume it there")
        }
        _ => None,
    }
}

/// Ask the running server that answers for this checkout ([`choose`]), and render the
/// answer. No running server in the repository is an answer for a question and a refusal
/// for a command: the mesh lives in the server.
fn ask(
    args: &MeshQueryArgs,
    method: &str,
    target: &str,
    body: Option<Value>,
    render: fn(&Value) -> String,
    failed: fn(&Value) -> bool,
) -> Result<u8> {
    let serving = server_url(args)?;
    ask_through(serving, args, method, target, body, render, failed)
}

/// [`ask`] once the server that answers, if any, is known.
fn ask_through(
    serving: Option<Serving>,
    args: &MeshQueryArgs,
    method: &str,
    target: &str,
    body: Option<Value>,
    render: fn(&Value) -> String,
    failed: fn(&Value) -> bool,
) -> Result<u8> {
    let Some(serving) = serving else {
        let answer = json!({
            "active": false,
            "reason": "no running server for any checkout of this repository: the mesh lives inside the shared server (majordomus serve ensure in the primary checkout starts one)",
        });
        emit(args, &answer, render);
        return Ok(if method == "GET" { 0 } else { EXIT_REFUSED });
    };
    if let Some(worktree) = &serving.borrowed_from {
        if let Some(why) = touches_the_serving_checkout(target, body.as_ref()) {
            let message = format!(
                "this checkout has no running server, and the one answering is {worktree}'s; {why}"
            );
            match args.format {
                OutputFormat::Json => println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "error": { "code": "borrowed_server", "message": message }
                    }))
                    .unwrap_or_default()
                ),
                OutputFormat::Text => eprintln!("mesh: borrowed_server: {message}"),
            }
            return Ok(EXIT_REFUSED);
        }
    }
    ask_at(&serving.url, args, method, target, body, render, failed)
}

/// [`ask`] of the server at `url`, already found.
fn ask_at(
    url: &str,
    args: &MeshQueryArgs,
    method: &str,
    target: &str,
    body: Option<Value>,
    render: fn(&Value) -> String,
    failed: fn(&Value) -> bool,
) -> Result<u8> {
    let timeout = if target.ends_with("/verify") {
        VERIFY_TIMEOUT
    } else {
        REQUEST_TIMEOUT
    };
    let payload = body.map(|b| strip_nulls(b).to_string());
    let reply = crate::mcp::bridge::request(
        url,
        method,
        target,
        &[("Content-Type", "application/json")],
        payload.as_deref(),
        timeout,
    )
    .map_err(|e| Error::Protocol {
        reason: format!("{url}{target}: {e}"),
    })?;
    let value: Value = serde_json::from_str(&reply.body).map_err(|e| Error::Protocol {
        reason: format!("{url}{target}: status {}, not JSON: {e}", reply.status),
    })?;
    if reply.status != 200 {
        // A typed refusal from the capability: printed, and exit 10.
        if let Some(error) = value.get("error") {
            match args.format {
                OutputFormat::Json => println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                ),
                OutputFormat::Text => eprintln!(
                    "mesh: {}: {}",
                    error["code"].as_str().unwrap_or("error"),
                    error["message"].as_str().unwrap_or("")
                ),
            }
            return Ok(EXIT_REFUSED);
        }
        return Err(Error::Protocol {
            reason: format!("{url}{target}: status {}", reply.status),
        });
    }
    emit(args, &value, render);
    Ok(if failed(&value) { EXIT_REFUSED } else { 0 })
}

/// `mesh beat --hook <provider>`: the beat the provider's hook event on `stdin` stands for
/// (I3992), asked of the server the provider session joined. It prints nothing and answers
/// 0 whatever happens — no payload, an event that is no beat, no server, a refusal, a
/// timeout — because a hook that fails or writes to stdout (which `UserPromptSubmit` hands
/// the model) is felt by the person, and a mark on the mesh is not worth that.
///
/// It runs on every tool call, so it builds no index and discovers nothing: the checkout is
/// the one its caller names with `--repo` (the hook passes its checkout's root), and that
/// checkout's own ready server is read from its lease ([`server_of`]) — the server the
/// provider's start event opened the session on. Discovering the repository is for its
/// owners alone (tests/discovery_has_its_owners.rs).
///
/// [`server_of`]: crate::integration::exclusive::server_of
fn hook_beat(provider: &str, query: &MeshQueryArgs, stdin: &mut dyn Read) -> u8 {
    let Some(body) = hook_body(provider, stdin) else {
        return 0;
    };
    let root = query
        .repo
        .repo
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    // the path as the lease records it: a hook names its checkout through a symlinked
    // directory as readily as not (macOS's /var is /private/var)
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    if let Some(server) = crate::integration::exclusive::server_of(&root) {
        use crate::integration::exclusive::Mesh;
        let _ = server.ask("POST", "/api/v1/mesh/beats", Some(body));
    }
    0
}

/// The `mesh.beat` input the hook payload on `stdin` stands for, as the JSON body to post;
/// `None` when it stands for none. The payload is one JSON object, read up to a bound.
fn hook_body(provider: &str, stdin: &mut dyn Read) -> Option<Value> {
    let mut payload = String::new();
    stdin.take(1 << 20).read_to_string(&mut payload).ok()?;
    let input = crate::capability::builtin::mesh::BeatInput::from_hook(provider, &payload)?;
    serde_json::to_value(&input).ok()
}

/// Drop `null` members, so an omitted option is absent rather than null in the input.
fn strip_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, strip_nulls(v)))
                .collect(),
        ),
        other => other,
    }
}

fn emit(args: &MeshQueryArgs, value: &Value, render: fn(&Value) -> String) {
    match args.format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(value).unwrap_or_default()
            )
        }
        OutputFormat::Text => println!("{}", render(value)),
    }
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn inactive(v: &Value) -> Option<String> {
    (v["active"] == json!(false)).then(|| {
        format!(
            "cooperation inactive\nreason     {}",
            v["reason"].as_str().unwrap_or("unknown")
        )
    })
}

fn render_status(v: &Value) -> String {
    let mut out = String::new();
    let active = v["active"].as_bool().unwrap_or(false);
    out.push_str(&format!(
        "mesh       {}\n",
        if active { "active" } else { "inactive" }
    ));
    if let Some(reason) = v["reason"].as_str() {
        out.push_str(&format!("reason     {reason}\n"));
    }
    if let Some(id) = v["identity"]["node_id"].as_str() {
        out.push_str(&format!(
            "node       {id} ({})\n",
            v["identity"]["display_name"].as_str().unwrap_or("")
        ));
    }
    if let Some(policy) = v["trust_policy"].as_str() {
        out.push_str(&format!("trust      {policy}\n"));
    }
    for p in v["providers"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "provider   {} {} sent {} received {}{}\n",
            p["id"].as_str().unwrap_or("?"),
            p["state"].as_str().unwrap_or("?"),
            p["sent"],
            p["received"],
            p["detail"]
                .as_str()
                .map(|d| format!(" — {d}"))
                .unwrap_or_default(),
        ));
    }
    let t = &v["tallies"];
    out.push_str(&format!(
        "nodes      {} ({} trusted, {} present); accepted {}, replayed {}, expired {}",
        t["nodes"], t["trusted"], t["present"], t["accepted"], t["replayed"], t["expired"]
    ));
    out
}

fn render_nodes(v: &Value) -> String {
    if v["active"] == json!(false) {
        return render_status(v);
    }
    let nodes = v["nodes"].as_array().cloned().unwrap_or_default();
    if nodes.is_empty() {
        return "mesh       0 node(s) observed".into();
    }
    let mut out = format!("mesh       {} node(s)\n", nodes.len());
    for n in &nodes {
        let sources: Vec<&str> = n["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["source"].as_str())
            .collect();
        out.push_str(&format!(
            "{}-{}  {}  trust {}  {}  [{}]  last seen {}\n",
            n["node_id"].as_str().unwrap_or("?"),
            n["runtime"].as_str().unwrap_or(""),
            n["display_name"].as_str().unwrap_or(""),
            n["trust"]["state"].as_str().unwrap_or("?"),
            n["presence"].as_str().unwrap_or("?"),
            sources.join(","),
            n["last_seen"].as_str().unwrap_or("?"),
        ));
    }
    out.trim_end().to_string()
}

/// `mesh build-cache ensure`: the capability answered in this process, whose exit code is the
/// command's own, so that a caller replacing `npm ci` with it sees the same failure.
fn build_cache_ensure(e: MeshBuildCacheEnsureArgs) -> Result<u8> {
    let app = App::load(&e.query.repo)?;
    let input = json!({ "kind": e.kind, "dir": e.dir, "command": e.command });
    let value = app
        .context
        .execute("mesh.build_cache.ensure", input)
        .map_err(map)?;
    emit(&e.query, &value, render_build_cache_ensure);
    Ok(ensure_exit(&value))
}

/// The command's exit code, clamped to what a process can return; 0 when nothing ran, 1 when
/// it could not start or a signal ended it.
fn ensure_exit(v: &Value) -> u8 {
    if !v["command"].is_object() {
        return 0;
    }
    match v["command"]["exit"].as_i64() {
        Some(0) => 0,
        Some(n) => u8::try_from(n.clamp(1, 255)).unwrap_or(1),
        None => 1,
    }
}

/// `mesh build-cache ensure`: where the content came from, and every note.
fn render_build_cache_ensure(v: &Value) -> String {
    let mut out = format!("kind       {} ({})\n", s(v, "kind"), s(v, "dir"));
    out.push_str(&format!(
        "key        {}\n",
        v["key"].as_str().unwrap_or("none")
    ));
    out.push_str(&format!("target     {}\n", s(v, "target")));
    out.push_str(&format!(
        "source     {}\n",
        s(v, "source").replace('_', " ")
    ));
    if v["command"].is_object() {
        let argv: Vec<&str> = v["command"]["argv"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let exit = v["command"]["exit"]
            .as_i64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "none".into());
        out.push_str(&format!("command    {} -> exit {exit}\n", argv.join(" ")));
    }
    let saved: Vec<&str> = v["saved"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !saved.is_empty() {
        out.push_str(&format!("saved      {}\n", saved.join(", ")));
    }
    let gib = |n: &Value| n.as_u64().unwrap_or(0) as f64 / (1024.0 * 1024.0 * 1024.0);
    out.push_str(&format!(
        "local      {}  {:.2} of {:.0} GiB, {} pruned\n",
        s(&v["local"], "dir"),
        gib(&v["local"]["bytes"]),
        gib(&v["local"]["bound_bytes"]),
        v["local"]["pruned"].as_u64().unwrap_or(0)
    ));
    for note in v["notes"].as_array().into_iter().flatten() {
        out.push_str(&format!("note       {}\n", note.as_str().unwrap_or("")));
    }
    out.trim_end().to_string()
}

/// `mesh build-cache env`: a fact of this machine (its sccache, its node file, its store), so
/// it is answered without loading a repository: a compile in any directory asks it.
fn build_cache_env(args: MeshBuildCacheEnvArgs) -> Result<u8> {
    use crate::mesh::build_cache::env::{report, script, EnvOptions};
    let answer = report(&EnvOptions {
        sccache: args.sccache.unwrap_or_else(|| "sccache".to_string()),
        node_file: args.node_file,
        credentials: args.credentials,
    });
    match args.format {
        OutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&answer).unwrap_or_default()
        ),
        OutputFormat::Text => print!("{}", script(&answer)),
    }
    Ok(0)
}

/// `mesh build-cache key`: one line per cached thing, its key or why it has none.
fn render_build_cache_key(v: &Value) -> String {
    let mut out = format!("platform   {}\n", v["platform"].as_str().unwrap_or(""));
    let kinds = v["kinds"].as_array().cloned().unwrap_or_default();
    if kinds.is_empty() {
        out.push_str("no lockfile is tracked: nothing here is cacheable\n");
    }
    for k in kinds {
        let kind = k["kind"].as_str().unwrap_or("");
        let dir = k["dir"].as_str().unwrap_or("");
        match k["key"].as_str() {
            Some(key) => out.push_str(&format!("{kind:<16} {dir:<12} {key}\n")),
            None => out.push_str(&format!(
                "{kind:<16} {dir:<12} no key: {}\n",
                k["unavailable"].as_str().unwrap_or("unknown")
            )),
        }
        out.push_str(&format!(
            "{:<29} -> {}\n",
            "",
            k["location"].as_str().unwrap_or("")
        ));
    }
    out
}

fn render_who(v: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = format!(
        "{} {} on {}: {}{}\n",
        text(&v["kind"]),
        text(&v["subject"]),
        text(&v["host"]),
        if v["known"] == json!(true) {
            "known"
        } else {
            "unknown"
        },
        if v["leftover"] == json!(true) {
            ", a leftover"
        } else {
            ""
        }
    );
    for o in v["owners"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "owner      {}  peer {}  issue {}{}\n",
            o["session"].as_str().unwrap_or("-"),
            o["peer"].as_str().unwrap_or("-"),
            o["issue"].as_str().unwrap_or("-"),
            o["name"]
                .as_str()
                .map(|n| format!("  name {n}"))
                .unwrap_or_default()
        ));
        if let Ok(a) = serde_json::from_value::<crate::peers::PeerAddress>(o["address"].clone()) {
            out.push_str(&format!("address    {}\n", a.line()));
        }
        for b in o["basis"].as_array().into_iter().flatten() {
            out.push_str(&format!("  because  {}\n", text(b)));
        }
    }
    for p in v["chain"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "process    {} <- {}  group {}  {}\n",
            p["pid"],
            p["ppid"],
            p["pgid"],
            p["command"].as_str().unwrap_or("")
        ));
    }
    for e in v["evidence"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{} {:<12} {}\n",
            if e["used"] == json!(true) {
                "used    "
            } else {
                "consulted"
            },
            text(&e["source"]),
            text(&e["detail"])
        ));
    }
    for m in v["missing"].as_array().into_iter().flatten() {
        out.push_str(&format!("missing    {}\n", text(m)));
    }
    out
}

fn render_enrolment(v: &Value) -> String {
    format!(
        "{}   {}\nkey        {}\nnext       {}",
        if v["added"] == json!(true) {
            "enrolled"
        } else {
            "listed  "
        },
        v["path"].as_str().unwrap_or_default(),
        v["key"].as_str().unwrap_or_default(),
        v["next"].as_str().unwrap_or_default()
    )
}

fn render_identity(v: &Value) -> String {
    let mut out = String::new();
    out.push_str(&format!("present    {}\n", v["present"]));
    if let Some(path) = v["path"].as_str() {
        out.push_str(&format!("path       {path}\n"));
    }
    if let Some(id) = v["identity"]["node_id"].as_str() {
        out.push_str(&format!("node       {id}\n"));
        out.push_str(&format!(
            "name       {}\n",
            v["identity"]["display_name"].as_str().unwrap_or("")
        ));
        out.push_str(&format!(
            "key        {}\n",
            v["identity"]["public_key"].as_str().unwrap_or("")
        ));
    }
    if let Some(error) = v["error"].as_str() {
        out.push_str(&format!("error      {error}\n"));
    }
    out.trim_end().to_string()
}

fn render_checks(v: &Value, out: &mut String) {
    for c in v["checks"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{}  {:<12} {}\n",
            // a check that holds and still names a remedy is a warning
            match (c["ok"] == json!(true), c["remediation"].is_string()) {
                (true, false) => "ok  ",
                (true, true) => "WARN",
                (false, _) => "FAIL",
            },
            c["check"].as_str().unwrap_or("?"),
            c["detail"].as_str().unwrap_or(""),
        ));
        if let Some(impact) = c["impact"].as_str() {
            out.push_str(&format!("      impact      {impact}\n"));
        }
        if let Some(remedy) = c["remediation"].as_str() {
            out.push_str(&format!("      remedy      {remedy}\n"));
        }
    }
}

fn render_firewall(v: &Value) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "backend     {} ({})\n",
        s(v, "backend"),
        s(v, "platform")
    ));
    let plan = &v["plan"];
    let rules = plan["rules"].as_array().cloned().unwrap_or_default();
    let networks = strings(&plan["networks"]);
    out.push_str(&format!(
        "plan        {} rule(s){}\n",
        rules.len(),
        if networks.is_empty() {
            String::new()
        } else {
            format!(" from {}", networks.join(", "))
        }
    ));
    for r in &rules {
        let to = match r["destination"].as_str() {
            Some(group) => format!("{}/{} to {group}", s(r, "protocol"), r["port"]),
            None => format!("{}/{}", s(r, "protocol"), r["port"]),
        };
        let from = strings(&r["sources"]);
        out.push_str(&format!(
            "  {:<10} {to} from {} — {}\n",
            s(r, "role"),
            if from.is_empty() {
                "any".to_string()
            } else {
                from.join(", ")
            },
            s(r, "reason")
        ));
    }
    out.push_str(&format!(
        "observation {}: {}\n",
        s(&v["observation"], "state"),
        s(&v["observation"], "detail")
    ));
    if let Some(blocked) = v["blocked_recently"].as_object() {
        let counts: Vec<String> = blocked
            .iter()
            .map(|(port, n)| format!("{port}: {n}"))
            .collect();
        out.push_str(&format!(
            "blocked     {} (kernel log, last {} s)\n",
            if counts.is_empty() {
                "none".to_string()
            } else {
                counts.join(", ")
            },
            v["window_seconds"]
        ));
    }
    let commands = v["commands"].as_array().cloned().unwrap_or_default();
    if !commands.is_empty() {
        out.push_str("commands    what `sudo majordomus mesh firewall apply` runs:\n");
        for c in &commands {
            out.push_str(&format!("  {}\n", s(c, "line")));
        }
    }
    out.push_str(&format!("verdict     {}", s(v, "verdict")));
    out
}

fn render_provision(v: &Value) -> String {
    let mut out = format!(
        "mode        {}\nroot        {}\n",
        s(v, "mode"),
        s(v, "root")
    );
    for f in v["plan"]["files"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{:<13} {} {} ({})\n",
            s(f, "state"),
            s(f, "mode"),
            s(f, "path"),
            s(f, "source")
        ));
    }
    for e in v["plan"]["edits"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{:<13} {}\n",
            if e["owed"] == json!(true) {
                "edit"
            } else {
                "current"
            },
            s(e, "path")
        ));
    }
    for st in v["plan"]["steps"].as_array().into_iter().flatten() {
        out.push_str(&format!("step ({})  {}\n", s(st, "when"), s(st, "line")));
    }
    out.push_str(&format!(
        "plan        {} change(s) owed, {} not observable here\n",
        v["plan"]["changes"], v["plan"]["unobservable"]
    ));
    if let Some(a) = v.get("apply").filter(|a| a.is_object()) {
        if let Some(r) = a["refused"].as_str() {
            out.push_str(&format!("refused     {r}\n"));
        }
        for p in a["written"].as_array().into_iter().flatten() {
            out.push_str(&format!("written     {}\n", p.as_str().unwrap_or("")));
        }
        for r in a["ran"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "{}  {}\n",
                if r["ok"] == json!(true) {
                    "ok  "
                } else {
                    "FAIL"
                },
                s(r, "line")
            ));
        }
        for k in a["skipped"].as_array().into_iter().flatten() {
            out.push_str(&format!("skipped     {}\n", k.as_str().unwrap_or("")));
        }
    }
    out.push_str(&format!(
        "verdict     {}",
        if v["ok"] == json!(true) {
            "ok"
        } else {
            "not provisioned (see above)"
        }
    ));
    out
}

fn render_firewall_apply(v: &Value) -> String {
    let mut out = String::new();
    if let Some(refused) = v["refused"].as_str() {
        out.push_str(&format!("refused     {refused}\n"));
    }
    for a in v["applied"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{}  {}\n",
            if a["ok"] == json!(true) {
                "ok  "
            } else {
                "FAIL"
            },
            s(a, "line")
        ));
        for line in s(a, "output").lines() {
            out.push_str(&format!("      {line}\n"));
        }
    }
    out.push_str(&format!(
        "observation {}: {}\n",
        s(&v["observation"], "state"),
        s(&v["observation"], "detail")
    ));
    out.push_str(&format!(
        "verdict     {}",
        if v["ok"] == json!(true) {
            "the host firewall admits the mesh"
        } else {
            "the host firewall does not admit the mesh (see above)"
        }
    ));
    out
}

/// The strings of a JSON array; nothing for anything else.
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(str::to_string))
        .collect()
}

fn render_doctor(v: &Value) -> String {
    let mut out = String::new();
    render_checks(v, &mut out);
    out.push_str(&format!(
        "verdict    {}",
        if v["ok"] == json!(true) {
            "every check holds"
        } else {
            "a check failed (see above)"
        }
    ));
    out
}

fn short(key: &str) -> String {
    match key.split_once('-') {
        Some((node, runtime)) => format!("{}…-{runtime}", &node[..node.len().min(8)]),
        None => key.to_string(),
    }
}

fn render_session(sess: &Value, indent: &str, out: &mut String) {
    let info = &sess["info"];
    out.push_str(&format!(
        "{indent}session  {} {} [{}]{}{}\n",
        s(info, "client"),
        s(sess, "state"),
        s(info, "session"),
        info["intent"]
            .as_str()
            .map(|i| format!(" — {i}"))
            .unwrap_or_default(),
        info["issue"]
            .as_str()
            .map(|i| format!(" ({i})"))
            .unwrap_or_default(),
    ));
    // what it is doing or waiting on, and when it last showed progress (I3990, I3992)
    let doing = match (sess["blocked"].as_str(), sess["phase"].as_str()) {
        (Some(why), _) => Some(format!("blocked: {why} — waiting on a person")),
        (None, Some(phase)) => Some(format!("phase {phase}")),
        (None, None) => None,
    };
    let progress = sess["progress_ms"]
        .as_u64()
        .map(|ms| format!("progress {} s ago", ms / 1000));
    let line: Vec<String> = [doing, progress].into_iter().flatten().collect();
    if !line.is_empty() {
        out.push_str(&format!("{indent}  {}\n", line.join("; ")));
    }
    for c in sess["claims"].as_array().into_iter().flatten() {
        let scope: Vec<&str> = c["scope"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push_str(&format!(
            "{indent}  claim  {} {} {}{}\n",
            scope.join(","),
            s(c, "mode"),
            c["state"]["state"].as_str().unwrap_or("?"),
            c["state"]["detail"]
                .as_str()
                .map(|d| format!(" ({d})"))
                .unwrap_or_default(),
        ));
    }
}

/// A runtime's version and follow setting as `mesh peers` prints them: ` v1.3.0 follow
/// stable`, each half only when the runtime said it (I2723).
fn version_and_follow(r: &Value) -> String {
    let mut out = String::new();
    if let Some(v) = r["version"].as_str() {
        out.push_str(&format!(" v{v}"));
    }
    if let Some(f) = r["follow"].as_str() {
        out.push_str(&format!(" follow {f}"));
    }
    out
}

/// The path a link takes, as `mesh peers` and `mesh peer` print it (I3187): the endpoint it
/// stands on and the rule that chose it, then every candidate with its source and expiry, and
/// — with `attempts` — the dial attempts with their outcome and latency.
fn render_path(link: &Value, indent: &str, attempts: bool, out: &mut String) {
    let path = &link["connectivity"];
    if !path.is_object() {
        return;
    }
    out.push_str(&format!(
        "{indent}path     {} {}: {}\n",
        path["chosen"].as_str().unwrap_or("none"),
        s(path, "rule"),
        s(path, "reason"),
    ));
    let candidates = path["candidates"].as_array().into_iter().flatten();
    let expired = path["expired"].as_array().into_iter().flatten();
    for (c, live) in candidates
        .map(|c| (c, true))
        .chain(expired.map(|c| (c, false)))
    {
        out.push_str(&format!(
            "{indent}  candidate {} {}{} observed {} {}\n",
            s(c, "endpoint"),
            s(c, "source"),
            c["via"]
                .as_str()
                .map(|v| format!(" via {v}"))
                .unwrap_or_default(),
            s(c, "observed_at"),
            match (live, c["expires_at"].as_str()) {
                (false, Some(at)) => format!("expired {at}, not dialed"),
                (_, Some(at)) => format!("expires {at}"),
                (_, None) => "declared".to_string(),
            },
        ));
    }
    if !attempts {
        return;
    }
    for a in path["attempts"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{indent}  attempt   {} {} {} at {}{}\n",
            s(a, "endpoint"),
            s(a, "outcome"),
            a["latency_ms"]
                .as_u64()
                .map_or_else(|| "unknown latency".to_string(), |ms| format!("{ms}ms")),
            s(a, "at"),
            a["detail"]
                .as_str()
                .map(|d| format!(" — {d}"))
                .unwrap_or_default(),
        ));
    }
}

fn render_peers(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    let mut out = String::new();
    out.push_str(&format!("runtime    {}\n", s(v, "runtime")));
    out.push_str(&format!("repository {}\n", s(v, "repository")));
    for m in v["machines"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "machine    {} {} ({})\n",
            s(m, "name"),
            s(m, "node"),
            if m["local"] == json!(true) {
                "local"
            } else {
                "remote"
            }
        ));
        for r in m["runtimes"].as_array().into_iter().flatten() {
            let link = &r["link"];
            out.push_str(&format!(
                "  runtime  {} {}{}{}{}{}\n",
                short(s(r, "runtime")),
                s(r, "liveness"),
                version_and_follow(r),
                if link.is_object() {
                    format!(" link {}", s(link, "state"))
                } else {
                    String::new()
                },
                r["last_beat_ms"]
                    .as_u64()
                    .map(|ms| format!(" beat {:.1}s ago", ms as f64 / 1000.0))
                    .unwrap_or_default(),
                link["rtt_ms"]
                    .as_u64()
                    .map(|ms| format!(" rtt {ms}ms"))
                    .unwrap_or_default(),
            ));
            render_path(link, "    ", false, &mut out);
            for sess in r["sessions"].as_array().into_iter().flatten() {
                render_session(sess, "    ", &mut out);
            }
        }
    }
    for r in v["refused"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "refused    {} {} {}: {}\n",
            s(r, "endpoint"),
            s(r, "direction"),
            s(&r["refusal"], "code"),
            s(&r["refusal"], "detail")
        ));
    }
    out.push_str(&format!("digest     {}", s(v, "digest")));
    out
}

fn render_peer(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    if v["found"] != json!(true) {
        return format!("not found  {}", v["reason"].as_str().unwrap_or(""));
    }
    let r = &v["runtime"];
    let mut out = format!(
        "machine    {}\nruntime    {}\nliveness   {}\n",
        s(v, "machine"),
        s(r, "runtime"),
        s(r, "liveness")
    );
    let link = &r["link"];
    if link.is_object() {
        out.push_str(&format!(
            "link       {} (out {}, in {}) protocol {} handshakes {} reconnects {} restarts {} failures {}\n",
            s(link, "state"),
            link["outbound"],
            link["inbound"],
            link["protocol"],
            link["handshakes"],
            link["reconnects"],
            link["restarts"],
            link["failures"]
        ));
        render_path(link, "", true, &mut out);
    }
    for sess in r["sessions"].as_array().into_iter().flatten() {
        render_session(sess, "", &mut out);
    }
    out.trim_end().to_string()
}

/// `path` with the view's flags as its query string, each value encoded.
fn viewed(path: &str, v: &crate::cli::MeshViewArgs) -> String {
    let pairs: Vec<String> = v
        .pairs()
        .iter()
        .map(|pair| {
            // every pair is `key=value`: `MeshViewArgs::pairs` writes them so
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            format!("{key}={}", encode(value))
        })
        .collect();
    if pairs.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{}", pairs.join("&"))
    }
}

/// The `mesh.events` route `mesh events` asks: each flag given becomes one query pair, and
/// no flag is the bare route under the server's own default page.
fn events_target(a: &crate::cli::MeshEventsArgs) -> String {
    let mut pairs = Vec::new();
    if let Some(after) = a.after {
        pairs.push(format!("after={after}"));
    }
    if let Some(cursor) = &a.cursor {
        pairs.push(format!("cursor={}", encode(cursor)));
    }
    if let Some(limit) = a.limit {
        pairs.push(format!("limit={limit}"));
    }
    if a.newest {
        pairs.push("newest=true".to_string());
    }
    if a.beats {
        pairs.push("beats=true".to_string());
    }
    let target = "/api/v1/mesh/events";
    if pairs.is_empty() {
        target.to_string()
    } else {
        format!("{target}?{}", pairs.join("&"))
    }
}

/// The summary view of `mesh.state`: the totals, then each runtime, the open reviews and
/// the untaken handovers, each list followed by how many it did not show.
fn render_summary(sm: &Value) -> String {
    let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    let mut out = format!(
        "sessions   {} active, {} closed, {} expired\nclaims     {} held, {} conflicted, {} released, {} expired\noverlaps   {}\n",
        n(&sm["sessions"], "active"),
        n(&sm["sessions"], "closed"),
        n(&sm["sessions"], "expired"),
        n(&sm["claims"], "held"),
        n(&sm["claims"], "conflicted"),
        n(&sm["claims"], "released"),
        n(&sm["claims"], "expired"),
        n(sm, "overlaps"),
    );
    let more = |out: &mut String, k: &str, what: &str| {
        let past = n(sm, k);
        if past > 0 {
            out.push_str(&format!("           and {past} more {what}\n"));
        }
    };
    for r in sm["runtimes"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "runtime    {} {}{} sessions {} active claims {} held{}\n",
            short(s(r, "runtime")),
            s(r, "liveness"),
            r["last_beat_ms"]
                .as_u64()
                .map(|ms| format!(" beat {:.1}s ago", ms as f64 / 1000.0))
                .unwrap_or_default(),
            n(&r["sessions"], "active"),
            n(&r["claims"], "held"),
            r["newest_claim"]
                .as_object()
                .map(|c| format!(
                    " newest {}{}",
                    c.get("issue").and_then(Value::as_str).unwrap_or("-"),
                    c.get("intent")
                        .and_then(Value::as_str)
                        .map(|i| format!(" — {i}"))
                        .unwrap_or_default()
                ))
                .unwrap_or_default(),
        ));
    }
    more(&mut out, "runtimes_not_listed", "runtime(s)");
    for r in sm["open_reviews"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "review     {} {} open\n",
            s(r, "key"),
            s(r, "subject")
        ));
    }
    more(&mut out, "open_reviews_not_listed", "open review(s)");
    for h in sm["untaken_handovers"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "handover   {} from {} branch {} untaken\n",
            s(h, "id"),
            short(s(h, "runtime")),
            h["branch"].as_str().unwrap_or("-"),
        ));
    }
    more(
        &mut out,
        "untaken_handovers_not_listed",
        "untaken handover(s)",
    );
    out.push_str(&format!("digest     {}", s(sm, "digest")));
    out
}

fn render_state(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    if v["summary"].is_object() {
        return render_summary(&v["summary"]);
    }
    let st = &v["state"];
    let count = |k: &str| st[k].as_array().map(Vec::len).unwrap_or(0);
    let mut out = format!(
        "sessions   {}\nclaims     {}\noverlaps   {}\nhandovers  {}\nreviews    {}\n",
        count("sessions"),
        count("claims"),
        count("overlaps"),
        count("handovers"),
        count("reviews")
    );
    for c in st["claims"].as_array().into_iter().flatten() {
        let scope: Vec<&str> = c["scope"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push_str(&format!(
            "claim      {} {} {} {}{}\n",
            s(c, "key"),
            scope.join(","),
            s(c, "mode"),
            c["state"]["state"].as_str().unwrap_or("?"),
            c["state"]["detail"]
                .as_str()
                .map(|d| format!(" ({d})"))
                .unwrap_or_default(),
        ));
    }
    for h in st["handovers"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "handover   {} from {} branch {} consumed by {}\n",
            s(h, "id"),
            short(s(h, "runtime")),
            h["handover"]["branch"].as_str().unwrap_or("-"),
            h["consumed_by"].as_array().map(Vec::len).unwrap_or(0)
        ));
    }
    for r in st["reviews"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "review     {} {} {} ({} answer(s))\n",
            s(r, "key"),
            s(r, "subject"),
            s(r, "state"),
            r["answers"].as_array().map(Vec::len).unwrap_or(0)
        ));
        if let Some(result) = r["result"].as_str() {
            let first = result.lines().next().unwrap_or_default();
            out.push_str(&format!("           result: {}\n", clip(first, 120)));
        }
    }
    out.push_str(&format!("digest     {}", s(st, "digest")));
    out
}

fn render_events(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    let mut out = String::new();
    for e in v["events"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{:>6}  {}/{}  {}\n",
            e["lamport"],
            short(&s(e, "stream").chars().take(49).collect::<String>()),
            e["seq"],
            e["body"]["kind"].as_str().unwrap_or("?")
        ));
    }
    out.push_str(&format!(
        "events     {} (lamport {})",
        v["count"], v["lamport"]
    ));
    if let Some(cursor) = v["cursor"].as_str() {
        out.push_str(&format!("\nnext       --cursor {cursor}"));
    }
    out
}

fn render_verify(v: &Value) -> String {
    let mut out = String::new();
    if let Some(runtime) = v["runtime"].as_str() {
        out.push_str(&format!("runtime    {runtime}\n"));
    }
    render_checks(v, &mut out);
    for p in v["peers"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "{}  peer {} {} {}{}{} — {}\n",
            if p["round_trip"] == json!(false) || p["state"] == json!("expired") {
                "FAIL"
            } else {
                "ok  "
            },
            short(s(p, "runtime")),
            s(p, "state"),
            if p["dialed"] == json!(true) {
                "dialed"
            } else {
                "dials us"
            },
            p["rtt_ms"]
                .as_u64()
                .map(|ms| format!(" rtt {ms}ms"))
                .unwrap_or_default(),
            p["converged"]
                .as_bool()
                .map(|c| if c { " converged" } else { " NOT converged" })
                .unwrap_or_default(),
            s(p, "detail"),
        ));
    }
    out.push_str(&format!(
        "verdict    {}",
        if v["ok"] == json!(true) {
            "cooperation verified"
        } else {
            "a check or a round failed (see above)"
        }
    ));
    out
}

/// A reservation as a person reads it: the identifier, its key and claim, what each source
/// held, and what was skipped on the way.
fn render_allocation(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    let mut out = format!(
        "reserved   {} {} ({})\nclaim      {}",
        s(v, "kind"),
        s(v, "value"),
        s(v, "reservation"),
        s(v, "claim")
    );
    for src in v["sources"].as_array().into_iter().flatten() {
        let high = src["highest"]
            .as_u64()
            .map_or("none".to_string(), |h| h.to_string());
        out.push_str(&format!(
            "\nsource     {} {high}: {}",
            s(src, "source"),
            s(src, "detail")
        ));
    }
    for k in v["skipped"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "\nskipped    {} held by {} ({})",
            k["number"],
            s(k, "holder"),
            s(k, "claim")
        ));
    }
    out
}

fn render_written(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    let mut out = format!(
        "written    {}\nevent      {} (lamport {})",
        s(v, "key"),
        s(v, "event"),
        v["lamport"]
    );
    // Said only when it is not so: an event the disk did not take is not acknowledged.
    if v["durability"] == json!("not_durable") {
        out.push_str(
            "\ndisk       NOT DURABLE — held in memory and replicated to peers, not on this \
             machine's disk; `majordomus mesh doctor` says why",
        );
    }
    out
}

fn render_consumed(v: &Value) -> String {
    if let Some(text) = inactive(v) {
        return text;
    }
    let mut out = format!(
        "handover   {}\nfrom       {}\nevent      {}\n",
        s(&v["handover"], "id"),
        s(&v["handover"], "runtime"),
        s(&v["written"], "event")
    );
    if let Some(path) = v["path"].as_str() {
        out.push_str(&format!("record     {path}\n"));
    }
    out.push_str(&format!(
        "branch     {}",
        v["handover"]["handover"]["branch"].as_str().unwrap_or("-")
    ));
    out
}

fn map(e: CapabilityError) -> Error {
    Error::Protocol {
        reason: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `mesh events` asks for what its flags say and nothing else: no flag is the bare
    /// route, and `--beats` asks for the session beats the journal hides by default (I3990).
    #[test]
    fn the_events_flags_are_the_query_the_server_is_asked() {
        use clap::Parser;
        let target = |args: &[&str]| {
            let cli = crate::cli::Cli::try_parse_from(
                ["majordomus", "mesh", "events"].iter().chain(args),
            )
            .unwrap();
            let crate::cli::Command::Mesh(mesh) = cli.command else {
                panic!("expected `mesh`")
            };
            let MeshCommand::Events(events) = mesh.command else {
                panic!("expected `events`")
            };
            events_target(&events)
        };
        assert_eq!(target(&[]), "/api/v1/mesh/events");
        assert_eq!(
            target(&["--beats"]),
            "/api/v1/mesh/events?beats=true",
            "beats are asked for by name"
        );
        assert_eq!(
            target(&["--after", "42", "--limit", "10", "--newest", "--beats"]),
            "/api/v1/mesh/events?after=42&limit=10&newest=true&beats=true"
        );
        assert_eq!(
            target(&["--cursor", "00000000000000aa:7", "--beats"]),
            "/api/v1/mesh/events?cursor=00000000000000aa%3A7&beats=true",
            "a cursor resumes the walk, encoded, beside the beats"
        );
    }

    /// One entry of `server.status`'s `servers`, as `checkouts_of` writes it.
    fn server(worktree: &str, primary: bool, this: bool, standing: &str, port: u16) -> Value {
        json!({
            "worktree": worktree,
            "primary": primary,
            "this_checkout": this,
            "standing": standing,
            "lease": { "url": format!("http://127.0.0.1:{port}") },
        })
    }

    #[test]
    fn this_checkouts_ready_server_answers_for_it() {
        let servers = [
            server("/r", true, false, "ready", 1),
            server("/r-wt/x", false, true, "ready", 2),
        ];
        assert_eq!(
            choose(&servers),
            Some(Serving {
                url: "http://127.0.0.1:2".into(),
                borrowed_from: None
            })
        );
    }

    #[test]
    fn a_worktree_without_a_server_borrows_the_primarys_first() {
        let servers = [
            server("/r", true, false, "ready", 1),
            server("/r-wt/x", false, true, "absent", 2),
            server("/r-wt/y", false, false, "ready", 3),
        ];
        assert_eq!(
            choose(&servers),
            Some(Serving {
                url: "http://127.0.0.1:1".into(),
                borrowed_from: Some("/r".into())
            })
        );
        // the primary not ready: the first ready other checkout
        let servers = [
            server("/r", true, false, "outdated", 1),
            server("/r-wt/x", false, true, "stale", 2),
            server("/r-wt/y", false, false, "ready", 3),
        ];
        assert_eq!(
            choose(&servers),
            Some(Serving {
                url: "http://127.0.0.1:3".into(),
                borrowed_from: Some("/r-wt/y".into())
            })
        );
        // nothing ready anywhere: no server, and the command answers so
        let servers = [
            server("/r", true, false, "absent", 1),
            server("/r-wt/x", false, true, "outdated", 2),
        ];
        assert_eq!(choose(&servers), None);
        assert_eq!(choose(&[]), None);
    }

    #[test]
    fn a_publish_and_a_materializing_consume_touch_the_serving_checkout() {
        let consume = "/api/v1/mesh/handovers/consume";
        assert!(touches_the_serving_checkout(
            consume,
            Some(&json!({ "handover": "h", "materialize": true }))
        )
        .is_some_and(|why| why.contains("--no-materialize")));
        assert_eq!(
            touches_the_serving_checkout(
                consume,
                Some(&json!({ "handover": "h", "materialize": false }))
            ),
            None
        );
        // a publish reads the serving checkout's handovers, named or latest
        assert!(touches_the_serving_checkout(
            "/api/v1/mesh/handovers",
            Some(&json!({ "path": "p" }))
        )
        .is_some_and(|why| why.contains("that checkout's handovers")));
        assert!(touches_the_serving_checkout("/api/v1/mesh/handovers", None).is_some());
        assert_eq!(
            touches_the_serving_checkout("/api/v1/mesh/claims", None),
            None
        );
        assert_eq!(touches_the_serving_checkout("/api/v1/mesh", None), None);
    }

    fn query(repo: Option<std::path::PathBuf>, format: OutputFormat) -> MeshQueryArgs {
        MeshQueryArgs {
            repo: crate::cli::RepoArgs {
                repo,
                ..Default::default()
            },
            format,
        }
    }

    /// A loopback address nothing listens on: a port the system handed out and took back.
    fn closed_url() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn a_question_outside_any_repository_is_an_error_not_an_answer() {
        let plain = tempfile::tempdir().unwrap();
        let args = query(Some(plain.path().to_path_buf()), OutputFormat::Json);
        assert!(ask(&args, "GET", "/api/v1/mesh", None, render_status, never).is_err());
    }

    /// `mesh doctor` outside any repository has no server to find and no layer to read:
    /// an error, not a report.
    #[test]
    fn a_doctor_outside_any_repository_is_an_error_not_a_report() {
        let plain = tempfile::tempdir().unwrap();
        let args = query(Some(plain.path().to_path_buf()), OutputFormat::Json);
        assert!(doctor(MeshDoctorArgs {
            query: args,
            build_host: false
        })
        .is_err());
    }

    /// Through a borrowed server, a publish is refused by name on the text surface too.
    #[test]
    fn a_publish_through_a_borrowed_server_is_refused_in_text() {
        let serving = Serving {
            url: closed_url(),
            borrowed_from: Some("/r".into()),
        };
        let code = ask_through(
            Some(serving),
            &query(None, OutputFormat::Text),
            "POST",
            "/api/v1/mesh/handovers",
            Some(json!({ "path": null })),
            render_written,
            never,
        )
        .unwrap();
        assert_eq!(code, EXIT_REFUSED);
    }

    /// A server that answers for this checkout is asked, by `ask` and by `doctor`; one that
    /// has gone since it was found is an error naming its address, not an absence.
    #[test]
    fn a_found_server_is_asked_and_one_gone_since_is_an_error_naming_it() {
        let url = closed_url();
        let serving = || Serving {
            url: url.clone(),
            borrowed_from: None,
        };
        let asked = ask_through(
            Some(serving()),
            &query(None, OutputFormat::Json),
            "GET",
            "/api/v1/mesh",
            None,
            render_status,
            never,
        )
        .expect_err("nothing answers");
        assert!(asked.to_string().contains(&url), "{asked}");
        let doctor = doctor_through(
            Some(serving()),
            MeshDoctorArgs {
                query: query(None, OutputFormat::Json),
                build_host: false,
            },
        )
        .expect_err("nothing answers");
        assert!(
            doctor.to_string().contains("/api/v1/mesh/doctor"),
            "{doctor}"
        );
        let build_host = doctor_through(
            Some(serving()),
            MeshDoctorArgs {
                query: query(None, OutputFormat::Json),
                build_host: true,
            },
        )
        .expect_err("nothing answers");
        assert!(
            build_host
                .to_string()
                .contains("/api/v1/mesh/doctor?build_host=true"),
            "{build_host}"
        );
    }

    #[test]
    fn an_enrolment_says_whether_it_changed_the_declaration_and_what_is_next() {
        let added = render_enrolment(&json!({
            "path": ".ai/repo/mesh/mesh.yaml", "key": "ab", "added": true, "next": "commit it",
        }));
        assert_eq!(
            added,
            "enrolled   .ai/repo/mesh/mesh.yaml\nkey        ab\nnext       commit it"
        );
        let listed = render_enrolment(&json!({
            "path": "p", "key": "ab", "added": false, "next": "nothing",
        }));
        assert!(listed.starts_with("listed     p\n"), "{listed}");
    }

    /// A 32-hex node key, as `<node>-<runtime>` carries it.
    const NODE_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const NODE_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn runtime_key(node: &str, runtime: &str) -> String {
        format!("{node}-{runtime}")
    }

    /// A renderer, as the command holds one.
    type Renderer = fn(&Value) -> String;

    /// Every renderer that carries the `inactive` guard, by the name a reader of the
    /// failure would look for.
    fn guarded() -> Vec<(&'static str, Renderer)> {
        vec![
            ("peers", render_peers as Renderer),
            ("peer", render_peer),
            ("state", render_state),
            ("events", render_events),
            ("written", render_written),
            ("consumed", render_consumed),
        ]
    }

    /// The view a `mesh <command> <args>` line parses to.
    fn view(args: &[&str]) -> crate::cli::MeshViewArgs {
        use clap::Parser;
        let line = ["majordomus", "mesh"].iter().chain(args).copied();
        let cli = crate::cli::Cli::try_parse_from(line).unwrap();
        let crate::cli::Command::Mesh(mesh) = cli.command else {
            panic!("expected `mesh`")
        };
        match mesh.command {
            MeshCommand::Peers(v) | MeshCommand::State(v) => v,
            _ => panic!("expected `peers` or `state`"),
        }
    }

    #[test]
    fn a_view_is_the_path_with_its_flags_as_an_encoded_query() {
        assert_eq!(
            viewed("/api/v1/mesh/peers", &view(&["peers"])),
            "/api/v1/mesh/peers"
        );
        assert_eq!(
            viewed(
                "/api/v1/mesh/state",
                &view(&["state", "--full", "--limit", "5", "--matching", "#905 a/b"])
            ),
            "/api/v1/mesh/state?view=full&limit=5&matching=%23905%20a%2Fb"
        );
    }

    #[test]
    fn the_summary_lists_totals_runtimes_reviews_and_handovers_and_counts_the_rest() {
        let a = runtime_key(NODE_A, "0001");
        let b = runtime_key(NODE_B, "0002");
        let answer = json!({
            "active": true,
            "summary": {
                "sessions": { "active": 2, "closed": 3, "expired": 1 },
                "claims": { "held": 4, "conflicted": 1, "released": 5, "expired": 6 },
                "overlaps": 7,
                "runtimes": [
                    {
                        "runtime": a, "liveness": "own", "last_beat_ms": 1500,
                        "sessions": { "active": 2 }, "claims": { "held": 4 },
                        "newest_claim": { "issue": "#905", "intent": "ship the inspector" },
                    },
                    // a degraded runtime: no beat, no counts, a newest claim with nothing in it
                    { "runtime": b, "liveness": "expired", "newest_claim": {} },
                    { "runtime": "bare", "liveness": "live" },
                ],
                "runtimes_not_listed": 2,
                "open_reviews": [{ "key": "r-1", "subject": "feature/x" }],
                "open_reviews_not_listed": 0,
                "untaken_handovers": [
                    { "id": "h1", "runtime": b, "branch": "feature/h" },
                    { "id": "h2", "runtime": "bare" },
                ],
                "untaken_handovers_not_listed": 1,
                "digest": "d1g3st",
            },
        });
        let text = render_state(&answer);
        for line in [
            "sessions   2 active, 3 closed, 1 expired",
            "claims     4 held, 1 conflicted, 5 released, 6 expired",
            "overlaps   7",
            "runtime    aaaaaaaa…-0001 own beat 1.5s ago sessions 2 active claims 4 held \
             newest #905 — ship the inspector",
            "runtime    bbbbbbbb…-0002 expired sessions 0 active claims 0 held newest -",
            "runtime    bare live sessions 0 active claims 0 held",
            "           and 2 more runtime(s)",
            "review     r-1 feature/x open",
            "handover   h1 from bbbbbbbb…-0002 branch feature/h untaken",
            "handover   h2 from bare branch - untaken",
            "           and 1 more untaken handover(s)",
            "digest     d1g3st",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "missing {line:?} in:\n{text}"
            );
        }
        assert!(
            !text.contains("open review(s)"),
            "none past the list: {text}"
        );
        let empty = render_state(&json!({ "summary": {} }));
        assert!(
            empty.starts_with("sessions   0 active, 0 closed, 0 expired"),
            "{empty}"
        );
        assert!(empty.ends_with("digest     "), "{empty}");
    }

    #[test]
    fn a_runtime_without_cooperation_answers_every_question_with_the_reason_it_is_off() {
        let answer = json!({
            "active": false,
            "reason": "no running server for this checkout: the mesh lives inside the shared server",
        });
        for (name, render) in guarded() {
            let text = render(&answer);
            assert!(
                text.starts_with("cooperation inactive"),
                "`mesh {name}` must say the mesh is off before anything else, got: {text}"
            );
            assert!(
                text.contains("the mesh lives inside the shared server"),
                "`mesh {name}` must carry the reason, not only the verdict, got: {text}"
            );
            assert!(
                !text.contains("digest"),
                "`mesh {name}` must render nothing of a state it does not have, got: {text}"
            );
        }
    }

    #[test]
    fn an_inactive_answer_that_gives_no_reason_says_so_rather_than_printing_nothing() {
        let text = render_state(&json!({ "active": false }));
        assert_eq!(text, "cooperation inactive\nreason     unknown");
    }

    #[test]
    fn an_active_answer_is_never_taken_for_an_inactive_one() {
        assert_eq!(inactive(&json!({ "active": true, "reason": "x" })), None);
        assert_eq!(
            inactive(&json!({})),
            None,
            "an answer that says nothing about activity is not a refusal"
        );
    }

    /// A peer tree with two machines. The local one comes first because the capability
    /// orders it first; the renderer must not reorder it, and must say which is which.
    fn two_machines() -> Value {
        json!({
            "active": true,
            "runtime": runtime_key(NODE_A, "0000000000000001"),
            "repository": "repo-1234",
            "machines": [
                {
                    "node": NODE_A,
                    "name": "laptop",
                    "local": true,
                    "runtimes": [{
                        "runtime": runtime_key(NODE_A, "0000000000000001"),
                        "this_runtime": true,
                        "liveness": "own",
                        "last_beat_ms": 2500,
                        "sessions": [{
                            "key": "s-1",
                            "info": {
                                "session": "s-1",
                                "client": "claude-code",
                                "intent": "raise coverage",
                                "issue": "#184",
                            },
                            "state": "open",
                            "claims": [{
                                "scope": ["apps/majordomus-cli", "docs"],
                                "mode": "exclusive",
                                "state": { "state": "held" },
                            }],
                            "reviews": [],
                        }],
                    }],
                },
                {
                    "node": NODE_B,
                    "name": "builder",
                    "local": false,
                    "runtimes": [{
                        "runtime": runtime_key(NODE_B, "0000000000000002"),
                        "this_runtime": false,
                        "liveness": "live",
                        "last_beat_ms": 800,
                        "link": { "state": "linked", "rtt_ms": 12 },
                        "sessions": [],
                    }],
                },
            ],
            "refused": [{
                "endpoint": "127.0.0.1:9",
                "direction": "inbound",
                "refusal": { "code": "untrusted", "detail": "no key allows this node" },
            }],
            "digest": "0123456789abcdef0123456789abcdef",
        })
    }

    #[test]
    fn the_peer_tree_prints_this_machine_before_the_others_and_says_which_is_which() {
        let text = render_peers(&two_machines());
        let local = text
            .find("machine    laptop")
            .expect("this machine is listed");
        let remote = text
            .find("machine    builder")
            .expect("the other machine is listed");
        assert!(
            local < remote,
            "the machine a person is on comes first:\n{text}"
        );
        assert!(text.contains("machine    laptop aaaaaaaa"), "{text}");
        assert!(text.contains("(local)"), "{text}");
        assert!(text.contains("(remote)"), "{text}");
        assert!(
            text.ends_with("digest     0123456789abcdef0123456789abcdef"),
            "{text}"
        );
    }

    #[test]
    fn a_runtime_in_the_tree_carries_its_liveness_its_beat_and_its_link() {
        let text = render_peers(&two_machines());
        assert!(
            text.contains("runtime  aaaaaaaa…-0000000000000001 own beat 2.5s ago"),
            "the local runtime beats and has no link to itself:\n{text}"
        );
        assert!(
            text.contains(
                "runtime  bbbbbbbb…-0000000000000002 live link linked beat 0.8s ago rtt 12ms"
            ),
            "a linked runtime shows the link state and the round trip:\n{text}"
        );
    }

    #[test]
    fn a_runtime_in_the_tree_names_its_version_and_its_follow_setting() {
        let mut v = two_machines();
        let runtime = v
            .pointer_mut("/machines/0/runtimes/0")
            .and_then(Value::as_object_mut)
            .expect("the first machine has a runtime");
        runtime.insert("version".into(), json!("1.3.0"));
        runtime.insert("follow".into(), json!("pinned"));
        let text = render_peers(&v);
        assert!(
            text.contains("v1.3.0 follow pinned"),
            "mesh peers prints each runtime's version and follow setting (I2723):\n{text}"
        );
    }

    #[test]
    fn a_session_in_the_tree_brings_its_intent_its_issue_and_its_claims() {
        let text = render_peers(&two_machines());
        assert!(
            text.contains("session  claude-code open [s-1] — raise coverage (#184)"),
            "{text}"
        );
        assert!(
            text.contains("claim  apps/majordomus-cli,docs exclusive held"),
            "every claimed path is printed, not the first:\n{text}"
        );
    }

    #[test]
    fn a_candidate_that_was_refused_is_shown_with_the_rule_that_refused_it() {
        let text = render_peers(&two_machines());
        assert!(
            text.contains("refused    127.0.0.1:9 inbound untrusted: no key allows this node"),
            "a link that never formed is the commonest failure and must be visible:\n{text}"
        );
    }

    /// A link's path record as `mesh.peers` carries it (I3187): one live candidate that
    /// linked after another failed, and one expired candidate that was never dialed.
    fn a_path() -> Value {
        json!({
            "candidates": [
                { "endpoint": "192.0.2.1:8791", "source": "udp_multicast", "via": "192.0.2.1",
                  "observed_at": "2026-12-05T10:00:00Z", "expires_at": "2026-12-05T10:15:00Z" },
                { "endpoint": "192.0.2.2:8791", "source": "seed",
                  "observed_at": "2026-12-05T10:00:00Z" },
            ],
            "expired": [
                { "endpoint": "192.0.2.3:8791", "source": "rendezvous",
                  "observed_at": "2026-12-05T09:00:00Z", "expires_at": "2026-12-05T09:15:00Z" },
            ],
            "attempts": [
                { "endpoint": "192.0.2.1:8791", "outcome": "unreachable", "latency_ms": 5,
                  "at": "2026-12-05T10:00:01Z", "detail": "connection refused" },
                { "endpoint": "192.0.2.3:8791", "outcome": "refused",
                  "at": "2026-12-05T10:00:01Z", "detail": "untrusted: no" },
                { "endpoint": "192.0.2.2:8791", "outcome": "linked", "latency_ms": 7,
                  "at": "2026-12-05T10:00:01Z" },
            ],
            "chosen": "192.0.2.2:8791",
            "rule": "fallback",
            "reason": "192.0.2.2:8791 answered after 192.0.2.1:8791 did not",
            "decided_at": "2026-12-05T10:00:01Z",
        })
    }

    #[test]
    fn a_link_in_the_tree_names_its_candidates_its_choice_and_why() {
        let mut v = two_machines();
        v.pointer_mut("/machines/1/runtimes/0/link")
            .and_then(Value::as_object_mut)
            .expect("the remote runtime has a link")
            .insert("connectivity".into(), a_path());
        let text = render_peers(&v);
        assert!(
            text.contains(
                "    path     192.0.2.2:8791 fallback: 192.0.2.2:8791 answered after 192.0.2.1:8791 did not"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "candidate 192.0.2.1:8791 udp_multicast via 192.0.2.1 observed 2026-12-05T10:00:00Z expires 2026-12-05T10:15:00Z"
            ),
            "{text}"
        );
        assert!(
            text.contains("candidate 192.0.2.2:8791 seed observed 2026-12-05T10:00:00Z declared"),
            "{text}"
        );
        assert!(
            text.contains("candidate 192.0.2.3:8791 rendezvous observed 2026-12-05T09:00:00Z expired 2026-12-05T09:15:00Z, not dialed"),
            "{text}"
        );
        assert!(
            !text.contains("attempt"),
            "the tree leaves the attempts to `mesh peer`:\n{text}"
        );
    }

    #[test]
    fn a_peer_detail_lists_the_dial_attempts_of_its_path() {
        let text = render_peer(&json!({
            "active": true,
            "found": true,
            "machine": "builder",
            "runtime": {
                "runtime": "r-2",
                "liveness": "live",
                "link": {
                    "state": "connected", "outbound": true, "inbound": false, "protocol": 1,
                    "handshakes": 1, "reconnects": 0, "restarts": 0, "failures": 0,
                    "connectivity": a_path(),
                },
                "sessions": [],
            },
        }));
        assert!(
            text.contains("attempt   192.0.2.1:8791 unreachable 5ms at 2026-12-05T10:00:01Z — connection refused"),
            "{text}"
        );
        assert!(
            text.ends_with("attempt   192.0.2.2:8791 linked 7ms at 2026-12-05T10:00:01Z"),
            "a linked attempt carries no detail, and the detail ends where the text does: {text}"
        );
        assert!(text.contains("path     192.0.2.2:8791 fallback"), "{text}");
        assert!(
            text.contains("attempt   192.0.2.3:8791 refused unknown latency at"),
            "an attempt that says no latency is not printed as instant: {text}"
        );
    }

    #[test]
    fn a_link_the_peer_dials_says_this_runtime_chose_no_path() {
        let mut out = String::new();
        render_path(
            &json!({ "connectivity": {
                "candidates": [], "attempts": [], "rule": "inbound",
                "reason": "the peer dials this runtime", "decided_at": "2026-12-05T10:00:00Z",
            }}),
            "",
            true,
            &mut out,
        );
        assert_eq!(out, "path     none inbound: the peer dials this runtime\n");
        let mut none = String::new();
        render_path(&json!({}), "", true, &mut none);
        assert!(
            none.is_empty(),
            "a link with no path record prints no path line"
        );
    }

    #[test]
    fn a_tree_of_no_machines_still_answers_with_the_runtime_and_the_digest() {
        let text = render_peers(&json!({
            "active": true,
            "runtime": "r-1",
            "repository": "repo-1234",
            "machines": [],
            "refused": [],
            "digest": "d0",
        }));
        assert_eq!(
            text, "runtime    r-1\nrepository repo-1234\ndigest     d0",
            "nothing between the header and the digest, and no blank claim of peers"
        );
    }

    #[test]
    fn a_runtime_nobody_here_has_heard_of_is_a_named_absence_not_an_empty_report() {
        let text = render_peer(&json!({
            "found": false,
            "reason": "no runtime cccc is linked or heard here",
            "refused": [],
        }));
        assert_eq!(text, "not found  no runtime cccc is linked or heard here");
    }

    #[test]
    fn a_peer_detail_carries_the_link_counters_a_person_diagnoses_a_flapping_link_by() {
        let text = render_peer(&json!({
            "found": true,
            "machine": "builder",
            "runtime": {
                "runtime": runtime_key(NODE_B, "0000000000000002"),
                "liveness": "live",
                "link": {
                    "state": "linked", "outbound": true, "inbound": false, "protocol": 1,
                    "handshakes": 3, "reconnects": 2, "restarts": 1, "failures": 0,
                },
                "sessions": [{
                    "key": "s-9",
                    "info": { "session": "s-9", "client": "codex" },
                    "state": "closed",
                    "claims": [],
                }],
            },
            "refused": [],
        }));
        assert!(text.starts_with("machine    builder\n"), "{text}");
        assert!(
            text.contains(
                "link       linked (out true, in false) protocol 1 handshakes 3 reconnects 2 restarts 1 failures 0"
            ),
            "a reconnect and a restart are different facts and both are printed:\n{text}"
        );
        assert!(
            text.ends_with("session  codex closed [s-9]"),
            "a session with no intent prints no dash:\n{text}"
        );
    }

    #[test]
    fn a_peer_detail_without_a_link_prints_the_runtime_and_no_link_line() {
        let text = render_peer(&json!({
            "found": true,
            "machine": "laptop",
            "runtime": { "runtime": "r-1", "liveness": "own", "sessions": [] },
            "refused": [],
        }));
        assert_eq!(text, "machine    laptop\nruntime    r-1\nliveness   own");
    }

    fn folded_state() -> Value {
        json!({
            "active": true,
            "state": {
                "sessions": [{ "key": "s/s1" }, { "key": "s/s2" }],
                "claims": [
                    {
                        "key": "s/c1", "scope": ["apps"], "mode": "exclusive",
                        "state": { "state": "held" },
                    },
                    {
                        "key": "s/c2", "scope": ["apps"], "mode": "exclusive",
                        "state": { "state": "conflicted", "detail": "s/c1" },
                    },
                ],
                "overlaps": [{ "a": "s/c1", "b": "s/c2" }],
                "handovers": [{
                    "id": "h1",
                    "runtime": runtime_key(NODE_A, "0000000000000001"),
                    "handover": { "branch": "feature/mesh-cooperation" },
                    "consumed_by": ["s/s2"],
                }],
                "reviews": [{
                    "key": "s/r1", "subject": "feature/mesh-cooperation", "state": "answered",
                    "answers": [{ "verdict": "approved" }, { "verdict": "changes" }],
                }],
                "digest": "cafebabecafebabecafebabecafebabe",
            },
            "streams": [],
        })
    }

    #[test]
    fn a_withdrawn_review_shows_the_requesters_result_under_it() {
        let mut v = folded_state();
        v["state"]["reviews"] = json!([{
            "key": "s/r2", "subject": "pre-flight #919", "state": "withdrawn", "answers": [],
            "result": format!("clean: 45 gates\nsecond line {}", "x".repeat(200)),
        }]);
        let text = render_state(&v);
        assert!(
            text.contains("review     s/r2 pre-flight #919 withdrawn (0 answer(s))\n"),
            "{text}"
        );
        assert!(
            text.contains("           result: clean: 45 gates\n"),
            "first line only:\n{text}"
        );
        assert_eq!(clip("abcdef", 3), "abc…");
        assert_eq!(clip("abc", 3), "abc");
    }

    #[test]
    fn a_claim_that_lost_its_scope_names_the_claim_that_beat_it() {
        let text = render_state(&folded_state());
        assert!(
            text.contains("claim      s/c2 apps exclusive conflicted (s/c1)"),
            "the loser must be told which key won, on every runtime:\n{text}"
        );
        assert!(
            text.contains("claim      s/c1 apps exclusive held\n"),
            "the winner carries no detail:\n{text}"
        );
    }

    #[test]
    fn the_state_counts_every_collection_before_it_lists_any_of_them() {
        let text = render_state(&folded_state());
        assert!(
            text.starts_with(
                "sessions   2\nclaims     2\noverlaps   1\nhandovers  1\nreviews    1\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("digest     cafebabecafebabecafebabecafebabe"),
            "{text}"
        );
    }

    #[test]
    fn a_handover_is_listed_by_its_branch_and_by_how_many_have_taken_it_up() {
        let text = render_state(&folded_state());
        assert!(
            text.contains(
                "handover   h1 from aaaaaaaa…-0000000000000001 branch feature/mesh-cooperation consumed by 1"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_review_is_listed_with_its_subject_and_the_number_of_answers_it_drew() {
        let text = render_state(&folded_state());
        assert!(
            text.contains("review     s/r1 feature/mesh-cooperation answered (2 answer(s))"),
            "two reviewers who disagree are two answers, not one verdict:\n{text}"
        );
    }

    #[test]
    fn an_empty_state_counts_zero_rather_than_omitting_the_collections() {
        let text = render_state(&json!({ "active": true, "state": { "digest": "d0" } }));
        assert_eq!(
            text,
            "sessions   0\nclaims     0\noverlaps   0\nhandovers  0\nreviews    0\ndigest     d0"
        );
    }

    #[test]
    fn the_event_list_renders_every_kind_and_ends_with_the_watermark_to_page_from() {
        let stream = format!("{NODE_A}-0000000000000001");
        let text = render_events(&json!({
            "active": true,
            "count": 3,
            "lamport": 12,
            "events": [
                { "lamport": 4, "stream": stream, "seq": 1,
                  "body": { "kind": "session_opened" } },
                { "lamport": 7, "stream": stream, "seq": 2,
                  "body": { "kind": "claim_acquired" } },
                { "lamport": 12, "stream": stream, "seq": 3,
                  "body": { "kind": "handover_published" } },
            ],
        }));
        for kind in ["session_opened", "claim_acquired", "handover_published"] {
            assert!(
                text.contains(kind),
                "the kind is what an event is read for:\n{text}"
            );
        }
        assert!(
            text.starts_with("4  aaaaaaaa…-0000000000000001/1  session_opened\n"),
            "the stamp, the stream and the sequence, then the kind:\n{text}"
        );
        assert!(
            text.ends_with("events     3 (lamport 12)"),
            "the watermark is the `after` of the next page:\n{text}"
        );
    }

    /// A page of a walk by cursor ends with the cursor to pass back, written as the flag
    /// that resumes the walk exactly after this page.
    #[test]
    fn a_cursor_page_ends_with_the_flag_that_resumes_the_walk() {
        let text = render_events(&json!({
            "active": true, "count": 0, "lamport": 3, "cursor": "00000000000000aa:7",
            "events": [],
        }));
        assert!(
            text.ends_with("events     0 (lamport 3)\nnext       --cursor 00000000000000aa:7"),
            "{text}"
        );
    }

    #[test]
    fn an_event_of_a_kind_this_executable_does_not_know_is_shown_rather_than_dropped() {
        let text = render_events(&json!({
            "active": true, "count": 1, "lamport": 1,
            "events": [{ "lamport": 1, "stream": "s", "seq": 1, "body": {} }],
        }));
        assert!(
            text.contains("s/1  ?"),
            "an opaque event still takes a line:\n{text}"
        );
    }

    #[test]
    fn a_verification_that_fails_names_the_check_and_the_peer_that_did_not_answer() {
        let text = render_verify(&json!({
            "ok": false,
            "runtime": "r-1",
            "checks": [
                { "check": "identity", "ok": true, "detail": "signed by this node" },
                { "check": "journal", "ok": false, "detail": "a stream is behind",
                  "impact": "peers do not see this runtime's claims",
                  "remediation": "restart the server" },
            ],
            "peers": [
                { "runtime": runtime_key(NODE_B, "0000000000000002"), "state": "linked",
                  "dialed": true, "round_trip": false, "detail": "no answer within the timeout" },
                { "runtime": runtime_key(NODE_A, "0000000000000003"), "state": "linked",
                  "dialed": false, "round_trip": true, "rtt_ms": 9, "converged": true,
                  "detail": "round complete" },
            ],
        }));
        assert!(text.starts_with("runtime    r-1\n"), "{text}");
        assert!(
            text.contains("ok    identity     signed by this node"),
            "{text}"
        );
        assert!(
            text.contains("FAIL  journal      a stream is behind"),
            "{text}"
        );
        assert!(
            text.contains("impact      peers do not see this runtime's claims"),
            "{text}"
        );
        assert!(text.contains("remedy      restart the server"), "{text}");
        assert!(
            text.contains("FAIL  peer bbbbbbbb…-0000000000000002 linked dialed — no answer within the timeout"),
            "a peer that did not come back is a failure of the round:\n{text}"
        );
        assert!(
            text.contains(
                "ok    peer aaaaaaaa…-0000000000000003 linked dials us rtt 9ms converged"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("verdict    a check or a round failed (see above)"),
            "{text}"
        );
    }

    #[test]
    fn a_peer_whose_stream_expired_fails_the_round_even_when_it_answered() {
        let text = render_verify(&json!({
            "ok": false,
            "checks": [],
            "peers": [{ "runtime": "r-2", "state": "expired", "dialed": true,
                        "round_trip": true, "converged": false, "detail": "stale" }],
        }));
        assert!(text.starts_with("FAIL  peer r…-2 expired"), "{text}");
        assert!(text.contains("NOT converged"), "{text}");
    }

    #[test]
    fn a_verification_that_holds_says_cooperation_is_verified() {
        let text = render_verify(&json!({
            "ok": true, "runtime": "r-1",
            "checks": [{ "check": "identity", "ok": true, "detail": "signed" }],
            "peers": [],
        }));
        assert_eq!(text.lines().last(), Some("verdict    cooperation verified"));
    }

    #[test]
    fn a_verification_has_no_guard_because_a_mesh_that_is_off_is_a_failed_verification() {
        let text = render_verify(&json!({
            "ok": false,
            "checks": [{ "check": "cooperation", "ok": false,
                         "detail": "cooperation is disabled in the declaration" }],
            "peers": [],
        }));
        assert!(
            !text.contains("cooperation inactive"),
            "`mesh verify` answers no, with the check, rather than declining to answer:\n{text}"
        );
        assert!(
            text.contains("FAIL  cooperation  cooperation is disabled"),
            "{text}"
        );
    }

    #[test]
    fn a_reservation_names_its_key_its_sources_and_what_it_skipped() {
        let text = render_allocation(&json!({
            "kind": "case", "value": "42", "reservation": "id:case/42", "claim": "s/c9",
            "sources": [
                {"source": "tree", "highest": 41, "detail": "1 file(s)"},
                {"source": "mesh", "highest": null, "detail": "0 reservation(s)"},
            ],
            "skipped": [{"number": 41, "holder": "s/b", "claim": "s/c1"}],
        }));
        assert_eq!(
            text,
            "reserved   case 42 (id:case/42)\nclaim      s/c9\nsource     tree 41: 1 file(s)\n\
             source     mesh none: 0 reservation(s)\nskipped    41 held by s/b (s/c1)"
        );
        assert!(
            render_allocation(&json!({"active": false, "reason": "no server"}))
                .starts_with("cooperation inactive")
        );
    }

    #[test]
    fn what_was_written_is_answered_by_its_key_its_event_and_its_stamp() {
        let text = render_written(&json!({
            "key": "s/c1", "event": "s/4", "lamport": 17,
        }));
        assert_eq!(text, "written    s/c1\nevent      s/4 (lamport 17)");
        let synced = render_written(&json!({
            "key": "s/c1", "event": "s/4", "lamport": 17, "durability": "synced",
        }));
        assert_eq!(synced, text, "a durable write says nothing more");
    }

    #[test]
    fn a_write_the_disk_did_not_take_is_said_not_to_be_durable() {
        let text = render_written(&json!({
            "key": "s/c1", "event": "s/4", "lamport": 17, "durability": "not_durable",
        }));
        assert!(text.contains("NOT DURABLE"), "{text}");
        assert!(text.contains("mesh doctor"), "{text}");
    }

    #[test]
    fn a_consumed_handover_names_the_record_it_wrote_into_the_checkout() {
        let text = render_consumed(&json!({
            "handover": {
                "id": "h1",
                "runtime": "r-1",
                "handover": { "branch": "feature/mesh-cooperation" },
            },
            "written": { "key": "s/x", "event": "s/5", "lamport": 20 },
            "path": ".ai/local/handovers/h1.md",
        }));
        assert_eq!(
            text,
            "handover   h1\nfrom       r-1\nevent      s/5\n\
             record     .ai/local/handovers/h1.md\nbranch     feature/mesh-cooperation"
        );
    }

    #[test]
    fn a_handover_consumed_without_materializing_writes_no_record_line() {
        let text = render_consumed(&json!({
            "handover": { "id": "h1", "runtime": "r-1", "handover": {} },
            "written": { "event": "s/5" },
        }));
        assert!(!text.contains("record"), "{text}");
        assert!(
            text.ends_with("branch     -"),
            "a handover that names no branch prints a dash, not an empty field:\n{text}"
        );
    }

    #[test]
    fn the_status_line_says_active_or_inactive_before_anything_else() {
        let off =
            render_status(&json!({ "active": false, "reason": "disabled in the declaration" }));
        assert!(
            off.starts_with("mesh       inactive\nreason     disabled in the declaration"),
            "{off}"
        );

        let on = render_status(&json!({
            "active": true,
            "identity": { "node_id": "n1", "display_name": "laptop" },
            "trust_policy": "deny_unknown",
            "providers": [
                { "id": "lan", "state": "running", "sent": 4, "received": 7 },
                { "id": "relay", "state": "failed", "sent": 0, "received": 0,
                  "detail": "no route to host" },
            ],
            "tallies": { "nodes": 3, "trusted": 2, "present": 1,
                         "accepted": 10, "replayed": 1, "expired": 0 },
        }));
        assert!(on.starts_with("mesh       active\n"), "{on}");
        assert!(on.contains("node       n1 (laptop)"), "{on}");
        assert!(on.contains("trust      deny_unknown"), "{on}");
        assert!(
            on.contains("provider   lan running sent 4 received 7\n"),
            "{on}"
        );
        assert!(
            on.contains("provider   relay failed sent 0 received 0 — no route to host"),
            "a failed provider says why, or it cannot be fixed:\n{on}"
        );
        assert!(
            on.ends_with("nodes      3 (2 trusted, 1 present); accepted 10, replayed 1, expired 0"),
            "{on}"
        );
    }

    #[test]
    fn the_node_list_falls_back_to_the_status_when_the_mesh_is_off() {
        let off = json!({ "active": false, "reason": "disabled", "tallies": {} });
        assert_eq!(render_nodes(&off), render_status(&off));
    }

    #[test]
    fn a_mesh_that_has_observed_nobody_says_zero_rather_than_printing_a_header() {
        assert_eq!(
            render_nodes(&json!({ "active": true, "nodes": [] })),
            "mesh       0 node(s) observed"
        );
    }

    #[test]
    fn every_observed_node_is_listed_with_the_sources_that_saw_it() {
        let text = render_nodes(&json!({
            "active": true,
            "nodes": [{
                "node_id": "n1", "runtime": "0000000000000001", "display_name": "laptop",
                "trust": { "state": "trusted" }, "presence": "present",
                "sources": [{ "source": "lan" }, { "source": "seed" }],
                "last_seen": "2026-09-17T10:00:00Z",
            }],
        }));
        assert!(text.starts_with("mesh       1 node(s)\n"), "{text}");
        assert!(
            text.contains("n1-0000000000000001  laptop  trust trusted  present  [lan,seed]  last seen 2026-09-17T10:00:00Z"),
            "two sources that saw one node are both named:\n{text}"
        );
    }

    #[test]
    fn the_identity_report_prints_the_key_a_peer_has_to_be_told_to_allow() {
        let text = render_identity(&json!({
            "present": true,
            "path": ".ai/local/mesh/identity.json",
            "identity": { "node_id": "n1", "display_name": "laptop", "public_key": "ed25519:AAAA" },
        }));
        assert!(text.contains("present    true"), "{text}");
        assert!(
            text.contains("path       .ai/local/mesh/identity.json"),
            "{text}"
        );
        assert!(text.contains("node       n1"), "{text}");
        assert!(text.contains("name       laptop"), "{text}");
        assert!(
            text.ends_with("key        ed25519:AAAA"),
            "the public key is what the other machine's trust.allow needs:\n{text}"
        );
    }

    #[test]
    fn an_unreadable_identity_reports_the_error_instead_of_an_empty_node() {
        let text = render_identity(&json!({ "present": false, "error": "not valid JSON" }));
        assert_eq!(text, "present    false\nerror      not valid JSON");
    }

    #[test]
    fn the_doctor_ends_with_one_verdict_over_every_check_it_ran() {
        let good = render_doctor(&json!({
            "ok": true,
            "checks": [{ "check": "identity", "ok": true, "detail": "readable" }],
        }));
        assert_eq!(
            good,
            "ok    identity     readable\nverdict    every check holds"
        );

        let bad = render_doctor(&json!({
            "ok": false,
            "checks": [{ "check": "sockets", "ok": false, "detail": "port 8742 is taken",
                         "impact": "no peer can reach this runtime",
                         "remediation": "free the port" }],
        }));
        assert!(
            bad.contains("FAIL  sockets      port 8742 is taken"),
            "{bad}"
        );
        assert!(
            bad.contains("      impact      no peer can reach this runtime"),
            "{bad}"
        );
        assert!(bad.contains("      remedy      free the port"), "{bad}");
        assert!(
            bad.ends_with("verdict    a check failed (see above)"),
            "{bad}"
        );
    }

    /// I4352: a check that holds and still names a remedy (the build host owing provisioning)
    /// is a warning row with its remedy, and the verdict stays that every check holds.
    #[test]
    fn a_check_that_holds_with_a_remedy_is_a_warning() {
        let warned = render_doctor(&json!({
            "ok": true,
            "checks": [{ "check": "build_host", "ok": true,
                         "detail": "lundra owes 3 provisioning change(s)",
                         "remediation": "sudo majordomus mesh build-cache provision --apply" }],
        }));
        assert!(
            warned.contains("WARN  build_host   lundra owes 3 provisioning change(s)"),
            "{warned}"
        );
        assert!(
            warned.contains("      remedy      sudo majordomus mesh build-cache provision --apply"),
            "{warned}"
        );
        assert!(warned.ends_with("verdict    every check holds"), "{warned}");
    }

    #[test]
    fn a_runtime_key_is_shortened_to_the_node_a_person_can_recognize_and_the_whole_runtime() {
        assert_eq!(
            short(&runtime_key(NODE_A, "0000000000000001")),
            "aaaaaaaa…-0000000000000001",
            "the node is elided, the runtime never is: two runtimes on one machine must differ"
        );
        assert_eq!(
            short("short-rt"),
            "short…-rt",
            "a node shorter than eight is not padded"
        );
        assert_eq!(
            short("nodash"),
            "nodash",
            "what is not a runtime key is printed as it is"
        );
    }

    #[test]
    fn a_query_value_is_percent_encoded_outside_the_unreserved_set() {
        assert_eq!(encode("abcXYZ019-_.~"), "abcXYZ019-_.~");
        assert_eq!(encode("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(
            encode("é"),
            "%C3%A9",
            "a non-ASCII value is encoded byte by byte, as a URL carries it"
        );
    }

    #[test]
    fn an_option_nobody_gave_is_absent_from_the_request_rather_than_null() {
        let body = strip_nulls(json!({
            "session": "s1",
            "issue": Value::Null,
            "nested": { "task": Value::Null, "scope": ["apps"] },
        }));
        assert_eq!(
            body,
            json!({ "session": "s1", "nested": { "scope": ["apps"] } })
        );
        assert_eq!(
            strip_nulls(json!([1, null])),
            json!([1, null]),
            "only members are dropped; an array the caller built is passed through"
        );
    }

    #[test]
    fn a_question_that_was_answered_is_never_a_failure_by_itself() {
        assert!(!never(&json!({ "ok": false })));
        assert_eq!(s(&json!({ "a": "b" }), "a"), "b");
        assert_eq!(
            s(&json!({ "a": 1 }), "a"),
            "",
            "a value that is not a string reads as empty"
        );
    }

    /// The firewall report of a declared hub whose ufw admits nothing of the mesh, as
    /// `mesh.firewall` answers it: the shape `FirewallReport` serialises to.
    fn firewall_report() -> Value {
        json!({
            "ok": false,
            "platform": "linux",
            "backend": "ufw",
            "plan": {
                "local_addresses": ["192.168.7.10"],
                "networks": ["100.64.0.0/10", "192.168.7.0/24"],
                "hub_ports": [8791],
                "rules": [
                    { "role": "multicast", "protocol": "udp", "port": 7741,
                      "destination": "239.255.77.77", "sources": [],
                      "reason": "every runtime of the segment advertises to the group" },
                    { "role": "hub", "protocol": "tcp", "port": 8791,
                      "sources": ["100.64.0.0/10", "192.168.7.0/24"],
                      "reason": "this machine is a declared rendezvous hub" },
                ],
            },
            "commands": [
                { "rule": "udp/7741 to 239.255.77.77 from any",
                  "argv": ["ufw", "allow", "in", "proto", "udp", "to", "239.255.77.77",
                           "port", "7741", "comment", "majordomus mesh: multicast discovery"],
                  "line": "ufw allow in proto udp to 239.255.77.77 port 7741 comment 'majordomus mesh: multicast discovery'" },
                { "rule": "tcp/8791 from 100.64.0.0/10, 192.168.7.0/24",
                  "argv": ["ufw", "allow", "in", "proto", "tcp", "from", "100.64.0.0/10",
                           "to", "any", "port", "8791", "comment", "majordomus mesh: rendezvous hub"],
                  "line": "ufw allow in proto tcp from 100.64.0.0/10 to any port 8791 comment 'majordomus mesh: rendezvous hub'" },
            ],
            "observation": {
                "state": "missing",
                "detail": "2 of 2 rule(s) not admitted",
                "missing": ["udp/7741 to 239.255.77.77 from any",
                            "tcp/8791 from 100.64.0.0/10, 192.168.7.0/24"],
            },
            "window_seconds": 300,
            "blocked_recently": { "7741": 3, "8791": 0 },
            "verdict": "the host firewall does not admit the mesh: 2 of 2 rule(s) not admitted; run `sudo majordomus mesh firewall apply`",
        })
    }

    #[test]
    fn the_firewall_report_lists_the_plan_the_firewalls_word_the_drops_and_the_commands() {
        let text = render_firewall(&firewall_report());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "backend     ufw (linux)",
                "plan        2 rule(s) from 100.64.0.0/10, 192.168.7.0/24",
                "  multicast  udp/7741 to 239.255.77.77 from any — every runtime of the segment advertises to the group",
                "  hub        tcp/8791 from 100.64.0.0/10, 192.168.7.0/24 — this machine is a declared rendezvous hub",
                "observation missing: 2 of 2 rule(s) not admitted",
                "blocked     7741: 3, 8791: 0 (kernel log, last 300 s)",
                "commands    what `sudo majordomus mesh firewall apply` runs:",
                "  ufw allow in proto udp to 239.255.77.77 port 7741 comment 'majordomus mesh: multicast discovery'",
                "  ufw allow in proto tcp from 100.64.0.0/10 to any port 8791 comment 'majordomus mesh: rendezvous hub'",
                "verdict     the host firewall does not admit the mesh: 2 of 2 rule(s) not admitted; run `sudo majordomus mesh firewall apply`",
            ]
        );
        assert!(
            not_ok(&firewall_report()),
            "a report whose `ok` is false is the exit code 10"
        );
    }

    #[test]
    fn a_firewall_report_that_needs_nothing_prints_no_rule_no_drop_and_no_command() {
        let nothing = json!({
            "ok": true,
            "platform": "macos",
            "backend": "application_firewall",
            "executable": "/opt/majordomus",
            "plan": { "local_addresses": [], "networks": [], "hub_ports": [], "rules": [] },
            "commands": [],
            "observation": { "state": "present", "detail": "the mesh needs no inbound admission on this host" },
            "window_seconds": 300,
            "verdict": "the mesh needs no inbound admission on this host",
        });
        assert_eq!(
            render_firewall(&nothing),
            "backend     application_firewall (macos)\n\
             plan        0 rule(s)\n\
             observation present: the mesh needs no inbound admission on this host\n\
             verdict     the mesh needs no inbound admission on this host"
        );
        assert!(!not_ok(&nothing));
    }

    #[test]
    fn a_kernel_log_that_was_read_and_counted_nothing_says_none_rather_than_nothing() {
        // The log line is printed whenever the log was read: its absence means the log
        // could not be read, which is a different answer from "nothing was dropped".
        let mut report = firewall_report();
        report["blocked_recently"] = json!({});
        let text = render_firewall(&report);
        assert!(
            text.contains("\nblocked     none (kernel log, last 300 s)\n"),
            "{text}"
        );
        report
            .as_object_mut()
            .expect("the report is an object")
            .remove("blocked_recently");
        let text = render_firewall(&report);
        assert!(!text.contains("blocked"), "{text}");
    }

    #[test]
    fn a_refused_firewall_apply_says_why_before_the_firewalls_word_and_the_verdict() {
        let refused = json!({
            "ok": false,
            "refused": "applying firewall rules needs root: run `sudo majordomus mesh firewall apply`",
            "applied": [],
            "observation": { "state": "missing", "detail": "2 of 2 rule(s) not admitted" },
            "before": firewall_report(),
        });
        assert_eq!(
            render_firewall_apply(&refused),
            "refused     applying firewall rules needs root: run `sudo majordomus mesh firewall apply`\n\
             observation missing: 2 of 2 rule(s) not admitted\n\
             verdict     the host firewall does not admit the mesh (see above)"
        );
        assert!(not_ok(&refused));
    }

    #[test]
    fn an_applied_firewall_lists_every_command_with_its_outcome_and_everything_it_printed() {
        let applied = json!({
            "ok": true,
            "applied": [
                { "line": "ufw allow in proto udp to 239.255.77.77 port 7741",
                  "ok": true, "output": "Rule added\nRule added (v6)" },
                { "line": "ufw allow in proto tcp from 100.64.0.0/10 to any port 8791",
                  "ok": true, "output": "" },
            ],
            "observation": { "state": "present", "detail": "every rule of the plan is admitted (2 rule(s))" },
            "before": firewall_report(),
        });
        assert_eq!(
            render_firewall_apply(&applied),
            "ok    ufw allow in proto udp to 239.255.77.77 port 7741\n      \
             Rule added\n      \
             Rule added (v6)\n\
             ok    ufw allow in proto tcp from 100.64.0.0/10 to any port 8791\n\
             observation present: every rule of the plan is admitted (2 rule(s))\n\
             verdict     the host firewall admits the mesh"
        );
        assert!(!not_ok(&applied));

        // a command the tool refused is marked, with what the tool said under it
        let failed = json!({
            "ok": false,
            "applied": [
                { "line": "ufw allow in proto udp to 239.255.77.77 port 7741",
                  "ok": false, "output": "ERROR: Invalid syntax" },
            ],
            "observation": { "state": "missing", "detail": "1 of 1 rule(s) not admitted" },
        });
        assert_eq!(
            render_firewall_apply(&failed),
            "FAIL  ufw allow in proto udp to 239.255.77.77 port 7741\n      \
             ERROR: Invalid syntax\n\
             observation missing: 1 of 1 rule(s) not admitted\n\
             verdict     the host firewall does not admit the mesh (see above)"
        );
    }

    #[test]
    fn only_the_strings_of_an_array_are_read_and_anything_else_is_no_strings() {
        assert_eq!(strings(&json!(["a", 1, "b", null])), ["a", "b"]);
        assert!(strings(&json!("a")).is_empty());
        assert!(strings(&Value::Null).is_empty());
        assert!(
            not_ok(&json!({})),
            "an answer that carries no `ok` has not said that it holds"
        );
    }

    #[test]
    fn an_input_the_capability_refuses_is_an_error_and_never_an_answer() {
        // The repository this crate is built in: `in_process` needs a layer to load, and the
        // refusal under test is the capability's, of an input the command line cannot type.
        let here = MeshQueryArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
                ..Default::default()
            },
            format: OutputFormat::Text,
        };
        let refused = in_process(
            here,
            &["mesh", "firewall"],
            json!({ "port": "eighty" }),
            render_firewall,
            not_ok,
        );
        assert!(
            refused.is_err(),
            "a port that is not a number was answered: {refused:?}"
        );
    }

    /// I3992: the hook reads the payload into the beat it stands for, and nothing else.
    #[test]
    fn a_hook_payload_becomes_the_beat_it_stands_for() {
        let mut stop = r#"{"session_id":"s1","hook_event_name":"Stop"}"#.as_bytes();
        assert_eq!(
            hook_body("claude-code", &mut stop),
            Some(json!({ "session": "claude-code-s1", "phase": "blocked: awaiting input" }))
        );
        let mut tool = r#"{"session_id":"s1","hook_event_name":"PreToolUse"}"#.as_bytes();
        assert_eq!(
            hook_body("claude-code", &mut tool),
            Some(json!({ "session": "claude-code-s1" })),
            "real work: no phase, which clears the wait"
        );
        assert_eq!(hook_body("claude-code", &mut "".as_bytes()), None);
        let mut other = r#"{"session_id":"s1","hook_event_name":"SessionStart"}"#.as_bytes();
        assert_eq!(hook_body("claude-code", &mut other), None);
    }

    /// I3992: the hook answers 0 whatever happens — no beat, no repository, no server.
    #[test]
    fn a_hook_beat_answers_zero_whatever_happens() {
        let dir = tempfile::tempdir().unwrap();
        let query = |repo: Option<std::path::PathBuf>| MeshQueryArgs {
            repo: crate::cli::RepoArgs {
                repo,
                discovery: crate::cli::DiscoveryMode::Vcs,
                strict: false,
                share: None,
            },
            format: OutputFormat::Text,
        };
        let stop = r#"{"session_id":"s1","hook_event_name":"Stop"}"#;
        let here = query(Some(dir.path().to_path_buf()));
        assert_eq!(hook_beat("claude-code", &here, &mut "".as_bytes()), 0);
        assert_eq!(
            hook_beat("claude-code", &here, &mut stop.as_bytes()),
            0,
            "no repository"
        );
        std::fs::create_dir_all(dir.path().join(".ai")).unwrap();
        std::fs::write(dir.path().join(".ai/manifest.yaml"), "schema: x\n").unwrap();
        assert_eq!(
            hook_beat("claude-code", &here, &mut stop.as_bytes()),
            0,
            "no server"
        );
    }

    /// I3992: a payload that is not text stands for no beat; nothing is asked of anyone.
    #[test]
    fn a_hook_payload_that_is_not_text_stands_for_no_beat() {
        assert_eq!(hook_body("claude-code", &mut &[0xff, 0xfe, 0xfd][..]), None);
    }

    /// I3992: in a checkout whose lease names a ready server the beat is posted to that
    /// server — after one probe that it answers for the checkout — and the hook still
    /// answers 0.
    #[test]
    fn a_hook_beat_is_posted_to_the_server_the_checkouts_lease_names() {
        use std::io::{BufRead, Read, Write};
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let index = json!({
            "name": "majordomus",
            "repository_id": crate::repository::identity(&root),
        });
        // answers the probe with the index, then the beat; hands back each request line
        // and body it was asked
        let server = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in [index.to_string(), "{}".to_string()] {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = std::io::BufReader::new(stream);
                let mut head = Vec::new();
                let mut length = 0usize;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push(line.trim().to_string());
                }
                let mut body = vec![0u8; length];
                reader.read_exact(&mut body).unwrap();
                asked.push((head[0].clone(), String::from_utf8(body).unwrap()));
                let mut stream = reader.into_inner();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .unwrap();
            }
            asked
        });
        let lease = crate::lease::lease_file(&root, ".ai/local");
        std::fs::create_dir_all(lease.parent().unwrap()).unwrap();
        let document = json!({
            "schema": crate::lease::SCHEMA,
            "pid": std::process::id(),
            "token": "t",
            "root": root,
            "url": url,
            "started_at": "2026-11-03T00:00:00Z",
            "version": crate::VERSION,
        });
        std::fs::write(&lease, document.to_string()).unwrap();

        let stop = r#"{"session_id":"s1","hook_event_name":"Stop"}"#;
        let here = query(Some(root.clone()), OutputFormat::Text);
        assert_eq!(hook_beat("claude-code", &here, &mut stop.as_bytes()), 0);
        let asked = server.join().unwrap();
        assert!(asked[0].0.starts_with("GET / "), "{asked:?}");
        assert!(
            asked[1].0.starts_with("POST /api/v1/mesh/beats "),
            "{asked:?}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked[1].1).unwrap(),
            json!({ "session": "claude-code-s1", "phase": "blocked: awaiting input" })
        );
    }

    /// I3992: the text board says what a session does, or that it waits on a person and
    /// why, beside when it last showed progress.
    #[test]
    fn a_session_line_says_what_it_does_or_whom_it_waits_on() {
        let line = |sess: Value| {
            let mut out = String::new();
            render_session(&sess, "", &mut out);
            out
        };
        let info = json!({ "client": "claude-code", "session": "claude-code-s1" });
        let blocked = line(json!({
            "info": info, "state": "active", "phase": "blocked: awaiting input",
            "blocked": "awaiting input", "progress_ms": 61_000,
        }));
        assert!(
            blocked
                .contains("  blocked: awaiting input — waiting on a person; progress 61 s ago\n"),
            "{blocked}"
        );
        let working = line(json!({ "info": info, "state": "active", "phase": "waiting on CI" }));
        assert!(working.contains("  phase waiting on CI\n"), "{working}");
        let silent = line(json!({ "info": info, "state": "active", "progress_ms": 2_000 }));
        assert!(silent.contains("  progress 2 s ago\n"), "{silent}");
        let quiet = line(json!({ "info": info, "state": "active" }));
        assert_eq!(
            quiet.lines().count(),
            1,
            "nothing said, nothing shown: {quiet}"
        );
    }

    #[test]
    fn an_ensure_answer_reads_as_its_source_command_levels_and_notes() {
        let v = json!({
            "kind": "npm-modules", "dir": "site", "target": "site/node_modules",
            "key": "v1/npm-modules/p/t/d", "source": "in_place",
            "command": { "argv": ["npm", "ci"], "exit": 0 },
            "saved": ["local", "store"],
            "notes": ["local: no archive under this key"],
            "local": { "dir": "~/.cache/majordomus/build-cache", "bytes": 1073741824_u64,
                       "bound_bytes": 21474836480_u64, "pruned": 2 },
        });
        let text = render_build_cache_ensure(&v);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "kind       npm-modules (site)",
                "key        v1/npm-modules/p/t/d",
                "target     site/node_modules",
                "source     in place",
                "command    npm ci -> exit 0",
                "saved      local, store",
                "local      ~/.cache/majordomus/build-cache  1.00 of 20 GiB, 2 pruned",
                "note       local: no archive under this key",
            ]
        );
        assert_eq!(ensure_exit(&v), 0);
        let bare = json!({ "kind": "mix-deps", "dir": ".", "source": "uncached",
                           "saved": [], "notes": [], "local": {} });
        let text = render_build_cache_ensure(&bare);
        assert!(text.contains("key        none"), "{text}");
        assert!(
            !text.contains("command") && !text.contains("saved"),
            "{text}"
        );
        assert_eq!(ensure_exit(&bare), 0, "nothing ran: nothing failed");
        assert_eq!(ensure_exit(&json!({ "command": { "exit": 3 } })), 3);
        assert_eq!(ensure_exit(&json!({ "command": { "exit": 300 } })), 255);
        assert_eq!(ensure_exit(&json!({ "command": { "argv": ["x"] } })), 1);
        let signalled = render_build_cache_ensure(&json!({ "command": { "argv": ["x"] } }));
        assert!(
            signalled.contains("command    x -> exit none"),
            "{signalled}"
        );
    }

    /// The repository this crate is built in, as the command line would name it.
    fn this_repository(format: OutputFormat) -> MeshQueryArgs {
        MeshQueryArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
                ..Default::default()
            },
            format,
        }
    }

    #[test]
    fn an_ensure_outside_a_repository_or_refused_by_the_capability_is_an_error() {
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = build_cache_ensure(MeshBuildCacheEnsureArgs {
            kind: crate::mesh::build_cache::key::Kind::NpmModules,
            dir: None,
            command: vec!["true".into()],
            query: MeshQueryArgs {
                repo: crate::cli::RepoArgs {
                    repo: Some(elsewhere.path().to_path_buf()),
                    ..Default::default()
                },
                format: OutputFormat::Text,
            },
        });
        assert!(
            outside.is_err(),
            "no layer to load was answered: {outside:?}"
        );
        // npm needs its install command: the capability refuses before anything runs
        let refused = build_cache_ensure(MeshBuildCacheEnsureArgs {
            kind: crate::mesh::build_cache::key::Kind::NpmModules,
            dir: None,
            command: Vec::new(),
            query: this_repository(OutputFormat::Text),
        });
        let why = refused.expect_err("an npm ensure without a command was answered");
        assert!(
            why.to_string()
                .contains("npm-modules needs the install command after `--`"),
            "{why}"
        );
    }

    #[test]
    fn the_env_answer_is_printed_as_json_and_asks_sccache_by_name_when_none_is_given() {
        let d = tempfile::tempdir().unwrap();
        // the node file is absent, so no store is asked whatever sccache is installed
        let code = build_cache_env(MeshBuildCacheEnvArgs {
            sccache: None,
            node_file: Some(d.path().join("absent.json")),
            credentials: None,
            format: OutputFormat::Json,
        })
        .unwrap();
        assert_eq!(code, 0, "the answer is a fact, never a failure");
    }

    #[test]
    fn a_key_answer_lists_each_kind_with_its_key_or_why_it_has_none() {
        let v = json!({
            "platform": "aarch64-apple-darwin",
            "kinds": [
                { "kind": "npm-modules", "dir": "site", "key": "v1/npm/k",
                  "location": "store/v1/npm/k" },
                { "kind": "mix-deps", "dir": ".", "unavailable": "elixir is not installed",
                  "location": "" },
                { "kind": "cargo-build-dir" },
            ],
        });
        let text = render_build_cache_key(&v);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "platform   aarch64-apple-darwin",
                "npm-modules      site         v1/npm/k",
                "                              -> store/v1/npm/k",
                "mix-deps         .            no key: elixir is not installed",
                "                              -> ",
                "cargo-build-dir               no key: unknown",
                "                              -> ",
            ]
        );
        let none = render_build_cache_key(&json!({ "platform": "p", "kinds": [] }));
        assert!(none.contains("nothing here is cacheable"), "{none}");
    }

    /// A known leftover is printed with every owner (its name, address and basis), its
    /// chain, and each source as used or consulted; an unknown answer says what is missing.
    #[test]
    fn a_who_answer_names_its_owners_chain_evidence_and_what_is_missing() {
        let v = json!({
            "subject": "lundra:30", "kind": "pid", "host": "lundra",
            "known": true, "leftover": true,
            "owners": [
                { "session": "claude-code-s1", "peer": "p2", "issue": "I3956", "name": "mj-39",
                  "address": { "provider": "claude-code", "host": "mac", "pid": 20,
                               "session": "s1", "socket": "/tmp/cc-socks/20.sock" },
                  "basis": ["run record 083ddafbbc (its tag) names its owner"] },
                { "basis": [] },
            ],
            "chain": [
                { "pid": 30, "ppid": 1, "pgid": 7, "command": "rustc --crate-name x" },
                { "pid": 7, "ppid": 1, "pgid": 7 },
            ],
            "evidence": [
                { "source": "process", "used": true, "detail": "pid 30" },
                { "source": "board", "used": false, "detail": "not read: off" },
            ],
            "missing": ["peer: no board row"],
        });
        let text = render_who(&v);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "pid lundra:30 on lundra: known, a leftover",
                "owner      claude-code-s1  peer p2  issue I3956  name mj-39",
                "address    claude-code pid 20 on mac, /tmp/cc-socks/20.sock",
                "  because  run record 083ddafbbc (its tag) names its owner",
                "owner      -  peer -  issue -",
                "process    30 <- 1  group 7  rustc --crate-name x",
                "process    7 <- 1  group 7  ",
                "used     process      pid 30",
                "consulted board        not read: off",
                "missing    peer: no board row",
            ]
        );
        let unknown = render_who(&json!({ "subject": "I1", "kind": "issue", "host": "mac" }));
        assert_eq!(unknown, "issue I1 on mac: unknown\n");
    }

    #[test]
    fn a_provision_answer_reads_its_edits_and_what_the_apply_did() {
        let v = json!({
            "mode": "apply", "root": "/srv/node", "ok": false,
            "plan": {
                "files": [{ "state": "owed", "mode": "0600", "path": "env", "source": "derived" }],
                "edits": [{ "owed": true, "path": "a.conf" }, { "owed": false, "path": "b.conf" }],
                "steps": [{ "when": "after", "line": "systemctl restart x" }],
                "changes": 2, "unobservable": 1,
            },
            "apply": {
                "refused": "the disk is below its floor",
                "written": ["env"],
                "ran": [{ "ok": true, "line": "true" }, { "ok": false, "line": "false" }],
                "skipped": ["systemctl restart x"],
            },
        });
        let text = render_provision(&v);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "mode        apply",
                "root        /srv/node",
                "owed          0600 env (derived)",
                "edit          a.conf",
                "current       b.conf",
                "step (after)  systemctl restart x",
                "plan        2 change(s) owed, 1 not observable here",
                "refused     the disk is below its floor",
                "written     env",
                "ok    true",
                "FAIL  false",
                "skipped     systemctl restart x",
                "verdict     not provisioned (see above)",
            ]
        );
        let planned = render_provision(&json!({ "mode": "plan", "root": "/r", "ok": true,
            "plan": { "changes": 0, "unobservable": 0 }, "apply": null }));
        assert!(planned.ends_with("verdict     ok"), "{planned}");
        assert!(!planned.contains("refused"), "{planned}");
        let applied = render_provision(&json!({ "mode": "apply", "root": "/r", "ok": true,
            "plan": { "changes": 0, "unobservable": 0 },
            "apply": { "refused": null, "written": ["env"], "ran": [], "skipped": [] } }));
        assert!(applied.contains("written     env"), "{applied}");
        assert!(
            !applied.contains("refused"),
            "an apply that was not refused says nothing of a refusal: {applied}"
        );
    }
}
