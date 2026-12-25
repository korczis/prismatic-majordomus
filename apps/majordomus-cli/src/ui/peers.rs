//! Peers: who works on this repository, on every board and every linked machine, what each
//! claims, which claims meet and what waits for whom (ADR 0176). One source, the blackboard
//! (`blackboard.snapshot`), read as every screen reads a source: its latest reading, which
//! follows the blackboard's change generation as well as the repository
//! (`crate::change::generation_of`), so a screen read after a change frame is either that
//! change or says it is catching up with it. Nothing here joins, counts or ranks a worker:
//! the capability did.
//!
//! The screen follows `/events?follow=blackboard&frames=snapshot` while JavaScript runs:
//! `share/ui/live.js` reads the screen again when the server says the blackboard changed,
//! and the line under the hero says whether it is live, reconnecting or reading on a timer.
//!
//! A record that waits carries the action of the capability that owns it (I2999): an open
//! review is answered through `mesh.review.answer`, an untaken handover is taken through
//! `mesh.handover.consume`, and a claim of this runtime's current run is released through
//! `mesh.release`. Each is a form naming the capability, its POST route and the record, and
//! `share/ui/ui.js` posts it to that route as any HTTP client would. Whether a reader is
//! offered one is the capability's declaration: a route, and an execution policy that admits
//! the reader, so a reader on another host is told why instead (ADR 0126). The page changes
//! nothing it shows on an answer: the row leaves when the blackboard's next reading no longer
//! holds the record.

use serde_json::{json, Value};

use crate::capability::{CapabilityError, Context, ExecutionPolicy};
use crate::cockpit::html::{el, El};
use crate::cockpit::view::alert;

use super::prose::{self, Known};
use super::shell::View;
use super::source::{ask, ask_input, Answer, Source};
use super::view::{hero, kpi, kpi_count, list, panel, state, table, text, unanswered, wide};

/// The route of the screen.
pub const ROUTE: &str = "/ui/peers";

/// The module that follows the live channel for a screen, beside `ui.js`.
pub const LIB: &str = "live.js";

/// The channel the screen follows: the snapshot frames alone, which say that it changed.
pub const CHANNEL: &str = "/events?follow=blackboard&frames=snapshot";

