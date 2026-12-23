//! Running a compiled script against a repository: [`Program`], its [`Grant`] and the one host
//! function it is given.
//!
//! A program is compiled once from bytes its loader has already judged, so what runs is what
//! was judged. One of its functions is called with JSON values and answers with one. It reaches
//! the repository through `cap(id, input)` and nothing else:
//!
//! ```text
//! cap(id: string, input: map) -> #{ ok: bool, value: <output> | (), error: () | string }
//! ```
//!
//! `cap` calls [`Context::execute`], so validation, caching, counters and redaction apply to a
//! script's call exactly as to one from HTTP or MCP. It never throws: a refusal is an answer, and
//! the script decides what a failed call means. An id the grant does not list is refused before
//! anything runs, and the context a call is made through can only read.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rhai::{Dynamic, Engine, EvalAltResult, Map, Position, Scope, AST};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::capability::{CapabilityError, Context};

use super::{measure, stoppable, Limits, CANCELLED, DEADLINE};

/// How many scripts may be waiting on one another: a script that calls a capability that runs a
/// script. Definitions cannot call in a circle, but a builtin that takes an id from its caller
/// could close one.
const DEPTH: u8 = 8;

/// The stack a script runs on. The engine walks a value recursively and bounds its size but not how
/// deep it nests, and an overflow would end the whole process. Each level a script adds walks all
/// those before it, so the deadline allows some ten thousand, and this holds ten times that.
const STACK: usize = 64 << 20;

/// What one run is allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grant {
    /// The exact ids `cap` answers for.
    pub(crate) calls: BTreeSet<String>,
    /// Operations, depths and sizes.
    pub(crate) limits: Limits,
    /// Wall-clock time from the start of the run, checked on every operation. A capability the
    /// script waits on finishes first; a script below it is held to what is left of this.
    pub(crate) deadline: Duration,
}

impl Default for Grant {
    /// No calls, the default limits, ten seconds.
    fn default() -> Self {
        Grant {
            calls: BTreeSet::new(),
            limits: Limits::default(),
            deadline: Duration::from_secs(10),
        }
    }
}

/// Where this call stands among the scripts waiting on it; carried by the [`Context`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Nesting {
    depth: u8,
    /// When the outermost script must be done.
    until: Option<Instant>,
}

/// A place in a script: its file and, when the engine knows it, the line and column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct At {
    file: String,
    line: Option<usize>,
    column: Option<usize>,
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
        match (self.line, self.column) {
            (Some(line), Some(column)) => write!(f, "{}:{line}:{column}", self.file),
            (Some(line), None) => write!(f, "{}:{line}", self.file),
            (None, _) => f.write_str(&self.file),
        }
    }
}

/// Why a script produced no output. Every case names the file and, where known, the place.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ScriptError {
    /// The file is not a valid script, or lacks the function it is called by.
    #[error("{at}: does not compile: {message}")]
    Compile { at: At, message: String },
    /// It failed while it ran: a thrown value, a limit, a type error.
    #[error("{at}: {message}")]
    Runtime { at: At, message: String },
    /// Its execution was asked to stop.
    #[error("{at}: the script was cancelled")]
    Cancelled { at: At },
    /// It ran past its deadline.
    #[error("{at}: the script ran past its deadline of {} ms", .deadline.as_millis())]
    Deadline { at: At, deadline: Duration },
    /// It was started by too many scripts waiting on one another.
    #[error("{at}: refused: {DEPTH} scripts already wait on this one")]
    Depth { at: At },
    /// Its answer is larger than its limits, or not a value JSON can hold.
    #[error("{at}: the script's output cannot be handed on: {message}")]
    Output { at: At, message: String },
}

impl From<ScriptError> for CapabilityError {
    fn from(e: ScriptError) -> Self {
        match e {
            ScriptError::Cancelled { .. } | ScriptError::Depth { .. } => {
                CapabilityError::Refused(e.to_string())
            }
            _ => CapabilityError::Internal(e.to_string()),
        }
    }
}

/// A compiled script, and which bytes it is.
#[derive(Debug, Clone)]
pub(crate) struct Program {
    /// The file it came from, as errors name it.
    pub(crate) file: String,
    /// SHA-256 of the text, hexadecimal.
    pub(crate) digest: String,
    ast: Arc<AST>,
}

