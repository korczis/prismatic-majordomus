//! `majordomus intent` invokes the registry's `intents.*` capabilities.
//!
//! This file renders; it decides nothing. Every answer is the output of the capability the
//! CLI exposure names, executed through the one executor, so the command line, the HTTP
//! routes and the MCP tools cannot answer the same question differently. The two verdicts
//! — `validate` and `preflight` — are read out of that output and turned into exit 10.

use std::io::Write;

use serde_json::{json, Value};

use crate::app::App;
use crate::capability::{CapabilityError, Context};
use crate::cli::{IntentArgs, IntentCommand, OutputFormat};
use crate::error::{Error, Result};

/// The exit code when `validate` finds a failure or `preflight` refuses.
pub const EXIT_INVALID: u8 = 10;

/// Run `majordomus intent`.
pub fn run(args: IntentArgs) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let format = args.format;
    match &args.command {
        IntentCommand::List => {
            let v = call(&app.context, &["intent", "list"], json!({}))?;
            emit(format, &v, list_text)?;
            Ok(0)
        }
        IntentCommand::Show { id } => {
            let v = call(&app.context, &["intent", "show"], json!({ "id": id }))?;
            emit(format, &v, show_text)?;
            Ok(0)
        }
        IntentCommand::Validate => {
            let v = call(&app.context, &["intent", "validate"], json!({}))?;
            emit(format, &v, validate_text)?;
            Ok(if v["valid"].as_bool() == Some(true) {
                0
            } else {
                EXIT_INVALID
            })
        }
        // the coverage is a projection of records the load already read: it has no refusal
        // of its own, so the only failure is the write, which is returned as it is
        IntentCommand::Coverage => call(&app.context, &["intent", "coverage"], json!({}))
            .and_then(|v| emit(format, &v, coverage_text))
            .map(|()| 0),
        IntentCommand::Preflight { issue, paths } => {
            let mut input = json!({ "paths": paths.join(",") });
            if let Some(issue) = issue {
                input["issue"] = json!(issue);
            }
            let v = call(&app.context, &["intent", "preflight"], input)?;
            emit(format, &v, preflight_text)?;
            Ok(if v["verdict"] == "refused" {
                EXIT_INVALID
            } else {
                0
            })
        }
        IntentCommand::Binding {
            issue,
            intent,
            paths,
            exempt,
            because,
        } => {
            let mut input = json!({ "paths": paths.join(",") });
            for (key, value) in [
                ("issue", issue),
                ("intent", intent),
                ("exemption", exempt),
                ("because", because),
            ] {
                if let Some(value) = value {
                    input[key] = json!(value);
                }
            }
            // the binding has no failure of its own beyond the call and the write, so both
            // are returned as they are and the exit follows the standing
            call(&app.context, &["intent", "binding"], input).and_then(|v| {
                emit(format, &v, binding_text).map(|()| {
                    if v["standing"] == "refused" {
                        EXIT_INVALID
                    } else {
                        0
                    }
                })
            })
        }
        IntentCommand::Realization { intent } => {
            let mut input = json!({});
            if let Some(intent) = intent {
                input["intent"] = json!(intent);
            }
            let v = call(&app.context, &["intent", "realization"], input)?;
            emit(format, &v, realization_text)?;
            let regressed = v["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|f| f["code"] == "closed_work_contradicted");
            Ok(if regressed { EXIT_INVALID } else { 0 })
        }
        IntentCommand::Explain { id } => {
            let v = call(&app.context, &["intent", "explain"], json!({ "id": id }))?;
            emit(format, &v, explain_text)?;
            Ok(0)
        }
        IntentCommand::Propose {
            statement,
            title,
            id,
        } => {
            let mut input = json!({ "statement": statement });
            for (key, value) in [("title", title), ("id", id)] {
                if let Some(value) = value {
                    input[key] = json!(value);
                }
            }
            call(&app.context, &["intent", "propose"], input)
                .and_then(|v| emit(format, &v, propose_text))
                .map(|()| 0)
        }
        IntentCommand::Criterion {
            id,
            criterion,
            verify,
        } => {
            let input = json!({ "id": id, "criterion": criterion, "verify": verify });
            let v = call(&app.context, &["intent", "criterion"], input)?;
            emit(format, &v, criterion_text)?;
            Ok(0)
        }
    }
}

