//! Workers: what carries out an issue's work once a confirmed Implement is placed (ADR 0225,
//! I3982, revived by I4881 from a8ff99d9694).
//!
//! A worker is an adapter, never a requirement. An adapter is declared beside its provider in
//! `share/providers.yaml` (`worker:`), or named by a path for a program that speaks the same
//! output (what a test's fixture worker is); a node asks for work by naming one in
//! `MAJORDOMUS_WORKER_ADAPTER` ([`select`]). [`run`] starts it headless in the issue's
//! worktree, as the leader of a process group of its own, and folds every line it writes into
//! the execution's events, in order. It reads the usage the adapter reports on the declared
//! seam (`stream-json`: each assistant message's `usage`, once per message id and with the
//! prompt cache's tokens, the final result's `usage` and `total_cost_usd`) and stops the whole
//! group, naming the bound, when the tokens reach the run's [`Bounds`] or, once the final
//! result reports it, the cost does; a deadline and a cancellation stop it too. Once the
//! worker exits, whatever it left running in its group is stopped with it.
//!
//! ```text
//!   select(spec) ──► run(adapter, assignment, progress, secrets)
//!                         │ spawn in the worktree, own process group, node's environment
//!                         │ stdout / stderr ──► scrub ──► Progress::stream ──► events
//!                         │ usage lines ──► Meter ──► Bounds
//!                         ▼
//!          Outcome: succeeded · failed(exit) · timed out · cancelled · bound reached
//!   validate(commands) ──► Check per command (the run's evidence)
//!   push(branch) ──► Pushed (the branch on the forge; opening the pull request is separate)
//! ```
//!
//! Credentials stay where they are: in the environment of the node that runs the work. The
//! worker and the validation inherit that environment less every credential variable but the
//! provider's own key ([`withhold_credentials`]); only the push is given the forge's, and it
//! sends nothing whose commits carry a credential's value. Nothing here copies a value of the
//! environment into an input, an event or a report, and every line a child writes is scrubbed
//! of the values of the node's credential variables ([`secrets_of`]) before it becomes an
//! event.
//!
//! ```
//! use majordomus_cli::worker::{select, Adapter};
//! let fixture = select("/bin/echo", &Default::default()).unwrap();
//! assert_eq!(fixture.id(), "/bin/echo");
//! assert!(select("no-such-adapter", &Default::default()).unwrap_err().contains("no-such-adapter"));
//! ```

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::execution::{LogStream, Progress};
use crate::share::WorkerDeclaration;

/// How often a run looks at its process, its output, its deadline and its cancellation.
const POLL: Duration = Duration::from_millis(25);

/// What a scrubbed credential is replaced by.
pub const SCRUBBED: &str = "«credential»";

/// How much one run may spend, as its adapter reports it; `None` bounds nothing.
///
/// ```
/// use majordomus_cli::worker::Bounds;
/// let b = Bounds { max_tokens: Some(10), max_cost_cents: None };
/// assert_eq!(serde_json::to_value(&b).unwrap()["max_tokens"], 10);
/// assert!(Bounds::default().max_tokens.is_none());
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WorkerBounds")]
pub struct Bounds {
    /// The tokens the run may use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    /// The estimated cost the run may reach, in US cents. An adapter reports its cost only in
    /// its final line, so this bound is judged after the fact, when that line arrives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_cents: Option<u64>,
}

impl Bounds {
    /// The bound one run of a fan-out of `runs` is held to: the smaller of its own and the
    /// fan-out's share, `fan_out / runs`, on each axis.
    ///
    /// ```
    /// use majordomus_cli::worker::Bounds;
    /// let own = Bounds { max_tokens: Some(100), max_cost_cents: None };
    /// let all = Bounds { max_tokens: Some(150), max_cost_cents: Some(90) };
    /// let one = own.within(&all, 3);
    /// assert_eq!((one.max_tokens, one.max_cost_cents), (Some(50), Some(30)));
    /// assert_eq!(own.within(&Bounds::default(), 3), own);
    /// ```
    pub fn within(&self, fan_out: &Bounds, runs: usize) -> Bounds {
        let runs = runs.max(1) as u64;
        let pick = |own: Option<u64>, all: Option<u64>| match (own, all.map(|a| a / runs)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Bounds {
            max_tokens: pick(self.max_tokens, fan_out.max_tokens),
            max_cost_cents: pick(self.max_cost_cents, fan_out.max_cost_cents),
        }
    }
}

/// What a run has spent so far, as its adapter reported it.
///
/// ```
/// use majordomus_cli::worker::Usage;
/// let mut u = Usage::default();
/// u.read(r#"{"type":"assistant","message":{"usage":{"input_tokens":3,"output_tokens":4}}}"#);
/// assert_eq!(u.tokens, 7);
/// u.read(r#"{"type":"result","total_cost_usd":0.123,"usage":{"input_tokens":5,"output_tokens":5}}"#);
/// assert_eq!((u.tokens, u.cost_cents), (10, 13));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WorkerUsage")]
pub struct Usage {
    /// Input and output tokens.
    pub tokens: u64,
    /// The estimated cost, in US cents, rounded up.
    pub cost_cents: u64,
}

/// The tokens one `usage` object of `stream-json` counts: input, output, and the input
/// written to and read from the prompt cache, which a provider bills and a bound must see.
fn tokens_of(usage: &serde_json::Value) -> u64 {
    [
        "input_tokens",
        "output_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .filter_map(|k| usage.get(*k).and_then(serde_json::Value::as_u64))
    .fold(0u64, u64::saturating_add)
}

impl Usage {
    /// Fold one line of `stream-json` output in, with no memory of the lines before it. An
    /// assistant message's usage adds to the tokens; the final result's usage and cost are the
    /// run's totals and replace what was counted when they are larger. Any other line changes
    /// nothing. A run reads its adapter through a [`Meter`], which also counts a message
    /// written as several events once.
    ///
    /// ```
    /// use majordomus_cli::worker::Usage;
    /// let mut u = Usage::default();
    /// u.read("plain text");
    /// u.read(r#"{"type":"result","total_cost_usd":1.0}"#);
    /// assert_eq!((u.tokens, u.cost_cents), (0, 100));
    /// u.read(r#"{"type":"assistant","message":{"usage":{"cache_read_input_tokens":5}}}"#);
    /// assert_eq!(u.tokens, 5, "the prompt cache counts");
    /// ```
    pub fn read(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        self.fold(&v);
    }

    fn fold(&mut self, v: &serde_json::Value) {
        match v.get("type").and_then(serde_json::Value::as_str) {
            Some("assistant") => {
                if let Some(u) = v.pointer("/message/usage") {
                    self.tokens = self.tokens.saturating_add(tokens_of(u));
                }
            }
            Some("result") => {
                if let Some(u) = v.get("usage") {
                    self.tokens = self.tokens.max(tokens_of(u));
                }
                if let Some(usd) = v.get("total_cost_usd").and_then(serde_json::Value::as_f64) {
                    self.cost_cents = self.cost_cents.max((usd * 100.0).ceil() as u64);
                }
            }
            _ => {}
        }
    }

    /// The bound this usage has reached, if any: `tokens` or `cost`, with what was used and
    /// the bound.
    ///
    /// ```
    /// use majordomus_cli::worker::{Bounds, Usage};
    /// let u = Usage { tokens: 10, cost_cents: 1 };
    /// assert_eq!(u.reached(&Bounds { max_tokens: Some(10), max_cost_cents: None }), Some(("tokens", 10, 10)));
    /// assert_eq!(u.reached(&Bounds { max_tokens: Some(11), max_cost_cents: Some(1) }), Some(("cost", 1, 1)));
    /// assert_eq!(u.reached(&Bounds::default()), None);
    /// ```
    pub fn reached(&self, bounds: &Bounds) -> Option<(&'static str, u64, u64)> {
        if let Some(max) = bounds.max_tokens.filter(|m| self.tokens >= *m) {
            return Some(("tokens", self.tokens, max));
        }
        bounds
            .max_cost_cents
            .filter(|m| self.cost_cents >= *m)
            .map(|max| ("cost", self.cost_cents, max))
    }
}

/// What a run has spent so far, read from its adapter's `stream-json` line by line: a
/// [`Usage`] that remembers each assistant message by its `message.id`.
///
/// A provider writes one assistant event per content block of a message, each repeating the
/// message's id and its usage so far, so adding every event's usage counts one message as many
/// times as it has blocks. A meter counts each message once, at the largest usage any of its
/// events reported. The cost is known only from the final `result` line, so a cost bound is
/// judged after the fact: it is checked as soon as that line arrives, never during the run;
/// a token bound is checked on every line.
///
/// ```
/// use majordomus_cli::worker::Meter;
/// let mut m = Meter::default();
/// let block = r#"{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":3,"output_tokens":4,"cache_read_input_tokens":10}}}"#;
/// m.read(block);
/// m.read(block);
/// assert_eq!(m.usage().tokens, 17, "one message, two blocks, counted once");
/// m.read(r#"{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":3,"output_tokens":9,"cache_read_input_tokens":10}}}"#);
/// assert_eq!(m.usage().tokens, 22, "its largest usage");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meter {
    usage: Usage,
    /// What each message id has been counted at so far.
    messages: BTreeMap<String, u64>,
}

impl Meter {
    /// Fold one line in: an assistant message with an id adds only what its usage grew by
    /// since that id was last counted; one without an id, and every other line, as
    /// [`Usage::read`] folds it.
    ///
    /// ```
    /// use majordomus_cli::worker::Meter;
    /// let mut m = Meter::default();
    /// m.read(r#"{"type":"assistant","message":{"usage":{"input_tokens":2}}}"#);
    /// m.read("not json");
    /// assert_eq!(m.usage().tokens, 2);
    /// ```
    pub fn read(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        let message = match v.get("type").and_then(serde_json::Value::as_str) {
            Some("assistant") => v.pointer("/message/id").and_then(serde_json::Value::as_str),
            _ => None,
        };
        match (message, v.pointer("/message/usage")) {
            (Some(id), Some(u)) => {
                let now = tokens_of(u);
                let counted = self.messages.entry(id.to_string()).or_insert(0);
                let grew = now.saturating_sub(*counted);
                *counted = (*counted).max(now);
                self.usage.tokens = self.usage.tokens.saturating_add(grew);
            }
            _ => self.usage.fold(&v),
        }
    }

