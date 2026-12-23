//! Reading the sources: capability answers through the one executor, and the bus through
//! the running server.
//!
//! Every reading is wrapped the same way, so the derivation can say what it drew from and
//! how fresh it is: `state` (`ok`, `pending`, `unavailable` or `error`), `read_at` (Unix
//! seconds), `took_ms`, and `answer` (a capability's answer) or `signals` (the bus's) or
//! `error` (why there is none). Nothing here judges an answer; the script does.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{Capability, Effect, HttpMethod};

/// The name the bus is read under: the capability it is the answer of.
pub(crate) const BUS: &str = "monitor.stream";

/// The capability every saver reads unless told otherwise.
pub(crate) const OVERVIEW: &str = "dashboard.overview";

/// The bus's window: the last hour ...
const BUS_SINCE: u64 = 3600;
/// ... at most this many signals.
const BUS_LIMIT: u64 = 200;
/// The modules whose answers are a running server's memory and not the checkout's files: asked in
/// another process they would describe a mesh that process is not in.
const LIVE: [&str; 2] = ["mesh", "monitor"];

/// Seconds since the Unix epoch.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// What a source is before its first reading.
pub(crate) fn pending() -> Value {
    json!({ "state": "pending", "error": "reading" })
}

/// A source that could not be read, and why.
pub(crate) fn failed(state: &str, why: impl std::fmt::Display) -> Value {
    json!({ "state": state, "error": why.to_string(), "read_at": now() })
}

/// One capability's answer, asked with an empty input through the one executor.
///
/// Only a capability that reads is asked. A source's name arrives from outside, over a `GET`
/// among others, and drawing a picture must never be a way to run a command: one whose effect
/// is above `read` is refused by the executor, through [`Context::reading_only`].
pub(crate) fn capability(ctx: &Context, id: &str) -> Value {
    let started = Instant::now();
    here(ctx.reading_only().execute(id, json!({})), started, answered)
}

/// The bus asked of this process's own executor: what a server answers about itself, where
/// the mesh journal is the one it holds.
pub(crate) fn bus_here(ctx: &Context) -> Value {
    let started = Instant::now();
    let input = json!({ "since": BUS_SINCE, "limit": BUS_LIMIT });
    here(ctx.execute(BUS, input), started, bus_page)
}

/// The bus asked of the running server, from a process that is not it.
pub(crate) fn bus(ctx: &Context) -> Value {
    let started = Instant::now();
    let window = [("since", BUS_SINCE), ("limit", BUS_LIMIT)];
    there(ask(ctx, BUS, &window), started, bus_page)
}

/// One source, from a process that is not the server: what lives in a server's memory is asked of
/// the running one, everything else is answered here.
pub(crate) fn from_outside(ctx: &Context, id: &str) -> Value {
    let live = |c: &Capability| LIVE.contains(&c.module.as_str()) && c.exposure.http.is_some();
    if !ctx.registry.get(id).is_some_and(live) {
        return capability(ctx, id);
    }
    let started = Instant::now();
    there(ask(ctx, id, &[]), started, answered)
}

/// What this process's executor answered, wrapped by `wrap`, or why it did not.
fn here(
    asked: Result<Value, CapabilityError>,
    started: Instant,
    wrap: fn(Value, Instant) -> Value,
) -> Value {
    match asked {
        Ok(answer) => wrap(answer, started),
        Err(e) => failed("error", e),
    }
}

/// What the running server answered, wrapped by `wrap` and named by the checkout whose server
/// it was, or why it could not be asked.
fn there(
    asked: Result<(Value, Option<String>), String>,
    started: Instant,
    wrap: fn(Value, Instant) -> Value,
) -> Value {
    match asked {
        Ok((answer, via)) => named(wrap(answer, started), via),
        Err(why) => failed("unavailable", why),
    }
}

/// Ask the running server for a capability that reads, at the route the registry gives it. A
/// checkout with no server of its own asks another checkout's of this repository, as
/// `majordomus mesh` does: the mesh is the repository's. Answers with that checkout's name.
fn ask(ctx: &Context, id: &str, query: &[(&str, u64)]) -> Result<(Value, Option<String>), String> {
    let known = ctx
        .registry
        .get(id)
        .filter(|c| c.execution.effect == Effect::Read);
    let route = known.and_then(|c| c.exposure.http.as_ref());
    let route = route
        .filter(|h| h.method == HttpMethod::Get)
        .ok_or_else(|| format!("{id} is not read over HTTP"))?;
    ask_among(ctx.execute("server.status", json!({})), &route.path, query)
}

