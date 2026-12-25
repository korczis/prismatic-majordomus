//! The confirmations this server issues before a start that writes (I4880).
//!
//! A page used to ask the browser to confirm a write (`window.confirm`): the question was
//! the page's, its answer the page's, and the server started whatever reached it. Here the
//! server asks. A first request answers a preview, which names what would start, and a
//! confirmation bound to exactly that: the subject (`issue:I4880`, `milestone:m`), and each
//! issue with the idempotency key it would start under. Only a request carrying the
//! confirmation, for the same subject and the same issues under the same keys, starts
//! anything; one for another subject, another issue or another key is refused with the
//! reason, and so is one this server never issued or that expired.
//!
//! A confirmation is not spent by its use. It is bound to idempotency keys, so a repeated
//! confirmed start (a double click, a second tab confirming its own preview) is answered the
//! executions those keys already started, and nothing starts twice: the key decides that,
//! not the confirmation. What the confirmation decides is that nothing starts that a person
//! was not shown.
//!
//! The book is in memory, like the executions it guards, and a confirmation does not outlive
//! the server that issued it. A token is 128 random bits: it is not a credential either, since
//! a start is admitted from loopback under the server's own origin only (the router's rule,
//! ADR 0126), but it must not be guessable from the page of another subject.
//!
//! ```
//! use majordomus_cli::execution::confirmation::{Bound, Confirmations};
//! let book = Confirmations::default();
//! // a preview names what would start and hands out a confirmation of exactly that
//! let previewed = vec![Bound { issue: "I1".into(), key: "implement-I1".into() }];
//! let issued = book.issue("issue:I1", previewed.clone());
//! // the confirmed start sends it back; the same work is admitted, other work is not
//! assert!(book.check(&issued.token, "issue:I1", &previewed).is_ok());
//! assert!(book.check(&issued.token, "issue:I2", &previewed).is_err());
//! ```

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a confirmation stands once issued: five minutes, long enough to read a preview
/// and short enough that a confirmation found in an old tab does not start today's work.
///
/// ```
/// use majordomus_cli::execution::confirmation::LIFETIME;
/// assert_eq!(LIFETIME.as_secs(), 300);
/// ```
pub const LIFETIME: Duration = Duration::from_secs(300);

/// The most confirmations the book holds at once. A preview issues one each time it is
/// asked, so a page asked in a loop would otherwise grow the book for five minutes without
/// bound; past this, the confirmation nearest its end is forgotten to make room, and a start
/// that sends it back is asked for a preview again.
///
/// ```
/// assert_eq!(majordomus_cli::execution::confirmation::MAX_STANDING, 1024);
/// ```
pub const MAX_STANDING: usize = 1024;

/// One issue a confirmation admits, under the key it would start with: the pair a confirmed
/// start must name again for the confirmation to admit it.
///
/// ```
/// use majordomus_cli::execution::confirmation::Bound;
/// let a = Bound { issue: "I1".into(), key: "implement-I1".into() };
/// let b = Bound { issue: "I1".into(), key: "click-2".into() };
/// assert_ne!(a, b, "one issue under another key is other work");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bound {
    /// The issue.
    pub issue: String,
    /// Its idempotency key.
    pub key: String,
}

#[derive(Debug, Clone)]
struct Grant {
    subject: String,
    // a set, so that the same issues under the same keys are one admission in any order
    bound: BTreeSet<Bound>,
    expires: Instant,
}

/// A confirmation as the preview hands it out: the token a confirmed start sends back, and how
/// long it stands from the preview.
///
/// ```
/// use majordomus_cli::execution::confirmation::{Confirmations, Issued};
/// let issued: Issued = Confirmations::default().issue("issue:I1", Vec::new());
/// assert_eq!(issued.token.len(), 32);
/// assert_eq!(issued.expires_in_seconds, 300);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    /// What a confirmed request sends back.
    pub token: String,
    /// How many seconds it stands from now.
    pub expires_in_seconds: u64,
}