const BLACKBOARD: Source = Source::with("blackboard.snapshot", r#"{"signals":0}"#);

/// Whether this runtime cooperates and which stream it writes: a claim of that stream is the
/// one kind this runtime can release. It follows the blackboard's generation too.
const COOPERATION: Source = Source::of("mesh.cooperation");

/// The verdicts a review is answered with, in the order the form offers them. The journal is
/// their authority: `mesh::journal::EventBody::validate` refuses any other word, and
/// `mesh.review.answer` answers that refusal, which the page shows. A test holds this list to
/// the journal's.
const VERDICTS: [&str; 3] = ["commented", "approved", "changes_requested"];

/// One action a record of the blackboard offers, through the capability that owns the record.
struct Act {
    /// The capability's id.
    capability: &'static str,
    /// The field of the capability's input that names the record.
    field: &'static str,
    /// The button's word.
    word: &'static str,
    /// Whether the capability records the session that acts. Over HTTP there is no calling
    /// session, so the reader names one.
    session: bool,
    /// The route and what a client asks first, when this reader is offered it; why not, when
    /// the reader is not.
    offer: Result<Offer, String>,
}

/// An action a reader is offered, as the capability's declaration describes it.
pub(super) struct Offer {
    /// The capability's POST route.
    pub(super) path: String,
    /// Its title.
    title: String,
    /// What it changes, in words, when its execution policy says a client asks first.
    effect: Option<String>,
}

/// The actions the screen's records offer, and the stream whose claims `mesh.release` lets go.
struct Acts {
    review: Act,
    handover: Act,
    release: Act,
    /// This runtime's current stream, as `mesh.cooperation` names it, when it cooperates:
    /// `mesh.release` releases a claim written there and refuses every other as `not_own`.
    own: Option<String>,
}

impl Acts {
    /// What `ctx`'s capabilities offer a reader, on this machine or on another host, beside
    /// what `mesh`, the reading of [`COOPERATION`], says this runtime's stream is.
    fn of(ctx: &Context, mesh: &Answer, remote: bool) -> Self {
        let act = |capability, field, word, session| Act {
            capability,
            field,
            word,
            session,
            offer: offer(ctx, capability, remote),
        };
        let own = mesh
            .ok()
            .and_then(|status| status.get("stream"))
            .and_then(Value::as_str)
            .map(String::from);
        Acts {
            review: act("mesh.review.answer", "request", "Answer", true),
            handover: act("mesh.handover.consume", "handover", "Take", true),
            release: act("mesh.release", "claim", "Release", false),
            own,
        }
    }

    /// Whether the release form belongs beside a claim: one written by this runtime's current
    /// run, the only kind `mesh.release` lets go of.
    fn owns(&self, record: &str) -> bool {
        self.own
            .as_deref()
            .is_some_and(|own| record.strip_prefix(own).is_some_and(|r| r.starts_with('/')))
    }
}

/// Whether `capability` is offered to this reader, as `capabilities.describe` declares it.
pub(super) fn offer(ctx: &Context, capability: &str, remote: bool) -> Result<Offer, String> {
    ask_input(ctx, "capabilities.describe", json!({ "id": capability }))
        .value
        .map_err(|e| format!("{capability} cannot be offered here: {e}"))
        .and_then(|described| judge(capability, &described, remote))
}

/// What a capability's declaration offers a reader: a POST route on this server, and an
/// execution policy that admits the reader. A reader on another host is refused what changes
/// something (ADR 0126) and is told so in the words the route would answer, rather than handed
/// a form the route refuses.
fn judge(capability: &str, described: &Value, remote: bool) -> Result<Offer, String> {
    let at = |p: &str| described.pointer(p).and_then(Value::as_str);
    let path = at("/exposure/http/path")
        .filter(|_| at("/exposure/http/method") == Some("POST"))
        .ok_or_else(|| {
            format!("{capability} is not served by POST here, so this page cannot call it; its command line still can")
        })?;
    let policy = serde_json::from_value::<ExecutionPolicy>(
        described.get("execution").cloned().unwrap_or_default(),
    )
    .map_err(|e| format!("{capability} declares no execution policy this page can read: {e}"))?;
    if remote && !policy.admits_remote() {
        return Err(CapabilityError::remote(capability).to_string());
    }
    Ok(Offer {
        path: path.to_string(),
        title: at("/title").unwrap_or(capability).to_string(),
        effect: at("/execution/effect")
            .filter(|_| policy.needs_confirmation())
            .map(|e| e.replace('_', " ")),
    })
}

/// The form that acts on `record` through `act`, when this reader is offered it. `fields` are
/// the controls the capability takes beside the record. Its button is disabled until `ui.js`
/// wires the form, so a page without the script offers nothing it cannot do.
fn form(act: &Act, record: &str, fields: Vec<El>) -> Option<El> {
    let offer = act.offer.as_ref().ok().filter(|_| !record.is_empty())?;
    let confirm = offer.effect.as_ref().map(|effect| {
        format!(
            "{} ({}) on {record} changes {effect}. Continue?",
            offer.title, act.capability
        )
    });
    Some(
        el("form")
            .class("mj-ui-badges")
            .attr("data-mj-act", act.capability)
            .attr("data-mj-path", offer.path.clone())
            .attr("data-mj-field", act.field)
            .attr("data-mj-record", record)
            .attr_if("data-mj-confirm", confirm)
            .when(act.session, |f| f.attr("data-mj-session", ""))
            .attr("aria-label", format!("{}: {record}", offer.title))
            .attr("novalidate", "")
            .children(fields)
            .child(
                el("button")
                    .attr("type", "submit")
                    .class("mj-button mj-button--primary")
                    .attr(
                        "title",
                        format!(
                            "{} through {}, POST {}",
                            offer.title, act.capability, offer.path
                        ),
                    )
                    .flag("disabled")
                    .text(act.word),
            )
            .child(
                el("p")
                    .attr("data-mj-act-said", "")
                    .attr("aria-live", "polite")
                    .flag("hidden"),
            ),
    )
}

/// The controls `mesh.review.answer` takes beside the request: a verdict and a note.
fn review_fields(record: &str) -> Vec<El> {
    vec![
        el("select")
            .class("mj-select")
            .attr("name", "verdict")
            .attr("data-mj-keep", "")
            .attr("aria-label", format!("Verdict on {record}"))
            .children(
                VERDICTS
                    .iter()
                    .map(|v| el("option").attr("value", *v).text(v.replace('_', " "))),
            ),
        el("input")
            .class("mj-input")
            .attr("type", "text")
            .attr("name", "note")
            .attr("data-mj-keep", "")
            .attr("placeholder", "A note (optional)")
            .attr("aria-label", format!("Note on {record}")),
    ]
}

/// The session a reader acts as, named once for every form that records one.
fn act_as() -> El {
    el("label")
        .class("mj-field")
        .child(el("span").class("mj-field-label").text("Act as session"))
        .child(
            el("input")
                .class("mj-input")
                .attr("type", "text")
                .attr("name", "session")
                .attr("data-mj-act-as", "")
                .attr("data-mj-keep", "")
                .attr("autocomplete", "off")
                .attr("placeholder", "operator"),
        )
        .child(el("span").class("mj-field-help").text(
            "The session the journal records as answering a review or taking a handover: a page has no session of its own, so name one. Releasing a claim needs none.",
        ))
}

/// The action of each act this reader is not offered, with the reason.
fn refused(acts: &[&Act]) -> Vec<El> {
    acts.iter()
        .filter_map(|a| {
            a.offer.as_ref().err().map(|why| {
                alert(
                    "warn",
                    format!("{} is not offered here: {why}", a.capability),
                )
                .attr("data-mj-act-refused", a.capability)
            })
        })
        .collect()
}

/// The Peers screen; `lib` is the URL of [`LIB`] the page loads to follow the channel, and
/// `remote` whether the reader is on another host.
pub fn screen(ctx: &Context, lib: &str, remote: bool) -> View {
    let board = ask(ctx, BLACKBOARD);
    let known = prose::known_of(ctx);
    let mesh = ask(ctx, COOPERATION);
    let acts = Acts::of(ctx, &mesh, remote);

    let top = hero(
        "users",
        "cyan",
        "Peers",
        "Who works on this repository, what each claims, and what waits for whom.",
        "Every board of every checkout and every session on the linked machines, joined only where an explicit identifier joins them. A relation that is only likely is said to be a candidate.",
        vec![
            kpi_count("Workers", &board.read("/workers")),
            kpi("Attached now", &board.read("/present")),
            kpi("Claims that meet", &board.read("/conflicts_total")),
            kpi_count("Reviews open", &board.read("/reviews")),
            kpi_count("Handovers waiting", &board.read("/handovers")),
            kpi("Every source read", &board.read("/complete")),
        ],
    );

    let following = el("p")
        .class("mj-muted")
        .attr("data-follow-state", "")
        .text("Read when this page was served. While JavaScript runs it follows the live channel and is read again when the blackboard changes.");
    // what an action came to once the blackboard shows it: written by ui.js, never by a timer
    let acted = el("p")
        .attr("data-mj-acted", "")
        .attr("aria-live", "polite")
        .flag("hidden");

    let grid = el("div")
        .class("mj-panels")
        .child(wide(panel(
            "Workers",
            "Each worker with where it works, the client it is, whether it is here, what it announced and what it claims. A claim of this runtime's current run can be released here.",
            workers(&board, &acts, &known),
            &[&board, &mesh],
        )))
        .child(panel(
            "Claims that meet",
            "Two workers whose scopes overlap. Confirmed when both claims are exclusive or one is already conflicted; potential otherwise.",
            conflicts(&board, &known),
            &[&board],
        ))
        .child(panel(
            "What waits",
            "Open review requests and handovers nobody has taken yet, each with the action its capability takes.",
            waiting(&board, &acts, &known),
            &[&board],
        ))
        .child(panel(
            "Relations",
            "Two workers related by a record: verified when an identifier joins them, a candidate when only a weaker match does.",
            relations(&board),
            &[&board],
        ))
        .child(panel(
            "Sources",
            "Every board and source the blackboard read, and why one could not be.",
            sources(&board),
            &[&board],
        ));

    View::new(
        "Peers",
        el("div")
            .class("mj-blocks")
            .attr("data-follow", CHANNEL)
            .attr("data-follow-lib", lib)
            // a reading that holds the blackboard: only such a reading tells ui.js that a record
            // it acted on is gone, never one whose source could not answer
            .when(board.value.is_ok(), |e| e.attr("data-mj-acts", ""))
            .child(top)
            .child(following)
            .child(acted)
            .child(grid),
    )
}

/// A worker's name as people use it: the board position or the session, then its key.
fn who(w: &Value) -> El {
    let name = [text(w, "board_peer"), text(w, "session")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    el("td")
        .child(el("span").class("mj-ui-cell-title").text(name))
        .child(
            el("span")
                .class("mj-ui-mono mj-muted mj-identity")
                .text(text(w, "key")),
        )
}

fn joined(parts: &[String]) -> String {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn claims(w: &Value, acts: &Acts, known: &Known) -> El {
    let mut cell = el("td");
    for claim in w
        .get("claims")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let scope = claim
            .get("scope")
            .and_then(Value::as_array)
            .map(|s| {
                s.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let mut line = el("div").class("mj-ui-mono mj-identity");
        line = line.nodes(prose::inline(&scope, known));
        if text(claim, "mode") == "exclusive" {
            line = line.child(el("span").class("mj-tag").text(" exclusive"));
        }
        if claim.get("conflicted").and_then(Value::as_bool) == Some(true) {
            line = line.child(el("span").class("mj-tag").text(" conflicted"));
        }
        cell = cell.child(line);
        let record = text(claim, "record");
        if acts.owns(&record) {
            cell = cell.children(form(&acts.release, &record, Vec::new()));
        }
    }
    cell
}

fn workers(answer: &Answer, acts: &Acts, known: &Known) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let rows = list(answer, "/workers")
            .iter()
            .map(|w| {
                el("tr")
                    .attr("id", format!("worker-{}", text(w, "key")))
                    .child(who(w))
                    .child(el("td").class("mj-ui-mono mj-identity").text(joined(&[
                        text(w, "checkout"),
                        text(w, "branch"),
                        text(w, "machine"),
                    ])))
                    .child(el("td").text(joined(&[text(w, "client"), text(w, "origin")])))
                    .child(el("td").child(state(w, "presence")))
                    .child(prose::cell(&text(w, "intent"), known))
                    .child(claims(w, acts, known))
            })
            .collect::<Vec<_>>();
        el("div")
            .class("mj-blocks")
            .children(refused(&[&acts.release]))
            .child(table(
                &["Worker", "Where", "Client", "Here", "Intent", "Claims"],
                rows,
                "Nobody is attached to a board or holds a session on the mesh.",
            ))
    })
}

fn side(r: Option<&Value>) -> String {
    r.map(|r| joined(&[text(r, "worker"), text(r, "claim")]))
        .unwrap_or_default()
}

fn conflicts(answer: &Answer, known: &Known) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let rows = list(answer, "/conflicts")
            .iter()
            .map(|c| {
                let paths = c
                    .get("paths")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|p| joined(&[text(p, "yours"), text(p, "theirs")]))
                    .collect::<Vec<_>>()
                    .join("; ");
                el("tr")
                    .child(el("td").child(state(c, "certainty")))
                    .child(
                        prose::cell(&side(c.get("first")), known).class("mj-ui-mono mj-identity"),
                    )
                    .child(
                        prose::cell(&side(c.get("second")), known).class("mj-ui-mono mj-identity"),
                    )
                    .child(prose::cell(&paths, known).class("mj-ui-mono mj-identity"))
            })
            .collect::<Vec<_>>();
        table(
            &["Certainty", "One", "The other", "Where they meet"],
            rows,
            "No two workers claim the same paths.",
        )
    })
}

