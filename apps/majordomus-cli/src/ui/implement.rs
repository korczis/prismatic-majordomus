//! The Implement action of an issue, a milestone and an intent inspector (I4880).
//!
//! One panel, adapted from Flowbite Pro's call-to-action card and its confirmation popup on
//! the kit's `--mj-*` classes (ADR 0230; no Pro source is copied): a heading, what the action
//! does, one primary button, and the place where the server's preview is shown with its two
//! answers, confirm and cancel. Nothing on it decides anything. The button asks
//! `devtask.start` for a preview, which names the issues it would start, each under its key,
//! every issue it leaves with why, and a confirmation the server issued; confirming sends that
//! confirmation back, and only then does anything start, one execution per issue
//! (`share/cockpit/moves.js`, `installImplement`). There is no browser dialog: the question is
//! the server's.
//!
//! The capability and its route come from `capabilities.describe`, so this page names no
//! path. The button is rendered disabled and the script enables it, so a page whose script
//! did not load, or a published snapshot no server stands behind, offers nothing it cannot
//! do, and the same request is printed for a terminal beside it. A start writes the
//! repository: the router refuses it from another machine or another origin (ADR 0126), and
//! the panel says so rather than pretending otherwise.
//!
//! Once a start is answered the panel follows each execution live (I4882): one channel per
//! execution on the one `/events` WebSocket, through the Cockpit's one client
//! (`share/ui/socket.js`, named by the page's `data-socket-lib`), at the address the
//! execution's own links name, and it renders the run's typed events as they arrive: its
//! steps, its output lines (already bounded and scrubbed of credentials by the worker), its
//! diagnostics, its claim and its end. Nothing polls while the socket is open. The live panel
//! offers Cancel (the execution's own `cancel` link, `executions.cancel`), Retry placement for
//! a run still held queued (the same confirmed start again) and Deliver for a run that
//! succeeded (`executions.start` of `devtask.deliver`, followed the same way). Deliver's route
//! and capability come from `capabilities.describe` too, rendered here as
//! `data-mj-implement-run` and `data-mj-implement-deliver`; an executable without either
//! renders neither, and the panel offers no Deliver.
//!
//! The runs this server already holds for the panel's issues are rendered into it as
//! `data-mj-implement-known` (I4883): one started in another tab, on an earlier visit or
//! before the server restarted is shown and followed as one this tab started, and its
//! channel replays it from its first kept event — past the memory bound, from the journal —
//! before it goes live. What the bound dropped is named by its sequences.
//!
//! Each known run carries the key it runs under, so a reader tells one attempt from the next
//! (I4885). A run whose outcome is not known offers Reconcile, asked of `executions.reconcile`
//! at the route its descriptor declares, rendered here as `data-mj-implement-reconcile`; a run
//! that ended, or whose outcome is not known, offers Implement again, a preview of its issue
//! under the next attempt's key.
//!
//! A run this node follows on another node (`executions.follow`, I4884) is rendered the same
//! way with the role `relay`: its channel is this node's own `/events`, served from the mirror
//! of it, and the panel offers no Cancel, Retry or Deliver for it, only the node that runs it,
//! which its links name.
//!
//! The panel is rendered only for an id the repository holds: an issue, a milestone or an
//! intent record, as `objects.get` answers it. Any other `?issue=`, `?milestone=` or `?intent=`
//! is answered that nothing can be implemented, and the request printed for a terminal is
//! built as JSON and shell-quoted, so no id reaches it as shell text. The panel names what
//! bounds it in the browser: the most events the server replays for one run
//! (`data-mj-implement-bound`, [`Limits::journal_events`]), beyond which the oldest lines and
//! timeline entries leave the page with a note, and how many runs it follows live at once
//! (`data-mj-implement-follow-max`, [`FOLLOW_MAX`]).
//!
//! [`Limits::journal_events`]: crate::execution::Limits::journal_events

use serde_json::{json, Value};

use crate::capability::Context;
use crate::cockpit::html::{el, El};

use super::source::ask_input;
use super::view::{nothing, panel};

/// The capability the action asks.
pub const CAPABILITY: &str = "devtask.start";