/// The record written, and what follows from it.
fn propose_text(v: &Value) -> String {
    format!(
        "proposed {}  {}\n  {}\n  unplanned: it names no milestone and no criterion yet; `majordomus intent show {}` derives its stage\n",
        s(v, "id"),
        s(v, "title"),
        s(v, "path"),
        s(v, "id"),
    )
}

/// The link an issue can cite and the verification the criterion references.
fn criterion_text(v: &Value) -> String {
    let mut text = format!(
        "added {}#{}  verify:{}\n  {}\n",
        s(v, "id"),
        s(v, "criterion"),
        s(v, "verify"),
        s(v, "path"),
    );
    if let Some(warning) = v["warning"].as_str() {
        text.push_str(&format!("  warning: {warning}\n"));
    }
    text
}

/// Each intent with how far reality is from it and who realises it, then every unit of work
/// with its strongest link or the reason it has none.
fn realization_text(v: &Value) -> String {
    let mut out = Vec::new();
    for i in v["intents"].as_array().into_iter().flatten() {
        out.push(format!(
            "{}  {}  {}/{} met  {}",
            s(i, "intent"),
            s(i, "stage"),
            i["met"],
            i["criteria"],
            s(i, "title")
        ));
        for c in i["unmet"].as_array().into_iter().flatten() {
            let issues: Vec<&str> = c["issues"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            out.push(format!(
                "  unmet     {}  {}{}",
                s(c, "id"),
                s(c, "state"),
                if issues.is_empty() {
                    String::new()
                } else {
                    format!("  served by {}", issues.join(" "))
                }
            ));
        }
        for w in i["work"].as_array().into_iter().flatten() {
            let providers: Vec<&str> = w["providers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            out.push(format!(
                "  work      {} {}  {}  {}  handovers {}{}",
                s(w, "kind"),
                s(w, "id"),
                s(w, "outcome"),
                s(w, "provenance"),
                w["handovers"],
                if providers.is_empty() {
                    String::new()
                } else {
                    format!("  by {}", providers.join(", "))
                }
            ));
        }
    }
    let work = v["work"].as_array().cloned().unwrap_or_default();
    if !work.is_empty() {
        out.push(String::new());
    }
    for w in &work {
        let unit = &w["work"];
        let link = w["links"].as_array().and_then(|l| l.first()).map(|l| {
            format!(
                "{} via {} {} ({})",
                s(l, "intent"),
                s(l, "issue"),
                s(l, "via"),
                s(l, "provenance")
            )
        });
        out.push(format!(
            "{} {}  {}  {}",
            s(unit, "kind"),
            s(unit, "id"),
            s(unit, "outcome"),
            link.unwrap_or_else(|| match w["class"].as_str() {
                Some(class) => format!("unlinked ({class}): {}", s(w, "unlinked")),
                None => format!("unlinked: {}", s(w, "unlinked")),
            })
        ));
    }
    findings_text(&mut out, &v["findings"]);
    // only the `orphan` class is work serving no intent; the two others say why a unit is not
    // (ADR 0075, amendment of 2026-10-15)
    let count = |k: &str| v[k].as_u64().unwrap_or(0);
    out.push(format!(
        "{} intent(s), {} unit(s) of work, {} serving no intent \
         ({} empty records, {} before the first intent)",
        v["intents"].as_array().map_or(0, Vec::len),
        work.len(),
        count("orphans"),
        count("empty"),
        count("before_intents")
    ));
    out.join("\n")
}

fn explain_text(v: &Value) -> String {
    let i = &v["intent"];
    let mut out = vec![
        format!("{}  {}", s(i, "id"), s(i, "title")),
        String::new(),
        format!("  {}", s(i, "statement")),
        String::new(),
    ];
    for b in v["because"].as_array().into_iter().flatten() {
        out.push(format!("  - {}", b.as_str().unwrap_or("")));
    }
    out.join("\n")
}

