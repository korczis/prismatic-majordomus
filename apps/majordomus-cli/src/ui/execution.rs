//! One execution, at an address of its own: `/ui/command?execution=<id>` (I4483). What the
//! engine holds about it, read from `executions.get` and `executions.events`: what it runs and
//! who asked, where it stands, its steps, its output, and the outcome or the typed error. The
//! screen decides nothing; an execution this process forgot is said to be not answered, in the
//! engine's words, and one that has not ended is read again until it has.

use serde_json::{json, Value};

use crate::capability::Context;
use crate::cockpit::html::{el, text as words, El, Node};
use crate::execution::{ExecutionId, ExecutionState};
use crate::web::kit;

use super::command::capability_href;
use super::source::{ask_input, Answer};
use super::view::{code_link, items, panel, state, text, unanswered, value, wide, CATCHING_UP};

/// The execution a query names, when it is an execution id by shape; anything else is dropped
/// and never echoed.
pub fn picked(query: &[(String, String)]) -> Option<String> {
    query
        .iter()
        .find(|(k, _)| k == "execution")
        .and_then(|(_, v)| ExecutionId::parse(v.trim()))
        .map(|id| id.to_string())
}

/// Where an execution's inspector is.
pub fn href(id: &str) -> String {
    format!("{}?execution={id}#execution", super::command::ROUTE)
}

/// What a reader on another host is told: an execution's input and output are this machine's
/// (I3842), and refused is not the same as empty.
pub fn withheld() -> El {
    kit::alert(
        "warn",
        "Executions are shown only on the machine that runs them, and this page was asked for from another host.",
    )
}

/// The panels of the execution `id`, in the order a person asks: what it is and where it
/// stands, what it did, what it said, and what came of it.
pub fn inspector(ctx: &Context, id: &str, remote: bool) -> Vec<El> {
    if remote {
        return vec![wide(panel("Execution", "", withheld(), &[])).attr("id", "execution")];
    }
    let run = ask_input(ctx, "executions.get", json!({ "id": id }));
    let trail = ask_input(ctx, "executions.events", json!({ "id": id }));
    drawn(id, &run, &trail)
}

fn drawn(id: &str, run: &Answer, trail: &Answer) -> Vec<El> {
    let head = |body: El| {
        wide(panel(
            "Execution",
            "What this process holds about one run, for as long as it remembers it.",
            body,
            &[run],
        ))
        .attr("id", "execution")
    };
    let held = match run.ok() {
        Some(held) => held,
        None => return vec![head(el("div").children(unanswered(run)))],
    };
    let mut panels = vec![
        head(facts(id, held)).when(!ended(held), |p| p.attr(CATCHING_UP, "")),
        panel("Steps", "What it did, in order.", steps(held), &[run]),
        panel(
            "Outcome",
            "What it answered, or why it did not.",
            outcome(held),
            &[run],
        ),
        wide(panel(
            "Output",
            "Every line it wrote that is still kept.",
            log(trail),
            &[trail],
        )),
    ];
    if !items(run, "/diagnostics").is_empty() {
        panels.push(wide(panel(
            "Findings",
            "What it reported beside its outcome.",
            findings(items(run, "/diagnostics")),
            &[run],
        )));
    }
    panels
}

/// Whether the engine says it is over. A state this executable does not know is not an end.
fn ended(held: &Value) -> bool {
    held.get("state")
        .and_then(|s| serde_json::from_value::<ExecutionState>(s.clone()).ok())
        .is_some_and(ExecutionState::is_final)
}

