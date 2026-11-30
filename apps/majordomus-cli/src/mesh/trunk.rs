//! A red on the trunk has one named carrier, and nobody else may land until it is paid
//! (I2709).
//!
//! On the night of 2026-10-13 the trunk was red three times in turn, and each time the
//! carrier was named by hand on the board and other landings were held only because the
//! release seat asked for it. Clause 8 of `project.an-expedited-landing-is-the-owners-word`
//! says a red on the trunk has one carrier; this module is what makes the board say who it
//! is and what makes `mesh.claim` hold the landing for it.
//!
//! Three things, each on a mechanism the mesh already had:
//!
//! - **The red is a journal event.** A session that reads a failed job in the trunk's
//!   validate run writes a `trunk_verdict` event (`red`, the commit, the run, the failed
//!   jobs). It is signed and replicated like a claim, and it outlives the session that read
//!   it: a red is a debt of the trunk, not of whoever noticed it.
//! - **The carrier is a claim.** The carrier is the session holding the live exclusive claim
//!   on [`CARRIER_SCOPE`]. Exclusive admission already makes it one session; a carrier that
//!   stops beating or closes stops holding it, so the seat falls vacant by itself and the
//!   next session may carry. Nobody declares the carrier: every fold reads it off the claims.
//! - **The landing is refused to anyone else.** While a red is unpaid, an exclusive claim
//!   that meets the landing seat ([`LANDING_SCOPE`]) is refused to every session but the
//!   carrier (or one that takes the carrier's claim in the same call while nobody carries).
//!
//! The debt is paid by a `green` verdict of a later trunk commit — one the writer's checkout
//! proves descends from the red one — or released by the carrier itself with a reason.
//!
//! ```
//! use std::sync::Arc;
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::journal::{ClaimMode, EventBody, Journal, StreamLiveness};
//! use majordomus_cli::mesh::state::fold;
//! use majordomus_cli::mesh::trunk::{TrunkWrite, CARRIER_SCOPE};
//!
//! let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
//!     "repo".into(), None).unwrap();
//! let red = TrunkWrite::red("a3a67a307e", Some("38470127001".into()), vec!["rust (3)".into()]);
//! j.append_own(red.event("s1")).unwrap();
//! j.append_own(EventBody::ClaimAcquired { claim: "c1".into(), session: "s1".into(),
//!     scope: vec![CARRIER_SCOPE.into()], intent: None, mode: ClaimMode::Exclusive,
//!     issue: None }).unwrap();
//!
//! let state = fold(&j.events(), &|_| StreamLiveness::Own);
//! let trunk = state.trunk.expect("a red was read");
//! assert!(trunk.open);
//! assert_eq!(trunk.reds[0].jobs, ["rust (3)"]);
//! assert_eq!(trunk.carrier.as_deref(), Some(format!("{}/s1", j.own_stream()).as_str()));
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::journal::{line, ClaimMode, EventBody, MeshEvent};
use super::state::{scopes_meet, ClaimState, ClaimView};

/// The claim scope whose live exclusive holder is the red's carrier.
pub const CARRIER_SCOPE: &str = "trunk/red";

/// The landing seat's claim scope (`project.the-cooperation-model-is-the-owners-word`, ADR
/// 0167): a `*` stands for one or more characters, the campaign's name.
pub const LANDING_SCOPE: &str = "campaign/*/landing";

/// The most failed jobs one red names, and the most red commits one green pays.
pub const MAX_TRUNK_ITEMS: usize = 16;

/// The most a failed job's name carries: one line.
pub const TRUNK_JOB_MAX: usize = 128;

/// The most a release's reason carries: one line.
pub const TRUNK_REASON_MAX: usize = 512;

/// What a `trunk_verdict` event says about the trunk.
///
/// ```
/// use majordomus_cli::mesh::trunk::Verdict;
/// assert_eq!(serde_json::to_value(Verdict::Released).unwrap(), "released");
/// assert!(serde_json::from_str::<Verdict>("\"amber\"").is_err(), "a closed set");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "MeshTrunkVerdict")]
pub enum Verdict {
    /// A job of the trunk's validate run on the commit failed.
    Red,
    /// The trunk's validate run on a later commit succeeded: it pays the reds it descends
    /// from.
    Green,
    /// The carrier released the red, with a reason.
    Released,
}