    /// What the run has spent so far.
    ///
    /// ```
    /// assert_eq!(majordomus_cli::worker::Meter::default().usage().tokens, 0);
    /// ```
    pub fn usage(&self) -> Usage {
        self.usage
    }
}

/// What a worker is given: the execution it works for, where, on what, for how long and
/// within which bounds. Never a credential: those stay in the node's environment.
///
/// ```
/// use majordomus_cli::worker::{Assignment, Bounds};
/// let a = Assignment::new("x", "/tmp/wt", "Implement I1").within(std::time::Duration::from_secs(60));
/// assert_eq!((a.deadline.as_secs(), a.bounds), (60, Bounds::default()));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The execution's id, passed to the worker so its own logs can name it.
    pub execution: String,
    /// The worktree the worker runs in; never the primary checkout.
    pub worktree: PathBuf,
    /// What it is asked to do.
    pub prompt: String,
    /// How long it may run before its whole process group is stopped.
    pub deadline: Duration,
    /// How much it may spend.
    pub bounds: Bounds,
    /// Where the worker's process group is named while it runs (I4885): a server that is
    /// killed leaves the group running, and the next one reads this file to stop it.
    pub named_in: Option<PathBuf>,
}

impl Assignment {
    /// An assignment with a deadline of one hour and no bounds: long enough for a worker to
    /// implement and test one issue, short enough that a hung one does not hold its claim
    /// through the night.
    ///
    /// ```
    /// use majordomus_cli::worker::Assignment;
    /// let a = Assignment::new("x", "/wt", "Implement I1");
    /// assert_eq!((a.deadline.as_secs(), a.prompt.as_str()), (3600, "Implement I1"));
    /// ```
    pub fn new(
        execution: impl Into<String>,
        worktree: impl Into<PathBuf>,
        prompt: impl Into<String>,
    ) -> Self {
        Assignment {
            execution: execution.into(),
            worktree: worktree.into(),
            prompt: prompt.into(),
            deadline: Duration::from_secs(3600),
            bounds: Bounds::default(),
            named_in: None,
        }
    }

    /// The same assignment, its worker named in `file` while it runs (I4885): its pid, the
    /// boot and its start time, removed once the run is over.
    ///
    /// ```
    /// use majordomus_cli::worker::Assignment;
    /// let a = Assignment::new("x", "/wt", "p").named_in("/state/x.worker.pid");
    /// assert_eq!(a.named_in.unwrap().to_str(), Some("/state/x.worker.pid"));
    /// ```
    pub fn named_in(mut self, file: impl Into<PathBuf>) -> Self {
        self.named_in = Some(file.into());
        self
    }

    /// The same assignment with another deadline, after which [`run`] stops the worker's
    /// whole process group and answers [`Outcome::TimedOut`].
    ///
    /// ```
    /// use majordomus_cli::worker::Assignment;
    /// let a = Assignment::new("x", "/wt", "p").within(std::time::Duration::from_secs(90));
    /// assert_eq!(a.deadline.as_secs(), 90);
    /// ```
    pub fn within(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    /// The same assignment held to `bounds`: [`run`] stops the worker when the usage it
    /// reports reaches one of them.
    ///
    /// ```
    /// use majordomus_cli::worker::{Assignment, Bounds};
    /// let b = Bounds { max_tokens: Some(1), max_cost_cents: None };
    /// assert_eq!(Assignment::new("x", "/w", "p").bounded(b).bounds, b);
    /// ```
    pub fn bounded(mut self, bounds: Bounds) -> Self {
        self.bounds = bounds;
        self
    }
}

/// One way of running a provider headless: whether it can run here and what it starts.
///
/// ```
/// use majordomus_cli::worker::{Adapter, Assignment, Program};
/// let p = Program::new("sh", "sh", &["-c", "{prompt}"]);
/// let cmd = p.command(&Assignment::new("x", "/tmp", "true"));
/// assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-c", "true"]);
/// ```
pub trait Adapter: Send + Sync {
    /// The adapter's id, as the run and a refusal name it.
    ///
    /// ```
    /// use majordomus_cli::worker::{Adapter, Program};
    /// assert_eq!(Program::new("fixture", "sh", &[]).id(), "fixture");
    /// ```
    fn id(&self) -> &str;
    /// Whether it can run on this machine now; the reason when it cannot, which the run and
    /// a placement show.
    ///
    /// ```
    /// use majordomus_cli::worker::{Adapter, Program};
    /// assert!(Program::new("sh", "sh", &[]).available().is_ok());
    /// ```
    fn available(&self) -> Result<(), String>;
    /// The process to start; [`run`] sets its directory, streams and group.
    ///
    /// ```
    /// use majordomus_cli::worker::{Adapter, Assignment, Program};
    /// let cmd = Program::new("e", "echo", &[]).command(&Assignment::new("x", "/tmp", "hi"));
    /// assert_eq!(cmd.get_program(), "echo");
    /// ```
    fn command(&self, assignment: &Assignment) -> Command;
}

/// An adapter that runs one program: a provider's declared invocation, or a fixture's.
/// `{prompt}` in an argument is the prompt; with none the prompt is appended last.
///
/// ```
/// use majordomus_cli::worker::{Adapter, Assignment, Program};
/// let p = Program::new("echo", "echo", &["say"]);
/// assert!(p.available().is_ok());
/// let args: Vec<_> = p.command(&Assignment::new("x", "/tmp", "hi")).get_args()
///     .map(|a| a.to_string_lossy().into_owned()).collect();
/// assert_eq!(args, ["say", "hi"]);
/// assert!(Program::new("x", "no-such-program-here", &[]).available().unwrap_err().contains("not on PATH"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    id: String,
    program: String,
    args: Vec<String>,
}

