//! What a peer's client process tree is doing (I5055), the second signal beside progress.
//!
//! A peer's *progress* is what it says over MCP (I3990). A Claude Code session that works
//! through shell loops, a `git push` with a long pre-push hook or subagents says nothing
//! over MCP for half an hour while its process tree burns CPU, and a board that reads only
//! progress calls it stalled. The board already knows each peer's host and pid
//! ([`super::PeerAddress`]), so it can look at the tree: the client pid and its
//! descendants, on this host only. *Activity* is accumulated CPU time that grew, or a
//! descendant that started, since the previous sample.
//!
//! The probe is cheap and off the hot path: it runs when the board is *listed*, at most
//! once per interval per peer, through one process-table snapshot shared by every due peer,
//! and never under the board's lock. A peer on another host, without a pid, or whose
//! process is gone is not observed, and not observed is never reported as zero.
//!
//! ```
//! use majordomus_cli::peers::{standing, Standing};
//! // busy and silent is not idle: progress is stale (900 s > 600 s) but the tree ran 3 s ago
//! assert_eq!(standing(Some(900), Some(3), true, 600), Standing::BusySilent);
//! assert_eq!(standing(Some(900), Some(800), true, 600), Standing::Idle);
//! assert_eq!(standing(Some(10), None, false, 600), Standing::Working);
//! assert_eq!(standing(Some(900), None, false, 600), Standing::Unobserved);
//! ```

use std::collections::HashMap;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One row of a process table: a process, its parent and the CPU time it has used in total.
///
/// ```
/// use majordomus_cli::peers::{parse_ps, Proc};
/// let row = Proc { pid: 42, ppid: 1, cpu_ms: 2_000 };
/// assert_eq!(parse_ps("42 1 00:00:02\n"), vec![row]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proc {
    /// The process id.
    pub pid: u32,
    /// Its parent's id.
    pub ppid: u32,
    /// Accumulated user plus system CPU time, in milliseconds.
    pub cpu_ms: u64,
}

/// A snapshot of the host's processes. Behind a trait so that a test injects a fake table
/// and the board never needs a real process to prove what it makes of a reading.
///
/// ```
/// use majordomus_cli::peers::{tree_of, Proc, ProcessTable};
/// struct Fake(Vec<Proc>);
/// impl ProcessTable for Fake {
///     fn snapshot(&self) -> Option<Vec<Proc>> {
///         Some(self.0.clone())
///     }
/// }
/// let table = Fake(vec![
///     Proc { pid: 10, ppid: 1, cpu_ms: 7 },
///     Proc { pid: 11, ppid: 10, cpu_ms: 9 },
/// ]);
/// let tree = tree_of(&table.snapshot().unwrap(), 10).unwrap();
/// assert_eq!(tree.values().sum::<u64>(), 16, "the client's tree used 16 ms in all");
/// ```
pub trait ProcessTable: Send + Sync {
    /// Every process now, or `None` when the table cannot be read (reported as not observed).
    ///
    /// ```
    /// use majordomus_cli::peers::{Proc, ProcessTable};
    /// struct Unreadable;
    /// impl ProcessTable for Unreadable {
    ///     fn snapshot(&self) -> Option<Vec<Proc>> {
    ///         None
    ///     }
    /// }
    /// assert!(Unreadable.snapshot().is_none(), "an unreadable table is no reading, not zero");
    /// ```
    fn snapshot(&self) -> Option<Vec<Proc>>;
}

/// The real table, read with `ps`, which macOS and Linux both ship.
///
/// ```
/// use majordomus_cli::peers::{ProcessTable, PsTable};
/// // where `ps` runs, this very process is in the table; where it cannot, the table is
/// // `None` and the board reports the peer as not observed rather than as zero
/// if let Some(rows) = PsTable.snapshot() {
///     assert!(rows.iter().any(|p| p.pid == std::process::id()));
/// }
/// ```
#[derive(Debug, Default, Clone, Copy)]
pub struct PsTable;

impl ProcessTable for PsTable {
    fn snapshot(&self) -> Option<Vec<Proc>> {
        read_with("ps")
    }
}

/// The table `program` prints when it is asked as `ps` is; `None` when it cannot be run or
/// says it failed.
fn read_with(program: &str) -> Option<Vec<Proc>> {
    let out = Command::new(program)
        .args(["-ax", "-o", "pid=,ppid=,time="])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_ps(&String::from_utf8_lossy(&out.stdout)))
}