/// The capability the live panel's Deliver is started through.
pub const RUN: &str = "executions.start";

/// The capability the live panel's Deliver starts, through [`RUN`].
pub const DELIVER: &str = "devtask.deliver";

/// The capability whose executions are the runs the panel follows.
pub const WORK: &str = "devtask.run";

/// The capability the live panel's Reconcile asks of a run whose outcome is not known (I4885).
pub const RECONCILE: &str = "executions.reconcile";

/// How many runs one panel follows live at once: each is a channel on the server's
/// `/events`, which serves [`crate::http::events::MAX_CONNECTIONS`] for every tab together. A
/// run beyond it is shown in the state the server rendered, and its own page follows it.
pub const FOLLOW_MAX: usize = 8;

/// Whether the repository holds `id` as a `kind`: an issue, a milestone or an intent record,
/// as `objects.get` answers it (ADR 0012: a page reads what a capability answered, never the
/// index). The panel is rendered for nothing else.
fn held(ctx: &Context, kind: &str, id: &str) -> bool {
    let kind = match kind {
        "issue" => crate::plan::ISSUE,
        "milestone" => crate::plan::MILESTONE,
        _ => crate::intent::INTENT,
    };
    ctx.execute(
        "objects.get",
        json!({ "uri": format!("majordomus://{kind}/{id}") }),
    )
    .is_ok()
}