impl Program {
    /// An adapter called `id` that runs `program` with `args`, the prompt where an argument
    /// says `{prompt}`, else last.
    ///
    /// ```
    /// use majordomus_cli::worker::{Adapter, Program};
    /// assert_eq!(Program::new("p", "sh", &["-c"]).id(), "p");
    /// ```
    pub fn new(id: &str, program: &str, args: &[&str]) -> Self {
        Program {
            id: id.into(),
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn declared(id: &str, d: &WorkerDeclaration) -> Self {
        Program {
            id: id.into(),
            program: d.program.clone(),
            args: d.args.clone(),
        }
    }
}

impl Adapter for Program {
    fn id(&self) -> &str {
        &self.id
    }

    fn available(&self) -> Result<(), String> {
        resolve(&self.program)
            .map(|_| ())
            .ok_or_else(|| format!("`{}` is not on PATH here", self.program))
    }

    fn command(&self, assignment: &Assignment) -> Command {
        let mut cmd = Command::new(&self.program);
        let mut placed = false;
        for a in &self.args {
            if a.contains("{prompt}") {
                placed = true;
                cmd.arg(a.replace("{prompt}", &assignment.prompt));
            } else {
                cmd.arg(a);
            }
        }
        if !placed {
            cmd.arg(&assignment.prompt);
        }
        cmd
    }
}

/// The adapter a node asked for work with: an id declared in `share/providers.yaml`
/// (`declared`), or a path to a program that speaks `stream-json` (a fixture). The reason
/// when the spec names neither.
///
/// ```
/// use majordomus_cli::worker::{select, Adapter};
/// assert_eq!(select("/opt/fixture/worker.sh", &Default::default()).unwrap().id(), "/opt/fixture/worker.sh");
/// assert!(select("claude-code", &Default::default()).is_err(), "declared nowhere here");
/// ```
pub fn select(
    spec: &str,
    declared: &BTreeMap<String, WorkerDeclaration>,
) -> Result<Program, String> {
    let spec = spec.trim();
    if let Some(d) = declared.get(spec) {
        return Ok(Program::declared(spec, d));
    }
    if spec.contains('/') {
        return Ok(Program::new(spec, spec, &[]));
    }
    let known: Vec<&str> = declared.keys().map(String::as_str).collect();
    Err(format!(
        "MAJORDOMUS_WORKER_ADAPTER names {spec}, which is neither an adapter share/providers.yaml declares ({}) nor a path to a program",
        if known.is_empty() { "none".to_string() } else { known.join(", ") }
    ))
}

/// The values of this node's credential variables, which no line a worker writes may carry
/// into an event: every variable whose name says it holds a secret ([`names_a_credential`])
/// with a value of at least eight characters, longest first.
///
/// ```
/// use majordomus_cli::worker::secrets_of;
/// let env = vec![("GH_TOKEN".to_string(), "ghp_0123456789".to_string()),
///     ("HOME".to_string(), "/home/someone".to_string()), ("AWS_KEY".to_string(), "short".to_string())];
/// assert_eq!(secrets_of(env), ["ghp_0123456789"]);
/// ```
pub fn secrets_of(env: impl IntoIterator<Item = (String, String)>) -> Vec<String> {
    // longest first, so that a secret holding a shorter one is scrubbed whole
    let held: std::collections::BTreeSet<(std::cmp::Reverse<usize>, String)> = env
        .into_iter()
        .filter(|(name, value)| value.len() >= 8 && names_a_credential(name))
        .map(|(_, value)| (std::cmp::Reverse(value.len()), value))
        .collect();
    held.into_iter().map(|(_, value)| value).collect()
}

/// `line` with every secret replaced by [`SCRUBBED`].
///
/// ```
/// use majordomus_cli::worker::{scrub, SCRUBBED};
/// assert_eq!(scrub("token=abcdefgh!", &["abcdefgh".into()]), format!("token={SCRUBBED}!"));
/// ```
pub fn scrub(line: &str, secrets: &[String]) -> String {
    secrets.iter().fold(line.to_string(), |text, s| {
        text.replace(s.as_str(), SCRUBBED)
    })
}

/// How a worker's run ended: the only thing the run reads about the worker before it
/// validates, and what its failure names when it does not validate at all.
///
/// ```
/// use majordomus_cli::worker::Outcome;
/// assert!(Outcome::Succeeded.ok());
/// let b = Outcome::BoundReached { bound: "tokens".into(), used: 12, limit: 10 };
/// assert!(!b.ok());
/// assert_eq!(b.to_string(), "the worker reached its tokens bound (12 of 10) and was stopped");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It exited 0.
    Succeeded,
    /// It exited otherwise; `None` when a signal ended it.
    Failed {
        /// Its exit code.
        exit: Option<i32>,
    },
    /// The deadline ended it.
    TimedOut,
    /// The execution was cancelled.
    Cancelled,
    /// Its reported usage reached a bound, and it was stopped.
    BoundReached {
        /// `tokens` or `cost`.
        bound: String,
        /// What it had used.
        used: u64,
        /// The bound.
        limit: u64,
    },
}

impl Outcome {
    /// Did the worker exit 0? A timeout, a cancellation, a bound and a signal are never
    /// success, whatever the worker wrote before it was stopped.
    ///
    /// ```
    /// use majordomus_cli::worker::Outcome;
    /// assert!(Outcome::Succeeded.ok() && !Outcome::TimedOut.ok());
    /// ```
    pub fn ok(&self) -> bool {
        matches!(self, Outcome::Succeeded)
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Outcome::Succeeded => write!(f, "the worker succeeded"),
            Outcome::Failed { exit: Some(code) } => write!(f, "the worker exited {code}"),
            Outcome::Failed { exit: None } => write!(f, "the worker was ended by a signal"),
            Outcome::TimedOut => write!(f, "the worker ran past its deadline and was stopped"),
            Outcome::Cancelled => write!(f, "the execution was cancelled and the worker stopped"),
            Outcome::BoundReached { bound, used, limit } => write!(
                f,
                "the worker reached its {bound} bound ({used} of {limit}) and was stopped"
            ),
        }
    }
}

/// How long a run waits, once its program has ended or been stopped, for its readers to
/// reach the end of its pipes. A pipe still open after that is held by a process that left
/// the program's group, and is abandoned to it: the run answers anyway.
const GRACE: Duration = Duration::from_secs(2);

/// What a driven program wrote, as a run keeps it: the SHA-256 of every line, scrubbed, one
/// after another with a newline between them, and the last line. Nothing else is kept, so a
/// program that writes without end costs a run no memory.
struct Written {
    digest: sha2::Sha256,
    lines: usize,
    last: Option<String>,
}

impl Written {
    fn new() -> Self {
        Written {
            digest: <sha2::Sha256 as sha2::Digest>::new(),
            lines: 0,
            last: None,
        }
    }

    fn take(&mut self, line: String) {
        use sha2::Digest;
        if self.lines > 0 {
            self.digest.update(b"\n");
        }
        self.digest.update(line.as_bytes());
        self.lines += 1;
        self.last = Some(line);
    }

    /// The hex SHA-256 of the lines joined by newlines: what
    /// `crate::policy::sha256_hex(&lines.join("\n"))` gives.
    fn sha256_hex(self) -> String {
        use sha2::Digest;
        format!("{:x}", self.digest.finalize())
    }
}

/// Join every reader that ends within `grace`, and abandon the rest: a reader still blocked
/// on a pipe some process outside the group holds open is left to that process.
fn join_within(readers: Vec<std::thread::JoinHandle<()>>, grace: Duration) {
    let until = Instant::now() + grace;
    while readers.iter().any(|r| !r.is_finished()) && Instant::now() < until {
        std::thread::sleep(POLL);
    }
    for reader in readers.into_iter().filter(|r| r.is_finished()) {
        let _ = reader.join();
    }
}

/// One line of a program's output, as bytes up to a newline, read whatever its encoding: a
/// byte sequence that is not UTF-8 is replaced, never a reason to stop reading (a reader that
/// stopped would leave the program to die of SIGPIPE on its next write).
fn read_lines(reader: impl Read, mut each: impl FnMut(String) -> bool) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                    buf.pop();
                }
                if !each(String::from_utf8_lossy(&buf).into_owned()) {
                    return;
                }
            }
        }
    }
}