/// The rows of `ps -ax -o pid=,ppid=,time=`. A line that does not parse is skipped.
///
/// ```
/// use majordomus_cli::peers::parse_ps;
/// let rows = parse_ps("  1     0   0:01.50\n 42     1 1-02:03:04\n junk\n 7 1 00:00:02\n");
/// assert_eq!(rows.len(), 3);
/// assert_eq!((rows[0].pid, rows[0].ppid, rows[0].cpu_ms), (1, 0, 1_500));
/// assert_eq!(rows[1].cpu_ms, ((24 + 2) * 3600 + 3 * 60 + 4) * 1000);
/// assert_eq!(rows[2].cpu_ms, 2_000);
/// ```
pub fn parse_ps(text: &str) -> Vec<Proc> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let pid = f.next()?.parse().ok()?;
            let ppid = f.next()?.parse().ok()?;
            let cpu_ms = parse_cpu_time(f.next()?)?;
            Some(Proc { pid, ppid, cpu_ms })
        })
        .collect()
}

/// `[[dd-]hh:]mm:ss[.cc]` in milliseconds.
fn parse_cpu_time(t: &str) -> Option<u64> {
    let (days, rest) = match t.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().ok()?, r),
        None => (0, t),
    };
    let mut secs = 0.0_f64;
    for part in rest.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(((days * 86_400) as f64 * 1000.0 + secs * 1000.0).round() as u64)
}

/// The client pid and every descendant of it, with their CPU times; `None` when the client
/// pid is not in the table.
///
/// ```
/// use majordomus_cli::peers::{tree_of, Proc};
/// let p = |pid, ppid, cpu_ms| Proc { pid, ppid, cpu_ms };
/// let table = [p(1, 0, 5), p(10, 1, 7), p(11, 10, 9), p(20, 1, 99)];
/// let tree = tree_of(&table, 10).unwrap();
/// assert_eq!(tree.len(), 2, "the client and its child, not its sibling");
/// assert!(tree_of(&table, 777).is_none());
/// ```
pub fn tree_of(table: &[Proc], root: u32) -> Option<HashMap<u32, u64>> {
    let root_row = table.iter().find(|p| p.pid == root)?;
    let mut tree = HashMap::from([(root, root_row.cpu_ms)]);
    loop {
        let before = tree.len();
        for p in table {
            if tree.contains_key(&p.ppid) && p.pid != p.ppid {
                tree.entry(p.pid).or_insert(p.cpu_ms);
            }
        }
        if tree.len() == before {
            return Some(tree);
        }
    }
}

/// What the board concludes about a peer, from both signals.
///
/// ```
/// use majordomus_cli::peers::Standing;
/// // a peer nobody could observe is never assumed busy or idle
/// assert_eq!(Standing::default(), Standing::Unobserved);
/// assert_eq!(serde_json::to_string(&Standing::BusySilent).unwrap(), "\"busy_silent\"");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PeerStanding")]
pub enum Standing {
    /// Progress is recent.
    Working,
    /// Progress is stale, but the client's process tree showed activity within the same
    /// bound: busy, not stalled.
    BusySilent,
    /// Both signals are stale: the only standing a "stalled" wording or an escalation may
    /// key off.
    Idle,
    /// The peer's process tree could not be observed (another host, no pid, process gone), or
    /// was sampled only once, which shows neither activity nor quiet.
    #[default]
    Unobserved,
}

/// The standing a peer's two signals give, with `bound` seconds as the one stale bound.
///
/// `activity` is the age of the newest reading of the tree and `grew` whether any growth
/// was ever seen: a tree sampled once and quiet since has an age counted from that sample
/// and `grew == false`, and that is not activity.
///
/// ```
/// use majordomus_cli::peers::{standing, Standing};
/// assert_eq!(standing(None, Some(0), false, 600), Standing::Idle, "a quiet tree is idle");
/// assert_eq!(standing(None, Some(0), true, 600), Standing::BusySilent);
/// assert_eq!(standing(None, None, false, 600), Standing::Unobserved);
/// ```
pub fn standing(progress: Option<u64>, activity: Option<u64>, grew: bool, bound: u64) -> Standing {
    if progress.is_some_and(|p| p <= bound) {
        return Standing::Working;
    }
    match activity {
        None => Standing::Unobserved,
        Some(a) if grew && a <= bound => Standing::BusySilent,
        Some(_) => Standing::Idle,
    }
}