fn facts(id: &str, held: &Value) -> El {
    let capability = text(held, "capability");
    let who = held.pointer("/actor/kind").and_then(Value::as_str);
    let took = held.get("duration_ms").and_then(Value::as_u64);
    let mut rows = vec![
        ("Execution", words(id)),
        ("State", Node::Element(state(held, "state"))),
        (
            "Runs",
            Node::Element(code_link(capability_href(&capability), capability.clone())),
        ),
        ("Asked by", words(who.unwrap_or("unknown"))),
        ("Accepted", words(value(held, "created_at"))),
    ];
    if let Some(ms) = took {
        rows.push(("Took", words(format!("{ms} ms"))));
    }
    if let Some(progress) = held.get("progress") {
        let count = |k: &str| progress.get(k).and_then(Value::as_u64);
        rows.push((
            "Progress",
            Node::Element(kit::meter(count("current"), count("total"))),
        ));
    }
    el("div")
        .class("mj-blocks")
        .child(kit::facts(rows))
        .child(folded("Input", held.get("input")))
}

/// A value the engine stored, already redacted, folded under its name.
fn folded(name: &str, stored: Option<&Value>) -> El {
    let shown = stored.map(|v| serde_json::to_string_pretty(v).unwrap_or_default());
    el("details")
        .class("mj-details")
        .child(el("summary").text(name))
        .child(crate::cockpit::view::pre(
            shown.unwrap_or_else(|| "none".into()),
        ))
}

fn steps(held: &Value) -> El {
    let all = held.get("steps").and_then(Value::as_array);
    let all = all.map(Vec::as_slice).unwrap_or_default();
    if all.is_empty() {
        return kit::empty("It has entered no step.");
    }
    kit::timeline(
        all.iter()
            .map(|s| kit::Moment {
                at: text(s, "started_at"),
                shown: text(s, "started_at"),
                title: text(s, "title"),
                detail: el("div")
                    .child(state(s, "state"))
                    .text(" ")
                    .text(text(s, "detail")),
            })
            .collect(),
    )
}

fn outcome(held: &Value) -> El {
    if let Some(error) = held.get("error").filter(|e| !e.is_null()) {
        let said = format!("{}: {}", value(error, "code"), value(error, "message"));
        let next = text(error, "suggestion");
        return el("div")
            .class("mj-blocks")
            .child(kit::alert("fail", said))
            .children((!next.is_empty()).then(|| el("p").text(next)));
    }
    match held.get("output").filter(|o| !o.is_null()) {
        Some(output) => folded("What it answered", Some(output)).flag("open"),
        None if ended(held) => kit::empty("It ended and answered nothing."),
        None => kit::empty("It has not ended; this page is read again until it has."),
    }
}