impl Program {
    /// Compile `text`, which must define `entry` over `arity` arguments.
    pub(crate) fn compile(
        file: &str,
        text: &str,
        entry: &str,
        arity: usize,
    ) -> Result<Self, ScriptError> {
        let engine = super::engine(&Limits::default(), || false);
        let ast = engine.compile(text).map_err(|e| ScriptError::Compile {
            at: At::of(file, e.position()),
            message: e.err_type().to_string(),
        })?;
        let defined = ast
            .iter_functions()
            .any(|f| f.name == entry && f.params.len() == arity);
        if !defined {
            return Err(ScriptError::Compile {
                at: At::of(file, Position::NONE),
                message: format!("it defines no function `{entry}` of {arity} argument(s)"),
            });
        }
        Ok(Program {
            file: file.to_string(),
            digest: format!("{:x}", Sha256::digest(text.as_bytes())),
            ast: Arc::new(ast),
        })
    }

    /// Call `entry` with `args` through `ctx`, within `grant`.
    pub(crate) fn run(
        &self,
        ctx: &Context,
        entry: &str,
        args: &[Value],
        grant: &Grant,
    ) -> Result<Value, ScriptError> {
        let nesting = ctx.nesting;
        if nesting.depth >= DEPTH {
            return Err(ScriptError::Depth {
                at: At::of(&self.file, Position::NONE),
            });
        }
        let own = Instant::now().checked_add(grant.deadline);
        let until = match (own, nesting.until) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let progress = ctx.progress.clone();
        let mut engine = stoppable(&grant.limits, move || {
            if progress.cancelled() {
                Some(CANCELLED)
            } else if until.is_some_and(|u| Instant::now() >= u) {
                Some(DEADLINE)
            } else {
                None
            }
        });
        let host = ctx.reading_only().nested(Nesting {
            depth: nesting.depth + 1,
            until,
        });
        let (calls, limits) = (grant.calls.clone(), grant.limits);
        engine.register_fn("cap", move |id: &str, input: Map| -> Map {
            reply(call(&host, &calls, &limits, id, input))
        });
        // a JSON value always has a Rhai form
        let args = args
            .iter()
            .map(|a| rhai::serde::to_dynamic(a).unwrap_or_default())
            .collect();
        let value = self.evaluate(&engine, entry, args, &grant.limits, grant.deadline)?;
        rhai::serde::from_dynamic(&value).map_err(|e| ScriptError::Output {
            at: At::of(&self.file, Position::NONE),
            message: e.to_string(),
        })
    }

    /// This program with an engine that is kept: for one that reaches no capability and is called
    /// many times a second, each call within `limits` and `deadline`.
    pub(crate) fn keep(self: &Arc<Self>, limits: &Limits, deadline: Duration) -> Kept {
        let until = Arc::new(Mutex::new(None::<Instant>));
        let asked = Arc::clone(&until);
        let engine = stoppable(limits, move || {
            let until = *asked.lock().unwrap_or_else(PoisonError::into_inner);
            until
                .is_some_and(|u| Instant::now() >= u)
                .then_some(DEADLINE)
        });
        Kept {
            program: Arc::clone(self),
            engine,
            until,
            limits: *limits,
            deadline,
        }
    }

    fn evaluate(
        &self,
        engine: &Engine,
        entry: &str,
        args: Vec<Dynamic>,
        limits: &Limits,
        deadline: Duration,
    ) -> Result<Dynamic, ScriptError> {
        let run = || {
            let value = engine
                .call_fn(&mut Scope::new(), &self.ast, entry, args)
                .map_err(|e| failure(&self.file, *e, deadline))?;
            measure(&value, limits).map_err(|message| ScriptError::Output {
                at: At::of(&self.file, Position::NONE),
                message,
            })?;
            Ok(value)
        };
        isolated(STACK, run).unwrap_or_else(|message| {
            Err(ScriptError::Runtime {
                at: At::of(&self.file, Position::NONE),
                message,
            })
        })
    }
}