/// One `trunk_verdict` as it is written: which verdict, about which commit, from which run,
/// and what it names. [`TrunkWrite::event`] turns it into the journal event of a session.
///
/// ```
/// use majordomus_cli::mesh::trunk::{TrunkWrite, Verdict};
/// let green = TrunkWrite::green("bbbbbbb", None, vec!["aaaaaaa".into()]);
/// assert_eq!(green.verdict, Verdict::Green);
/// assert!(green.validate().is_ok());
/// // a green that pays nothing says nothing about a red
/// assert!(TrunkWrite::green("bbbbbbb", None, vec![]).validate().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTrunkWrite")]
pub struct TrunkWrite {
    /// Red, green or released.
    pub verdict: Verdict,
    /// The commit the run judged; absent from a release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The run that judged it, as the forge numbers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The failed jobs of a red.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<String>,
    /// The red commits a green pays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pays: Vec<String>,
    /// Why the carrier released the red.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl TrunkWrite {
    /// A red: `jobs` failed in the run on `commit`.
    ///
    /// ```
    /// use majordomus_cli::mesh::trunk::{TrunkWrite, Verdict};
    /// let red = TrunkWrite::red("a3a67a3", None, vec!["pages".into()]);
    /// assert_eq!((red.verdict, red.commit.as_deref()), (Verdict::Red, Some("a3a67a3")));
    /// ```
    pub fn red(commit: &str, run: Option<String>, jobs: Vec<String>) -> Self {
        TrunkWrite {
            verdict: Verdict::Red,
            commit: Some(commit.into()),
            run,
            jobs,
            pays: Vec::new(),
            reason: None,
        }
    }

    /// A green of `commit`, paying the red commits `pays`.
    ///
    /// ```
    /// use majordomus_cli::mesh::trunk::TrunkWrite;
    /// let green = TrunkWrite::green("bbbbbbb", Some("9".into()), vec!["aaaaaaa".into()]);
    /// assert_eq!(green.pays, ["aaaaaaa"]);
    /// ```
    pub fn green(commit: &str, run: Option<String>, pays: Vec<String>) -> Self {
        TrunkWrite {
            verdict: Verdict::Green,
            commit: Some(commit.into()),
            run,
            jobs: Vec::new(),
            pays,
            reason: None,
        }
    }

    /// The carrier's release of the red, with why.
    ///
    /// ```
    /// use majordomus_cli::mesh::trunk::{TrunkWrite, Verdict};
    /// let release = TrunkWrite::released("the job was a runner fault; re-run green");
    /// assert_eq!(release.verdict, Verdict::Released);
    /// assert!(release.validate().is_ok());
    /// ```
    pub fn released(reason: &str) -> Self {
        TrunkWrite {
            verdict: Verdict::Released,
            commit: None,
            run: None,
            jobs: Vec::new(),
            pays: Vec::new(),
            reason: Some(reason.into()),
        }
    }

    /// The journal event `session` writes for this verdict.
    ///
    /// ```
    /// use majordomus_cli::mesh::trunk::TrunkWrite;
    /// let event = TrunkWrite::released("flake").event("s1");
    /// assert_eq!(event.kind(), "trunk_verdict");
    /// ```
    pub fn event(self, session: &str) -> EventBody {
        EventBody::TrunkVerdict {
            session: session.into(),
            verdict: self.verdict,
            commit: self.commit,
            run: self.run,
            jobs: self.jobs,
            pays: self.pays,
            reason: self.reason,
        }
    }

    /// Check the verdict's shape: a red names its commit and at least one failed job, a
    /// green its commit and the reds it pays, a release its reason and nothing else; every
    /// commit is 7 to 64 lowercase hex digits and every text one bounded line. A body out of
    /// shape is refused before it is signed and when a peer sends it.
    ///
    /// ```
    /// use majordomus_cli::mesh::trunk::TrunkWrite;
    /// assert!(TrunkWrite::red("a3a67a3", None, vec!["rust (3)".into()]).validate().is_ok());
    /// assert!(TrunkWrite::red("a3a67a3", None, vec![]).validate().is_err(), "which job?");
    /// assert!(TrunkWrite::red("HEAD", None, vec!["x".into()]).validate().is_err(), "a commit");
    /// assert!(TrunkWrite::released("").validate().is_err(), "a release says why");
    /// ```
    pub fn validate(&self) -> Result<(), String> {
        if let Some(run) = &self.run {
            super::journal::ident("run", run)?;
        }
        match self.verdict {
            Verdict::Red | Verdict::Green => {
                let Some(commit) = &self.commit else {
                    return Err(format!("a {} verdict names its commit", self.word()));
                };
                commit_id("commit", commit)?;
                if self.reason.is_some() {
                    return Err("only a release carries a reason".into());
                }
            }
            Verdict::Released => {
                if self.commit.is_some() || self.run.is_some() {
                    return Err("a release names no commit and no run".into());
                }
                match self.reason.as_deref() {
                    Some(reason) if !reason.trim().is_empty() => {
                        line("reason", reason, TRUNK_REASON_MAX)?
                    }
                    _ => return Err("a release says why".into()),
                }
            }
        }
        let (jobs, pays) = match self.verdict {
            Verdict::Red => (1, 0),
            Verdict::Green => (0, 1),
            Verdict::Released => (0, 0),
        };
        bounded("jobs", self.jobs.len(), jobs, self.word())?;
        bounded("pays", self.pays.len(), pays, self.word())?;
        for job in &self.jobs {
            if job.trim().is_empty() {
                return Err("a failed job has a name".into());
            }
            line("job", job, TRUNK_JOB_MAX)?;
        }
        for paid in &self.pays {
            commit_id("pays", paid)?;
        }
        Ok(())
    }