fn log(trail: &Answer) -> El {
    unanswered(trail).unwrap_or_else(|| {
        let lines: Vec<kit::Line> = items(trail, "/events")
            .iter()
            .filter(|e| text(e, "type") == "execution.log")
            .map(|e| kit::Line {
                at: text(e, "timestamp"),
                stream: e
                    .pointer("/data/stream")
                    .and_then(Value::as_str)
                    .unwrap_or("out")
                    .into(),
                text: e
                    .pointer("/data/message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            })
            .collect();
        let is = |k: &str| trail.ok().and_then(|v| v.get(k)) == Some(&Value::Bool(true));
        el("div")
            .class("mj-blocks")
            .children(is("truncated").then(|| {
                kit::alert(
                    "warn",
                    "Its first events are no longer kept, so this is not all it wrote.",
                )
            }))
            .child(kit::log(lines))
            .children(is("more").then(|| kit::alert("info", "It wrote more than one page holds.")))
    })
}

fn findings(all: &[Value]) -> El {
    el("div").class("mj-blocks").children(all.iter().map(|d| {
        let level = match text(d, "severity").as_str() {
            "error" => "fail",
            "warning" | "warn" => "warn",
            _ => "info",
        };
        kit::alert(
            level,
            format!("{}: {}", value(d, "code"), value(d, "summary")),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;
    use crate::ui::source::{Exposure, Source, Standing};

    const ID: &str = "x-20260908T010203Z-0a1b2c3d";

    fn answer(value: Value) -> Answer {
        Answer {
            source: Source::of("executions.get"),
            route: None,
            exposure: Exposure::default(),
            standing: Standing::NOW,
            value: Ok(value.into()),
            took: std::time::Duration::ZERO,
        }
    }

    fn html(run: Value, trail: Value) -> String {
        el("div")
            .children(drawn(ID, &answer(run), &answer(trail)))
            .render()
    }

    #[test]
    fn only_an_execution_id_by_shape_is_picked() {
        let q = |v: &str| vec![("execution".to_string(), v.to_string())];
        assert_eq!(picked(&q(ID)).as_deref(), Some(ID));
        for not in ["", "x-1", "<script>", "../../etc/passwd"] {
            assert_eq!(picked(&q(not)), None, "{not}");
        }
        assert!(href(ID).ends_with("?execution=x-20260908T010203Z-0a1b2c3d#execution"));
    }

    #[test]
    fn a_run_this_process_made_is_drawn_and_a_forgotten_one_is_not_answered() {
        let repo = SyntheticRepository::small().expect("a repository");
        let ctx = repo.context().expect("a context");
        let started = ctx
            .execute(
                "executions.start",
                json!({ "capability": "executions.demonstrate", "input": { "steps": 1, "delay_ms": 0 } }),
            )
            .expect("it starts");
        let id = started["id"].as_str().expect("its id");
        let page = |id: &str, remote| el("div").children(inspector(&ctx, id, remote)).render();
        let drawn = page(id, false);
        for want in [
            id,
            "/ui/capabilities?id=executions.demonstrate",
            "Steps",
            "Output",
        ] {
            assert!(drawn.contains(want), "{want}: {drawn}");
        }
        let forgotten = page(ID, false);
        assert!(forgotten.contains("could not answer"), "{forgotten}");
        assert!(!forgotten.contains("Steps"), "{forgotten}");
        let away = page(id, true);
        assert!(
            away.contains("another host") && !away.contains(id),
            "{away}"
        );
    }

    #[test]
    fn a_run_that_has_not_ended_is_read_again_and_one_that_has_is_not() {
        let trail = || json!({ "events": [] });
        let running = html(json!({ "state": "running", "capability": "x.y" }), trail());
        assert!(running.contains(CATCHING_UP), "{running}");
        assert!(running.contains("It has not ended"), "{running}");
        let done = html(
            json!({ "state": "succeeded", "capability": "x.y" }),
            trail(),
        );
        assert!(!done.contains(CATCHING_UP), "{done}");
        assert!(done.contains("answered nothing"), "{done}");
        assert!(done.contains("entered no step"), "{done}");
    }

    #[test]
    fn what_it_said_and_how_it_failed_are_text() {
        let html = html(
            json!({
                "state": "failed", "capability": "x.y", "duration_ms": 12,
                "actor": { "kind": "http" },
                "progress": { "current": 1, "total": 2 },
                "steps": [{ "name": "a", "title": "Read it", "state": "completed", "started_at": "t", "detail": "ok" }],
                "error": { "code": "refused", "message": "no <b>", "suggestion": "Ask again" },
                "diagnostics": [
                    { "severity": "error", "code": "e1", "summary": "bad" },
                    { "severity": "warning", "code": "w1", "summary": "odd" },
                    { "severity": "info", "code": "i1", "summary": "fyi" }
                ]
            }),
            json!({ "truncated": true, "more": true, "events": [
                { "type": "execution.created", "timestamp": "t" },
                { "type": "execution.log", "timestamp": "t", "data": { "stream": "stderr", "message": "<script>x</script>" } }
            ] }),
        );
        assert!(
            !html.contains("<script>") && !html.contains("no <b>"),
            "{html}"
        );
        for want in [
            "&lt;script&gt;",
            "refused: no",
            "Ask again",
            "Read it",
            "12 ms",
            "1 of 2",
            "no longer kept",
            "more than one page",
            "e1: bad",
            "w1: odd",
            "i1: fyi",
        ] {
            assert!(html.contains(want), "{want}: {html}");
        }
        let answered = self::html(
            json!({ "state": "succeeded", "output": { "n": 1 } }),
            json!({ "events": [] }),
        );
        assert!(answered.contains("What it answered"), "{answered}");
        assert!(answered.contains("wrote nothing"), "{answered}");
    }
}
