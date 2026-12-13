//! Reading the sources: capability answers through the one executor, and the bus through
//! the running server.
//!
//! Every reading is wrapped the same way, so the derivation can say what it drew from and
//! how fresh it is: `state` (`ok`, `pending`, `unavailable` or `error`), `read_at` (Unix
//! seconds), `took_ms`, and `answer` (a capability's answer) or `signals` (the bus's) or
//! `error` (why there is none). Nothing here judges an answer; the script does.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::app::App;

/// The name the bus is read under: the capability it is the answer of.
pub(crate) const BUS: &str = "monitor.stream";

/// The capability every saver reads unless told otherwise.
pub(crate) const OVERVIEW: &str = "dashboard.overview";

/// The bus's window: the last hour, at most 200 signals.
const BUS_TARGET: &str = "/api/v1/monitor?since=3600&limit=200";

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
pub(crate) fn capability(app: &App, id: &str) -> Value {
    let started = Instant::now();
    match app.context.execute(id, json!({})) {
        Ok(answer) => json!({
            "state": "ok",
            "answer": answer,
            "read_at": now(),
            "took_ms": started.elapsed().as_millis() as u64,
        }),
        Err(e) => failed("error", e),
    }
}

/// The bus: the running server's `monitor.stream` over the last hour. With no server it is
/// `unavailable`, and says so; the stream lives in the server's memory, not in the checkout.
pub(crate) fn bus(app: &App) -> Value {
    let started = Instant::now();
    let url = match app.context.execute("server.status", json!({})) {
        Ok(status) => crate::commands::monitor::ready_url(&status),
        Err(e) => return failed("error", format!("server.status: {e}")),
    };
    let Some(url) = url else {
        return failed("unavailable", "no running server for this checkout");
    };
    let reply =
        crate::mcp::bridge::request(&url, "GET", BUS_TARGET, &[], None, Duration::from_secs(15));
    match reply {
        Err(e) => failed("unavailable", format!("{url}: {e}")),
        Ok(reply) if reply.status != 200 => failed(
            "error",
            format!("{url}{BUS_TARGET}: status {}", reply.status),
        ),
        Ok(reply) => match serde_json::from_str::<Value>(&reply.body) {
            Err(e) => failed("error", format!("{url}{BUS_TARGET}: {e}")),
            Ok(page) => json!({
                "state": "ok",
                "signals": page["signals"],
                "sources": page["sources"],
                "read_at": now(),
                "took_ms": started.elapsed().as_millis() as u64,
            }),
        },
    }
}

/// Every source read once, in order: the capabilities, then the bus unless left out.
pub(crate) fn read_all(app: &App, capabilities: &[String], with_bus: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for id in capabilities {
        out.insert(id.clone(), capability(app, id));
    }
    if with_bus {
        out.insert(BUS.to_string(), bus(app));
    }
    out
}
