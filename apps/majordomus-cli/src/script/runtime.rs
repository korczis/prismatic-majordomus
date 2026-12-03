//! Running a tracked script against a repository: [`run`] and the one host function it binds.
//!
//! A script is compiled from its tracked file ([`super::source`]) into the sandboxed engine
//! ([`super::engine`]), sees its input as the constant `input`, and answers with its last
//! expression. It reaches the repository through `cap(id, input)` and nothing else:
//!
//! ```text
//! cap(id: string, input: map) -> #{ ok: bool, value: <output> | (), error: () | string }
//! ```
//!
//! `cap` calls [`Context::execute`], so schema validation, caching, counters and redaction
//! apply to a script's call exactly as they apply to one from HTTP or MCP. It never throws:
//! a refusal or a failure is an answer with `ok: false` and the reason in `error`, so a script
//! decides what a failed call means. It refuses, without running anything,
//!
//! - an id beginning `script.` — a script does not call a script;
//! - an id the registry does not hold;
//! - a capability whose effect is above the [`Grant`]'s ceiling.
//!
//! Every call, refused or not, is recorded in the [`Outcome`] with how long it took.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rhai::{Dynamic, EvalAltResult, Map, Position, Scope};
use serde::Serialize;
use serde_json::Value;

use crate::capability::{Context, Effect};

use super::{source, stoppable, Limits, CANCELLED, DEADLINE};

/// The prefix of a scripted capability's id, which `cap` refuses so a script cannot recurse.
const SCRIPTED: &str = "script.";

/// What one run of a script is allowed: the highest effect a capability it calls may have,
/// the engine's limits, and how long it may run by the wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grant {
    /// The highest effect `cap` will call; anything above it is refused.
    pub(crate) ceiling: Effect,
    /// Operations, depths and sizes.
    pub(crate) limits: Limits,
    /// Wall-clock time from the start of the run. Checked on every operation, so a script
    /// stops at the first operation past it — but a capability it is waiting on finishes
    /// first, which is that capability's own bound to keep.
    pub(crate) deadline: Duration,
}

impl Default for Grant {
    /// Read only, the default limits, one minute.
    fn default() -> Self {
        Grant {
            ceiling: Effect::Read,
            limits: Limits::default(),
            deadline: Duration::from_secs(60),
        }
    }
}

/// One `cap` call a script made, in the order it made them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Call {
    /// The capability asked for.
    pub(crate) id: String,
    /// Whether it answered with an output.
    pub(crate) ok: bool,
    /// How long the call took, refusals included.
    pub(crate) elapsed_ms: u64,
    /// Why it did not, when it did not.
    pub(crate) error: Option<String>,
}

/// What a script answered, and every capability call it made on the way.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Outcome {
    /// The script's last expression, as JSON.
    pub(crate) output: Value,
    /// Every `cap` call, in order.
    pub(crate) calls: Vec<Call>,
}

/// A place in a script: its repository-relative file and, when the engine knows it, the line
/// and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct At {
    /// `.ai/repo/scripts/<name>.rhai`, or the name as given when it did not resolve.
    pub(crate) file: String,
    /// 1-based.
    pub(crate) line: Option<usize>,
    /// 1-based.
    pub(crate) column: Option<usize>,
}

impl At {
    fn of(file: &str, position: Position) -> Self {
        At {
            file: file.to_string(),
            line: position.line(),
            column: position.position(),
        }
    }
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // a column means nothing without its line
        match (self.line, self.column) {
            (Some(line), Some(column)) => write!(f, "{}:{line}:{column}", self.file),
            (Some(line), None) => write!(f, "{}:{line}", self.file),
            (None, _) => f.write_str(&self.file),
        }
    }
}