/// Run `cmd` in `dir` with no stdin, streaming every line it writes, scrubbed, into
/// `progress`, and asking `on_line` of each line of standard output whether to stop. Ends
/// when the program exits, at `deadline`, on cancellation or when `on_line` answers an
/// outcome; in the last three cases the whole group is stopped first, and once the program
/// has exited its group is stopped too, so that nothing it left running holds its pipes.
/// What it wrote is returned as a digest and its last line. An error is a program that could
/// not start.
#[allow(clippy::too_many_arguments)]
fn drive(
    cmd: &mut Command,
    dir: &Path,
    deadline: Duration,
    progress: &Progress,
    secrets: &[String],
    named_in: Option<&Path>,
    mut on_line: impl FnMut(&str) -> Option<Outcome>,
) -> Result<(Outcome, Written), String> {
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, _group) = crate::process::spawn_group(cmd).map_err(|e| e.to_string())?;
    // named while it runs, so that the server after this one can stop it if this one is
    // killed (I4885); a file that cannot be written is said, and the run goes on
    let named = named_in.filter(|file| {
        crate::execution::WorkerRecord::of(child.id(), dir)
            .write(file)
            .inspect_err(|e| {
                tracing::warn!(file = %file.display(), "the worker could not be named: {e}");
            })
            .is_ok()
    });
    let (tx, rx) = std::sync::mpsc::channel::<(LogStream, String)>();
    let mut readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|s| (LogStream::Stdout, Box::new(s) as Box<dyn Read + Send>)),
        child
            .stderr
            .take()
            .map(|s| (LogStream::Stderr, Box::new(s) as Box<dyn Read + Send>)),
    ]
    .into_iter()
    .flatten()
    .map(|(stream, reader)| {
        let tx = tx.clone();
        // a receiver that is gone ends the reader: nobody is listening any more
        std::thread::spawn(move || read_lines(reader, |line| tx.send((stream, line)).is_ok()))
    })
    .collect();
    drop(tx);
    let mut written = Written::new();
    let mut take = |stream: LogStream, line: String, written: &mut Written| {
        let clean = scrub(&line, secrets);
        progress.stream(stream, &clean);
        written.take(clean);
        if stream == LogStream::Stdout {
            on_line(&line)
        } else {
            None
        }
    };
    let started = Instant::now();
    let ended = 'run: loop {
        // a wait that cannot be asked is asked again, until the deadline ends the run; once the
        // program exited, whatever it left running in its group is stopped and its readers are
        // let finish, so that every line it wrote is taken below, and a bound its last line
        // reaches still counts
        let exited = match child.try_wait() {
            Ok(Some(status)) if status.success() => Some(Outcome::Succeeded),
            Ok(Some(status)) => Some(Outcome::Failed {
                exit: status.code(),
            }),
            _ => None,
        };
        if exited.is_some() {
            crate::process::kill_group(&mut child);
            join_within(std::mem::take(&mut readers), GRACE);
        }
        while let Ok((stream, line)) = rx.try_recv() {
            if let Some(stop) = take(stream, line, &mut written) {
                crate::process::kill_group(&mut child);
                break 'run stop;
            }
        }
        if let Some(outcome) = exited {
            break outcome;
        }
        let stop = if progress.cancelled() {
            Some(Outcome::Cancelled)
        } else if started.elapsed() >= deadline {
            Some(Outcome::TimedOut)
        } else {
            None
        };
        if let Some(outcome) = stop {
            crate::process::kill_group(&mut child);
            break outcome;
        }
        std::thread::sleep(POLL);
    };
    // a stopped program's readers end with its group; what they took after the stop is
    // dropped, and a reader a process outside the group still holds is abandoned to it
    join_within(readers, GRACE);
    if let Some(file) = named {
        let _ = std::fs::remove_file(file);
    }
    Ok((ended, written))
}

/// The provider credentials an adapter may keep: the key of the provider it runs, which it
/// cannot work without. Every other credential variable of the node is withheld from it.
pub const ADAPTER_CREDENTIALS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

/// Whether a variable's name says it holds a credential: `TOKEN`, `SECRET`, `PASSWORD`,
/// `PASSWD`, `CREDENTIAL`, `API_KEY`, `PRIVATE_KEY`, `AUTH`, or a name ending `_KEY`.
///
/// ```
/// use majordomus_cli::worker::names_a_credential;
/// assert!(names_a_credential("GH_TOKEN") && names_a_credential("aws_secret_key"));
/// assert!(!names_a_credential("HOME"));
/// ```
pub fn names_a_credential(name: &str) -> bool {
    const SAYS_SECRET: &[&str] = &[
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "CREDENTIAL",
        "API_KEY",
        "PRIVATE_KEY",
        "AUTH",
    ];
    let name = name.to_ascii_uppercase();
    SAYS_SECRET.iter().any(|s| name.contains(s)) || name.ends_with("_KEY")
}

/// Withhold from `cmd` every credential variable it would inherit or was given, except the
/// ones `keep` names: the forge's credentials (`MAJORDOMUS_FORGE_TOKEN`, `GH_TOKEN`,
/// `GITHUB_TOKEN`) reach only the push, never the worker or the validation it is judged by.
/// Answers the names withheld.
///
/// ```
/// use majordomus_cli::worker::withhold_credentials;
/// let mut cmd = std::process::Command::new("true");
/// cmd.env("GH_TOKEN", "x").env("ANTHROPIC_API_KEY", "y");
/// let withheld = withhold_credentials(&mut cmd, &["ANTHROPIC_API_KEY"]);
/// assert!(withheld.contains(&"GH_TOKEN".to_string()));
/// assert!(!withheld.contains(&"ANTHROPIC_API_KEY".to_string()));
/// ```
pub fn withhold_credentials(cmd: &mut Command, keep: &[&str]) -> Vec<String> {
    let given: Vec<std::ffi::OsString> = cmd
        .get_envs()
        .filter(|(_, value)| value.is_some())
        .map(|(name, _)| name.to_os_string())
        .collect();
    let names: std::collections::BTreeSet<String> = std::env::vars_os()
        .map(|(name, _)| name)
        .chain(given)
        .filter_map(|name| name.into_string().ok())
        .filter(|name| names_a_credential(name) && !keep.contains(&name.as_str()))
        .collect();
    for name in &names {
        cmd.env_remove(name);
    }
    names.into_iter().collect()
}

/// Run an adapter for an assignment: the worker's run, with its usage held to the
/// assignment's bounds. The node's environment is the child's, less every credential but the
/// provider's own ([`ADAPTER_CREDENTIALS`], [`withhold_credentials`]), with the execution's id
/// and the bounds added (`MAJORDOMUS_EXECUTION_ID`, `MAJORDOMUS_RUN_MAX_TOKENS`,
/// `MAJORDOMUS_RUN_MAX_COST_CENTS`) so an adapter that can bound itself does too. The tokens
/// are counted on every line ([`Meter`]); the cost only when the adapter's final line reports
/// it, so a cost bound is judged after the fact.
///
/// ```
/// use majordomus_cli::execution::Progress;
/// use majordomus_cli::worker::{run, Assignment, Outcome, Program};
/// let dir = tempfile::tempdir().unwrap();
/// let echo = Program::new("echo", "echo", &[]);
/// let (outcome, usage) = run(&echo, &Assignment::new("x", dir.path(), "one"), &Progress::silent(), &[]).unwrap();
/// assert_eq!((outcome, usage.tokens), (Outcome::Succeeded, 0));
/// ```
pub fn run(
    adapter: &dyn Adapter,
    assignment: &Assignment,
    progress: &Progress,
    secrets: &[String],
) -> Result<(Outcome, Usage), String> {
    let mut cmd = adapter.command(assignment);
    withhold_credentials(&mut cmd, ADAPTER_CREDENTIALS);
    cmd.env("MAJORDOMUS_EXECUTION_ID", &assignment.execution);
    if let Some(t) = assignment.bounds.max_tokens {
        cmd.env("MAJORDOMUS_RUN_MAX_TOKENS", t.to_string());
    }
    if let Some(c) = assignment.bounds.max_cost_cents {
        cmd.env("MAJORDOMUS_RUN_MAX_COST_CENTS", c.to_string());
    }
    let mut meter = Meter::default();
    let bounds = assignment.bounds;
    let (outcome, _) = drive(
        &mut cmd,
        &assignment.worktree,
        assignment.deadline,
        progress,
        secrets,
        assignment.named_in.as_deref(),
        |line| {
            meter.read(line);
            meter
                .usage()
                .reached(&bounds)
                .map(|(bound, used, limit)| Outcome::BoundReached {
                    bound: bound.to_string(),
                    used,
                    limit,
                })
        },
    )
    .map_err(|e| format!("{}: {e}", adapter.id()))?;
    Ok((outcome, meter.usage()))
}