/// Run `work` on a thread of its own with `stack` bytes of stack, and wait for it. A thread that
/// cannot be started, or that panics, is the reason there is no answer.
fn isolated<T: Send>(stack: usize, work: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("script".into())
            .stack_size(stack)
            .spawn_scoped(s, work)
            .map_err(|e| format!("no thread to run it in: {e}"))?
            .join()
            .map_err(|_| "the interpreter panicked".to_string())
    })
}

/// A program and the engine it is called in again and again.
pub(crate) struct Kept {
    program: Arc<Program>,
    engine: Engine,
    until: Arc<Mutex<Option<Instant>>>,
    limits: Limits,
    deadline: Duration,
}

impl Kept {
    pub(crate) fn call(&self, entry: &str, args: Vec<Dynamic>) -> Result<Dynamic, ScriptError> {
        *self.until.lock().unwrap_or_else(PoisonError::into_inner) =
            Instant::now().checked_add(self.deadline);
        self.program
            .evaluate(&self.engine, entry, args, &self.limits, self.deadline)
    }
}

/// One `cap` call: refused before anything runs, or executed through the context.
fn call(
    ctx: &Context,
    calls: &BTreeSet<String>,
    limits: &Limits,
    id: &str,
    input: Map,
) -> Result<Value, String> {
    if !calls.contains(id) {
        return Err(format!(
            "refused: {id} is not among the `calls` of this script's definition"
        ));
    }
    let input = Dynamic::from_map(input);
    measure(&input, limits)?;
    let input =
        rhai::serde::from_dynamic::<Value>(&input).map_err(|e| format!("invalid input: {e}"))?;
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
    Map::from([
        ("ok".into(), Dynamic::from_bool(ok)),
        ("value".into(), value),
        ("error".into(), error),
    ])
}