/// Why a script produced no output. Each case names the file and, where the engine knows
/// it, the line and column.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ScriptError {
    /// The name did not resolve to a tracked script.
    #[error("{at}: refused: {reason}")]
    Refused {
        /// The name as given.
        at: At,
        /// Why.
        reason: String,
    },
    /// The file is not a valid script.
    #[error("{at}: does not compile: {message}")]
    Compile {
        /// Where.
        at: At,
        /// What the parser said.
        message: String,
    },
    /// The script failed while it ran: a thrown value, a limit, a type error.
    #[error("{at}: {message}")]
    Runtime {
        /// Where.
        at: At,
        /// What the engine said.
        message: String,
    },
    /// Its execution was asked to stop.
    #[error("{at}: the script was cancelled")]
    Cancelled {
        /// The operation it stopped at.
        at: At,
    },
    /// It ran past its grant's deadline.
    #[error("{at}: the script ran past its deadline of {} ms", .deadline.as_millis())]
    Deadline {
        /// The operation it stopped at.
        at: At,
        /// The deadline it was given.
        deadline: Duration,
    },
    /// Its last expression is not a value JSON can hold.
    #[error("{at}: the script's output is not JSON: {message}")]
    Output {
        /// The file.
        at: At,
        /// What the conversion said.
        message: String,
    },
}

/// Run the tracked script `name` over `input`, calling capabilities through `ctx` within
/// `grant`.
///
/// `name` resolves to `.ai/repo/scripts/<name>.rhai` under the repository `ctx` was read
/// from; see [`super::source`] for what is refused. The run stops at the first operation
/// after `ctx.progress` reports the execution cancelled or the grant's deadline passes.
pub(crate) fn run(
    ctx: &Context,
    name: &str,
    input: Value,
    grant: &Grant,
) -> Result<Outcome, ScriptError> {
    let root = std::path::Path::new(&ctx.index.repository.root);
    let source = source::resolve(root, name).map_err(|reason| ScriptError::Refused {
        at: At::of(name, Position::NONE),
        reason,
    })?;
    let file = source.relative.as_str();
    let text = &source.text;

    let progress = ctx.progress.clone();
    let deadline = Instant::now().checked_add(grant.deadline);
    let mut engine = stoppable(&grant.limits, move || {
        if progress.cancelled() {
            Some(CANCELLED)
        } else if deadline.is_some_and(|d| Instant::now() >= d) {
            Some(DEADLINE)
        } else {
            None
        }
    });
    let calls = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&calls);
    let host = ctx.clone();
    let ceiling = grant.ceiling;
    engine.register_fn("cap", move |id: &str, input: Map| -> Map {
        let started = Instant::now();
        let answer = call(&host, ceiling, id, input);
        record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Call {
                id: id.to_string(),
                ok: answer.is_ok(),
                elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                error: answer.as_ref().err().cloned(),
            });
        reply(answer)
    });

    let ast = engine.compile(text).map_err(|e| ScriptError::Compile {
        at: At::of(file, e.position()),
        message: e.err_type().to_string(),
    })?;
    let mut scope = Scope::new();
    // a JSON value always has a Rhai form: null, booleans, numbers, strings, arrays, maps
    scope.push_constant("input", rhai::serde::to_dynamic(&input).unwrap_or_default());
    let value = engine
        .eval_ast_with_scope::<Dynamic>(&mut scope, &ast)
        .map_err(|e| failure(file, *e, grant.deadline))?;
    let output = rhai::serde::from_dynamic::<Value>(&value).map_err(|e| ScriptError::Output {
        at: At::of(file, Position::NONE),
        message: e.to_string(),
    })?;
    drop(engine);
    let calls = std::mem::take(&mut *calls.lock().unwrap_or_else(PoisonError::into_inner));
    Ok(Outcome { output, calls })
}