/// The confirmations one server issued, each a token bound to one subject and to exactly the
/// issues and keys its preview named, standing [`LIFETIME`]. Held by the execution engine, in
/// memory, so a restart forgets every one and a confirmed start after it is refused.
///
/// ```
/// use majordomus_cli::execution::confirmation::{Bound, Confirmations};
/// let book = Confirmations::default();
/// let bound = vec![Bound { issue: "I1".into(), key: "implement-I1".into() }];
/// let issued = book.issue("issue:I1", bound.clone());
/// assert!(book.check(&issued.token, "issue:I1", &bound).is_ok());
/// let other = vec![Bound { issue: "I1".into(), key: "click-2".into() }];
/// assert!(book.check(&issued.token, "issue:I1", &other).unwrap_err().contains("click-2"));
/// assert!(book.check(&issued.token, "issue:I2", &bound).unwrap_err().contains("issue:I2"));
/// assert!(book.check("forged", "issue:I1", &bound).unwrap_err().contains("did not issue"));
/// ```
#[derive(Debug, Default)]
pub struct Confirmations {
    grants: Mutex<HashMap<String, Grant>>,
}

impl Confirmations {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Grant>> {
        // a panic while the map was held left it whole: every entry is one insert
        self.grants.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The book with every confirmation that ran out forgotten: what each access holds.
    fn pruned(&self) -> std::sync::MutexGuard<'_, HashMap<String, Grant>> {
        let now = Instant::now();
        let mut grants = self.lock();
        grants.retain(|_, g| g.expires > now);
        grants
    }

    /// Issue a confirmation for `subject` and exactly these issues under these keys, standing
    /// for [`LIFETIME`]. Expired ones are forgotten on the way, so the book holds at most what
    /// was previewed in the last five minutes, and never more than [`MAX_STANDING`]. Every
    /// call issues a new token, so two tabs that preview the same work hold two
    /// confirmations of it.
    ///
    /// ```
    /// use majordomus_cli::execution::confirmation::{Bound, Confirmations, LIFETIME};
    /// let book = Confirmations::default();
    /// let a = book.issue("milestone:m", vec![Bound { issue: "I1".into(), key: "implement-I1".into() }]);
    /// let b = book.issue("milestone:m", Vec::new());
    /// assert_ne!(a.token, b.token);
    /// assert_eq!(a.expires_in_seconds, LIFETIME.as_secs());
    /// ```
    pub fn issue(&self, subject: &str, bound: Vec<Bound>) -> Issued {
        self.issue_for(subject, bound, LIFETIME)
    }

    /// [`Self::issue`], with the lifetime given: a test passes one that has already run out,
    /// and the next issue forgets it.
    ///
    /// ```
    /// use majordomus_cli::execution::confirmation::Confirmations;
    /// let book = Confirmations::default();
    /// let old = book.issue_for("issue:I1", Vec::new(), std::time::Duration::ZERO);
    /// assert!(book.check(&old.token, "issue:I1", &[]).unwrap_err().starts_with("the confirmation expired"));
    /// assert!(book.is_empty(), "an expired one does not stand");
    /// ```
    pub fn issue_for(&self, subject: &str, bound: Vec<Bound>, lifetime: Duration) -> Issued {
        let bound: BTreeSet<Bound> = bound.into_iter().collect();
        let token = token();
        let now = Instant::now();
        let mut grants = self.pruned();
        while grants.len() >= MAX_STANDING {
            // the book is not empty here, so it has a confirmation nearest its end
            if let Some(soonest) = grants
                .iter()
                .min_by_key(|(_, g)| g.expires)
                .map(|(t, _)| t.clone())
            {
                grants.remove(&soonest);
            }
        }
        grants.insert(
            token.clone(),
            Grant {
                subject: subject.to_string(),
                bound,
                expires: now + lifetime,
            },
        );
        Issued {
            token,
            expires_in_seconds: lifetime.as_secs(),
        }
    }

    /// Whether `token` confirms a start of `subject` with exactly these issues under these
    /// keys, in any order; the reason when it does not, naming what differs. A confirmation is
    /// not spent by a check: the keys, not the token, keep a repeated start from starting twice.
    ///
    /// ```
    /// use majordomus_cli::execution::confirmation::{Bound, Confirmations};
    /// let book = Confirmations::default();
    /// let b = |i: &str| Bound { issue: i.into(), key: format!("implement-{i}") };
    /// let issued = book.issue("milestone:m", vec![b("I1"), b("I2")]);
    /// assert!(book.check(&issued.token, "milestone:m", &[b("I2"), b("I1")]).is_ok());
    /// assert!(book.check(&issued.token, "milestone:m", &[b("I2"), b("I1")]).is_ok(), "not spent");
    /// let fewer = book.check(&issued.token, "milestone:m", &[b("I1")]).unwrap_err();
    /// assert!(fewer.contains("this start is I1 under implement-I1"), "{fewer}");
    /// ```
    pub fn check(&self, token: &str, subject: &str, bound: &[Bound]) -> Result<(), String> {
        let mut grants = self.lock();
        let verdict = judge(grants.get(token), subject, bound);
        // what ran out is forgotten once it has been named as expired
        let now = Instant::now();
        grants.retain(|_, g| g.expires > now);
        verdict
    }