fn waiting(answer: &Answer, acts: &Acts, known: &Known) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let acting = acts.review.offer.is_ok() || acts.handover.offer.is_ok();
        let mut rows = list(answer, "/reviews")
            .iter()
            .map(|r| {
                let reviewer = text(r, "reviewer");
                let key = text(r, "key");
                el("tr")
                    .child(el("td").text("review"))
                    .child(
                        el("td")
                            .class("mj-ui-mono mj-identity")
                            .text(text(r, "from")),
                    )
                    .child(el("td").text(if reviewer.is_empty() {
                        "anyone".to_string()
                    } else {
                        reviewer
                    }))
                    .child(prose::cell(
                        &joined(&[text(r, "issue"), text(r, "subject")]),
                        known,
                    ))
                    .when(acting, |row| {
                        row.child(el("td").children(form(&acts.review, &key, review_fields(&key))))
                    })
            })
            .collect::<Vec<_>>();
        rows.extend(list(answer, "/handovers").iter().map(|h| {
            let id = text(h, "id");
            el("tr")
                .child(el("td").text("handover"))
                .child(
                    el("td")
                        .class("mj-ui-mono mj-identity")
                        .text(text(h, "runtime")),
                )
                .child(el("td").text("whoever takes it"))
                .child(prose::cell(
                    &joined(&[text(h, "issue"), text(h, "name"), text(h, "branch")]),
                    known,
                ))
                .when(acting, |row| {
                    row.child(el("td").children(form(&acts.handover, &id, Vec::new())))
                })
        }));
        let mut headers = vec!["What", "From", "For", "About"];
        if acting {
            headers.push("Act");
        }
        let named = acting && !rows.is_empty();
        el("div")
            .class("mj-blocks")
            .children(refused(&[&acts.review, &acts.handover]))
            .when(named, |e| e.child(act_as()))
            .child(table(&headers, rows, "No review and no handover waits."))
    })
}