fn call(ctx: &Context, path: &[&str], input: Value) -> Result<Value> {
    let words: Vec<String> = path.iter().map(|w| w.to_string()).collect();
    let id = ctx
        .registry
        .by_cli(&words)
        .map(|c| c.id.to_string())
        .ok_or_else(|| Error::Protocol {
            reason: format!(
                "no capability is exposed as `majordomus {}`",
                path.join(" ")
            ),
        })?;
    ctx.execute(&id, input).map_err(|e| match e {
        CapabilityError::NotFound(reason) => Error::NotFound { reason },
        other => Error::Protocol {
            reason: other.to_string(),
        },
    })
}

fn emit(format: OutputFormat, v: &Value, text: impl Fn(&Value) -> String) -> Result<()> {
    let body = match format {
        // `{:#}` is serde_json's own pretty writer, the one `to_string_pretty` runs, so the
        // bytes are the same; serialising a `Value` cannot fail, so there is no fallback
        OutputFormat::Json => format!("{v:#}"),
        OutputFormat::Text => text(v),
    };
    writeln!(std::io::stdout().lock(), "{body}").map_err(Error::Transport)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn list_text(v: &Value) -> String {
    let intents = v["intents"].as_array().cloned().unwrap_or_default();
    let width = intents
        .iter()
        .map(|i| s(i, "id").len())
        .max()
        .unwrap_or(2)
        .max(2);
    let mut out = vec![format!(
        "{:<width$}  {:<10}  {:<11}  {:<7}  TITLE",
        "ID", "STAGE", "VERDICT", "MET"
    )];
    for i in &intents {
        let total = i["satisfaction"].as_array().map_or(0, Vec::len);
        out.push(format!(
            "{:<width$}  {:<10}  {:<11}  {:<7}  {}",
            s(i, "id"),
            s(i, "stage"),
            s(&i["verdict"], "state"),
            format!("{}/{total}", i["met"]),
            s(i, "title"),
        ));
    }
    out.push(String::new());
    out.push(format!("{} intent(s)", v["count"]));
    out.join("\n")
}

/// Every criterion with the work that carries it, then every issue with the reason it exists.
fn coverage_text(v: &Value) -> String {
    let criteria = v["criteria"].as_array().cloned().unwrap_or_default();
    let mut out = vec![format!("{:<28}  {:<9}  ISSUES", "CRITERION", "STRENGTH")];
    for c in &criteria {
        let issues: Vec<&str> = c["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| s(i, "id"))
            .collect();
        out.push(format!(
            "{:<28}  {:<9}  {}",
            format!("{}#{}", s(c, "intent"), s(c, "criterion")),
            s(c, "strength"),
            if issues.is_empty() {
                "—".into()
            } else {
                issues.join(" ")
            },
        ));
    }
    let issues = v["issues"].as_array().cloned().unwrap_or_default();
    let mut origins: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for i in &issues {
        *origins.entry(s(i, "origin")).or_default() += 1;
    }
    out.push(String::new());
    out.push(format!(
        "{} criterion(s); {} issue(s): {}",
        criteria.len(),
        issues.len(),
        origins
            .iter()
            .map(|(o, n)| format!("{n} {o}"))
            .collect::<Vec<_>>()
            .join(", "),
    ));
    out.join("\n")
}

fn show_text(v: &Value) -> String {
    let mut out = vec![
        format!("{}  {}", s(v, "id"), s(v, "title")),
        String::new(),
        format!("  {}", s(v, "statement")),
        String::new(),
        format!(
            "  stage {}   verdict {}   source {}",
            s(v, "stage"),
            s(&v["verdict"], "state"),
            s(v, "source")
        ),
    ];
    for inv in v["invariants"].as_array().into_iter().flatten() {
        out.push(format!("  invariant   {}", inv.as_str().unwrap_or("")));
    }
    for m in v["milestones"].as_array().into_iter().flatten() {
        out.push(format!(
            "  milestone   {}  {}",
            s(m, "id"),
            m["status"].as_str().unwrap_or("unresolved")
        ));
    }
    for c in v["satisfaction"].as_array().into_iter().flatten() {
        out.push(format!(
            "  criterion   {}  {}{}  {} {}{}",
            s(c, "id"),
            s(c, "state"),
            // a met criterion names the verdict it rests on: `proven` and `inputs_unchanged`
            // are two answers, never one tick
            match (c["met"].as_bool(), c["proof"].as_str()) {
                (Some(true), Some(p)) => format!(" ({p})"),
                _ => String::new(),
            },
            s(c, "evidence"),
            s(c, "ref"),
            c["reproduce"]
                .as_str()
                .map(|r| format!("  [reproduce: {r}]"))
                .unwrap_or_default()
        ));
    }
    for r in v["verdict"]["reasons"].as_array().into_iter().flatten() {
        out.push(format!(
            "  held back   {}  {} {}",
            s(r, "criterion"),
            s(r, "evidence"),
            s(r, "state"),
        ));
    }
    for g in v["governance"].as_array().into_iter().flatten() {
        out.push(format!("  governance  {}", g.as_str().unwrap_or("")));
    }
    out.join("\n")
}

fn findings_text(out: &mut Vec<String>, findings: &Value) {
    for f in findings.as_array().into_iter().flatten() {
        out.push(format!(
            "{} {}  {}: {}  [reproduce: {}]",
            s(f, "level"),
            s(f, "code"),
            s(f, "subject"),
            s(f, "message"),
            s(f, "reproduce"),
        ));
    }
}

fn validate_text(v: &Value) -> String {
    let mut out = Vec::new();
    findings_text(&mut out, &v["findings"]);
    out.push(format!(
        "{} intent(s), {} failure(s), {} warning(s): {}",
        v["intents"],
        v["failures"],
        v["warnings"],
        if v["valid"].as_bool() == Some(true) {
            "valid"
        } else {
            "invalid"
        }
    ));
    out.join("\n")
}

fn words(v: &Value) -> Vec<&str> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The standing, what was named, then what the preflight prints for the same issues and
/// intents, the pins, the notes and every refusal with its cause.
fn binding_text(v: &Value) -> String {
    let mut out = vec![format!("standing    {}", s(v, "standing"))];
    let named = &v["named"];
    for key in ["issue", "intent"] {
        if named[key].is_string() {
            out.push(format!("named       {key} {}", s(named, key)));
        }
    }
    let exemption = &v["exemption"];
    if exemption.is_object() {
        out.push(format!(
            "exempt      {} — {}",
            s(exemption, "class"),
            s(exemption, "because")
        ));
    }
    held_text(v, &mut out);
    if !s(v, "plan_revision").is_empty() {
        out.push(format!("plan        {}", s(v, "plan_revision")));
        out.push(format!("evidence    {}", s(v, "evidence_standing")));
    }
    for n in words(&v["notes"]) {
        out.push(format!("note        {n}"));
    }
    refusals_text(v, &mut out);
    out.join("\n")
}

/// The verdict, each issue with its own, each intent the work is held to with what it asks
/// of the worker, then every refusal with its cause.
fn preflight_text(v: &Value) -> String {
    let mut out = vec![format!("verdict     {}", s(v, "verdict"))];
    held_text(v, &mut out);
    refusals_text(v, &mut out);
    out.join("\n")
}

/// The issues, the intents the work is held to and their governance: the part a preflight
/// and a binding print alike, because a binding is the preflight's answer with more beside it.
fn held_text(v: &Value, out: &mut Vec<String>) {
    for i in v["issues"].as_array().into_iter().flatten() {
        let serves = words(&i["serves"]);
        out.push(format!(
            "issue       {}  {}  milestone {}{}",
            s(i, "issue"),
            s(i, "verdict"),
            s(i, "milestone"),
            if serves.is_empty() {
                String::new()
            } else {
                format!("  serves {}", serves.join(" "))
            }
        ));
    }
    for i in v["intents"].as_array().into_iter().flatten() {
        out.push(format!(
            "intent      {}  {}  {}",
            s(i, "id"),
            s(i, "stage"),
            s(i, "title")
        ));
        out.push(format!("  statement   {}", s(i, "statement")));
        for c in i["criteria"].as_array().into_iter().flatten() {
            out.push(format!("  criterion   {}  {}", s(c, "id"), s(c, "state")));
        }
        for inv in words(&i["invariants"]) {
            out.push(format!("  invariant   {inv}"));
        }
        for n in words(&i["non_goals"]) {
            out.push(format!("  non-goal    {n}"));
        }
        let critique = &i["critique"];
        if critique.is_object() {
            let open: Vec<&str> = critique["open_blocking"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| s(f, "id"))
                .collect();
            out.push(format!(
                "  critique    reviewed at {} by {}; open blocking: {}",
                s(critique, "reviewed_at"),
                s(critique, "reviewed_by"),
                if open.is_empty() {
                    "none".to_string()
                } else {
                    open.join(", ")
                }
            ));
        } else {
            out.push("  critique    none recorded".into());
        }
        let gap = &i["gap"];
        if gap.is_object() {
            let conditions: Vec<String> = gap["conditions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| format!("{} {}", s(c, "criterion"), s(c, "state_text")))
                .collect();
            out.push(format!(
                "  gap         observed at {}: {}",
                s(gap, "observed_at"),
                conditions.join(", ")
            ));
        }
    }
    for g in words(&v["governance"]) {
        out.push(format!("governance  {g}"));
    }
}

/// Every refusal, with its cause first: the word a reader greps for.
fn refusals_text(v: &Value, out: &mut Vec<String>) {
    for r in v["refusals"].as_array().into_iter().flatten() {
        out.push(format!(
            "refusal     {}  {}",
            s(r, "cause"),
            s(r, "message")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    /// Every part of an answer has its line: an issue serving nothing, an intent with
    /// non-goals, an open blocking finding and a recorded gap, one with no critique at all,
    /// the governance and each refusal with its cause.
    #[test]
    fn the_preflight_text_says_every_part_of_the_answer() {
        let answer = json!({
            "verdict": "refused",
            "issues": [
                {"issue": "I1", "verdict": "serves", "milestone": "m", "serves": ["x#case"]},
                {"issue": "I2", "verdict": "refused", "milestone": "m", "serves": []}
            ],
            "intents": [
                {"id": "x", "stage": "active", "title": "The x", "statement": "x holds",
                 "criteria": [{"id": "case", "state": "current"}],
                 "invariants": ["never y"], "non_goals": ["not z"],
                 "critique": {"reviewed_at": "c0ffee", "reviewed_by": "a reviewer",
                              "open_blocking": [{"id": "F1"}, {"id": "F2"}]},
                 "gap": {"observed_at": "2026-10-06T00:00:00Z",
                         "conditions": [{"criterion": "case", "state_text": "not met"}]}},
                {"id": "w", "stage": "active", "title": "The w", "statement": "w holds",
                 "criteria": [], "invariants": [], "non_goals": [], "critique": null,
                 "gap": null}
            ],
            "governance": ["rule:project.alpha"],
            "refusals": [{"cause": "issue_serves_nothing", "message": "I2 serves nothing"}]
        });
        let text = preflight_text(&answer);
        for line in [
            "verdict     refused",
            "issue       I1  serves  milestone m  serves x#case",
            "issue       I2  refused  milestone m",
            "intent      x  active  The x",
            "  statement   x holds",
            "  criterion   case  current",
            "  invariant   never y",
            "  non-goal    not z",
            "  critique    reviewed at c0ffee by a reviewer; open blocking: F1, F2",
            "  gap         observed at 2026-10-06T00:00:00Z: case not met",
            "intent      w  active  The w",
            "  critique    none recorded",
            "governance  rule:project.alpha",
            "refusal     issue_serves_nothing  I2 serves nothing",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "{line:?} missing from\n{text}"
            );
        }
        // an issue that serves nothing says no `serves` at all
        assert!(text
            .lines()
            .any(|l| l.ends_with("milestone m") && l.contains("I2")));
    }

    /// A binding says its standing first, then what was named, the exemption, the pins, the
    /// notes and each refusal: every part has its line, and a part that is absent has none.
    #[test]
    fn the_binding_text_says_every_part_of_the_answer() {
        let bound = json!({
            "standing": "bound",
            "named": {"issue": "I1", "intent": "x"},
            "issues": [{"issue": "I1", "verdict": "serves", "milestone": "m", "serves": ["x#case"]}],
            "intents": [],
            "governance": [],
            "plan_revision": "aaaa",
            "evidence_standing": "bbbb",
            "notes": ["docs lie outside the scope of I1"],
            "refusals": []
        });
        let text = binding_text(&bound);
        for line in [
            "standing    bound",
            "named       issue I1",
            "named       intent x",
            "issue       I1  serves  milestone m  serves x#case",
            "plan        aaaa",
            "evidence    bbbb",
            "note        docs lie outside the scope of I1",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "{line:?} missing from\n{text}"
            );
        }
        assert!(!text.contains("exempt "), "{text}");

        let exempt = json!({
            "standing": "exempt",
            "named": {"exemption": "emergency", "because": "the trunk is red"},
            "exemption": {"class": "emergency", "because": "the trunk is red"},
            "issues": [], "intents": [], "governance": [],
            "plan_revision": "", "evidence_standing": "", "refusals": []
        });
        let text = binding_text(&exempt);
        assert!(
            text.lines()
                .any(|l| l == "exempt      emergency — the trunk is red"),
            "{text}"
        );
        assert!(
            !text.contains("plan "),
            "nothing reached, nothing pinned: {text}"
        );

        let refused = json!({
            "standing": "refused", "named": {}, "issues": [], "intents": [], "governance": [],
            "plan_revision": "", "evidence_standing": "",
            "refusals": [{"cause": "nothing_named", "message": "nothing was named"}]
        });
        assert!(binding_text(&refused)
            .lines()
            .any(|l| l == "refusal     nothing_named  nothing was named"));
    }

    /// `intent propose` writes the record through `intents.propose`, a second proposal of
    /// the same identity is the capability's refusal, and the text names what was written.
    #[test]
    fn propose_writes_one_record_and_refuses_the_second() {
        let repo = SyntheticRepository::small().unwrap();
        let root = repo.root().to_string_lossy().into_owned();
        let share = crate::synthetic::crate_share()
            .to_string_lossy()
            .into_owned();
        let run = |extra: &[&str]| {
            let mut argv = vec![
                "majordomus",
                "intent",
                "propose",
                "--repo",
                &root,
                "--discovery",
                "filesystem",
                "--share",
                &share,
                "--format",
                "json",
            ];
            argv.extend_from_slice(extra);
            crate::commands::run(<crate::cli::Cli as clap::Parser>::parse_from(argv))
        };
        let extra = [
            "--statement",
            "The UI answers at once",
            "--title",
            "Fast UI",
            "--id",
            "fast-ui",
        ];
        assert_eq!(run(&extra).unwrap(), 0);
        let record = repo.root().join(".ai/repo/project/intents/fast-ui.yaml");
        let text = std::fs::read_to_string(&record).unwrap();
        assert!(
            text.starts_with("id: fast-ui\ntitle: \"Fast UI\"\n"),
            "{text}"
        );
        match run(&extra) {
            Err(Error::Protocol { reason }) => {
                assert!(reason.contains("never overwrites"), "{reason}")
            }
            other => panic!("a second proposal answered: {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&record).unwrap(), text);
        match run(&["--statement", " "]) {
            Err(Error::Protocol { reason }) => {
                assert!(reason.contains("needs a statement"), "{reason}")
            }
            other => panic!("an empty statement answered: {other:?}"),
        }
        let said = propose_text(&json!({"id": "fast-ui", "title": "Fast UI",
            "path": ".ai/repo/project/intents/fast-ui.yaml"}));
        assert!(said
            .starts_with("proposed fast-ui  Fast UI\n  .ai/repo/project/intents/fast-ui.yaml\n"));
        assert!(said.contains("`majordomus intent show fast-ui`"));
    }

    #[test]
    fn a_criterion_names_the_link_its_verification_and_the_record() {
        let output = criterion_text(&json!({
            "id": "fast-ui", "criterion": "the-page-opens", "verify": "tests",
            "path": ".ai/repo/project/intents/fast-ui.yaml"
        }));
        assert_eq!(
            output,
            "added fast-ui#the-page-opens  verify:tests\n  .ai/repo/project/intents/fast-ui.yaml\n"
        );
        let unplanned = criterion_text(&json!({
            "id": "fast-ui", "criterion": "the-page-opens", "verify": "tests",
            "path": ".ai/repo/project/intents/fast-ui.yaml", "warning": "Link a milestone."
        }));
        assert_eq!(unplanned, format!("{output}  warning: Link a milestone.\n"));
    }

    #[test]
    fn each_verb_reaches_its_capability_and_an_unexposed_one_is_named() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();

        // a repository with no intent answers the list, and validates
        let list = call(&ctx, &["intent", "list"], json!({})).unwrap();
        assert_eq!(list["count"], 0);
        // the JSON the command prints is byte for byte serde_json's pretty rendering
        assert_eq!(
            format!("{list:#}"),
            serde_json::to_string_pretty(&list).unwrap()
        );
        let valid = call(&ctx, &["intent", "validate"], json!({})).unwrap();
        assert_eq!(valid["valid"], true);

        match call(&ctx, &["intent", "absent"], json!({})) {
            Err(Error::Protocol { reason }) => assert_eq!(
                reason,
                "no capability is exposed as `majordomus intent absent`"
            ),
            other => panic!("an unexposed verb answered: {other:?}"),
        }
        // the capability's own not-found is the command line's not-found, exit 12
        match call(&ctx, &["intent", "show"], json!({ "id": "absent" })) {
            Err(e @ Error::NotFound { .. }) => {
                assert_eq!(e.exit_code(), 12);
                assert!(e.to_string().contains("no intent 'absent'"), "{e}");
            }
            other => panic!("an absent intent answered: {other:?}"),
        }
        // the command itself: a refused binding is exit 10, whatever was or was not named
        let root = repo.root().to_string_lossy().into_owned();
        let share = crate::synthetic::crate_share()
            .to_string_lossy()
            .into_owned();
        let cli = <crate::cli::Cli as clap::Parser>::parse_from([
            "majordomus",
            "intent",
            "binding",
            "--repo",
            &root,
            "--discovery",
            "filesystem",
            "--share",
            &share,
            "--exempt",
            "whim",
            "--because",
            "a reason",
            "--format",
            "json",
        ]);
        assert_eq!(crate::commands::run(cli).unwrap(), EXIT_INVALID);
        // the binding of nothing is an answer, not an error: refused, with its cause
        let nothing = call(&ctx, &["intent", "binding"], json!({ "paths": "" })).unwrap();
        assert_eq!(nothing["standing"], "refused");
        assert_eq!(nothing["refusals"][0]["cause"], "nothing_named");
        // every other refusal is a protocol error carrying the capability's message
        match call(&ctx, &["intent", "preflight"], json!({ "paths": "" })) {
            Err(Error::Protocol { reason }) => {
                assert!(reason.contains("name the issue"), "{reason}")
            }
            other => panic!("a preflight of nothing answered: {other:?}"),
        }
    }

    #[test]
    fn list_and_show_print_the_verdict_beside_the_stage() {
        let intent = json!({
            "id": "probe", "title": "Probe", "statement": "True.", "stage": "executing",
            "source": "s.yaml", "met": 1,
            "satisfaction": [{"id": "a"}, {"id": "b"}],
            "verdict": {"state": "unknown",
                        "reasons": [{"criterion": "b", "evidence": "command",
                                     "state": "not_derivable"}]},
        });
        let list = list_text(&json!({ "count": 1, "intents": [intent] }));
        assert_eq!(
            list.lines().take(2).collect::<Vec<_>>(),
            [
                "ID     STAGE       VERDICT      MET      TITLE",
                "probe  executing   unknown      1/2      Probe",
            ]
        );
        let show = show_text(&intent);
        assert!(
            show.contains("  stage executing   verdict unknown   source s.yaml"),
            "{show}"
        );
        assert!(
            show.contains("  held back   b  command not_derivable"),
            "{show}"
        );
    }

    #[test]
    fn realization_text_separates_work_from_intents_only_when_there_is_work() {
        let intent = json!({ "intent": "I1", "stage": "proposed", "met": 0, "criteria": 1,
                             "title": "Ship it" });
        let idle = json!({ "intents": [intent], "work": [], "findings": [], "orphans": 0,
                           "empty": 0, "before_intents": 0 });
        assert_eq!(
            realization_text(&idle),
            "I1  proposed  0/1 met  Ship it\n\
             1 intent(s), 0 unit(s) of work, 0 serving no intent \
             (0 empty records, 0 before the first intent)"
        );

        let busy = json!({
            "intents": [intent],
            "work": [{
                "work": { "kind": "task", "id": "t-1", "outcome": "active" },
                "links": [],
                "unlinked": "names no issue",
                "class": "orphan",
            }],
            "findings": [],
            "orphans": 1,
            "empty": 0,
            "before_intents": 0,
        });
        assert_eq!(
            realization_text(&busy),
            "I1  proposed  0/1 met  Ship it\n\
             \n\
             task t-1  active  unlinked (orphan): names no issue\n\
             1 intent(s), 1 unit(s) of work, 1 serving no intent \
             (0 empty records, 0 before the first intent)"
        );
    }

    /// ADR 0075, amendment of 2026-10-15: only the `orphan` class is work serving no intent;
    /// the summary counts the two other classes beside it and each unlinked line names its
    /// class. An answer from before the classes (no `class`, no counts) still reads.
    #[test]
    fn realization_text_counts_only_orphans_as_serving_no_intent() {
        let unlinked = |kind: &str, id: &str, outcome: &str, class: &str| {
            json!({
                "work": { "kind": kind, "id": id, "outcome": outcome },
                "links": [],
                "unlinked": "names no issue",
                "class": class,
            })
        };
        let v = json!({
            "intents": [],
            "work": [
                unlinked("session", "s-1", "closed", "empty"),
                unlinked("session", "s-2", "closed", "empty"),
                unlinked("session", "s-3", "closed", "before_intents"),
                unlinked("task", "t-1", "active", "orphan"),
            ],
            "findings": [],
            "orphans": 1,
            "empty": 2,
            "before_intents": 1,
        });
        assert_eq!(
            realization_text(&v),
            "\n\
             session s-1  closed  unlinked (empty): names no issue\n\
             session s-2  closed  unlinked (empty): names no issue\n\
             session s-3  closed  unlinked (before_intents): names no issue\n\
             task t-1  active  unlinked (orphan): names no issue\n\
             0 intent(s), 4 unit(s) of work, 1 serving no intent \
             (2 empty records, 1 before the first intent)"
        );

        let old = json!({
            "intents": [],
            "work": [{
                "work": { "kind": "task", "id": "t-1", "outcome": "active" },
                "links": [],
                "unlinked": "names no issue",
            }],
            "findings": [],
            "orphans": 1,
        });
        assert!(
            realization_text(&old).ends_with(
                "task t-1  active  unlinked: names no issue\n\
                 0 intent(s), 1 unit(s) of work, 1 serving no intent \
                 (0 empty records, 0 before the first intent)"
            ),
            "{}",
            realization_text(&old)
        );
    }
}