    fn word(&self) -> &'static str {
        match self.verdict {
            Verdict::Red => "red",
            Verdict::Green => "green",
            Verdict::Released => "released",
        }
    }
}

/// `len` items of `name` for a verdict that needs at least `min` of them, none when `min` is
/// 0, and never more than [`MAX_TRUNK_ITEMS`].
fn bounded(name: &str, len: usize, min: usize, verdict: &str) -> Result<(), String> {
    if min == 0 && len > 0 {
        return Err(format!("a {verdict} verdict carries no {name}"));
    }
    if len < min {
        return Err(format!("a {verdict} verdict names its {name}"));
    }
    if len > MAX_TRUNK_ITEMS {
        return Err(format!("more than {MAX_TRUNK_ITEMS} {name}"));
    }
    Ok(())
}

fn commit_id(name: &str, value: &str) -> Result<(), String> {
    let ok = (7..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{name} '{value}' is not a commit (7-64 lowercase hex digits)"
        ))
    }
}

/// One red commit not yet paid: what failed, in which run, and who read it.
///
/// ```
/// use majordomus_cli::mesh::trunk::TrunkRed;
/// let red = TrunkRed { commit: "a3a67a3".into(), run: None, jobs: vec!["pages".into()],
///     read_by: "s/s1".into(), read_lamport: 4 };
/// assert_eq!(serde_json::to_value(&red).unwrap()["jobs"][0], "pages");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTrunkRed")]
pub struct TrunkRed {
    /// The trunk commit whose run failed.
    pub commit: String,
    /// The run, as the forge numbers it; the newest read when several were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Every failed job read for the commit, in the order first read.
    pub jobs: Vec<String>,
    /// The session (`<stream>/<session>`) that read it first.
    pub read_by: String,
    /// The Lamport stamp of that first reading.
    pub read_lamport: u64,
}

/// How the last red was paid: by a green of a later commit, or by its carrier's release.
///
/// ```
/// use majordomus_cli::mesh::trunk::{TrunkPaid, Verdict};
/// let paid = TrunkPaid { verdict: Verdict::Green, by: "s/s2".into(), lamport: 9,
///     commit: Some("bbbbbbb".into()), run: None, reason: None, paid: vec!["aaaaaaa".into()] };
/// assert_eq!(serde_json::to_value(&paid).unwrap()["verdict"], "green");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshTrunkPaid")]
pub struct TrunkPaid {
    /// `green` or `released`.
    pub verdict: Verdict,
    /// The session (`<stream>/<session>`) that wrote it.
    pub by: String,
    /// Its Lamport stamp.
    pub lamport: u64,
    /// The green commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The green run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The carrier's reason for a release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The red commits it paid.
    pub paid: Vec<String>,
}

/// The board's red-trunk entry: the reds not yet paid and their carrier, or how the last one
/// was paid. Absent from the state until anybody reads a red.
///
/// ```
/// use majordomus_cli::mesh::trunk::RedTrunk;
/// let green = RedTrunk::default();
/// assert!(!green.open && green.carrier.is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshRedTrunk")]
pub struct RedTrunk {
    /// Whether a red is unpaid: while it is, only the carrier may take the landing.
    pub open: bool,
    /// The unpaid reds, in the order read.
    pub reds: Vec<TrunkRed>,
    /// The carrier: the session holding the live exclusive claim on [`CARRIER_SCOPE`] while
    /// a red is unpaid; absent when nobody carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<String>,
    /// The carrier's claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier_claim: Option<String>,
    /// How the last red was paid; absent while one is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid: Option<TrunkPaid>,
}

/// The trunk verdicts folded in causal order: the state's red-trunk entry is what is left.
#[derive(Debug, Default)]
pub(crate) struct TrunkFold {
    seen: bool,
    reds: Vec<TrunkRed>,
    paid: Option<TrunkPaid>,
}