/// [`ask`] once the route is known: `path` asked of the server `status` (an answer of
/// `server.status`) names for this checkout.
fn ask_among(
    status: Result<Value, CapabilityError>,
    path: &str,
    query: &[(&str, u64)],
) -> Result<(Value, Option<String>), String> {
    let status = status.map_err(|e| format!("server.status: {e}"))?;
    let servers = status["servers"].as_array().map_or(&[][..], Vec::as_slice);
    let serving = crate::commands::mesh::choose(servers)
        .ok_or("no running server for any checkout of this repository")?;
    let pairs: Vec<String> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let target = match pairs.is_empty() {
        true => path.to_string(),
        false => format!("{path}?{}", pairs.join("&")),
    };
    let url = &serving.url;
    let wait = Duration::from_secs(15);
    let reply = crate::mcp::bridge::request(url, "GET", &target, &[], None, wait)
        .map_err(|e| format!("{url}: {e}"))?;
    if reply.status != 200 {
        return Err(format!("{url}{target}: status {}", reply.status));
    }
    let answer = serde_json::from_str(&reply.body).map_err(|e| format!("{url}{target}: {e}"))?;
    Ok((answer, serving.borrowed_from))
}

/// A reading with the checkout whose server gave it, when that is another one.
fn named(mut reading: Value, via: Option<String>) -> Value {
    if let Some(via) = via {
        reading["via"] = json!(via);
    }
    reading
}

/// An answer, wrapped as a reading.
fn answered(answer: Value, started: Instant) -> Value {
    json!({
        "state": "ok",
        "answer": answer,
        "read_at": now(),
        "took_ms": started.elapsed().as_millis() as u64,
    })
}

/// A page of the stream, wrapped as a reading.
fn bus_page(page: Value, started: Instant) -> Value {
    json!({
        "state": "ok",
        "signals": page["signals"],
        "sources": page["sources"],
        "read_at": now(),
        "took_ms": started.elapsed().as_millis() as u64,
    })
}

/// Where the sources are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reader {
    /// This process is the server, or answers for itself.
    Here,
    /// A process beside the server: [`from_outside`].
    Outside,
}