/// The issues a panel of `kind` and `id` starts: the issue itself, the issues of a milestone,
/// or the issues that serve an intent, as `plan.issues` answers them.
fn issues_of(ctx: &Context, kind: &str, id: &str) -> Vec<String> {
    if kind == "issue" {
        return vec![id.to_string()];
    }
    let answer = ask_input(ctx, "plan.issues", json!({}));
    let plan = answer.ok().cloned().unwrap_or(Value::Null);
    let served = format!("{id}#");
    plan.get("issues")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|issue| match kind {
            "milestone" => issue.get("milestone").and_then(Value::as_str) == Some(id),
            _ => issue
                .get("serves")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|s| s == id || s.starts_with(&served)),
        })
        .filter_map(|issue| issue.get("id").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// The runs this server holds for the panel's issues, oldest first, each as the panel follows
/// it: the issue, and the execution's id, capability, state, last event and links (I4883). The
/// last event is where a replay of a run that ended, or was reconciled, may let go.
fn known_runs(ctx: &Context, kind: &str, id: &str) -> Vec<Value> {
    let issues = issues_of(ctx, kind, id);
    let mut runs: Vec<Value> = ctx
        .executions
        .store()
        .list(
            None,
            Some(WORK),
            crate::capability::builtin::executions::MAX_LIST,
        )
        .into_iter()
        .filter_map(|e| {
            let issue = e
                .input
                .get("issue")
                .and_then(Value::as_str)
                .filter(|i| issues.iter().any(|known| known == i))?
                .to_string();
            let links = crate::capability::builtin::executions::ExecutionLinks::of(ctx, &e.id);
            Some(json!({
                "issue": issue,
                "execution": {
                    "id": e.id,
                    "capability": e.capability,
                    "state": e.state,
                    "last_sequence": e.last_sequence,
                    "idempotency_key": e.idempotency_key,
                    "links": links,
                },
            }))
        })
        .collect();
    runs.reverse();
    // and the runs this node follows on another node for the same issues (I4884): followed as
    // relays, read-only, their links naming the node that runs them
    let relayed = crate::capability::builtin::executions::relayed_views(ctx, Some(WORK));
    runs.extend(relayed.into_iter().rev().filter_map(|view| {
        let issue = view
            .execution
            .input
            .get("issue")
            .and_then(Value::as_str)
            .filter(|i| issues.iter().any(|known| known == i))?
            .to_string();
        Some(json!({
            "issue": issue,
            "role": "relay",
            "execution": {
                "id": view.execution.id,
                "capability": view.execution.capability,
                "state": view.execution.state,
                "last_sequence": view.execution.last_sequence,
                "links": view.links,
            },
        }))
    }));
    runs
}

/// The member at `pointer` of `capability`'s description, when this executable has it.
fn member_of(ctx: &Context, capability: &str, pointer: &str) -> Option<String> {
    ask_input(ctx, "capabilities.describe", json!({ "id": capability }))
        .ok()
        .and_then(|d| {
            d.pointer(pointer)
                .and_then(Value::as_str)
                .map(str::to_string)
        })
}

/// The Implement panel for `kind` (`issue`, `milestone` or `intent`) and `id`.
pub fn action(ctx: &Context, kind: &str, id: &str) -> El {
    titled(ctx, "Implement", kind, id)
}

/// [`action`] under a title of the screen's own: the Intent workspace asks a question in
/// every heading (I3001).
pub fn titled(ctx: &Context, title: &str, kind: &str, id: &str) -> El {
    let described = ask_input(ctx, "capabilities.describe", json!({ "id": CAPABILITY }))
        .ok()
        .cloned();
    let at = |pointer: &str| {
        described
            .as_ref()
            .and_then(|d| d.pointer(pointer))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let sub = "Ask this server what would start, read its preview, and confirm it: one execution per issue, however often it is clicked.";
    let (Some(capability), Some(start)) = (at("/id"), at("/exposure/http/path")) else {
        return panel(
            title,
            sub,
            nothing(&format!(
                "This executable has no {CAPABILITY} it serves over HTTP, so nothing can be implemented from this page."
            )),
            &[],
        );
    };
    if !held(ctx, kind, id) {
        return panel(
            title,
            sub,
            nothing(&format!(
                "This repository's plan holds no {kind} {id}, so nothing can be implemented from this page."
            )),
            &[],
        );
    }
    // every capability's description carries its effect; a start writes the repository, so
    // that is what the panel says if a description ever came without one
    let effect = at("/execution/effect").unwrap_or(String::from("repository_mutation"));
    let what = match kind {
        "issue" => "this issue".to_string(),
        "milestone" => format!("the issues milestone {id} admits now"),
        _ => format!("the issues intent {id} admits now"),
    };
    let subject = match kind {
        "issue" => super::prs::issue_link(id),
        _ => el("span").text(id),
    };
    // JSON, then one shell word: no id reaches the terminal's command as shell text
    let request =
        crate::worktree::uncommitted::shell_quote(&json!({ "kind": kind, "id": id }).to_string());
    let mut body = el("div");
    let known = known_runs(ctx, kind, id);
    if !known.is_empty() {
        body = body.attr("data-mj-implement-known", Value::Array(known).to_string());
    }
    for (attr, capability, pointer) in [
        ("data-mj-implement-run", RUN, "/exposure/http/path"),
        ("data-mj-implement-deliver", DELIVER, "/id"),
        (
            "data-mj-implement-reconcile",
            RECONCILE,
            "/exposure/http/path",
        ),
    ] {
        if let Some(value) = member_of(ctx, capability, pointer) {
            body = body.attr(attr, value);
        }
    }
    let body = body
        .class("mj-ui-detail")
        .attr("id", "implement")
        .attr("data-mj-implement", kind)
        .attr("data-mj-implement-id", id)
        .attr("data-mj-implement-start", start.clone())
        .attr("data-mj-implement-capability", capability.clone())
        .attr("aria-busy", "false")
        .attr(
            "data-mj-implement-bound",
            ctx.executions
                .store()
                .limits()
                .journal_events()
                .to_string(),
        )
        .attr("data-mj-implement-follow-max", FOLLOW_MAX.to_string())
        .child(
            el("div")
                .class("mj-ui-detail-head")
                .child(
                    el("p")
                        .class("mj-ui-mono mj-muted")
                        .text(format!("{capability} · {}", effect.replace('_', " "))),
                )
                .child(
                    el("h3")
                        .class("mj-ui-detail-title")
                        .text("Implement ")
                        .child(subject),
                ),
        )
        .child(el("p").class("mj-page-lead").text(format!(
            "Implements {what}: the server answers a preview naming each issue, the key it starts under and every issue it leaves, with a confirmation it issued. Only that confirmation starts anything, and a second click or a second tab is answered the same executions. Each run then streams here as it happens: its steps and its output, with Cancel while it runs."
        )))
        .child(
            el("p")
                .class("mj-alert mj-alert--warn")
                .text("A start writes the repository: this server admits it only from this machine, under its own address."),
        )
        .child(
            el("div").class("mj-ui-badges").child(
                el("button")
                    .class("mj-btn mj-btn--accent")
                    .attr("type", "button")
                    .attr("data-mj-implement-ask", "")
                    // enabled by moves.js: a page whose script did not load offers nothing
                    .flag("disabled")
                    .text("Implement"),
            ),
        )
        .child(
            el("div")
                .attr("data-mj-implement-preview", "")
                .attr("aria-live", "polite"),
        )
        .child(
            el("details")
                .class("mj-details")
                .child(el("summary").class("mj-summary").text("The same from a terminal"))
                .child(el("pre").class("mj-pre").text(format!(
                    "curl -sS -X POST -H 'Content-Type: application/json' -d {request} http://127.0.0.1:<port>{start}\n# then the same body with \"confirmation\": the preview's confirmation.token"
                ))),
        );
    panel("Implement", sub, body, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The planned synthetic repository with one intent, `i-first`, serving `m-first`.
    fn planned_with_an_intent() -> crate::synthetic::SyntheticRepository {
        let repo = crate::synthetic::SyntheticRepository::planned();
        let sources = repo.root().join(".ai/repo/knowledge/sources.yaml");
        let mut text = std::fs::read_to_string(&sources).unwrap();
        text.push_str(
            "  - id: intent\n    kind: intent\n    discovery: vcs\n    \
             pathspec: ':(glob).ai/repo/project/intents/*.yaml'\n    required: false\n",
        );
        std::fs::write(&sources, text).unwrap();
        let intent = repo.root().join(".ai/repo/project/intents/i-first.yaml");
        std::fs::create_dir_all(intent.parent().unwrap()).unwrap();
        std::fs::write(
            &intent,
            "id: i-first\ntitle: The first intent\nstatement: \"The first milestone is real.\"\n\
             invariants:\n  - It stays real\nmilestones:\n  - m-first\nsatisfaction:\n  - id: it-holds\n    \
             criterion: It holds\n    evidence: test\n    ref: tests/first.rs\n",
        )
        .unwrap();
        repo
    }

    #[test]
    fn the_action_names_its_capability_route_and_work_and_starts_disabled() {
        let repo = planned_with_an_intent();
        let ctx = repo.context().unwrap();
        let html = action(&ctx, "issue", "I0001").render();
        assert!(html.contains(r#"data-mj-implement="issue""#), "{html}");
        assert!(html.contains(r#"data-mj-implement-id="I0001""#), "{html}");
        assert!(
            html.contains(r#"data-mj-implement-start="/api/v1/devtask/start""#),
            "{html}"
        );
        assert!(
            html.contains(r#"data-mj-implement-capability="devtask.start""#),
            "{html}"
        );
        assert!(html.contains("repository mutation"), "{html}");
        // the live panel's Deliver route and capability are the descriptors' own
        assert!(
            html.contains(r#"data-mj-implement-run="/api/v1/executions/start""#),
            "{html}"
        );
        assert!(
            html.contains(r#"data-mj-implement-deliver="devtask.deliver""#),
            "{html}"
        );
        assert!(
            html.contains(r#"data-mj-implement-reconcile="/api/v1/executions/reconcile""#),
            "the live panel's Reconcile route is the descriptor's own (I4885): {html}"
        );
        assert!(html.contains("disabled"), "the script enables it: {html}");
        assert!(!html.contains("confirm("), "no browser dialog: {html}");
        let milestone = action(&ctx, "milestone", "m-first").render();
        assert!(
            milestone.contains("milestone m-first admits now"),
            "{milestone}"
        );
        let intent = action(&ctx, "intent", "i-first").render();
        assert!(intent.contains("intent i-first admits now"), "{intent}");
        // what bounds it in the browser: the most the server replays of a run, and how many
        // runs it follows live at once
        let bound = ctx.executions.store().limits().journal_events();
        assert!(
            html.contains(&format!(r#"data-mj-implement-bound="{bound}""#)),
            "{html}"
        );
        assert!(
            html.contains(&format!(r#"data-mj-implement-follow-max="{FOLLOW_MAX}""#)),
            "{html}"
        );
    }

    /// An id the plan does not hold is offered nothing, and the request printed for a terminal
    /// is JSON in one shell word: a quote in an id cannot end it.
    #[test]
    fn only_an_id_the_plan_holds_is_offered_and_its_request_is_one_shell_word() {
        let repo = planned_with_an_intent();
        let ctx = repo.context().unwrap();
        for (kind, id) in [
            ("issue", "I0001'; touch /tmp/owned; echo '"),
            ("issue", "I9999"),
            ("milestone", "m-nowhere"),
            ("intent", "i-nowhere"),
        ] {
            let html = action(&ctx, kind, id).render();
            assert!(
                html.contains(&crate::cockpit::html::escape(&format!(
                    "plan holds no {kind} {id}"
                ))),
                "{html}"
            );
            assert!(!html.contains("data-mj-implement="), "{html}");
            assert!(
                !html.contains("curl"),
                "no command is printed for it: {html}"
            );
        }
        let html = action(&ctx, "issue", "I0001").render();
        let quoted = crate::worktree::uncommitted::shell_quote(r#"{"kind":"issue","id":"I0001"}"#);
        assert!(
            html.contains(&crate::cockpit::html::escape(&format!(
                "-d {quoted} http://"
            ))),
            "{html}"
        );
    }

    /// The panel of a server whose registry lacks `without`.
    fn rendered_without(without: &[&str]) -> String {
        let repo = crate::synthetic::SyntheticRepository::planned();
        let index = repo.index().unwrap();
        let modules = crate::capability::builtin::modules()
            .into_iter()
            .map(|mut m| {
                m.capabilities
                    .retain(|e| !without.contains(&e.capability.id.as_str()));
                m
            })
            .collect();
        let registry = crate::capability::CapabilityRegistry::builder()
            .with_modules(modules)
            .with_index(&index)
            .build()
            .unwrap();
        let ctx = Context::new(std::sync::Arc::new(index), std::sync::Arc::new(registry));
        action(&ctx, "issue", "I0001").render()
    }

    #[test]
    fn without_the_capability_the_panel_says_so_and_offers_nothing() {
        let html = rendered_without(&[CAPABILITY, RUN, DELIVER]);
        assert!(html.contains("has no devtask.start"), "{html}");
        assert!(!html.contains("data-mj-implement="), "{html}");
    }

    #[test]
    fn without_start_or_deliver_the_live_panel_names_no_route_for_them() {
        let html = rendered_without(&[RUN, DELIVER]);
        assert!(html.contains(r#"data-mj-implement="issue""#), "{html}");
        assert!(!html.contains("data-mj-implement-deliver"), "{html}");
        assert!(!html.contains("data-mj-implement-run"), "{html}");
    }

    #[test]
    fn the_runs_held_for_the_panels_issues_are_rendered_for_it_to_follow() {
        use crate::execution::{Actor, ActorKind, ExecutionId, RepositoryRef};
        let repo = crate::synthetic::SyntheticRepository::planned();
        let third = repo.root().join(".ai/repo/project/issues/I0003.yaml");
        let mut text = std::fs::read_to_string(&third).unwrap();
        text.push_str("serves:\n  - the-goal#it-holds\n");
        std::fs::write(&third, text).unwrap();
        let ctx = repo.context().unwrap();
        let store = ctx.executions.store();
        let run = |capability: &str, issue: &str| {
            let id = ExecutionId::fresh();
            store.create(
                id.clone(),
                capability,
                "A run",
                json!({ "issue": issue }),
                true,
                Actor::of(ActorKind::Internal),
                RepositoryRef {
                    name: "r".into(),
                    id: "r".into(),
                    branch: None,
                },
            );
            id.to_string()
        };
        let first = run(WORK, "I0001");
        let served = run(WORK, "I0003");
        let looping = run(WORK, "I0010");
        run("executions.demonstrate", "I0001");
        let ids = |kind: &str, id: &str| -> Vec<String> {
            known_runs(&ctx, kind, id)
                .iter()
                .map(|r| r["execution"]["id"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            ids("issue", "I0001"),
            std::slice::from_ref(&first),
            "its own run, and no other capability's"
        );
        assert_eq!(
            ids("milestone", "m-first"),
            [first.clone(), served.clone()],
            "oldest first"
        );
        assert_eq!(ids("milestone", "m-loop"), [looping]);
        assert_eq!(ids("intent", "the-goal"), std::slice::from_ref(&served));
        assert!(ids("intent", "another").is_empty());
        let known = &known_runs(&ctx, "issue", "I0001")[0];
        assert_eq!(known["issue"], "I0001");
        assert_eq!(known["execution"]["capability"], WORK);
        assert_eq!(known["execution"]["state"], "queued");
        assert!(
            known["execution"]["last_sequence"]
                .as_u64()
                .is_some_and(|n| n > 0),
            "{known}"
        );
        assert!(
            known["execution"]["idempotency_key"].is_null(),
            "started with no key"
        );
        assert_eq!(
            known["execution"]["links"]["websocket"],
            format!("/events?execution={first}")
        );
        let html = action(&ctx, "issue", "I0001").render();
        assert!(html.contains("data-mj-implement-known="), "{html}");
        assert!(html.contains(&first), "{html}");
        let none = action(&ctx, "issue", "I0002").render();
        assert!(!none.contains("data-mj-implement-known"), "{none}");
    }

    /// A run this node follows on another node is listed for its issue as a relay: its
    /// links name the node that runs it and carry no cancel, and a followed run of an issue
    /// the panel does not start is left out (I4884).
    #[test]
    fn a_relayed_run_of_a_known_issue_is_listed_read_only() {
        use crate::execution::{
            Actor, ActorKind, ExecutionId, ExecutionStore, Limits, RepositoryRef,
        };
        use crate::mesh::relay::{RelayAnswer, RelayOrigin};
        let repo = crate::synthetic::SyntheticRepository::planned();
        let ctx = repo.context().unwrap();
        // the node that runs them holds them in a store of its own
        let elsewhere = ExecutionStore::new(Limits::default());
        let origin = RelayOrigin {
            runtime: "node-b-runtime".into(),
            node: "node-b".into(),
            name: "b".into(),
        };
        let follow = |issue: &str| {
            let id = ExecutionId::fresh();
            elsewhere.create(
                id.clone(),
                WORK,
                "A run",
                json!({ "issue": issue }),
                true,
                Actor::of(ActorKind::Internal),
                RepositoryRef {
                    name: "r".into(),
                    id: "r".into(),
                    branch: None,
                },
            );
            ctx.mesh.relays().mirror().apply(
                &origin,
                RelayAnswer {
                    execution: id.to_string(),
                    origin: origin.clone(),
                    nonce: String::new(),
                    ts: 0,
                    snapshot: elsewhere.get(&id),
                    events: Vec::new(),
                    last_sequence: 0,
                    more: false,
                    truncated: false,
                    dropped: None,
                    relays: 1,
                },
            );
            id.to_string()
        };
        let relayed = follow("I0001");
        follow("I0010");
        let runs = known_runs(&ctx, "issue", "I0001");
        assert_eq!(
            runs.len(),
            1,
            "the other issue's run is not this panel's: {runs:?}"
        );
        let run = &runs[0];
        assert_eq!(run["issue"], "I0001");
        assert_eq!(run["role"], "relay");
        assert_eq!(run["execution"]["id"], relayed.as_str());
        assert_eq!(run["execution"]["capability"], WORK);
        assert_eq!(run["execution"]["state"], "queued");
        assert_eq!(run["execution"]["links"]["cancel"], "", "no cancel here");
        assert_eq!(run["execution"]["links"]["origin"]["node"], "node-b");
        assert!(known_runs(&ctx, "issue", "I0002").is_empty());
        let html = action(&ctx, "issue", "I0001").render();
        assert!(html.contains("data-mj-implement-known="), "{html}");
        assert!(html.contains(&relayed), "{html}");
    }
}