impl TrunkFold {
    /// Apply one verdict `session` (`<stream>/<session>`) wrote in `event`. A release counts
    /// only from a session that, at that point of the causal order, held an exclusive claim
    /// on [`CARRIER_SCOPE`] that was neither released nor ended by a close: admission refuses
    /// any other, and a peer that writes one anyway is ignored.
    pub(crate) fn apply(
        &mut self,
        event: &MeshEvent,
        session: String,
        write: TrunkWrite,
        claims: &BTreeMap<String, ClaimView>,
        closed_at: &BTreeMap<String, u64>,
    ) {
        self.seen = true;
        match write.verdict {
            Verdict::Red => {
                let Some(commit) = write.commit else { return };
                if self.reds.is_empty() {
                    self.paid = None;
                }
                match self.reds.iter_mut().find(|r| r.commit == commit) {
                    Some(red) => {
                        for job in write.jobs {
                            if !red.jobs.contains(&job) {
                                red.jobs.push(job);
                            }
                        }
                        if write.run.is_some() {
                            red.run = write.run;
                        }
                    }
                    None => self.reds.push(TrunkRed {
                        commit,
                        run: write.run,
                        jobs: write.jobs,
                        read_by: session,
                        read_lamport: event.lamport,
                    }),
                }
            }
            Verdict::Green => {
                let (paid, unpaid): (Vec<TrunkRed>, Vec<TrunkRed>) = std::mem::take(&mut self.reds)
                    .into_iter()
                    .partition(|r| write.pays.contains(&r.commit));
                self.reds = unpaid;
                if !paid.is_empty() && self.reds.is_empty() {
                    self.paid = Some(TrunkPaid {
                        verdict: Verdict::Green,
                        by: session,
                        lamport: event.lamport,
                        commit: write.commit,
                        run: write.run,
                        reason: None,
                        paid: paid.into_iter().map(|r| r.commit).collect(),
                    });
                }
            }
            Verdict::Released => {
                let carried = claims.values().any(|c| {
                    c.session == session
                        && c.mode == ClaimMode::Exclusive
                        && c.state != ClaimState::Released
                        && carries(&c.scope)
                        && closed_at
                            .get(&session)
                            .is_none_or(|closed| c.acquired_lamport > *closed)
                });
                if !carried || self.reds.is_empty() {
                    return;
                }
                self.paid = Some(TrunkPaid {
                    verdict: Verdict::Released,
                    by: session,
                    lamport: event.lamport,
                    commit: None,
                    run: None,
                    reason: write.reason,
                    paid: std::mem::take(&mut self.reds)
                        .into_iter()
                        .map(|r| r.commit)
                        .collect(),
                });
            }
        }
    }

    /// The entry, its carrier read off `claims` as they stand after liveness and exclusivity
    /// were judged: the earliest held exclusive claim on [`CARRIER_SCOPE`].
    pub(crate) fn finish(self, claims: &[ClaimView]) -> Option<RedTrunk> {
        if !self.seen {
            return None;
        }
        let open = !self.reds.is_empty();
        let carrier = claims
            .iter()
            .filter(|c| {
                open && c.state == ClaimState::Held
                    && c.mode == ClaimMode::Exclusive
                    && carries(&c.scope)
            })
            .min_by_key(|c| (c.acquired_lamport, c.stream.clone(), c.acquired_seq));
        Some(RedTrunk {
            open,
            reds: self.reds,
            carrier: carrier.map(|c| c.session.clone()),
            carrier_claim: carrier.map(|c| c.key.clone()),
            paid: if open { None } else { self.paid },
        })
    }
}

/// Whether a claim over `scope` holds the carrier's seat.
///
/// ```
/// use majordomus_cli::mesh::trunk::carries;
/// assert!(carries(&["trunk/red".into()]));
/// assert!(carries(&["trunk".into()]), "a tree contains it");
/// assert!(!carries(&["trunk/green".into()]));
/// ```
pub fn carries(scope: &[String]) -> bool {
    scopes_meet(scope, &[CARRIER_SCOPE.to_string()])
}

/// Whether a claimed path meets the landing seat: a path [`LANDING_SCOPE`] matches, one
/// under such a path, or one of its ancestors (`campaign`, `campaign/<name>`), since a
/// claim on a directory holds what is under it.
///
/// ```
/// use majordomus_cli::mesh::trunk::meets_landing;
/// assert!(meets_landing("campaign/majordomus-autonomous-convergence/landing"));
/// assert!(meets_landing("campaign/x/landing/batch-2"), "under it");
/// assert!(meets_landing("campaign/x") && meets_landing("campaign"), "over it");
/// assert!(!meets_landing("campaign/x/review") && !meets_landing("campaign//landing"));
/// assert!(!meets_landing("release/seat") && !meets_landing("apps/landing"));
/// ```
pub fn meets_landing(path: &str) -> bool {
    let path = path.trim().trim_end_matches('/');
    let (head, tail) = LANDING_SCOPE.split_once('*').unwrap_or((LANDING_SCOPE, ""));
    let base = head.trim_end_matches('/');
    if path == base {
        return true;
    }
    let Some(rest) = path.strip_prefix(head) else {
        return false;
    };
    if !rest.is_empty() && !rest.contains('/') {
        return true;
    }
    // the path itself, or the longest landing path it lies under
    let landing = |p: &str| p.len() > head.len() + tail.len() && p.ends_with(tail);
    landing(path)
        || path
            .match_indices('/')
            .any(|(i, _)| i > head.len() && landing(&path[..i]))
}

