//! One intent in full, for the Roadmap's inspector (`/ui/roadmap?intent=intent-bound-work`):
//! what it says, the invariants it holds the work to, the milestones and issues that serve
//! it, and each criterion of its satisfaction with the evidence that would prove it and
//! whether it is met.
//!
//! Read from `intents.list` and `plan.issues`, both answering in milliseconds. Every milestone
//! leads to its inspector and every issue to its own: from what the work is for to the work.

use serde_json::Value;

use crate::cockpit::html::{el, El};
use crate::cockpit::view::word_badge;

use super::source::Answer;
use super::view::{command, items, nothing, panel, state, table, text, unanswered};

/// An intent id, as the repository writes them (`intent-bound-work`): letters, digits, `-`
/// and `_`, and nothing a link could carry anything else in.
pub fn is_intent_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The intent a `serves` entry names: an entry is the intent (`intent-planning`) or one of
/// its criteria (`intent-planning#criteria-are-covered`).
pub fn intent_of(serves: &str) -> &str {
    serves.split('#').next().unwrap_or(serves)
}

/// The intent a query names, when it names one.
pub fn picked(query: &[(String, String)]) -> Option<String> {
    query
        .iter()
        .find(|(k, _)| k == "intent")
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| is_intent_id(v))
}

/// Where an intent's inspector is.
pub fn href(id: &str) -> String {
    format!("{}?intent={id}#intent", super::roadmap::ROUTE)
}

fn chip(href: String, label: String) -> El {
    el("a")
        .class("mj-ui-chip mj-ui-chip--link")
        .attr("href", href)
        .child(el("code").class("mj-ui-chip-value").text(label))
}

fn strings(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The verdict of an intent as its badge: `intents.list` answers the verdict as an object
/// whose `state` is the word, which a reader of a plain string would draw as `unknown`.
pub fn verdict(i: &Value) -> El {
    match i.get("verdict") {
        Some(v @ Value::Object(_)) => state(v, "state"),
        _ => state(i, "verdict"),
    }
}

/// What an intent whose criteria are all met still holds open (I2904): the issues of the
/// milestones it names that are neither done nor cancelled, counted by `plan.roadmap` per
/// milestone; a milestone answered without its counts makes the number unknown, and it is said to be.
/// `None` while a criterion is unmet, when none is declared, and when nothing is
/// open; every surface that shows an intent says this sentence, so none reads as finished
/// work an intent whose work is not.
pub fn still_open(
    met: usize,
    criteria: usize,
    milestones: &[String],
    roadmap: &[Value],
) -> Option<String> {
    if criteria == 0 || met < criteria {
        return None;
    }
    let count = |m: &Value, at: &str| m.pointer(at).and_then(Value::as_u64);
    let open: Option<u64> = roadmap
        .iter()
        .filter(|m| milestones.contains(&text(m, "id")))
        .map(|m| {
            Some(count(m, "/counts/required")?.saturating_sub(count(m, "/counts/by_status/DONE")?))
        })
        .sum();
    match open {
        Some(0) => None,
        Some(open) => Some(format!("criteria met; {open} issue(s) still open")),
        None => Some("criteria met; how many issues are still open is unknown".to_string()),
    }
}

/// [`still_open`] of one intent as `intents.list` answers it.
pub fn record_still_open(intent: &Value, roadmap: &Answer) -> Option<String> {
    let criteria = items_of(intent, "satisfaction");
    let met = criteria
        .iter()
        .filter(|c| c.get("met").and_then(Value::as_bool) == Some(true))
        .count();
    let milestones: Vec<String> = items_of(intent, "milestones")
        .iter()
        .map(|m| text(m, "id"))
        .collect();
    still_open(
        met,
        criteria.len(),
        &milestones,
        items(roadmap, "/milestones"),
    )
}

/// The list under `key` of one record, empty when it has none.
fn items_of<'a>(record: &'a Value, key: &str) -> &'a [Value] {
    record
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The inspector of intent `id`, closed to the Roadmap.
pub fn inspector(intents: &Answer, issues: &Answer, roadmap: &Answer, id: &str) -> El {
    inspector_closing_to(intents, issues, roadmap, id, super::roadmap::ROUTE)
}