/// One validation command run as evidence: what ran, at which commit, how it ended, and the
/// SHA-256 of its scrubbed output.
///
/// ```
/// use majordomus_cli::worker::Check;
/// let c = Check { command: "true".into(), commit: None, exit: Some(0), ok: true, elapsed_ms: 1, output_sha256: "e3".into() };
/// assert_eq!(serde_json::to_value(&c).unwrap()["ok"], true);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "EvidenceCheck")]
pub struct Check {
    /// The command, as the issue's `validation` declares it.
    pub command: String,
    /// The commit of the worktree it ran at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Its exit code; `None` when it was stopped or could not start.
    pub exit: Option<i32>,
    /// Whether it exited 0.
    pub ok: bool,
    /// How long it took.
    pub elapsed_ms: u64,
    /// The SHA-256 of what it wrote, scrubbed, one line after another.
    pub output_sha256: String,
}

/// The commit `dir` is at, when git can say.
fn head_of(dir: &Path) -> Option<String> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Run each validation command in `worktree` with `sh -c`, one after another, each within
/// what is left of `deadline`, and answer one [`Check`] per command: the run's evidence. A
/// command that fails does not stop the rest, so the evidence names every one. No command
/// inherits a credential of the node ([`withhold_credentials`]): what the worker wrote is run
/// here, and only the push is given the forge's.
///
/// ```
/// use majordomus_cli::execution::Progress;
/// let dir = tempfile::tempdir().unwrap();
/// let checks = majordomus_cli::worker::validate(dir.path(), &["true".into(), "exit 3".into()],
///     std::time::Duration::from_secs(30), &Progress::silent(), &[]);
/// assert_eq!(checks.iter().map(|c| (c.ok, c.exit)).collect::<Vec<_>>(), [(true, Some(0)), (false, Some(3))]);
/// ```
pub fn validate(
    worktree: &Path,
    commands: &[String],
    deadline: Duration,
    progress: &Progress,
    secrets: &[String],
) -> Vec<Check> {
    let until = Instant::now() + deadline;
    commands
        .iter()
        .map(|command| {
            let started = Instant::now();
            let commit = head_of(worktree);
            let left = until.saturating_duration_since(started);
            let mut cmd = Command::new("sh");
            cmd.args(["-c", command]);
            withhold_credentials(&mut cmd, &[]);
            let (exit, output_sha256) =
                match drive(&mut cmd, worktree, left, progress, secrets, None, |_| None) {
                    Ok((Outcome::Failed { exit }, written)) => (exit, written.sha256_hex()),
                    Ok((Outcome::Succeeded, written)) => (Some(0), written.sha256_hex()),
                    Ok((_, written)) => (None, written.sha256_hex()),
                    Err(e) => (None, crate::policy::sha256_hex(&e)),
                };
            Check {
                command: command.clone(),
                commit,
                exit,
                ok: exit == Some(0),
                elapsed_ms: started.elapsed().as_millis() as u64,
                output_sha256,
            }
        })
        .collect()
}

/// What a push left on the forge: the remote, the branch and the commit it holds now.
///
/// ```
/// use majordomus_cli::worker::Pushed;
/// let p = Pushed { remote: "origin".into(), branch: "feature/I1-x".into(), commit: "abc".into() };
/// assert_eq!(serde_json::to_value(&p).unwrap()["branch"], "feature/I1-x");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PushedBranch")]
pub struct Pushed {
    /// The remote it was pushed to, by name (never its URL, which may carry a credential).
    pub remote: String,
    /// The branch.
    pub branch: String,
    /// The commit the branch holds there now.
    pub commit: String,
}

/// Push `branch` from `worktree` to `remote`, fast-forward only, through git and whatever
/// credential the node's environment and git configuration hold. The output is streamed
/// scrubbed; the reason when the push is refused. Nothing is sent when a commit the remote
/// does not have yet carries the value of one of the node's credentials (`secrets`), in its
/// changes or its message.
///
/// ```
/// use majordomus_cli::execution::Progress;
/// let dir = tempfile::tempdir().unwrap();
/// let refused = majordomus_cli::worker::push(dir.path(), "origin", "b",
///     std::time::Duration::from_secs(30), &Progress::silent(), &[]).unwrap_err();
/// assert!(refused.contains("push"), "{refused}");
/// ```
pub fn push(
    worktree: &Path,
    remote: &str,
    branch: &str,
    deadline: Duration,
    progress: &Progress,
    secrets: &[String],
) -> Result<Pushed, String> {
    let started = Instant::now();
    if let Some(why) = carries_a_credential(worktree, remote, deadline, secrets) {
        return Err(format!(
            "the push of {branch} to {remote} was refused before it was sent: {why}"
        ));
    }
    let mut cmd = Command::new("git");
    cmd.args(["push", remote, &format!("HEAD:refs/heads/{branch}")]);
    let left = deadline.saturating_sub(started.elapsed());
    let (outcome, written) = drive(&mut cmd, worktree, left, progress, secrets, None, |_| None)?;
    if !outcome.ok() {
        return Err(format!(
            "the push of {branch} to {remote} did not succeed ({outcome}): {}",
            written.last.as_deref().unwrap_or("git said nothing")
        ));
    }
    Ok(Pushed {
        remote: remote.to_string(),
        branch: branch.to_string(),
        commit: head_of(worktree).unwrap_or_default(),
    })
}

/// Whether what a worker left in `worktree` is committed work of its own: no tracked change
/// left uncommitted (an untracked file, a worker's pid file say, is not the work), and at
/// least one commit the remote's trunk (`origin/HEAD`, else `origin/master`, else
/// `origin/main`) does not hold. The reason otherwise, because validation records the commit
/// it ran at: an uncommitted change would be validated under a commit that does not carry it,
/// and a branch with no commit of its own would be pushed and delivered as an empty change.
///
/// ```
/// let dir = tempfile::tempdir().unwrap();
/// let refused = majordomus_cli::worker::committed(dir.path()).unwrap_err();
/// assert!(refused.contains("not a git worktree"), "{refused}");
/// ```
pub fn committed(worktree: &Path) -> Result<(), String> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            // the end only: a porcelain line starts with its status column, often a space
            .map(|o| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
    };
    let changed = git(&["status", "--porcelain", "--untracked-files=no"])
        .ok_or_else(|| format!("{} is not a git worktree", worktree.display()))?;
    if !changed.is_empty() {
        let paths: Vec<&str> = changed.lines().map(|l| l.get(3..).unwrap_or(l)).collect();
        return Err(format!(
            "the worker left {} tracked change(s) uncommitted ({})",
            paths.len(),
            paths.join(", ")
        ));
    }
    let trunk = ["origin/HEAD", "origin/master", "origin/main"]
        .into_iter()
        .find(|t| {
            git(&[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{t}^{{commit}}"),
            ])
            .is_some()
        })
        .ok_or("the worktree's remote has no trunk to compare the work with")?;
    let own = git(&["rev-list", "--count", &format!("{trunk}..HEAD")])
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0);
    if own == 0 {
        return Err(format!("the worker committed nothing beyond {trunk}"));
    }
    Ok(())
}