/// The red that refuses `session` (`<stream>/<session>`) an exclusive claim over `scope`, or
/// `None` when the claim may be admitted: it meets no landing path, no red is unpaid, the
/// session carries the red, or nobody carries it and the same claim takes the carrier's
/// seat.
///
/// ```
/// use majordomus_cli::mesh::trunk::{landing_refusal, RedTrunk, TrunkRed};
/// let red = RedTrunk { open: true, reds: vec![TrunkRed { commit: "a3a67a3".into(), run: None,
///     jobs: vec!["pages".into()], read_by: "s/s1".into(), read_lamport: 1 }],
///     carrier: Some("s/s1".into()), carrier_claim: Some("s/c1".into()), paid: None };
/// let landing = ["campaign/x/landing".to_string()];
/// assert!(landing_refusal(Some(&red), "s/s2", &landing).is_some(), "not the carrier");
/// assert!(landing_refusal(Some(&red), "s/s1", &landing).is_none(), "the carrier lands");
/// assert!(landing_refusal(Some(&red), "s/s2", &["apps".into()]).is_none(), "not landing");
/// assert!(landing_refusal(None, "s/s2", &landing).is_none(), "no red was ever read");
/// ```
pub fn landing_refusal<'a>(
    trunk: Option<&'a RedTrunk>,
    session: &str,
    scope: &[String],
) -> Option<&'a RedTrunk> {
    let trunk = trunk.filter(|t| t.open)?;
    if !scope.iter().any(|p| meets_landing(p)) {
        return None;
    }
    match trunk.carrier.as_deref() {
        Some(carrier) if carrier == session => None,
        None if carries(scope) => None,
        _ => Some(trunk),
    }
}

/// The sentence a refused landing claim carries: the unpaid reds, their failed jobs and the
/// carrier, or that nobody carries them and how to.
///
/// ```
/// use majordomus_cli::mesh::trunk::{refusal_text, RedTrunk, TrunkRed};
/// let red = RedTrunk { open: true, reds: vec![TrunkRed { commit: "a3a67a307e".into(),
///     run: Some("38470127001".into()), jobs: vec!["rust (3)".into()], read_by: "s/s1".into(),
///     read_lamport: 1 }], carrier: None, carrier_claim: None, paid: None };
/// let text = refusal_text(&red);
/// assert!(text.contains("a3a67a307e") && text.contains("rust (3)") && text.contains("38470127001"));
/// assert!(text.contains("nobody carries it") && text.contains("trunk/red"));
/// ```
pub fn refusal_text(trunk: &RedTrunk) -> String {
    let reds: Vec<String> = trunk
        .reds
        .iter()
        .map(|r| {
            let run = r
                .run
                .as_deref()
                .map(|n| format!(" run {n}"))
                .unwrap_or_default();
            format!("{}{run} failed {}", r.commit, r.jobs.join(", "))
        })
        .collect();
    let who = match &trunk.carrier {
        Some(carrier) => format!("its carrier is {carrier}, and only the carrier may land"),
        None => format!(
            "nobody carries it: claim {CARRIER_SCOPE} exclusively to carry it, and only the \
             carrier may land"
        ),
    };
    format!(
        "the trunk is red ({}); {who} until a later trunk commit's run is green \
         (`majordomus mesh trunk green`) or the carrier releases it with a reason",
        reds.join("; ")
    )
}