/// What one peer's samples have shown so far.
#[derive(Debug, Default)]
pub(super) struct Activity {
    /// When this peer was last sampled (the throttle), observed or not.
    pub(super) sampled: Option<Instant>,
    /// CPU milliseconds per pid of the tree at the previous sample.
    cpu: HashMap<u32, u64>,
    /// When the tree was first seen: the baseline, which is not activity.
    first: Option<Instant>,
    /// Whether a later sample was compared with the baseline: until one was, nobody knows
    /// whether the tree is quiet.
    compared: bool,
    /// When the tree last showed growth or a new descendant.
    grew: Option<Instant>,
}

impl Activity {
    /// Fold one sample in: `tree` is `None` when the process is gone, which forgets the
    /// baseline so a recycled pid is not compared with the old process.
    pub(super) fn observe(&mut self, tree: Option<HashMap<u32, u64>>, now: Instant) {
        self.sampled = Some(now);
        let Some(tree) = tree else {
            *self = Activity {
                sampled: Some(now),
                ..Activity::default()
            };
            return;
        };
        if self.first.is_none() {
            self.first = Some(now);
        } else {
            self.compared = true;
            if tree
                .iter()
                .any(|(pid, cpu)| self.cpu.get(pid).is_none_or(|old| cpu > old))
            {
                self.grew = Some(now);
            }
        }
        self.cpu = tree;
    }

    /// Seconds since the newest growth, or since the baseline while none was seen; `None`
    /// until two samples were compared, because one sample cannot tell a quiet tree from a
    /// busy one. And whether growth was ever seen.
    pub(super) fn reading(&self) -> (Option<u64>, bool) {
        let at = self.grew.or(self.first.filter(|_| self.compared));
        (at.map(|t| t.elapsed().as_secs()), self.grew.is_some())
    }
}

/// How the board probes: which table, which machine counts as this one, how often, and how
/// long without a sign counts as stale.
pub(super) struct Probe {
    pub(super) table: Box<dyn ProcessTable>,
    /// This machine's name; `None` reads [`local_host`] on first use.
    pub(super) host: Option<String>,
    pub(super) every: Duration,
    pub(super) stale: Duration,
}

/// Seconds between samples of one peer (`MAJORDOMUS_PEER_ACTIVITY_SECS` overrides it for a
/// test that cannot wait this long).
///
/// ```
/// use majordomus_cli::peers::SAMPLE_EVERY;
/// assert_eq!(SAMPLE_EVERY.as_secs(), 15);
/// ```
pub const SAMPLE_EVERY: Duration = Duration::from_secs(15);

impl Default for Probe {
    fn default() -> Self {
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u64>().ok());
        Probe {
            table: Box::new(PsTable),
            host: None,
            every: env("MAJORDOMUS_PEER_ACTIVITY_SECS").map_or(SAMPLE_EVERY, Duration::from_secs),
            // the one clock the repository has for stale progress (I3990); the override is
            // for a test that cannot wait ten minutes
            stale: Duration::from_secs(
                env("MAJORDOMUS_PEER_STALE_SECS")
                    .unwrap_or(crate::mesh::config::DEFAULT_SESSION_TTL),
            ),
        }
    }
}

impl Probe {
    pub(super) fn is_local(&self, host: &str) -> bool {
        match &self.host {
            Some(h) => h == host,
            None => host == local_host(),
        }
    }
}

/// This machine's name, read once.
fn local_host() -> &'static str {
    static HOST: OnceLock<String> = OnceLock::new();
    HOST.get_or_init(crate::integration::drain::host)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line cut short or garbled in any of its three fields, or in any part of its time, is
    /// skipped, and the lines around it are still read.
    #[test]
    fn a_line_that_does_not_parse_is_skipped_wherever_it_breaks() {
        let rows = parse_ps(
            "1 0 00:01\n\njunk 1 00:01\n2\n2 junk 00:01\n2 1\n2 1 junk\n2 1 x-00:01\n2 1 1-00:x\n3 1 1-00:00:01\n",
        );
        let read: Vec<(u32, u64)> = rows.iter().map(|p| (p.pid, p.cpu_ms)).collect();
        assert_eq!(read, [(1, 1_000), (3, 86_401_000)]);
    }

    /// A program that is not there and one that fails give no table, which is not an empty one.
    #[test]
    fn a_table_that_cannot_be_read_is_none() {
        assert_eq!(read_with("majordomus-no-such-program"), None);
        assert_eq!(read_with("false"), None);
    }
}