/// Why the commits `worktree` would push to `remote` may not leave this node, if they may
/// not: one of them carries the value of a credential in `secrets`, in a change or a message,
/// or what they carry could not be read within `deadline` (a push that cannot be checked is
/// not sent). The commits are the ones no ref of `remote` already holds.
fn carries_a_credential(
    worktree: &Path,
    remote: &str,
    deadline: Duration,
    secrets: &[String],
) -> Option<String> {
    if secrets.is_empty() {
        return None;
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(worktree)
        .args(["log", "-p", "--no-color", "--no-ext-diff", "HEAD", "--not"])
        .arg(format!("--remotes={remote}"));
    withhold_credentials(&mut cmd, &[]);
    let read = crate::process::run_bounded(&mut cmd, deadline, POLL);
    let text = match read {
        Ok(crate::process::Bounded {
            status: Some(status),
            stdout,
            ..
        }) if status.success() => stdout,
        // nothing to read the commits of is not a leak: the push itself says why it fails
        Ok(crate::process::Bounded {
            status: Some(_), ..
        })
        | Err(_) => return None,
        Ok(_) => {
            return Some("what it would push could not be read within its deadline".to_string())
        }
    };
    if secrets.iter().any(|s| contains(&text, s.as_bytes())) {
        Some(
            "a commit it would push carries the value of one of this node's credential variables"
                .to_string(),
        )
    } else {
        None
    }
}

/// Whether `needle` occurs in `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// The program's path: itself when it names a path, else the first match on `PATH`.
fn resolve(program: &str) -> Option<PathBuf> {
    let candidate = Path::new(program);
    if candidate.components().count() > 1 {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(program))
            .find(|p| p.is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Program {
        Program::new("fixture", "sh", &["-c", script])
    }

    #[test]
    fn a_declared_adapter_is_selected_by_its_id_and_its_prompt_is_placed() {
        let mut declared = BTreeMap::new();
        declared.insert(
            "claude-code".to_string(),
            WorkerDeclaration {
                program: "claude".into(),
                args: vec!["-p".into(), "{prompt}".into(), "--verbose".into()],
                usage: "stream-json".into(),
                evidence: "e".into(),
            },
        );
        let a = select(" claude-code ", &declared).unwrap();
        let cmd = a.command(&Assignment::new("x", "/w", "do it"));
        assert_eq!(cmd.get_program(), "claude");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["-p", "do it", "--verbose"]
        );
        let none = select("codex", &declared).unwrap_err();
        assert!(none.contains("(claude-code)"), "{none}");
        assert!(select("codex", &BTreeMap::new())
            .unwrap_err()
            .contains("(none)"));
        assert!(Program::new("p", "/no/such/file", &[]).available().is_err());
    }

    #[test]
    fn the_distribution_declares_a_claude_code_worker_and_a_bad_file_is_named() {
        let share = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../share");
        let declared = crate::share::worker_declarations(&share).unwrap();
        assert_eq!(declared["claude-code"].program, "claude");
        assert_eq!(declared["claude-code"].usage, "stream-json");
        // the run's prompt asks the worker to test and commit; a headless run refuses every
        // command it is not allowed, so the declaration allows exactly those (I4881)
        let args = declared["claude-code"].args.join(" ");
        for allowed in [
            "Bash(git add:*)",
            "Bash(git commit:*)",
            "Bash(cargo test:*)",
            // this repository's commit hook refuses stale derived data (I3309)
            "Bash(scripts/derive:*)",
            "Bash(majordomus offload derive:*)",
        ] {
            assert!(
                args.contains(allowed),
                "the worker may not run {allowed}: {args}"
            );
        }
        assert!(!args.contains("bypassPermissions"), "{args}");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("providers.yaml"),
            "providers:\n  x:\n    worker:\n      nonsense: 1\n",
        )
        .unwrap();
        let bad = crate::share::worker_declarations(dir.path()).unwrap_err();
        assert!(bad.contains("providers.yaml"), "{bad}");
    }

    #[test]
    fn a_run_reaching_its_token_bound_is_stopped_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"for i in 1 2 3 4 5 6 7 8 9; do echo '{"type":"assistant","message":{"usage":{"input_tokens":40,"output_tokens":10}}}'; sleep 0.05; done; sleep 30"#;
        let a = Assignment::new("x", dir.path(), "").bounded(Bounds {
            max_tokens: Some(100),
            max_cost_cents: None,
        });
        let started = Instant::now();
        let (outcome, usage) = run(&sh(script), &a, &Progress::silent(), &[]).unwrap();
        assert_eq!(
            outcome,
            Outcome::BoundReached {
                bound: "tokens".into(),
                used: 100,
                limit: 100
            }
        );
        assert_eq!(usage.tokens, 100);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "stopped, not waited out"
        );
    }

    #[test]
    fn a_run_reaching_its_cost_bound_or_its_deadline_or_failing_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let cost = r#"echo '{"type":"result","total_cost_usd":0.5,"usage":{"input_tokens":1,"output_tokens":1}}'; sleep 30"#;
        let a = Assignment::new("x", dir.path(), "").bounded(Bounds {
            max_tokens: None,
            max_cost_cents: Some(50),
        });
        let (outcome, _) = run(&sh(cost), &a, &Progress::silent(), &[]).unwrap();
        assert_eq!(
            outcome.to_string(),
            "the worker reached its cost bound (50 of 50) and was stopped"
        );

        let slow = Assignment::new("x", dir.path(), "").within(Duration::from_millis(200));
        let (outcome, _) = run(&sh("sleep 30"), &slow, &Progress::silent(), &[]).unwrap();
        assert_eq!(outcome, Outcome::TimedOut);
        assert_eq!(
            outcome.to_string(),
            "the worker ran past its deadline and was stopped"
        );

        let (outcome, _) = run(
            &sh("echo not json; exit 4"),
            &Assignment::new("x", dir.path(), ""),
            &Progress::silent(),
            &[],
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Failed { exit: Some(4) });
        assert_eq!(outcome.to_string(), "the worker exited 4");
        assert_eq!(
            Outcome::Failed { exit: None }.to_string(),
            "the worker was ended by a signal"
        );
        assert_eq!(Outcome::Succeeded.to_string(), "the worker succeeded");
        assert_eq!(
            Outcome::Cancelled.to_string(),
            "the execution was cancelled and the worker stopped"
        );

        let missing = Program::new("gone", "/no/such/program", &[]);
        let err = run(
            &missing,
            &Assignment::new("x", dir.path(), ""),
            &Progress::silent(),
            &[],
        )
        .unwrap_err();
        assert!(err.starts_with("gone: "), "{err}");
    }

    #[test]
    fn a_run_whose_last_line_reaches_the_bound_after_it_exits_still_reports_the_bound() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"echo '{"type":"assistant","message":{"usage":{"input_tokens":9,"output_tokens":9}}}'"#;
        let a = Assignment::new("x", dir.path(), "").bounded(Bounds {
            max_tokens: Some(10),
            max_cost_cents: None,
        });
        let (outcome, _) = run(&sh(script), &a, &Progress::silent(), &[]).unwrap();
        assert!(
            matches!(outcome, Outcome::BoundReached { .. }),
            "{outcome:?}"
        );
    }

    #[test]
    fn a_cancelled_execution_stops_its_worker() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let store = Arc::new(crate::execution::ExecutionStore::new(Default::default()));
        let id = crate::execution::ExecutionId::fresh();
        let cancel = Arc::new(AtomicBool::new(true));
        let progress = Progress::reporting(store, id, cancel);
        let dir = tempfile::tempdir().unwrap();
        let (outcome, _) = run(
            &sh("sleep 30"),
            &Assignment::new("x", dir.path(), ""),
            &progress,
            &[],
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Cancelled);
    }

    /// The worker is named while it runs, by the exact pid of its group's leader, and the
    /// name goes when the run is over (I4885); a name that cannot be written stops nothing.
    #[test]
    fn a_worker_is_named_while_it_runs_and_not_after() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.worker.pid");
        let script = format!("sleep 0.3; cat '{}'; echo; echo $$", file.display());
        let (store, id, progress) = reporting();
        let mut cmd = sh(&script).command(&Assignment::new("x", dir.path(), ""));
        let (outcome, _) = drive(
            &mut cmd,
            dir.path(),
            Duration::from_secs(30),
            &progress,
            &[],
            Some(&file),
            |_| None,
        )
        .unwrap();
        let lines: Vec<String> = store
            .events(&id, 0, 1000)
            .unwrap()
            .events
            .iter()
            .filter_map(|e| match &e.payload {
                crate::execution::EventPayload::Log { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect();
        assert!(outcome.ok(), "{lines:?}");
        let named: crate::execution::WorkerRecord = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(
            named.pid.to_string(),
            lines[1],
            "the leader, by its exact pid"
        );
        assert!(!file.exists(), "removed once the run is over");
        // a file that cannot be written: said, and the run goes on
        let nowhere = dir.path().join("missing").join("x.worker.pid");
        let (outcome, _) = run(
            &sh("true"),
            &Assignment::new("x", dir.path(), "").named_in(&nowhere),
            &Progress::silent(),
            &[],
        )
        .unwrap();
        assert!(outcome.ok());
        assert!(!nowhere.exists());
    }

    #[test]
    fn a_line_carrying_a_credential_is_scrubbed_before_it_is_an_event() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let store = Arc::new(crate::execution::ExecutionStore::new(Default::default()));
        let id = crate::execution::ExecutionId::fresh();
        store
            .create_once(
                id.clone(),
                crate::execution::Seed {
                    capability: "c",
                    title: "t",
                    input: serde_json::json!({}),
                    cancellable: true,
                    actor: crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                    repository: crate::execution::RepositoryRef {
                        name: "r".into(),
                        id: "r".into(),
                        branch: None,
                    },
                },
                None,
            )
            .unwrap();
        let progress = Progress::reporting(
            Arc::clone(&store),
            id.clone(),
            Arc::new(AtomicBool::new(false)),
        );
        let dir = tempfile::tempdir().unwrap();
        let secrets = secrets_of([(
            "PLANTED_TOKEN".to_string(),
            "planted-secret-1234".to_string(),
        )]);
        let (outcome, _) = run(
            &sh("echo the token is planted-secret-1234; echo again planted-secret-1234 >&2"),
            &Assignment::new("x", dir.path(), ""),
            &progress,
            &secrets,
        )
        .unwrap();
        assert!(outcome.ok());
        let events: String = store
            .events(&id, 0, 100)
            .unwrap()
            .events
            .iter()
            .map(|e| serde_json::to_string(&**e).unwrap())
            .collect();
        assert!(!events.contains("planted-secret-1234"), "{events}");
        assert!(events.contains(SCRUBBED), "{events}");
    }

    #[test]
    fn a_program_is_found_on_path_and_a_worktree_that_is_not_there_runs_nothing() {
        assert!(Program::new("sh", "sh", &[]).available().is_ok());
        assert!(Program::new("x", "no-such-program-4881", &[])
            .available()
            .is_err());
        let gone = Path::new("/no/such/worktree-4881");
        let checks = validate(
            gone,
            &["true".into()],
            Duration::from_secs(5),
            &Progress::silent(),
            &[],
        );
        assert_eq!((checks[0].ok, checks[0].exit), (false, None));
        let refused = push(
            gone,
            "origin",
            "b",
            Duration::from_secs(5),
            &Progress::silent(),
            &[],
        )
        .unwrap_err();
        assert!(!refused.is_empty());
        let dir = tempfile::tempdir().unwrap();
        assert!(crate::share::worker_declarations(dir.path())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn usage_ignores_what_it_cannot_read() {
        let mut u = Usage::default();
        u.read("not json");
        u.read(r#"{"type":"system"}"#);
        u.read(r#"{"type":"assistant","message":{}}"#);
        u.read(r#"{"type":"result"}"#);
        assert_eq!(u, Usage::default());
    }

    #[test]
    fn validation_and_push_record_what_happened() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("wt");
        let bare = dir.path().join("forge.git");
        let git = |cwd: &Path, args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(cwd)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        std::fs::create_dir_all(&root).unwrap();
        git(dir.path(), &["init", "-q", "--bare", "forge.git"]);
        git(&root, &["init", "-q"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        let checks = validate(
            &root,
            &["echo ok".into(), "sleep 30".into()],
            Duration::from_millis(500),
            &Progress::silent(),
            &[],
        );
        assert!(checks[0].ok && checks[0].commit.is_some());
        assert_eq!(
            (checks[1].ok, checks[1].exit),
            (false, None),
            "stopped at the deadline"
        );
        let pushed = push(
            &root,
            "origin",
            "feature/I1-x",
            Duration::from_secs(30),
            &Progress::silent(),
            &[],
        )
        .unwrap();
        assert_eq!(pushed.commit, checks[0].commit.clone().unwrap());
        let refused = push(
            &root,
            "nowhere",
            "b",
            Duration::from_secs(30),
            &Progress::silent(),
            &[],
        )
        .unwrap_err();
        assert!(refused.contains("did not succeed"), "{refused}");
        assert_eq!(head_of(dir.path()), None);
    }

    /// A worker's exit is judged before its validation: nothing of its own, a change it left
    /// uncommitted, and a remote with no trunk are each refused with why; one commit beyond
    /// the trunk, with only an untracked file beside it, is the work.
    #[test]
    fn only_committed_work_beyond_the_trunk_is_validated() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("w");
        let git = |cwd: &Path, args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(cwd)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "master"]);
        std::fs::write(root.join("a.txt"), "1\n").unwrap();
        git(&root, &["add", "a.txt"]);
        git(&root, &["commit", "-q", "-m", "one"]);
        let none = committed(&root).unwrap_err();
        assert!(none.contains("no trunk"), "{none}");
        git(&root, &["update-ref", "refs/remotes/origin/master", "HEAD"]);
        let nothing = committed(&root).unwrap_err();
        assert!(
            nothing.contains("committed nothing beyond origin/master"),
            "{nothing}"
        );
        std::fs::write(root.join("a.txt"), "2\n").unwrap();
        let left = committed(&root).unwrap_err();
        assert!(
            left.contains("1 tracked change(s) uncommitted (a.txt)"),
            "{left}"
        );
        git(&root, &["commit", "-q", "-am", "two"]);
        std::fs::write(root.join("worker.pid"), "1\n").unwrap();
        assert_eq!(committed(&root), Ok(()));
    }

    /// A directory git does not know is refused as no worktree at all, before anything is
    /// asked of a trunk.
    #[test]
    fn a_directory_that_is_not_a_git_worktree_is_refused_as_such() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let refused = committed(&plain).unwrap_err();
        assert_eq!(
            refused,
            format!("{} is not a git worktree", plain.display())
        );
    }

    /// What a run wrote to its events, as one text: a store, an execution and a progress that
    /// reports into it.
    fn reporting() -> (
        std::sync::Arc<crate::execution::ExecutionStore>,
        crate::execution::ExecutionId,
        Progress,
    ) {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let store = Arc::new(crate::execution::ExecutionStore::new(Default::default()));
        let id = crate::execution::ExecutionId::fresh();
        store
            .create_once(
                id.clone(),
                crate::execution::Seed {
                    capability: "c",
                    title: "t",
                    input: serde_json::json!({}),
                    cancellable: true,
                    actor: crate::execution::Actor::of(crate::execution::ActorKind::Internal),
                    repository: crate::execution::RepositoryRef {
                        name: "r".into(),
                        id: "r".into(),
                        branch: None,
                    },
                },
                None,
            )
            .unwrap();
        let progress = Progress::reporting(
            Arc::clone(&store),
            id.clone(),
            Arc::new(AtomicBool::new(false)),
        );
        (store, id, progress)
    }

    fn written(
        store: &crate::execution::ExecutionStore,
        id: &crate::execution::ExecutionId,
    ) -> String {
        store
            .events(id, 0, 1000)
            .unwrap()
            .events
            .iter()
            .map(|e| serde_json::to_string(&**e).unwrap())
            .collect()
    }

    /// A worker that exits leaving a process of its group holding its standard output ends
    /// the run at once, and nothing of its group outlives the run: the run stops the group
    /// once its leader exits, rather than waiting for the pipe to close (it waited 300 s).
    #[cfg(unix)]
    #[test]
    fn a_worker_that_leaves_a_process_holding_its_output_is_stopped_with_its_group() {
        let dir = tempfile::tempdir().unwrap();
        let leader = dir.path().join("leader");
        let script = format!("echo $$ > '{}'; sleep 300 & echo started", leader.display());
        let started = Instant::now();
        let (outcome, _) = run(
            &sh(&script),
            &Assignment::new("x", dir.path(), ""),
            &Progress::silent(),
            &[],
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Succeeded);
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the run waited for its leftover process: {:?}",
            started.elapsed()
        );
        let pgid: libc::pid_t = std::fs::read_to_string(&leader)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut alive = true;
        for _ in 0..250 {
            // SAFETY: signal 0 sends nothing; it asks whether the group has a member
            alive = unsafe { libc::killpg(pgid, 0) } == 0;
            if !alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive, "a member of the group {pgid} outlived the run");
    }

    /// The worker and the validation never see the forge's credentials or any other
    /// credential variable of the node; the worker keeps its provider's key.
    #[test]
    fn the_worker_and_the_validation_inherit_no_forge_credential() {
        struct Leaky;
        impl Adapter for Leaky {
            fn id(&self) -> &str {
                "leaky"
            }
            fn available(&self) -> Result<(), String> {
                Ok(())
            }
            fn command(&self, _: &Assignment) -> Command {
                let mut cmd = Command::new("sh");
                cmd.args([
                    "-c",
                    "echo \"gh=${GH_TOKEN:-unset} forge=${MAJORDOMUS_FORGE_TOKEN:-unset} \
                     github=${GITHUB_TOKEN:-unset} provider=${ANTHROPIC_API_KEY:-unset}\"",
                ])
                .env("GH_TOKEN", "ghp_planted_4881_value")
                .env("MAJORDOMUS_FORGE_TOKEN", "forge-planted-4881-value")
                .env("GITHUB_TOKEN", "github-planted-4881-value")
                .env("ANTHROPIC_API_KEY", "sk-provider-4881-value");
                cmd
            }
        }
        assert!(Leaky.available().is_ok() && Leaky.id() == "leaky");
        let (store, id, progress) = reporting();
        let dir = tempfile::tempdir().unwrap();
        let (outcome, _) = run(
            &Leaky,
            &Assignment::new("x", dir.path(), ""),
            &progress,
            &[],
        )
        .unwrap();
        assert!(outcome.ok());
        let events = written(&store, &id);
        assert!(
            events.contains("gh=unset forge=unset github=unset provider=sk-provider-4881-value"),
            "{events}"
        );
        // a validation command inherits none of this process's credential variables
        std::env::set_var(
            "MAJORDOMUS_TEST_4881_VALIDATION_TOKEN",
            "planted-validation-4881",
        );
        let checks = validate(
            dir.path(),
            &["test -z \"$MAJORDOMUS_TEST_4881_VALIDATION_TOKEN\"".into()],
            Duration::from_secs(30),
            &Progress::silent(),
            &[],
        );
        std::env::remove_var("MAJORDOMUS_TEST_4881_VALIDATION_TOKEN");
        assert!(
            checks[0].ok,
            "the validation saw the credential: {checks:?}"
        );
        assert!(names_a_credential("aws_secret_key") && !names_a_credential("HOME"));
    }

    /// A branch whose commits carry the value of a credential is not pushed, and a push whose
    /// commits cannot be read in time is not sent either.
    #[test]
    fn a_push_whose_commits_carry_a_credential_is_refused_before_it_is_sent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("wt");
        let bare = dir.path().join("forge.git");
        let git = |cwd: &Path, args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(cwd)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        std::fs::create_dir_all(&root).unwrap();
        git(dir.path(), &["init", "-q", "--bare", "forge.git"]);
        git(&root, &["init", "-q"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        let secrets = vec!["planted-push-token-4881".to_string()];
        // nothing planted: the push goes
        push(
            &root,
            "origin",
            "feature/I1-clean",
            Duration::from_secs(30),
            &Progress::silent(),
            &secrets,
        )
        .unwrap();
        std::fs::write(root.join("leak.txt"), "token = planted-push-token-4881\n").unwrap();
        git(&root, &["add", "leak.txt"]);
        git(&root, &["commit", "-q", "-m", "two"]);
        let refused = push(
            &root,
            "origin",
            "feature/I1-leak",
            Duration::from_secs(30),
            &Progress::silent(),
            &secrets,
        )
        .unwrap_err();
        assert!(
            refused.contains("was refused before it was sent"),
            "{refused}"
        );
        assert!(!refused.contains("planted-push-token-4881"), "{refused}");
        let on_forge = Command::new("git")
            .arg("--git-dir")
            .arg(&bare)
            .args(["rev-parse", "--verify", "-q", "refs/heads/feature/I1-leak"])
            .status()
            .unwrap();
        assert!(!on_forge.success(), "the leaking branch reached the forge");
        let unread = push(
            &root,
            "origin",
            "feature/I1-late",
            Duration::ZERO,
            &Progress::silent(),
            &secrets,
        )
        .unwrap_err();
        assert!(unread.contains("could not be read"), "{unread}");
        // a worktree that is not there has nothing to read: the push says why it fails
        let gone = push(
            Path::new("/no/such/worktree-4881"),
            "origin",
            "b",
            Duration::from_secs(5),
            &Progress::silent(),
            &secrets,
        )
        .unwrap_err();
        assert!(!gone.contains("refused before"), "{gone}");
        assert!(!contains(b"abc", b"") && contains(b"abc", b"bc"));
    }

    /// One message written as several events is counted once, at its largest usage, with the
    /// prompt cache's tokens; the bound stops the run at the message that reaches it.
    #[test]
    fn usage_counts_each_message_once_with_its_cache_and_the_bound_stops_where_it_is_reached() {
        let dir = tempfile::tempdir().unwrap();
        let event = |id: &str, out: u64| {
            format!(
                r#"echo '{{"type":"assistant","message":{{"id":"{id}","usage":{{"input_tokens":10,"output_tokens":{out},"cache_creation_input_tokens":5,"cache_read_input_tokens":15}}}}}}'"#
            )
        };
        // m1: 40 tokens, written three times; m2: 40, twice; m3: 50
        let script = [
            event("m1", 10),
            event("m1", 10),
            event("m1", 10),
            event("m2", 10),
            event("m2", 10),
            event("m3", 20),
            "sleep 30".to_string(),
        ]
        .join("; ");
        let a = Assignment::new("x", dir.path(), "").bounded(Bounds {
            max_tokens: Some(100),
            max_cost_cents: None,
        });
        let (outcome, usage) = run(&sh(&script), &a, &Progress::silent(), &[]).unwrap();
        assert_eq!(
            outcome,
            Outcome::BoundReached {
                bound: "tokens".into(),
                used: 130,
                limit: 100
            }
        );
        assert_eq!(usage.tokens, 130);

        let mut m = Meter::default();
        m.read(r#"{"type":"assistant","message":{"id":"a","usage":{"input_tokens":1,"cache_read_input_tokens":9}}}"#);
        m.read(r#"{"type":"assistant","message":{"id":"a","usage":{"input_tokens":1,"cache_read_input_tokens":9}}}"#);
        m.read(r#"{"type":"assistant","message":{"usage":{"output_tokens":2}}}"#);
        m.read(r#"{"type":"result","total_cost_usd":0.011,"usage":{"input_tokens":3}}"#);
        m.read("not json");
        assert_eq!(
            m.usage(),
            Usage {
                tokens: 12,
                cost_cents: 2
            }
        );
        let mut u = Usage::default();
        u.read(r#"{"type":"assistant","message":{"usage":{"cache_creation_input_tokens":4}}}"#);
        assert_eq!(u.tokens, 4);
    }

    /// Output that is not UTF-8 is read on, replaced, rather than ending the reader and
    /// leaving the program to die of SIGPIPE; the evidence's digest is the one the joined
    /// lines give.
    #[test]
    fn output_that_is_not_utf8_is_read_on_and_the_digest_is_of_the_lines() {
        let dir = tempfile::tempdir().unwrap();
        let (outcome, _) = run(
            &sh("printf 'bad \\377 byte\\n'; sleep 0.3; i=0; while [ $i -lt 200 ]; do echo after $i; i=$((i+1)); done"),
            &Assignment::new("x", dir.path(), ""),
            &Progress::silent(),
            &[],
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Succeeded);
        let checks = validate(
            dir.path(),
            &["printf 'a\\nb\\r\\n'".into(), "true".into()],
            Duration::from_secs(30),
            &Progress::silent(),
            &[],
        );
        assert_eq!(checks[0].output_sha256, crate::policy::sha256_hex("a\nb"));
        assert_eq!(checks[1].output_sha256, crate::policy::sha256_hex(""));
    }
}