    /// How many confirmations stand now: issued, and not yet past their lifetime. One that
    /// expired is not counted, and is forgotten.
    ///
    /// ```
    /// use majordomus_cli::execution::confirmation::Confirmations;
    /// let book = Confirmations::default();
    /// book.issue("issue:I1", Vec::new());
    /// book.issue_for("issue:I2", Vec::new(), std::time::Duration::ZERO);
    /// assert_eq!(book.len(), 1);
    /// ```
    pub fn len(&self) -> usize {
        self.pruned().len()
    }

    /// Whether no confirmation stands now, so that no confirmed start could be admitted.
    ///
    /// ```
    /// use majordomus_cli::execution::confirmation::Confirmations;
    /// assert!(Confirmations::default().is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Whether `grant`, the confirmation a token names, admits a start of `subject` with exactly
/// these issues under these keys; the reason when it does not ([`Confirmations::check`]).
fn judge(grant: Option<&Grant>, subject: &str, bound: &[Bound]) -> Result<(), String> {
    let Some(grant) = grant else {
        return Err(
            "this server did not issue that confirmation, or has restarted since; ask for a preview again"
                .into(),
        );
    };
    if grant.expires <= Instant::now() {
        return Err(format!(
            "the confirmation expired: it stands {} s after its preview; ask for a preview again",
            LIFETIME.as_secs()
        ));
    }
    if grant.subject != subject {
        return Err(format!(
            "the confirmation was issued for {}, not for {subject}",
            grant.subject
        ));
    }
    let asked: BTreeSet<Bound> = bound.iter().cloned().collect();
    if grant.bound != asked {
        let say = |b: &BTreeSet<Bound>| {
            if b.is_empty() {
                return "nothing".to_string();
            }
            b.iter()
                .map(|b| format!("{} under {}", b.issue, b.key))
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(format!(
            "the confirmation admits {}, and this start is {}; the work changed since the preview, or another key was sent: ask for a preview again",
            say(&grant.bound),
            say(&asked)
        ));
    }
    Ok(())
}

/// 128 random bits in hex; [`clock_bytes`] when the system has no randomness to give.
fn token() -> String {
    token_from(getrandom::getrandom)
}

/// 128 bits from `fill` in hex, or [`clock_bytes`] when `fill` cannot give them: the source
/// is a parameter so that a test can be a system without randomness.
fn token_from<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> String {
    let mut bytes = [0u8; 16];
    let bytes = if fill(&mut bytes).is_ok() {
        bytes
    } else {
        clock_bytes()
    };
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The clock and a counter, which leave a token unique within the process and only less
/// unguessable.
fn clock_bytes() -> [u8; 16] {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&nanos.to_le_bytes());
    bytes[8..].copy_from_slice(&n.to_le_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound(issue: &str, key: &str) -> Bound {
        Bound {
            issue: issue.into(),
            key: key.into(),
        }
    }

    /// A system with no randomness still gets a token: 32 hex digits from the clock and a
    /// counter, never the same twice in a process.
    #[test]
    fn a_system_without_randomness_gets_a_clock_token_unique_in_the_process() {
        let none = |_: &mut [u8]| Err(());
        let (a, b) = (token_from(none), token_from(none));
        assert_eq!(a.len(), 32, "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_ne!(a, b);
        assert_eq!(
            token_from(|b: &mut [u8]| {
                b.fill(0xab);
                Ok::<(), ()>(())
            }),
            "ab".repeat(16)
        );
    }

    #[test]
    fn a_confirmation_admits_its_subject_and_issues_in_any_order_and_stands_when_used() {
        let book = Confirmations::default();
        let issued = book.issue(
            "milestone:m",
            vec![bound("I2", "implement-I2"), bound("I1", "implement-I1")],
        );
        assert_eq!(issued.token.len(), 32);
        assert_eq!(issued.expires_in_seconds, LIFETIME.as_secs());
        let asked = [bound("I1", "implement-I1"), bound("I2", "implement-I2")];
        assert!(book.check(&issued.token, "milestone:m", &asked).is_ok());
        // used once, it still stands: the keys decide that nothing starts twice
        assert!(book.check(&issued.token, "milestone:m", &asked).is_ok());
        assert_eq!(book.len(), 1);
        assert!(!book.is_empty());
    }

    #[test]
    fn a_confirmation_for_other_work_another_key_or_past_its_time_is_refused() {
        let book = Confirmations::default();
        let one = [bound("I1", "implement-I1")];
        let issued = book.issue("issue:I1", one.to_vec());
        let fewer = book.check(&issued.token, "issue:I1", &[]).unwrap_err();
        assert!(fewer.contains("this start is nothing"), "{fewer}");
        let more = book
            .check(
                &issued.token,
                "issue:I1",
                &[bound("I1", "implement-I1"), bound("I3", "implement-I3")],
            )
            .unwrap_err();
        assert!(more.contains("I3 under implement-I3"), "{more}");
        let empty = book.issue("issue:I9", Vec::new());
        let shown = book.check(&empty.token, "issue:I9", &one).unwrap_err();
        assert!(
            shown.starts_with("the confirmation admits nothing"),
            "{shown}"
        );

        let old = book.issue_for("issue:I1", one.to_vec(), Duration::ZERO);
        let expired = book.check(&old.token, "issue:I1", &one).unwrap_err();
        assert!(expired.starts_with("the confirmation expired"), "{expired}");
        // the next issue forgets what ran out
        let _ = book.issue("issue:I2", Vec::new());
        let forgotten = book.check(&old.token, "issue:I1", &one).unwrap_err();
        assert!(forgotten.contains("did not issue"), "{forgotten}");
    }

    /// A panic while the book was held poisons its lock, and the book still answers what it
    /// issued: every entry is one insert, so what a poisoned lock holds is whole.
    #[test]
    fn a_panic_while_the_book_was_held_leaves_it_answering() {
        let book = Confirmations::default();
        let one = [bound("I1", "implement-I1")];
        let issued = book.issue("issue:I1", one.to_vec());
        let panicked = std::thread::scope(|s| {
            s.spawn(|| {
                let _held = book.lock();
                panic!("a panic while the book is held");
            })
            .join()
        });
        assert!(panicked.is_err());
        assert!(book.grants.is_poisoned());
        assert!(book.check(&issued.token, "issue:I1", &one).is_ok());
        assert_eq!(book.len(), 1);
    }

    /// The book holds what stands and no more: what ran out is forgotten on any access, and
    /// a preview asked in a loop makes room by forgetting the confirmation nearest its end.
    #[test]
    fn the_book_forgets_what_ran_out_on_every_access_and_holds_at_most_its_bound() {
        let book = Confirmations::default();
        let old = book.issue_for("issue:I1", Vec::new(), Duration::ZERO);
        assert_eq!(book.lock().len(), 1, "issued");
        assert_eq!(book.len(), 0);
        assert!(book.lock().is_empty(), "a reading forgets what ran out");
        let again = book.issue_for("issue:I1", Vec::new(), Duration::ZERO);
        let expired = book.check(&again.token, "issue:I1", &[]).unwrap_err();
        assert!(expired.starts_with("the confirmation expired"), "{expired}");
        assert!(book.lock().is_empty(), "a check forgets what ran out");
        assert!(book
            .check(&old.token, "issue:I1", &[])
            .unwrap_err()
            .contains("did not issue"));

        let first = book.issue("issue:I1", Vec::new());
        let mut last = first.clone();
        for _ in 0..MAX_STANDING + 10 {
            last = book.issue("issue:I1", Vec::new());
        }
        assert_eq!(book.len(), MAX_STANDING);
        assert!(book
            .check(&first.token, "issue:I1", &[])
            .unwrap_err()
            .contains("did not issue"));
        assert!(book.check(&last.token, "issue:I1", &[]).is_ok());
    }

    #[test]
    fn two_tokens_are_never_the_same() {
        let book = Confirmations::default();
        let a = book.issue("issue:I1", Vec::new());
        let b = book.issue("issue:I1", Vec::new());
        assert_ne!(a.token, b.token);
        assert!(a.token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(clock_bytes(), clock_bytes(), "the counter tells two apart");
    }
}