/// Which of the unpaid `reds` the green `commit` pays, by the checkout at `root`: a red is
/// paid by a commit it is a strict ancestor of. Answers `(paid, unpaid)` with each commit as
/// the red named it; a red this checkout does not know is unpaid. A green commit the
/// checkout does not know is refused: fetch first.
///
/// ```
/// use majordomus_cli::mesh::trunk::{paid_by, TrunkRed};
/// let dir = tempfile::tempdir().unwrap();
/// let git = |args: &[&str]| {
///     let out = std::process::Command::new("git").args(args).current_dir(dir.path())
///         .env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@example.com")
///         .env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@example.com")
///         .output().unwrap();
///     String::from_utf8(out.stdout).unwrap().trim().to_string()
/// };
/// git(&["init", "-q"]);
/// git(&["-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "red"]);
/// let red = git(&["rev-parse", "HEAD"]);
/// git(&["-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "fix"]);
/// let fix = git(&["rev-parse", "HEAD"]);
/// let reds = [TrunkRed { commit: red[..10].into(), run: None, jobs: vec!["x".into()],
///     read_by: "s/s1".into(), read_lamport: 1 }];
/// assert_eq!(paid_by(dir.path(), &fix, &reds).unwrap(), (vec![red[..10].to_string()], vec![]));
/// // the red commit re-run green is not a later commit
/// assert_eq!(paid_by(dir.path(), &red, &reds).unwrap().0, Vec::<String>::new());
/// assert!(paid_by(dir.path(), "0123456789abcdef", &reds).is_err(), "unknown here");
/// ```
pub fn paid_by(
    root: &Path,
    commit: &str,
    reds: &[TrunkRed],
) -> Result<(Vec<String>, Vec<String>), String> {
    let resolve = |c: &str| -> Option<String> {
        let out = Command::new("git")
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{c}^{{commit}}"),
            ])
            .current_dir(root)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let green = resolve(commit).ok_or_else(|| {
        format!("{commit} is not a commit this checkout knows: fetch the trunk first")
    })?;
    let (mut paid, mut unpaid) = (Vec::new(), Vec::new());
    for red in reds {
        let later = resolve(&red.commit).is_some_and(|full| {
            full != green
                && Command::new("git")
                    .args(["merge-base", "--is-ancestor", &full, &green])
                    .current_dir(root)
                    .status()
                    .is_ok_and(|s| s.success())
        });
        if later {
            paid.push(red.commit.clone());
        } else {
            unpaid.push(red.commit.clone());
        }
    }
    Ok((paid, unpaid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::identity::NodeIdentity;
    use crate::mesh::journal::{EventBody, Journal, SessionInfo, StreamLiveness};
    use crate::mesh::state::fold;
    use std::sync::Arc;

    fn journal() -> Journal {
        Journal::open(
            Arc::new(NodeIdentity::ephemeral().unwrap()),
            "0000000000000001",
            "repo".into(),
            None,
        )
        .unwrap()
    }

    fn claim(j: &Journal, claim: &str, session: &str, scope: &str, mode: ClaimMode) {
        j.append_own(EventBody::ClaimAcquired {
            claim: claim.into(),
            session: session.into(),
            scope: vec![scope.into()],
            intent: None,
            mode,
            issue: None,
        })
        .unwrap();
    }

    fn trunk(j: &Journal) -> RedTrunk {
        fold(&j.events(), &|_| StreamLiveness::Own)
            .trunk
            .expect("a verdict was folded")
    }

    fn red(commit: &str, job: &str) -> TrunkWrite {
        TrunkWrite::red(commit, None, vec![job.into()])
    }

    /// A red read twice gathers its jobs and its newest run; a second red commit stays its
    /// own debt, and a green paying one of two leaves the entry open.
    #[test]
    fn reds_gather_and_a_green_pays_only_what_it_names() {
        let j = journal();
        j.append_own(red("aaaaaaa", "rust (3)").event("s1"))
            .unwrap();
        j.append_own(
            TrunkWrite::red(
                "aaaaaaa",
                Some("41".into()),
                vec!["pages".into(), "rust (3)".into()],
            )
            .event("s2"),
        )
        .unwrap();
        let t = trunk(&j);
        assert!(t.open);
        assert_eq!(t.reds.len(), 1);
        assert_eq!(t.reds[0].jobs, ["rust (3)", "pages"]);
        assert_eq!(t.reds[0].run.as_deref(), Some("41"));
        assert!(
            t.reds[0].read_by.ends_with("/s1"),
            "the first reader stays named"
        );
        assert_eq!(t.carrier, None, "nobody carries it yet");

        // a later run with no number keeps the one read
        j.append_own(red("aaaaaaa", "pages").event("s3")).unwrap();
        assert_eq!(trunk(&j).reds[0].run.as_deref(), Some("41"));

        j.append_own(red("bbbbbbb", "structure").event("s1"))
            .unwrap();
        j.append_own(TrunkWrite::green("ccccccc", None, vec!["aaaaaaa".into()]).event("s2"))
            .unwrap();
        let t = trunk(&j);
        assert!(t.open, "bbbbbbb is still unpaid");
        assert_eq!(
            t.reds.iter().map(|r| r.commit.as_str()).collect::<Vec<_>>(),
            ["bbbbbbb"]
        );
        assert_eq!(t.paid, None);

        // a green paying nothing open changes nothing
        j.append_own(TrunkWrite::green("ddddddd", None, vec!["eeeeeee".into()]).event("s2"))
            .unwrap();
        assert!(trunk(&j).open);

        j.append_own(
            TrunkWrite::green("ddddddd", Some("44".into()), vec!["bbbbbbb".into()]).event("s2"),
        )
        .unwrap();
        let t = trunk(&j);
        assert!(!t.open && t.reds.is_empty() && t.carrier.is_none());
        let paid = t.paid.expect("paid");
        assert_eq!(paid.verdict, Verdict::Green);
        assert_eq!(paid.commit.as_deref(), Some("ddddddd"));
        assert_eq!(paid.run.as_deref(), Some("44"));
        assert_eq!(paid.paid, ["bbbbbbb"]);
        assert!(paid.by.ends_with("/s2"));

        // a new red opens a new entry and forgets the old payment
        j.append_own(red("fffffff", "rust (1)").event("s1"))
            .unwrap();
        let t = trunk(&j);
        assert!(t.open && t.paid.is_none());
    }

    /// The carrier is the earliest held exclusive claim on trunk/red, read while a red is
    /// open: an advisory claim, another scope, a released or closed carrier carries nothing.
    #[test]
    fn the_carrier_is_read_off_the_live_claims() {
        let j = journal();
        let stream = j.own_stream().to_string();
        assert!(fold(&j.events(), &|_| StreamLiveness::Own).trunk.is_none());
        claim(&j, "c0", "s0", CARRIER_SCOPE, ClaimMode::Exclusive);
        j.append_own(TrunkWrite::green("ddddddd", None, vec!["aaaaaaa".into()]).event("s2"))
            .unwrap();
        let t = trunk(&j);
        assert!(!t.open && t.carrier.is_none(), "no red, nothing to carry");
        j.append_own(EventBody::ClaimReleased {
            claim: "c0".into(),
            reason: None,
        })
        .unwrap();

        j.append_own(red("aaaaaaa", "pages").event("s1")).unwrap();
        claim(&j, "c1", "s1", CARRIER_SCOPE, ClaimMode::Advisory);
        claim(&j, "c2", "s2", "trunk/green", ClaimMode::Exclusive);
        assert_eq!(trunk(&j).carrier, None);
        claim(&j, "c3", "s3", "trunk", ClaimMode::Exclusive);
        claim(&j, "c4", "s3", CARRIER_SCOPE, ClaimMode::Exclusive);
        // c3 lost `trunk` to s2's `trunk/green`: a conflicted claim carries nothing, c4 does
        let t = trunk(&j);
        assert_eq!(t.carrier.as_deref(), Some(format!("{stream}/s3").as_str()));
        assert_eq!(
            t.carrier_claim.as_deref(),
            Some(format!("{stream}/c4").as_str())
        );

        j.append_own(EventBody::SessionOpened {
            info: SessionInfo::named("s3", "cli"),
        })
        .unwrap();
        j.append_own(EventBody::SessionClosed {
            session: "s3".into(),
        })
        .unwrap();
        assert_eq!(trunk(&j).carrier, None, "a closed carrier carries nothing");

        // read where the carrier's runtime stopped beating, nobody carries it
        claim(&j, "c5", "s5", CARRIER_SCOPE, ClaimMode::Exclusive);
        let dead = fold(&j.events(), &|_| StreamLiveness::Expired)
            .trunk
            .unwrap();
        assert_eq!(dead.carrier, None);
        assert_eq!(
            trunk(&j).carrier.as_deref(),
            Some(format!("{stream}/s5").as_str())
        );
    }

    /// Only a session that held the carrier's claim at that point releases the red; anyone
    /// else's release, one after the carrier let go or closed, or one with nothing open is
    /// ignored.
    #[test]
    fn only_the_carrier_releases_the_red() {
        let j = journal();
        j.append_own(TrunkWrite::released("nothing to release").event("s1"))
            .unwrap();
        assert!(!trunk(&j).open, "a release with no red open opens nothing");
        claim(&j, "c1", "s1", CARRIER_SCOPE, ClaimMode::Exclusive);
        j.append_own(TrunkWrite::released("before any red").event("s1"))
            .unwrap();
        assert!(trunk(&j).paid.is_none(), "nothing was open to release");

        j.append_own(red("aaaaaaa", "pages").event("s2")).unwrap();
        j.append_own(TrunkWrite::released("not mine").event("s2"))
            .unwrap();
        claim(&j, "c2", "s2", CARRIER_SCOPE, ClaimMode::Advisory);
        j.append_own(TrunkWrite::released("advisory is not carrying").event("s2"))
            .unwrap();
        claim(&j, "c2x", "s2", "apps", ClaimMode::Exclusive);
        j.append_own(TrunkWrite::released("another seat is not carrying").event("s2"))
            .unwrap();
        assert!(trunk(&j).open, "a non-carrier's release is ignored");

        j.append_own(EventBody::SessionOpened {
            info: SessionInfo::named("s1", "cli"),
        })
        .unwrap();
        j.append_own(EventBody::SessionClosed {
            session: "s1".into(),
        })
        .unwrap();
        j.append_own(TrunkWrite::released("after my session closed").event("s1"))
            .unwrap();
        assert!(trunk(&j).open, "a closed carrier's release is ignored");

        claim(&j, "c3", "s3", CARRIER_SCOPE, ClaimMode::Exclusive);
        j.append_own(EventBody::ClaimReleased {
            claim: "c3".into(),
            reason: None,
        })
        .unwrap();
        j.append_own(TrunkWrite::released("after I let go").event("s3"))
            .unwrap();
        assert!(trunk(&j).open, "a released carrier's release is ignored");

        claim(&j, "c4", "s4", CARRIER_SCOPE, ClaimMode::Exclusive);
        j.append_own(TrunkWrite::released("runner fault, re-run green").event("s4"))
            .unwrap();
        let t = trunk(&j);
        assert!(!t.open);
        let paid = t.paid.unwrap();
        assert_eq!(paid.verdict, Verdict::Released);
        assert_eq!(paid.reason.as_deref(), Some("runner fault, re-run green"));
        assert_eq!(paid.paid, ["aaaaaaa"]);
        assert!(paid.by.ends_with("/s4"));
    }

    /// The landing is refused to all but the carrier, and to nobody while no red is open; a
    /// session that takes the vacant carrier's seat in the same claim may land.
    #[test]
    fn the_landing_is_refused_to_all_but_the_carrier() {
        let mut t = RedTrunk {
            open: true,
            reds: vec![TrunkRed {
                commit: "aaaaaaa".into(),
                run: None,
                jobs: vec!["pages".into()],
                read_by: "s/s1".into(),
                read_lamport: 1,
            }],
            ..RedTrunk::default()
        };
        let landing = vec!["campaign/x/landing".to_string()];
        let both = vec![CARRIER_SCOPE.to_string(), "campaign/x/landing".to_string()];
        assert_eq!(landing_refusal(Some(&t), "s/s2", &landing), Some(&t));
        assert_eq!(
            landing_refusal(Some(&t), "s/s2", &both),
            None,
            "carries it in the same call"
        );
        assert_eq!(landing_refusal(Some(&t), "s/s2", &["docs".into()]), None);
        t.carrier = Some("s/s1".into());
        assert_eq!(landing_refusal(Some(&t), "s/s1", &landing), None);
        assert_eq!(landing_refusal(Some(&t), "s/s2", &landing), Some(&t));
        assert_eq!(
            landing_refusal(Some(&t), "s/s2", &both),
            Some(&t),
            "the seat is taken"
        );
        assert!(refusal_text(&t).contains("its carrier is s/s1"));
        assert!(refusal_text(&t).contains("aaaaaaa failed pages"));
        t.open = false;
        assert_eq!(landing_refusal(Some(&t), "s/s2", &landing), None, "paid");
    }

    #[test]
    fn a_landing_path_is_the_seat_over_or_under_it() {
        for yes in [
            "campaign/c/landing",
            "campaign/c/landing/",
            "campaign/a/b/landing",
            "campaign/c/landing/x/y",
            "campaign/c",
            "campaign",
            // a campaign named `landing`: its directory holds campaign/landing/landing
            "campaign/landing",
        ] {
            assert!(meets_landing(yes), "{yes}");
        }
        for no in [
            "campaign/c/review",
            "campaign/c/review/x",
            "campaigns/c/landing",
            "campaign//landing",
            "trunk/red",
            "",
        ] {
            assert!(!meets_landing(no), "{no}");
        }
    }

    #[test]
    fn a_verdict_out_of_shape_is_refused() {
        let ok = red("aaaaaaa", "pages");
        assert!(ok.validate().is_ok());
        let cases = [
            (
                TrunkWrite {
                    commit: None,
                    ..ok.clone()
                },
                "names its commit",
            ),
            (
                TrunkWrite {
                    commit: Some("AAAAAAA".into()),
                    ..ok.clone()
                },
                "not a commit",
            ),
            (
                TrunkWrite {
                    commit: Some("aaaaaa".into()),
                    ..ok.clone()
                },
                "not a commit",
            ),
            (
                TrunkWrite {
                    commit: Some("a".repeat(65)),
                    ..ok.clone()
                },
                "not a commit",
            ),
            (
                TrunkWrite {
                    reason: Some("x".into()),
                    ..ok.clone()
                },
                "only a release",
            ),
            (
                TrunkWrite {
                    pays: vec!["bbbbbbb".into()],
                    ..ok.clone()
                },
                "carries no pays",
            ),
            (
                TrunkWrite {
                    jobs: vec![" ".into()],
                    ..ok.clone()
                },
                "has a name",
            ),
            (
                TrunkWrite {
                    jobs: vec!["a\nb".into()],
                    ..ok.clone()
                },
                "single line",
            ),
            (
                TrunkWrite {
                    jobs: vec!["j".repeat(TRUNK_JOB_MAX + 1)],
                    ..ok.clone()
                },
                "over",
            ),
            (
                TrunkWrite {
                    jobs: vec!["j".into(); MAX_TRUNK_ITEMS + 1],
                    ..ok.clone()
                },
                "more than",
            ),
            (
                TrunkWrite {
                    run: Some("a run".into()),
                    ..ok.clone()
                },
                "identifier",
            ),
            (
                TrunkWrite::green("bbbbbbb", None, vec!["xyz".into()]),
                "not a commit",
            ),
            (
                TrunkWrite {
                    jobs: vec!["j".into()],
                    ..TrunkWrite::green("bbbbbbb", None, vec!["aaaaaaa".into()])
                },
                "carries no jobs",
            ),
            (
                TrunkWrite {
                    commit: Some("aaaaaaa".into()),
                    ..TrunkWrite::released("x")
                },
                "no commit",
            ),
            (
                TrunkWrite {
                    run: Some("1".into()),
                    ..TrunkWrite::released("x")
                },
                "no commit",
            ),
            (
                TrunkWrite {
                    reason: None,
                    ..TrunkWrite::released("x")
                },
                "says why",
            ),
            (TrunkWrite::released("two\nlines"), "single line"),
            (
                TrunkWrite::released(&"r".repeat(TRUNK_REASON_MAX + 1)),
                "over",
            ),
        ];
        for (write, why) in cases {
            let err = write.validate().expect_err(why);
            assert!(err.contains(why), "{why}: {err}");
        }
        assert!(
            TrunkWrite::red(
                &"a".repeat(64),
                Some("38470127001".into()),
                vec!["j".repeat(TRUNK_JOB_MAX); MAX_TRUNK_ITEMS]
            )
            .validate()
            .is_ok(),
            "the bounds themselves are admitted"
        );
        assert!(TrunkWrite::released(&"r".repeat(TRUNK_REASON_MAX))
            .validate()
            .is_ok());
    }
}