/// The error a failed evaluation becomes. An error inside a function is wrapped in the call that
/// made it; the innermost one carries the place a reader must look at.
fn failure(file: &str, mut error: EvalAltResult, deadline: Duration) -> ScriptError {
    while let EvalAltResult::ErrorInFunctionCall(_, _, inner, _) = error {
        error = *inner;
    }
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
    use serde_json::json;

    fn repository() -> crate::synthetic::SyntheticRepository {
        crate::synthetic::SyntheticRepository::small().expect("a repository")
    }

    fn program(text: &str) -> Program {
        Program::compile("t.rhai", text, "run", 1).expect("compiles")
    }

    fn granted(ids: &[&str]) -> Grant {
        Grant {
            calls: ids.iter().map(ToString::to_string).collect(),
            ..Grant::default()
        }
    }

    #[test]
    fn a_script_reads_the_repository_through_a_listed_capability() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let p = program(
            r#"fn run(i) { let r = cap("repository.info", #{}); #{ ok: r.ok, n: i.n + 1, has: r.value != () } }"#,
        );
        let got = p.run(
            &ctx,
            "run",
            &[json!({ "n": 1 })],
            &granted(&["repository.info"]),
        );
        assert_eq!(got, Ok(json!({ "ok": true, "n": 2, "has": true })));
    }

    #[test]
    fn an_unlisted_capability_is_refused_and_never_runs() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let before = ctx.executor.handler_invocations();
        let p = program(
            r#"fn run(i) { let r = cap("repository.info", #{}); #{ ok: r.ok, e: r.error } }"#,
        );
        let got = p
            .run(&ctx, "run", &[json!({})], &Grant::default())
            .expect("an answer");
        assert_eq!(got["ok"], json!(false));
        assert!(
            got["e"].as_str().is_some_and(|e| e.contains("calls")),
            "{got}"
        );
        assert_eq!(ctx.executor.handler_invocations(), before);
    }

    #[test]
    fn a_listed_capability_that_changes_something_is_still_refused() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let writer = ctx
            .registry
            .iter()
            .find(|c| c.execution.effect > crate::capability::Effect::Read)
            .expect("a capability that changes something")
            .id
            .to_string();
        let before = ctx.executor.handler_invocations();
        let p = program(&format!(r#"fn run(i) {{ cap("{writer}", #{{}}) }}"#));
        let got = p
            .run(&ctx, "run", &[json!({})], &granted(&[&writer]))
            .expect("an answer");
        assert_eq!(got["ok"], json!(false));
        assert_eq!(ctx.executor.handler_invocations(), before);
    }

    #[test]
    fn an_error_names_the_file_the_line_and_the_column_it_happened_at() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let e = Program::compile("t.rhai", "fn run(i) {\n  let = 1;\n}", "run", 1).unwrap_err();
        assert!(e.to_string().starts_with("t.rhai:2:"), "{e}");
        let p = program("fn inner(i) {\n  throw \"no\";\n}\nfn run(i) { inner(i) }");
        let e = p
            .run(&ctx, "run", &[json!({})], &Grant::default())
            .unwrap_err();
        assert!(e.to_string().starts_with("t.rhai:2:3: "), "{e}");
        assert!(e.to_string().contains("no"), "{e}");
    }

    #[test]
    fn a_program_without_its_entry_is_refused_when_it_is_compiled() {
        let e = Program::compile("t.rhai", "fn run(a, b) { a }", "run", 1).unwrap_err();
        assert!(e.to_string().contains("1 argument"), "{e}");
    }

    #[test]
    fn a_value_nested_without_end_is_an_error_and_not_the_end_of_the_process() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let p = program("fn run(i) { let m = #{}; for n in 0..100000 { m = #{ a: m }; } m }");
        let e = p.run(&ctx, "run", &[json!({})], &Grant::default());
        assert!(e.is_err(), "nested too deep to be handed on");
        let p = program("fn run(i) { let m = #{}; for n in 0..100 { m = #{ a: m }; } m }");
        let e = p.run(&ctx, "run", &[json!({})], &Grant::default());
        let e = e.expect_err("too deep").to_string();
        assert!(e.contains("nested deeper"), "{e}");
    }

    #[test]
    fn a_map_grown_key_by_key_is_measured_before_it_is_handed_on() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let grant = Grant {
            limits: Limits {
                map_size: 8,
                ..Limits::default()
            },
            ..Grant::default()
        };
        let p = program(r#"fn run(i) { let m = #{}; for n in 0..100 { m["k" + n] = n; } m }"#);
        let e = p.run(&ctx, "run", &[json!({})], &grant);
        let e = e.expect_err("too large").to_string();
        assert!(e.contains("too many entries"), "{e}");
    }

    #[test]
    fn an_endless_script_stops_at_its_deadline() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let grant = Grant {
            deadline: Duration::from_millis(20),
            limits: Limits {
                operations: 0,
                ..Limits::default()
            },
            ..Grant::default()
        };
        let e = program("fn run(i) { loop { } }").run(&ctx, "run", &[json!({})], &grant);
        assert!(matches!(e, Err(ScriptError::Deadline { .. })), "{e:?}");
    }

    #[test]
    fn scripts_waiting_on_one_another_are_bounded_and_share_one_deadline() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let p = program("fn run(i) { i }");
        let deep = ctx.nested(Nesting {
            depth: DEPTH,
            until: None,
        });
        let e = p.run(&deep, "run", &[json!({})], &Grant::default());
        assert!(matches!(e, Err(ScriptError::Depth { .. })), "{e:?}");
        let late = ctx.nested(Nesting {
            depth: 1,
            until: Some(Instant::now()),
        });
        let e = program("fn run(i) { let n = 0; while n < 9 { n += 1 } n }").run(
            &late,
            "run",
            &[json!({})],
            &Grant::default(),
        );
        assert!(matches!(e, Err(ScriptError::Deadline { .. })), "{e:?}");
    }

    /// A place the engine knows the line of and not the column is written as the file and the line.
    #[test]
    fn a_place_without_a_column_is_its_file_and_its_line() {
        let at = At {
            file: "t.rhai".into(),
            line: Some(3),
            column: None,
        };
        assert_eq!(at.to_string(), "t.rhai:3");
    }

    /// A script that was stopped or nested too deep is a refusal; anything else that went wrong
    /// inside it is the handler's own failure.
    #[test]
    fn a_stopped_or_too_deep_script_is_refused_and_any_other_failure_is_internal() {
        let at = At::of("t.rhai", Position::NONE);
        let refused = [
            ScriptError::Cancelled { at: at.clone() },
            ScriptError::Depth { at: at.clone() },
        ];
        for e in refused {
            let c = CapabilityError::from(e);
            assert!(matches!(c, CapabilityError::Refused(_)), "{c:?}");
        }
        let failed = ScriptError::Runtime {
            at,
            message: "no".into(),
        };
        let c = CapabilityError::from(failed);
        assert!(
            matches!(c, CapabilityError::Internal(ref m) if m.contains("no")),
            "{c:?}"
        );
    }

    /// A script whose execution was asked to stop ends at its next operation as cancelled, and not
    /// as one that ran out of time.
    #[test]
    fn a_cancelled_execution_stops_its_script_as_cancelled() {
        use crate::execution::{Actor, ActorKind, ExecutionId, ExecutionStore, Progress};
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let store = Arc::new(ExecutionStore::new(crate::execution::Limits::default()));
        let id = ExecutionId::fresh();
        let cancel = store.create(
            id.clone(),
            "demo.x",
            "Demo",
            json!({}),
            true,
            Actor::of(ActorKind::Internal),
            crate::execution::RepositoryRef {
                name: "r".into(),
                id: "i".into(),
                branch: None,
            },
        );
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut cancelled = (*ctx).clone();
        cancelled.progress = Progress::reporting(store, id, cancel);
        let e = program("fn run(i) { let n = 0; while n < 9 { n += 1 } n }").run(
            &cancelled,
            "run",
            &[json!({})],
            &Grant::default(),
        );
        assert!(matches!(e, Err(ScriptError::Cancelled { .. })), "{e:?}");
    }

    /// An answer JSON cannot hold, a function pointer, is refused when it is handed on.
    #[test]
    fn an_answer_json_cannot_hold_is_refused_as_output() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let e =
            program(r#"fn run(i) { Fn("run") }"#).run(&ctx, "run", &[json!({})], &Grant::default());
        assert!(matches!(e, Err(ScriptError::Output { .. })), "{e:?}");
    }

    /// The input of a `cap` call is held to the script's limits and to what JSON can hold before
    /// the capability is asked, and the script is told why it was not.
    #[test]
    fn a_cap_input_too_large_or_not_json_is_refused_before_anything_runs() {
        let repo = repository();
        let ctx = repo.context().expect("a context");
        let before = ctx.executor.handler_invocations();
        let grant = Grant {
            limits: Limits {
                map_size: 8,
                ..Limits::default()
            },
            ..granted(&["repository.info"])
        };
        let large = program(
            r#"fn run(i) { let m = #{}; for n in 0..20 { m["k" + n] = n; } cap("repository.info", m).error }"#,
        );
        let got = large.run(&ctx, "run", &[json!({})], &grant);
        let got = got.expect("an answer");
        assert!(
            got.as_str().is_some_and(|e| e.contains("too many entries")),
            "{got}"
        );
        let opaque = program(r#"fn run(i) { cap("repository.info", #{ f: Fn("run") }).error }"#);
        let got = opaque.run(&ctx, "run", &[json!({})], &grant);
        let got = got.expect("an answer");
        assert!(
            got.as_str().is_some_and(|e| e.starts_with("invalid input")),
            "{got}"
        );
        assert_eq!(ctx.executor.handler_invocations(), before);
    }

    /// An interpreter that panics ends its run with an error naming that, and not the process.
    #[test]
    fn a_panic_in_the_interpreter_is_an_error_and_not_the_end_of_the_process() {
        let mut engine = stoppable(&Limits::default(), || None);
        engine.register_fn("boom", || -> i64 { panic!("a test asked for it") });
        let e = program("fn run(i) { boom() }").evaluate(
            &engine,
            "run",
            vec![Dynamic::UNIT],
            &Limits::default(),
            Duration::from_secs(10),
        );
        assert!(
            matches!(&e, Err(ScriptError::Runtime { message, .. }) if message.contains("panicked")),
            "{e:?}"
        );
    }

    /// A thread that cannot be started, here for a stack no address space holds, is the reason
    /// there is no answer, and nothing panics.
    #[test]
    fn a_thread_that_cannot_be_started_is_a_reason_and_not_a_panic() {
        let e = isolated(1 << 50, || ()).expect_err("no such stack");
        assert!(e.starts_with("no thread to run it in"), "{e}");
        assert_eq!(isolated(1 << 20, || 7), Ok(7));
    }
}