/// Every source read once, in order: the capabilities, then the bus when it is wanted.
pub(crate) fn read_all(
    ctx: &Context,
    capabilities: &[String],
    reader: Reader,
    with_bus: bool,
) -> Map<String, Value> {
    let mut out = Map::new();
    for id in capabilities {
        let read = match reader {
            Reader::Here => capability(ctx, id),
            Reader::Outside => from_outside(ctx, id),
        };
        out.insert(id.clone(), read);
    }
    if with_bus {
        let read = match reader {
            Reader::Here => bus_here(ctx),
            Reader::Outside => bus(ctx),
        };
        out.insert(BUS.to_string(), read);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    /// The synthetic repository has no server, so a live source says so and is never answered from
    /// this process, which is in no mesh.
    #[test]
    fn what_lives_in_a_server_is_asked_of_one_and_the_rest_is_answered_here() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        for id in ["mesh.nodes", "mesh.peers"] {
            let read = from_outside(&ctx, id);
            assert_eq!(read["state"], "unavailable", "{id}: {read}");
        }
        assert_eq!(bus(&ctx)["state"], "unavailable");
        assert_eq!(from_outside(&ctx, "repository.info")["state"], "ok");
        let refused = from_outside(&ctx, "mesh.claim");
        assert_ne!(refused["state"], "ok", "a command is not a source");
    }

    /// The routes are the registry's; a renamed one would otherwise leave the picture grey.
    #[test]
    fn a_live_source_is_read_at_the_route_the_registry_gives_it() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        for id in [BUS, "mesh.nodes"] {
            let c = ctx.registry.get(id).expect(id);
            assert!(LIVE.contains(&c.module.as_str()), "{id}: {:?}", c.module);
            let http = c.exposure.http.as_ref().expect("a route");
            assert_eq!(http.method, HttpMethod::Get, "{id}");
        }
    }

    #[test]
    fn a_source_that_changes_something_is_refused_and_one_that_reads_is_asked() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let ran = ctx.executor.handler_invocations();
        let mut refused = 0;
        for c in ctx.registry.iter() {
            if c.execution.effect == Effect::Read {
                continue;
            }
            let read = capability(&ctx, c.id.as_str());
            assert_eq!(read["state"], "error", "{}", c.id.as_str());
            let why = read["error"].as_str().unwrap_or_default();
            assert!(why.starts_with("refused: "), "{}: {why}", c.id.as_str());
            refused += 1;
        }
        assert!(refused > 0, "the registry holds commands to refuse");
        assert_eq!(ctx.executor.handler_invocations(), ran, "no handler ran");
        assert!(ctx.registry.get("continuity.sync").is_some());
        assert_eq!(capability(&ctx, "repository.info")["state"], "ok");
    }

    /// A server on a loopback port that answers one request with `status` and `body`, and
    /// hands back the request line it was sent.
    fn answering(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim_end().is_empty() {
                    break;
                }
            }
            stream.write_all(reply.as_bytes()).unwrap();
            first.trim_end().to_string()
        });
        (url, server)
    }

    /// What `server.status` answers when one ready server, another checkout's, is running at `url`.
    fn one_server(url: &str) -> Result<Value, CapabilityError> {
        Ok(json!({ "servers": [{
            "standing": "ready",
            "lease": { "url": url },
            "this_checkout": false,
            "worktree": "feat/elsewhere",
        }]}))
    }

    /// A running server is asked at the route with the window as its query, and its answer comes
    /// back with the checkout whose server it was.
    #[test]
    fn a_running_server_is_asked_at_the_route_with_the_window() {
        let (url, server) = answering("200 OK", r#"{"signals":[{"kind":"pr_merged"}]}"#);
        let window = [("since", 3600), ("limit", 200)];
        let (answer, via) = ask_among(one_server(&url), "/v1/monitor/stream", &window).unwrap();
        assert_eq!(answer["signals"][0]["kind"], "pr_merged");
        assert_eq!(via.as_deref(), Some("feat/elsewhere"));
        let line = server.join().unwrap();
        assert_eq!(line, "GET /v1/monitor/stream?since=3600&limit=200 HTTP/1.1");
    }

    /// A source with no query is asked at its bare route.
    #[test]
    fn a_source_without_a_window_is_asked_at_its_bare_route() {
        let (url, server) = answering("200 OK", "[]");
        let (answer, _) = ask_among(one_server(&url), "/v1/mesh/nodes", &[]).unwrap();
        assert_eq!(answer, json!([]));
        assert_eq!(server.join().unwrap(), "GET /v1/mesh/nodes HTTP/1.1");
    }

    /// A server that answers with anything but 200, or with a body that is not JSON, is no
    /// answer, and the reason names the server and the route.
    #[test]
    fn a_refusal_or_a_body_that_is_not_json_is_no_answer() {
        let (url, server) = answering("503 Service Unavailable", "{}");
        let why = ask_among(one_server(&url), "/v1/mesh/nodes", &[]).unwrap_err();
        assert_eq!(why, format!("{url}/v1/mesh/nodes: status 503"));
        server.join().unwrap();
        let (url, server) = answering("200 OK", "not json");
        let why = ask_among(one_server(&url), "/v1/mesh/nodes", &[]).unwrap_err();
        assert!(why.starts_with(&format!("{url}/v1/mesh/nodes: ")), "{why}");
        server.join().unwrap();
    }

    /// A server whose lease names a port nobody listens on is unreachable, and the reason
    /// names it.
    #[test]
    fn a_server_that_cannot_be_reached_is_named() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        let why = ask_among(one_server(&url), "/v1/mesh/nodes", &[]).unwrap_err();
        assert!(why.starts_with(&format!("{url}: ")), "{why}");
    }

    /// When `server.status` itself fails, or names no ready server, nothing is asked and the
    /// reason says which.
    #[test]
    fn no_status_or_no_server_is_said() {
        let down = Err(CapabilityError::Internal(
            "the host index is unreadable".into(),
        ));
        let why = ask_among(down, "/v1/mesh/nodes", &[]).unwrap_err();
        assert_eq!(why, "server.status: internal: the host index is unreadable");
        let none = ask_among(Ok(json!({ "servers": [] })), "/v1/mesh/nodes", &[]).unwrap_err();
        assert!(none.starts_with("no running server"), "{none}");
    }

    /// An answer of the running server is wrapped as a reading and carries the checkout it came
    /// from only when that is another one.
    #[test]
    fn an_answer_from_the_server_is_a_reading_named_by_its_checkout() {
        let page = json!({ "signals": [1, 2], "sources": ["github"] });
        let borrowed = there(
            Ok((page.clone(), Some("main".into()))),
            Instant::now(),
            bus_page,
        );
        assert_eq!(borrowed["state"], "ok");
        assert_eq!(borrowed["signals"], json!([1, 2]));
        assert_eq!(borrowed["via"], "main");
        let own = there(Ok((json!(7), None)), Instant::now(), answered);
        assert_eq!(
            (own["state"].clone(), own["answer"].clone()),
            (json!("ok"), json!(7))
        );
        assert!(own.get("via").is_none());
    }

    /// The bus asked of this process's executor is a reading of the page, or the reason the
    /// executor gave.
    #[test]
    fn the_bus_asked_here_is_a_reading_or_the_executors_reason() {
        let page = json!({ "signals": [], "sources": [] });
        assert_eq!(here(Ok(page), Instant::now(), bus_page)["state"], "ok");
        let refused = here(
            Err(CapabilityError::Refused("no".into())),
            Instant::now(),
            bus_page,
        );
        assert_eq!(
            (refused["state"].clone(), refused["error"].clone()),
            (json!("error"), json!("refused: no"))
        );
    }
}