/// The inspector of intent `id`, whose "Close" leads to `close`: the screen it is open on.
pub fn inspector_closing_to(
    intents: &Answer,
    issues: &Answer,
    roadmap: &Answer,
    id: &str,
    close: &str,
) -> El {
    let body = unanswered(intents)
        .or_else(|| unanswered(issues))
        .unwrap_or_else(|| {
            let Some(i) = items(intents, "/intents")
                .iter()
                .find(|i| text(i, "id") == id)
            else {
                return nothing(&format!("{id} is not an intent of this repository."));
            };
            let milestones = i
                .get("milestones")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            // the records the intent's prose may name: every issue of the plan and every
            // milestone the intent names that the plan resolves; an id links only to those (I3000)
            let known = super::prose::Known {
                issues: super::view::items(issues, "/issues")
                    .iter()
                    .map(|x| text(x, "id"))
                    .collect(),
                milestones: milestones
                    .iter()
                    .filter(|m| m.get("resolved").and_then(Value::as_bool) == Some(true))
                    .map(|m| text(m, "id"))
                    .collect(),
            };
            let serving: Vec<Value> = super::view::items(issues, "/issues")
                .iter()
                .filter(|x| strings(x, "serves").iter().any(|s| intent_of(s) == id))
                .cloned()
                .collect();
            let criteria = i
                .get("satisfaction")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let met = criteria
                .iter()
                .filter(|c| c.get("met").and_then(Value::as_bool) == Some(true))
                .count();
            let rows = criteria
                .iter()
                .map(|c| {
                    let reproduce = text(c, "reproduce");
                    el("tr")
                        .child(
                            el("td")
                                .child(el("span").class("mj-ui-mono mj-ui-dim").text(text(c, "id")))
                                .child(
                                    el("span")
                                        .class("mj-ui-cell-title")
                                        .nodes(super::prose::inline(&text(c, "criterion"), &known)),
                                ),
                        )
                        .child(el("td").class("mj-ui-mono").text(text(c, "evidence")))
                        .child(el("td").child(state(c, "state")))
                        .child(el("td").child(word_badge(
                            if c.get("met").and_then(Value::as_bool) == Some(true) {
                                "met"
                            } else {
                                "unmet"
                            },
                        )))
                        .child(el("td").child(if reproduce.is_empty() {
                            el("span").class("mj-ui-dim").text("none")
                        } else {
                            command(&reproduce)
                        }))
                })
                .collect::<Vec<_>>();
            el("section")
                .class("mj-ui-detail")
                .attr("id", "intent")
                .attr("aria-label", format!("Intent {id}"))
                .child(
                    el("div")
                        .class("mj-ui-detail-head")
                        .child(el("p").class("mj-ui-mono mj-ui-dim").text(id.to_string()))
                        .child(
                            el("h3")
                                .class("mj-ui-detail-title")
                                .nodes(super::prose::label(&text(i, "title"))),
                        )
                        .child(
                            el("p")
                                .class("mj-ui-badges")
                                .child(state(i, "stage"))
                                .child(verdict(i))
                                .child(
                                    el("span")
                                        .class("mj-ui-mono mj-ui-dim")
                                        .text(format!("{met} of {} criteria met", criteria.len())),
                                )
                                .children(
                                    record_still_open(i, roadmap).map(|open| {
                                        el("span").attr("data-still-open", "").text(open)
                                    }),
                                )
                                .child(
                                    el("a")
                                        .class("mj-ui-more")
                                        .attr("href", close)
                                        .text("Close"),
                                ),
                        ),
                )
                .child(super::prose::paragraph(&text(i, "statement"), &known))
                .child(
                    el("h4")
                        .class("mj-ui-panel-title")
                        .text("What does it hold the work to?"),
                )
                .child({
                    let inv = strings(i, "invariants");
                    if inv.is_empty() {
                        nothing("It declares no invariant.")
                    } else {
                        super::prose::bullets(&inv, &known)
                    }
                })
                .child(
                    el("h4")
                        .class("mj-ui-panel-title")
                        .text("Which milestones serve it?"),
                )
                .child(if milestones.is_empty() {
                    nothing("No milestone serves it yet.")
                } else {
                    el("p")
                        .class("mj-ui-badges")
                        .children(milestones.iter().map(|m| {
                            let mid = text(m, "id");
                            el("span")
                                .child(chip(super::milestone::href(&mid), mid))
                                .child(state(m, "status"))
                        }))
                })
                .child(
                    el("h4")
                        .class("mj-ui-panel-title")
                        .text("Which issues serve it?"),
                )
                .child(if serving.is_empty() {
                    nothing("No issue of the plan names it.")
                } else {
                    el("p")
                        .class("mj-ui-badges")
                        .children(serving.iter().map(|x| {
                            let iid = text(x, "id");
                            chip(format!("{}?issue={iid}#issue", super::prs::ROUTE), iid)
                        }))
                })
                .child(
                    el("h4")
                        .class("mj-ui-panel-title")
                        .text("When is it satisfied?"),
                )
                .child(table(
                    &["Criterion", "Evidence", "State", "Met", "Reproduce"],
                    rows,
                    "It declares no criterion.",
                ))
        });
    panel(
        "What is this intent for?",
        "What the work is for, what it holds the work to, and whether the evidence says it is met.",
        body,
        &[intents, issues, roadmap],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::source::{Exposure, Source};
    use std::time::Duration;

    fn answer(capability: &'static str, value: Value) -> Answer {
        Answer {
            source: Source::of(capability),
            route: None,
            exposure: Exposure::default(),
            value: Ok(value.into()),
            took: Duration::from_millis(1),
            standing: crate::ui::source::Standing::NOW,
        }
    }

    fn data() -> (Answer, Answer) {
        (
            answer(
                "intents.list",
                serde_json::json!({ "intents": [{
                    "id": "intent-a", "title": "A is done", "statement": "Work is bound.", "stage": "planned",
                    "verdict": "unmet", "invariants": ["one rule"],
                    "milestones": [{ "id": "M7", "status": "BLOCKED" }],
                    "satisfaction": [
                        { "id": "c1", "criterion": "it binds", "evidence": "test", "state": "not_run", "met": false, "reproduce": "cargo test --test x" },
                        { "id": "c2", "criterion": "it says why", "evidence": "doc", "state": "passed", "met": true, "reproduce": "" }
                    ]
                }]}),
            ),
            answer(
                "plan.issues",
                serde_json::json!({ "issues": [
                { "id": "I0009", "serves": ["intent-a#c1"] }, { "id": "I0010", "serves": ["other"] } ]}),
            ),
        )
    }

    /// A roadmap of M7 with three issues, one cancelled, and of the other two `done` done;
    /// M8 is nobody's here and holds an open issue that must not be counted.
    fn roadmap(done: u64) -> Answer {
        answer(
            "plan.roadmap",
            serde_json::json!({ "milestones": [
                { "id": "M7", "counts": { "total": 3, "required": 2, "by_status": { "DONE": done, "CANCELLED": 1 } } },
                { "id": "M8", "counts": { "total": 1, "required": 1, "by_status": { "DONE": 0 } } }
            ] }),
        )
    }

    /// An intent whose criteria are all met while its milestones hold open issues says how
    /// many; with a criterion unmet, with none declared, or with nothing open it does not
    /// (I2904).
    #[test]
    fn met_criteria_with_open_issues_say_so() {
        let intent = |met: &[bool]| {
            serde_json::json!({ "id": "i", "milestones": [{ "id": "M7" }],
                "satisfaction": met.iter().map(|m| serde_json::json!({ "id": "c", "met": m })).collect::<Vec<_>>() })
        };
        let says = |met: &[bool], done| record_still_open(&intent(met), &roadmap(done));
        assert_eq!(
            says(&[true, true], 1).as_deref(),
            Some("criteria met; 1 issue(s) still open")
        );
        assert_eq!(says(&[true, true], 2), None, "nothing is open");
        assert_eq!(says(&[true, false], 1), None, "a criterion is unmet");
        assert_eq!(says(&[], 1), None, "no criterion is declared");
        for counts in [
            serde_json::json!({ "required": 2 }),
            serde_json::json!({ "by_status": { "DONE": 2 } }),
        ] {
            let uncounted = answer(
                "plan.roadmap",
                serde_json::json!({ "milestones": [{ "id": "M7", "counts": counts }] }),
            );
            assert_eq!(
                record_still_open(&intent(&[true]), &uncounted).as_deref(),
                Some("criteria met; how many issues are still open is unknown")
            );
        }

        let intents = answer(
            "intents.list",
            serde_json::json!({ "intents": [intent(&[true])] }),
        );
        let issues = answer("plan.issues", serde_json::json!({ "issues": [] }));
        let html = inspector(&intents, &issues, &roadmap(0), "i").render();
        assert!(
            html.contains("criteria met; 2 issue(s) still open"),
            "{html}"
        );
    }

    #[test]
    fn an_intent_shows_its_criteria_and_leads_to_what_serves_it() {
        let (intents, issues) = data();
        let html = inspector(&intents, &issues, &roadmap(0), "intent-a").render();
        for want in [
            "id=\"intent\"",
            "1 of 2 criteria met",
            "<pre class=\"mj-ui-command-text\"><code>cargo test --test x</code></pre>",
            "/ui/roadmap?milestone=M7#milestone",
            "/ui/prs?issue=I0009#issue",
            "one rule",
        ] {
            assert!(html.contains(want), "no {want}: {html}");
        }
        assert!(
            !html.contains("I0010"),
            "an issue serving another intent is not its own"
        );
    }

    /// An intent that declares no invariant and that no milestone or issue serves yet says
    /// each of those.
    #[test]
    fn an_intent_nothing_serves_yet_says_so() {
        let intents = answer(
            "intents.list",
            serde_json::json!({ "intents": [{ "id": "intent-b", "title": "B", "statement": "B holds." }] }),
        );
        let issues = answer("plan.issues", serde_json::json!({ "issues": [] }));
        let html = inspector(&intents, &issues, &roadmap(0), "intent-b").render();
        for want in [
            "It declares no invariant.",
            "No milestone serves it yet.",
            "No issue of the plan names it.",
            "It declares no criterion.",
        ] {
            assert!(html.contains(want), "no {want}: {html}");
        }
    }

    #[test]
    fn an_unknown_intent_says_so_and_a_hostile_one_is_never_picked() {
        let (intents, issues) = data();
        assert!(inspector(&intents, &issues, &roadmap(0), "nope")
            .render()
            .contains("nope is not an intent"));
        let q = |v: &str| vec![("intent".to_string(), v.to_string())];
        assert_eq!(picked(&q("intent-a")), Some("intent-a".into()));
        assert_eq!(picked(&q("a\" onclick=\"x")), None);
    }
}