/// One `cap` call: refused before anything runs, or executed through the context.
fn call(ctx: &Context, ceiling: Effect, id: &str, input: Map) -> Result<Value, String> {
    if id.starts_with(SCRIPTED) {
        return Err(format!(
            "refused: {id} is a scripted capability, and a script does not call a script"
        ));
    }
    let Some(capability) = ctx.registry.get(id) else {
        return Err(format!("unknown capability: {id}"));
    };
    let effect = capability.execution.effect;
    if effect > ceiling {
        return Err(format!(
            "refused: {id} has the effect {effect:?}, above this script's grant of {ceiling:?}"
        ));
    }
    let input = rhai::serde::from_dynamic::<Value>(&Dynamic::from_map(input))
        .map_err(|e| format!("invalid input: {e}"))?;
    ctx.execute(id, input).map_err(|e| e.to_string())
}

/// The map a script receives from `cap`.
fn reply(answer: Result<Value, String>) -> Map {
    let (ok, value, error) = match answer {
        Ok(value) => (
            true,
            rhai::serde::to_dynamic(&value).unwrap_or_default(),
            Dynamic::UNIT,
        ),
        Err(error) => (false, Dynamic::UNIT, Dynamic::from(error)),
    };
    let mut map = Map::new();
    map.insert("ok".into(), Dynamic::from_bool(ok));
    map.insert("value".into(), value);
    map.insert("error".into(), error);
    map
}