fn relations(answer: &Answer) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let rows = list(answer, "/relations")
            .iter()
            .map(|r| {
                el("tr")
                    .child(el("td").text(text(r, "kind").replace('_', " ")))
                    .child(el("td").child(state(r, "evidence")))
                    .child(
                        el("td")
                            .class("mj-ui-mono mj-identity")
                            .text(text(r, "from")),
                    )
                    .child(el("td").class("mj-ui-mono mj-identity").text(text(r, "to")))
            })
            .collect::<Vec<_>>();
        table(
            &["Relation", "Evidence", "From", "To"],
            rows,
            "No record relates two workers.",
        )
    })
}

fn sources(answer: &Answer) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let rows = list(answer, "/sources")
            .iter()
            .map(|s| {
                el("tr")
                    .child(el("td").class("mj-ui-mono").text(text(s, "source")))
                    .child(el("td").child(state(s, "state")))
                    .child(
                        el("td")
                            .class("mj-muted mj-identity")
                            .nodes(prose::label(&text(s, "reason"))),
                    )
            })
            .collect::<Vec<_>>();
        table(
            &["Source", "State", "Why"],
            rows,
            "The blackboard read no source.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A worker announced on this checkout's board is a row with its intent and its claim,
    /// and the screen names the channel it follows and the module that follows it.
    #[test]
    fn an_announced_worker_is_a_row_and_the_screen_names_its_channel() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let id = ctx.peers.attach(crate::peers::Transport::Http);
        ctx.peers.identify(
            &id,
            crate::peers::ClientInfo {
                name: "case-peer".into(),
                version: "1".into(),
                title: None,
            },
        );
        ctx.peers
            .announce(&id, "the peers screen", vec!["docs".into()]);
        let html = screen(&ctx, "/ui/assets/live.js?v=1", false).main.render();
        assert!(html.contains("the peers screen"), "{html}");
        assert!(html.contains(">docs<"), "{html}");
        assert!(
            html.contains("data-follow=\"/events?follow=blackboard&amp;frames=snapshot\""),
            "{html}"
        );
        assert!(
            html.contains("data-follow-lib=\"/ui/assets/live.js?v=1\""),
            "{html}"
        );
        assert!(html.contains("data-follow-state"), "{html}");
        // the reading that says which claims are this runtime's is cited, so the page is read
        // again while it catches up
        assert!(
            html.contains("<span class=\"mj-ui-source-name\">mesh.cooperation</span>"),
            "{html}"
        );
        // a reading that holds the blackboard says so, and carries the line an action's end is
        // said on, empty and hidden until ui.js writes it
        assert!(html.contains("data-mj-acts"), "{html}");
        assert!(
            html.contains("<p data-mj-acted aria-live=\"polite\" hidden></p>"),
            "{html}"
        );
    }

    /// Every part of an answer is drawn: an exclusive claim that the mesh marked conflicted,
    /// a pair of claims that meet with the paths where, a review for a named reviewer and one
    /// for anyone, a handover for whoever takes it, and a relation with its evidence.
    #[test]
    fn what_meets_what_waits_and_what_relates_are_drawn() {
        let board = serde_json::json!({
            "workers": [{
                "key": "mesh:s/one",
                "claims": [{ "scope": ["src"], "mode": "exclusive", "conflicted": true }],
            }],
            "conflicts": [{
                "certainty": "confirmed",
                "first": { "worker": "mesh:s/one", "claim": "c-1" },
                "second": { "worker": "board:x/p1", "claim": "announcement" },
                "paths": [{ "yours": "src", "theirs": "src/main.rs" }],
            }],
            "reviews": [
                { "from": "mesh:s/one", "reviewer": "1b", "issue": "I1", "subject": "read #1" },
                { "from": "mesh:s/one", "subject": "anyone, please" },
            ],
            "handovers": [{ "runtime": "r-1", "issue": "I2", "name": "the rest", "branch": "b" }],
            "relations": [{
                "kind": "same_worker",
                "evidence": "verified",
                "from": "board:x/p1",
                "to": "mesh:s/one",
            }],
        });
        let answer = answered(board);
        let acts = refusing("not in this test");
        let html = [
            workers(&answer, &acts, &Known::default()),
            conflicts(&answer, &Known::default()),
            waiting(&answer, &acts, &Known::default()),
            relations(&answer),
        ]
        .map(|e| e.render())
        .concat();
        for said in [
            " exclusive",
            " conflicted",
            "mesh:s/one · c-1",
            "board:x/p1 · announcement",
            "src · src/main.rs",
            ">1b<",
            ">anyone<",
            "I1 · read #1",
            "whoever takes it",
            "I2 · the rest · b",
            "same worker",
        ] {
            assert!(html.contains(said), "{said:?} is not in {html}");
        }
    }

    /// The blackboard as a source answered it.
    fn answered(board: Value) -> Answer {
        Answer {
            source: BLACKBOARD,
            route: None,
            exposure: crate::ui::source::Exposure::default(),
            value: Ok(std::sync::Arc::new(board)),
            took: std::time::Duration::from_millis(1),
            standing: crate::ui::source::Standing::NOW,
        }
    }

    /// Acts none of which is offered, each for `why`.
    fn refusing(why: &str) -> Acts {
        let act = |capability, field, word, session| Act {
            capability,
            field,
            word,
            session,
            offer: Err(why.to_string()),
        };
        Acts {
            review: act("mesh.review.answer", "request", "Answer", true),
            handover: act("mesh.handover.consume", "handover", "Take", true),
            release: act("mesh.release", "claim", "Release", false),
            own: None,
        }
    }

    /// A board with a review, a handover and two claims: one written by the stream `s`, one by
    /// another stream.
    fn waiting_board() -> Value {
        serde_json::json!({
            "workers": [{
                "key": "mesh:s/one",
                "claims": [
                    { "scope": ["src"], "mode": "exclusive", "record": "s/c-1" },
                    { "scope": ["docs"], "mode": "exclusive", "record": "other/c-2" },
                    { "scope": ["site"], "mode": "advisory" },
                ],
            }],
            "reviews": [{ "key": "t/r-1", "from": "mesh:t/asker", "subject": "read #1" }],
            "handovers": [{ "id": "h0123", "runtime": "r-1", "name": "the rest" }],
        })
    }

    /// On this machine each record that waits carries the form of the capability that owns it,
    /// with the route, the record and the question the capability's policy asks first, all
    /// read from its declaration; the button is disabled until the script wires it, and a
    /// claim is offered for release only when this runtime's current run wrote it.
    #[test]
    fn a_reader_on_this_machine_is_offered_each_action_through_its_capability() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let mut acts = Acts::of(&ctx, &ask(&ctx, COOPERATION), false);
        for (act, path) in [
            (&acts.review, "/api/v1/mesh/reviews/answer"),
            (&acts.handover, "/api/v1/mesh/handovers/consume"),
            (&acts.release, "/api/v1/mesh/claims/release"),
        ] {
            let offer = act.offer.as_ref().expect("offered on this machine");
            assert_eq!(offer.path, path, "{}", act.capability);
            assert_eq!(
                offer.effect.as_deref(),
                Some("process state"),
                "{}",
                act.capability
            );
        }
        // the synthetic repository cooperates with nobody: no stream, so no claim is its own
        assert!(acts.own.is_none());
        assert!(!acts.owns("s/c-1"));

        // the stream is the one the reading of `mesh.cooperation` names
        let mesh = answered(serde_json::json!({ "stream": "s" }));
        acts = Acts::of(&ctx, &mesh, false);
        assert_eq!(acts.own.as_deref(), Some("s"));
        assert!(acts.owns("s/c-1") && !acts.owns("other/c-2") && !acts.owns("ss/c-3"));
        let board = answered(waiting_board());
        let html = [
            waiting(&board, &acts, &Known::default()),
            workers(&board, &acts, &Known::default()),
        ]
        .map(|e| e.render())
        .concat();
        for said in [
            "data-mj-act=\"mesh.review.answer\"",
            "data-mj-path=\"/api/v1/mesh/reviews/answer\"",
            "data-mj-field=\"request\" data-mj-record=\"t/r-1\"",
            "data-mj-act=\"mesh.handover.consume\"",
            "data-mj-field=\"handover\" data-mj-record=\"h0123\"",
            "data-mj-act=\"mesh.release\"",
            "data-mj-field=\"claim\" data-mj-record=\"s/c-1\"",
            "(mesh.review.answer) on t/r-1 changes process state. Continue?",
            "<option value=\"changes_requested\">changes requested</option>",
            "name=\"note\"",
            "data-mj-act-as",
            ">Act<",
            "disabled>Answer</button>",
            "disabled>Take</button>",
            "disabled>Release</button>",
        ] {
            assert!(html.contains(said), "{said:?} is not in {html}");
        }
        // a claim of another stream, and an announcement, are not this runtime's to release
        assert!(!html.contains("data-mj-record=\"other/c-2\""), "{html}");
        assert_eq!(
            html.matches("data-mj-act=\"mesh.release\"").count(),
            1,
            "{html}"
        );
        // release records no session; answering and taking do
        assert_eq!(html.matches("data-mj-session").count(), 2, "{html}");
        assert!(!html.contains("data-mj-act-refused"), "{html}");

        // nothing waits: no session to name and nothing to answer
        let empty = waiting(&answered(serde_json::json!({})), &acts, &Known::default()).render();
        assert!(
            !empty.contains("data-mj-act-as") && !empty.contains("<form"),
            "{empty}"
        );
    }

    /// A reader on another host is offered no action: each capability's refusal is said in the
    /// words its route would answer, and no form, column or session field is drawn.
    #[test]
    fn a_reader_on_another_host_is_told_why_and_offered_nothing() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let mut acts = Acts::of(&ctx, &ask(&ctx, COOPERATION), true);
        acts.own = Some("s".into());
        for act in [&acts.review, &acts.handover, &acts.release] {
            let why = act.offer.as_ref().err().expect("refused to another host");
            assert_eq!(why, &CapabilityError::remote(act.capability).to_string());
        }
        let board = answered(waiting_board());
        let html = [
            waiting(&board, &acts, &Known::default()),
            workers(&board, &acts, &Known::default()),
        ]
        .map(|e| e.render())
        .concat();
        assert!(!html.contains("<form"), "{html}");
        assert!(
            !html.contains("data-mj-act-as") && !html.contains(">Act<"),
            "{html}"
        );
        for capability in [
            "mesh.review.answer",
            "mesh.handover.consume",
            "mesh.release",
        ] {
            assert!(
                html.contains(&format!("data-mj-act-refused=\"{capability}\"")),
                "{capability}: {html}"
            );
        }
        assert!(
            html.contains("this request came from another host"),
            "{html}"
        );
    }

    /// The UI hands the screen the reader's address: the same server offers the actions to a
    /// reader on this machine and refuses them, with the reason, to one on another host.
    #[test]
    fn the_screen_is_told_where_its_reader_is() {
        use crate::http::router::Request;
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ui = crate::ui::Ui::new(repo.context().unwrap(), "0.0.0-test", None);
        let page = |from: &str| {
            let req = Request::parse_target("GET", ROUTE, Vec::new())
                .with_remote(Some(from.parse().expect("an address")));
            let r = ui.handle(&req);
            assert_eq!(r.status, 200);
            r.body.text().into_owned()
        };
        let here = page("127.0.0.1");
        assert!(!here.contains("data-mj-act-refused"), "{here}");
        let away = page("192.168.1.5");
        assert_eq!(away.matches("data-mj-act-refused").count(), 3, "{away}");
    }

    /// What a declaration offers: only a POST route, only with a policy the page can read, and
    /// to another host only what its policy admits there; the question asked first follows the
    /// policy, and a capability the server does not know is not offered.
    #[test]
    fn a_declaration_decides_what_is_offered() {
        let declared = |method: &str, execution: Value| {
            serde_json::json!({
                "exposure": { "http": { "method": method, "path": "/api/v1/x" } },
                "execution": execution,
            })
        };
        let command = serde_json::json!({
            "effect": "process_state", "cancellable": false, "concurrency": "serial"
        });
        let read = serde_json::json!({
            "effect": "read", "cancellable": false, "concurrency": "unrestricted"
        });
        let refused = |r: Result<Offer, String>| r.err().expect("refused");
        assert!(refused(judge("x", &declared("GET", command.clone()), false)).contains("POST"));
        assert!(refused(judge("x", &serde_json::json!({}), false)).contains("POST"));
        assert!(refused(judge("x", &declared("POST", Value::Null), false))
            .contains("no execution policy"));
        assert!(
            refused(judge("x", &declared("POST", command.clone()), true)).starts_with("forbidden")
        );
        // a read is admitted from anywhere and asks nothing first; with no title, its id stands
        let open = judge("x", &declared("POST", read), true).expect("a read is admitted");
        assert_eq!((open.title.as_str(), open.effect), ("x", None));
        let asked = judge("x", &declared("POST", command), false).expect("offered here");
        assert_eq!(asked.effect.as_deref(), Some("process state"));

        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        assert!(refused(offer(&ctx, "no.such.capability", false)).contains("cannot be offered"));
        // an act with no record names nothing to act on, and draws no form
        let mut acts = refusing("unused");
        acts.release.offer = Ok(asked);
        assert!(form(&acts.release, "", Vec::new()).is_none());
        assert!(form(&acts.release, "s/c-1", Vec::new()).is_some());
    }

    /// The verdicts the form offers are exactly the words the journal admits, so no choice on
    /// the page is one the capability refuses.
    #[test]
    fn the_verdicts_offered_are_the_journals() {
        let answer = |verdict: &str| crate::mesh::journal::EventBody::ReviewAnswered {
            request: "s/r-1".into(),
            session: "operator".into(),
            verdict: verdict.into(),
            note: None,
        };
        for verdict in VERDICTS {
            assert!(answer(verdict).validate().is_ok(), "{verdict}");
        }
        assert!(answer("lgtm").validate().is_err());
    }
}