/// The error a failed evaluation becomes, with the token of a stopped script read back.
fn failure(file: &str, mut error: EvalAltResult, deadline: Duration) -> ScriptError {
    let at = At::of(file, error.take_position());
    match error {
        EvalAltResult::ErrorTerminated(token, _) if token.to_string() == DEADLINE => {
            ScriptError::Deadline { at, deadline }
        }
        EvalAltResult::ErrorTerminated(..) => ScriptError::Cancelled { at },
        other => ScriptError::Runtime {
            at,
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // through the module's own re-export: the path every caller of the runtime takes
    use crate::script::source::tests::tracked;
    use crate::script::{run, At, Call, Grant, Outcome, ScriptError};
    use crate::synthetic::SyntheticRepository;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};

    const SCORING: &str = include_str!("../../../../.ai/repo/scripts/scoring.rhai");
    const PROBE: &str = include_str!("../../../../.ai/repo/scripts/repository-probe.rhai");

    /// A synthetic repository whose scripts directory holds these tracked files, besides the
    /// repository's own two scripts, and a context over it.
    fn repository(extra: &[(&str, &str)]) -> (SyntheticRepository, Arc<Context>) {
        let repo = SyntheticRepository::small().expect("a synthetic repository");
        let mut scripts = vec![("scoring.rhai", SCORING), ("repository-probe.rhai", PROBE)];
        scripts.extend_from_slice(extra);
        tracked(repo.root(), &scripts);
        let ctx = repo.context().expect("a context");
        (repo, ctx)
    }

    fn read(pred: i64, label: i64, fp: usize, fneg: usize) -> Value {
        json!({
            "prediction_facts_count": pred,
            "label_facts_count": label,
            "false_positives": vec!["x"; fp],
            "false_negatives": vec!["y"; fneg],
            "error": null,
        })
    }

    fn score(ctx: &Context, reads: Vec<Value>) -> Value {
        let outcome = run(ctx, "scoring", json!({ "reads": reads }), &Grant::default())
            .expect("the scorer runs");
        assert!(outcome.calls.is_empty(), "the scorer calls no capability");
        outcome.output
    }

    fn close(actual: &Value, expected: f64) {
        let actual = actual
            .as_f64()
            .unwrap_or_else(|| panic!("a number: {actual}"));
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn the_scorer_aggregates_micro_over_the_reads() {
        let (_repo, ctx) = repository(&[]);
        let out = score(&ctx, vec![read(10, 8, 1, 0), read(5, 6, 0, 2)]);
        let (p, r) = (14.0 / 15.0, 12.0 / 14.0);
        close(&out["precision"], p);
        close(&out["recall"], r);
        close(&out["f1"], 2.0 * p * r / (p + r));
        assert_eq!(out["scored"], 2);
        assert_eq!(out["errors"], 0);
        assert_eq!(out["exact"], 0);
        close(&out["accuracy"], 0.0);
        let first = &out["reads"][0];
        close(&first["p"], 0.9);
        close(&first["r"], 1.0);
        assert_eq!(first["fp"], 1);
        assert_eq!(first["fn"], 0);
        assert_eq!(first["exact"], false);
        close(&out["reads"][1]["r"], 4.0 / 6.0);
    }

    #[test]
    fn nothing_predicted_is_precision_zero_and_nothing_labelled_is_recall_one() {
        let (_repo, ctx) = repository(&[]);
        let out = score(&ctx, vec![read(0, 0, 0, 0)]);
        let only = &out["reads"][0];
        close(&only["p"], 0.0);
        close(&only["r"], 1.0);
        assert_eq!(only["exact"], false, "an empty prediction is never exact");
        close(&out["precision"], 0.0);
        close(&out["recall"], 1.0);
        close(&out["f1"], 0.0);

        // a perfect read with nothing labelled: exact, and every ratio is one
        let out = score(&ctx, vec![read(3, 0, 0, 0)]);
        assert_eq!(out["reads"][0]["exact"], true);
        assert_eq!(out["exact"], 1);
        close(&out["accuracy"], 1.0);
        close(&out["f1"], 1.0);
    }

    #[test]
    fn lists_longer_than_their_counts_are_clamped_and_p_plus_r_zero_is_f1_zero() {
        let (_repo, ctx) = repository(&[]);
        // 2 predicted with 5 false positives listed, 3 labelled with 7 missing
        let out = score(&ctx, vec![read(2, 3, 5, 7)]);
        let only = &out["reads"][0];
        assert_eq!(only["fp"], 2);
        assert_eq!(only["fn"], 3);
        close(&only["p"], 0.0);
        close(&only["r"], 0.0);
        close(&out["precision"], 0.0);
        close(&out["recall"], 0.0);
        close(&out["f1"], 0.0);
    }

    #[test]
    fn a_read_with_an_error_is_excluded_from_every_sum_and_counted() {
        let (_repo, ctx) = repository(&[]);
        let mut failed = read(100, 100, 100, 100);
        failed["error"] = json!("the model timed out");
        let out = score(&ctx, vec![read(4, 4, 0, 0), failed]);
        assert_eq!(out["scored"], 1);
        assert_eq!(out["errors"], 1);
        assert_eq!(out["exact"], 1);
        close(&out["precision"], 1.0);
        close(&out["recall"], 1.0);
        close(&out["accuracy"], 1.0);
        assert_eq!(out["reads"][1], json!({ "error": "the model timed out" }));
    }

    #[test]
    fn a_negative_count_is_an_error_naming_the_line_that_threw() {
        let (_repo, ctx) = repository(&[]);
        let err = run(
            &ctx,
            "scoring",
            json!({ "reads": [read(-1, 2, 0, 0)] }),
            &Grant::default(),
        )
        .expect_err("a negative count is refused");
        let ScriptError::Runtime { at, message } = &err else {
            panic!("a runtime error: {err}");
        };
        assert_eq!(at.file, ".ai/repo/scripts/scoring.rhai");
        let line = SCORING
            .lines()
            .position(|l| l.contains("throw"))
            .map(|i| i + 1);
        assert_eq!(at.line, line);
        assert!(at.column.is_some());
        assert!(message.contains("negative count"), "{message}");
        assert!(err
            .to_string()
            .starts_with(".ai/repo/scripts/scoring.rhai:"));
    }

    #[test]
    fn a_script_reads_the_repository_through_cap_and_a_write_is_refused() {
        let (_repo, ctx) = repository(&[]);
        let transition = ctx
            .registry
            .get("plan.transition")
            .expect("plan.transition");
        assert_eq!(transition.execution.effect, Effect::RepositoryMutation);
        let outcome: Outcome = run(&ctx, "repository-probe", json!({}), &Grant::default()).unwrap();
        let objects = ctx.execute("repository.info", json!({})).unwrap()["objects"].clone();
        assert_eq!(
            outcome.output,
            json!({
                "read": true,
                "objects": objects,
                "refused": true,
                "reason": "refused: plan.transition has the effect RepositoryMutation, above this script's grant of Read",
            })
        );
        let ids: Vec<(&str, bool)> = outcome
            .calls
            .iter()
            .map(|c| (c.id.as_str(), c.ok))
            .collect();
        assert_eq!(ids, [("repository.info", true), ("plan.transition", false)]);
        let first: &Call = &outcome.calls[0];
        assert_eq!(first.error, None);
        assert!(outcome.calls[1].error.as_deref().unwrap().contains("above"));
    }

    #[test]
    fn cap_refuses_an_unknown_id_a_script_and_a_process_state_effect_above_read() {
        let process = {
            let (_repo, ctx) = repository(&[]);
            let id = ctx
                .registry
                .iter()
                .find(|c| c.execution.effect == Effect::ProcessState)
                .expect("a capability that changes process state")
                .id
                .to_string();
            id
        };
        let body = format!(
            r#"[cap("no.such", #{{}}), cap("script.scoring", #{{}}), cap("{process}", #{{}})]"#
        );
        let (_repo, ctx) = repository(&[("refusals.rhai", &body)]);
        let outcome = run(&ctx, "refusals", json!(null), &Grant::default()).unwrap();
        let errors: Vec<String> = outcome
            .calls
            .iter()
            .map(|c| c.error.clone().unwrap_or_default())
            .collect();
        assert!(
            errors[0].starts_with("unknown capability: no.such"),
            "{errors:?}"
        );
        assert!(
            errors[1].contains("a script does not call a script"),
            "{errors:?}"
        );
        assert!(errors[2].contains("ProcessState"), "{errors:?}");
        for answer in outcome.output.as_array().unwrap() {
            assert_eq!(answer["ok"], false);
            assert_eq!(answer["value"], Value::Null);
        }

        // the same capability under a grant that admits process state is called
        let grant = Grant {
            ceiling: Effect::ProcessState,
            ..Grant::default()
        };
        let outcome = run(&ctx, "refusals", json!(null), &grant).unwrap();
        assert!(!outcome.calls[2]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("grant"));
    }

    #[test]
    fn a_failed_call_and_an_input_that_is_not_json_are_answers_not_throws() {
        let body =
            r#"[cap("repository.info", #{ f: Fn("abs") }), cap("plan.transition", #{ id: 1 })]"#;
        let (_repo, ctx) = repository(&[("failing.rhai", body)]);
        let grant = Grant {
            ceiling: Effect::RepositoryMutation,
            ..Grant::default()
        };
        let outcome = run(&ctx, "failing", json!(null), &grant).unwrap();
        let errors: Vec<String> = outcome
            .calls
            .iter()
            .map(|c| c.error.clone().unwrap_or_default())
            .collect();
        assert!(errors[0].starts_with("invalid input"), "{errors:?}");
        assert!(errors[1].starts_with("invalid input"), "{errors:?}");
    }

    #[test]
    fn the_input_is_a_constant_and_the_last_expression_is_the_output() {
        let (_repo, ctx) = repository(&[
            ("echo.rhai", "#{ doubled: input.n * 2, name: input.name }"),
            ("assign.rhai", "input = 1;"),
        ]);
        let out = run(
            &ctx,
            "echo",
            json!({ "n": 21, "name": "x" }),
            &Grant::default(),
        );
        assert_eq!(out.unwrap().output, json!({ "doubled": 42, "name": "x" }));
        let err = run(&ctx, "assign", json!({}), &Grant::default()).unwrap_err();
        assert!(matches!(err, ScriptError::Runtime { .. }), "{err}");
    }

    #[test]
    fn a_compile_error_names_the_file_line_and_column() {
        let (_repo, ctx) = repository(&[("broken.rhai", "let a = 1;\nlet = ;\n")]);
        let err = run(&ctx, "broken", json!({}), &Grant::default()).unwrap_err();
        let ScriptError::Compile { at, .. } = &err else {
            panic!("a compile error: {err}");
        };
        assert_eq!(at.line, Some(2));
        assert_eq!(at.column, Some(5));
        assert!(err
            .to_string()
            .starts_with(".ai/repo/scripts/broken.rhai:2:5: does not compile"));
    }

    #[test]
    fn a_refused_name_is_an_error_naming_it() {
        let (_repo, ctx) = repository(&[]);
        for name in ["../scoring", "/etc/passwd", "scoring.sh", "absent"] {
            let err = run(&ctx, name, json!({}), &Grant::default()).unwrap_err();
            assert!(matches!(err, ScriptError::Refused { .. }), "{name}: {err}");
            assert!(
                err.to_string().starts_with(&format!("{name}: refused")),
                "{err}"
            );
        }
    }

    #[test]
    fn an_output_json_cannot_hold_is_an_error() {
        let (_repo, ctx) = repository(&[("function.rhai", "Fn(\"abs\")")]);
        let err = run(&ctx, "function", json!({}), &Grant::default()).unwrap_err();
        assert!(matches!(err, ScriptError::Output { .. }), "{err}");
    }

    #[test]
    fn a_script_past_its_deadline_is_stopped() {
        let (_repo, ctx) = repository(&[("spin.rhai", "let x = 0;\nloop { x += 1; }\n")]);
        let grant = Grant {
            deadline: Duration::from_millis(20),
            limits: Limits {
                operations: u64::MAX,
                ..Limits::default()
            },
            ..Grant::default()
        };
        let started = Instant::now();
        let err = run(&ctx, "spin", json!({}), &grant).unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(10));
        let ScriptError::Deadline { at, deadline } = &err else {
            panic!("a deadline: {err}");
        };
        assert_eq!(*deadline, Duration::from_millis(20));
        assert_eq!(at.file, ".ai/repo/scripts/spin.rhai");
        assert!(err.to_string().contains("deadline of 20 ms"), "{err}");
    }

    #[test]
    fn a_script_whose_execution_is_cancelled_stops_mid_run() {
        let (_repo, ctx) = repository(&[("spin.rhai", "let x = 0;\nloop { x += 1; }\n")]);
        let store = Arc::new(crate::execution::store::ExecutionStore::new(
            Default::default(),
        ));
        let flag = Arc::new(AtomicBool::new(false));
        let progress = crate::execution::Progress::reporting(
            store,
            crate::execution::ExecutionId::fresh(),
            Arc::clone(&flag),
        );
        let ctx = ctx.reporting(progress);
        let grant = Grant {
            limits: Limits {
                operations: u64::MAX,
                ..Limits::default()
            },
            ..Grant::default()
        };
        let raiser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::SeqCst);
        });
        let err = run(&ctx, "spin", json!({}), &grant).unwrap_err();
        raiser.join().unwrap();
        assert!(matches!(err, ScriptError::Cancelled { .. }), "{err}");
        assert!(
            err.to_string().ends_with("the script was cancelled"),
            "{err}"
        );
    }

    #[test]
    fn a_place_without_a_line_is_its_file_and_a_line_without_a_column_is_both() {
        let at = |line, column| {
            At {
                file: "f.rhai".into(),
                line,
                column,
            }
            .to_string()
        };
        assert_eq!(at(None, None), "f.rhai");
        assert_eq!(at(Some(3), None), "f.rhai:3");
        assert_eq!(at(Some(3), Some(4)), "f.rhai:3:4");
        assert_eq!(at(None, Some(4)), "f.rhai");
    }
}
