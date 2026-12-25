//! Where a confirmed Implement runs (I4881).
//!
//! A run is placed on a candidate: this node, when it asked for work by naming a worker
//! adapter (`MAJORDOMUS_WORKER_ADAPTER`), the attached peer that asked, or a node of the
//! mesh. [`place`] is one pure function over the candidates and the [`Limits`]: it reads
//! nothing, writes nothing, and answers the first candidate that passes every bound, or a
//! refusal naming each node and the limit it is at, in the form I4876 asks of a capacity
//! refusal: `<node> is at its <limit>: <observed> against <bound> (<source>)`.
//!
//! Each candidate is asked, in this order: did it ask for work, is it live, does it run this
//! executable's version, does it hold a claim that conflicts with the issue's, can it say
//! what it has, is its free disk above the floor, is its builder count under the limit, and
//! is its available memory above the memory gate. A figure it cannot report while a bound
//! asks for it refuses the candidate, as I4829 refuses an offload host that cannot say its
//! memory: a bound that cannot be checked is not a bound that passed.
//!
//! The bounds are read through one accessor, [`Limits::read`], and never written here.
//! Until I3825 and I4006 move them into policy data, their one source is the one the local
//! build already obeys: `MAJORDOMUS_MIN_FREE_MB` and `MAJORDOMUS_MAX_BUILDERS` from the
//! node's environment, else the defaults `lib/rust_bin.sh` declares
//! (`MJ_MIN_FREE_MB_DEFAULT`, `MJ_MAX_BUILDERS_DEFAULT`), else the same numbers compiled in
//! for a repository that has no `lib/rust_bin.sh`. The memory gate is
//! `MAJORDOMUS_MIN_AVAILABLE_MEM_GIB` from the node's environment, else I4829's
//! `min_available_mem_gib` of `.ai/repo/offload/derive.yaml`, else 6 GiB, I4829's default.
//! Each value carries where it came from, so a refusal names the source to change.
//!
//! ```
//! use majordomus_cli::execution::placement::{place, Candidate, Limits, Observation, Placement};
//! let limits = Limits::defaults();
//! let roomy = Observation { free_mb: Some(100_000), builders: Some(0), available_mem_mb: Some(32_768) };
//! let full = Observation { free_mb: Some(1_000), ..roomy.clone() };
//! let here = |worker: &str, o: &Observation| Candidate::here("this-node", worker, "1.0.0", o.clone());
//! match place(&[here("p3", &full), here("adapter:fixture", &roomy)], &limits, "1.0.0") {
//!     Placement::Chosen { candidate, refused } => {
//!         assert_eq!(candidate.worker, "adapter:fixture");
//!         assert_eq!(refused[0].limit, "disk floor");
//!     }
//!     other => panic!("{other:?}"),
//! }
//! ```

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The disk floor compiled in, in MiB: `MJ_MIN_FREE_MB_DEFAULT` of `lib/rust_bin.sh`, for a
/// repository that does not carry that file.
///
/// ```
/// assert_eq!(majordomus_cli::execution::placement::DEFAULT_MIN_FREE_MB, 5120);
/// ```
pub const DEFAULT_MIN_FREE_MB: u64 = 5120;

/// The builder limit compiled in: `MJ_MAX_BUILDERS_DEFAULT` of `lib/rust_bin.sh`.
///
/// ```
/// assert_eq!(majordomus_cli::execution::placement::DEFAULT_MAX_BUILDERS, 5);
/// ```
pub const DEFAULT_MAX_BUILDERS: u64 = 5;

/// The memory gate compiled in, in GiB: I4829's default, one rustc of this crate.
///
/// ```
/// assert_eq!(majordomus_cli::execution::placement::DEFAULT_MIN_AVAILABLE_MEM_GIB, 6);
/// ```
pub const DEFAULT_MIN_AVAILABLE_MEM_GIB: u64 = 6;

/// The bounds a candidate must be under, each with where it was read.
///
/// ```
/// use majordomus_cli::execution::placement::Limits;
/// let l = Limits::defaults();
/// assert_eq!((l.min_free_mb, l.max_builders, l.min_available_mem_gib), (5120, 5, 6));
/// assert_eq!(l.min_free_mb_from, "compiled default");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PlacementLimits")]
pub struct Limits {
    /// Free MiB on the volume below which a node takes no run; 0 asks nothing.
    pub min_free_mb: u64,
    /// Where the floor was read.
    pub min_free_mb_from: String,
    /// Builds already running at which a node takes no run; 0 asks nothing.
    pub max_builders: u64,
    /// Where the limit was read.
    pub max_builders_from: String,
    /// Available GiB of memory below which a node takes no run; 0 asks nothing.
    pub min_available_mem_gib: u64,
    /// Where the memory gate was read.
    pub min_available_mem_gib_from: String,
}

impl Limits {
    /// The compiled defaults, each saying so.
    ///
    /// ```
    /// use majordomus_cli::execution::placement::Limits;
    /// assert_eq!(Limits::defaults().max_builders_from, "compiled default");
    /// ```
    pub fn defaults() -> Self {
        let from = || "compiled default".to_string();
        Limits {
            min_free_mb: DEFAULT_MIN_FREE_MB,
            min_free_mb_from: from(),
            max_builders: DEFAULT_MAX_BUILDERS,
            max_builders_from: from(),
            min_available_mem_gib: DEFAULT_MIN_AVAILABLE_MEM_GIB,
            min_available_mem_gib_from: from(),
        }
    }

    /// The bounds of the repository at `root`, as this node's environment and the
    /// repository's own sources declare them (the module's order).
    ///
    /// ```
    /// use majordomus_cli::execution::placement::Limits;
    /// let dir = tempfile::tempdir().unwrap();
    /// std::fs::create_dir_all(dir.path().join("lib")).unwrap();
    /// std::fs::write(dir.path().join("lib/rust_bin.sh"), "MJ_MIN_FREE_MB_DEFAULT=9000\n").unwrap();
    /// let read = Limits::read(dir.path());
    /// assert!(read.min_free_mb > 0, "the floor is read from somewhere");
    /// let l = Limits::read_with(dir.path(), &|_| None);
    /// assert_eq!((l.min_free_mb, l.min_free_mb_from.as_str()), (9000, "lib/rust_bin.sh MJ_MIN_FREE_MB_DEFAULT"));
    /// ```
    pub fn read(root: &Path) -> Self {
        Self::read_with(root, &|name| std::env::var(name).ok())
    }

    /// [`Self::read`], with the environment given: a test passes its own.
    ///
    /// ```
    /// use majordomus_cli::execution::placement::Limits;
    /// let dir = tempfile::tempdir().unwrap();
    /// let env = |n: &str| (n == "MAJORDOMUS_MAX_BUILDERS").then(|| "2".to_string());
    /// let l = Limits::read_with(dir.path(), &env);
    /// assert_eq!((l.max_builders, l.max_builders_from.as_str()), (2, "MAJORDOMUS_MAX_BUILDERS"));
    /// assert_eq!(l.min_free_mb, 5120, "a repository without lib/rust_bin.sh has the compiled floor");
    /// ```
    pub fn read_with(root: &Path, env: &dyn Fn(&str) -> Option<String>) -> Self {
        let rust_bin = std::fs::read_to_string(root.join("lib/rust_bin.sh")).unwrap_or_default();
        let derive =
            std::fs::read_to_string(root.join(".ai/repo/offload/derive.yaml")).unwrap_or_default();
        let (min_free_mb, min_free_mb_from) = first_of(&[
            from_env(env, "MAJORDOMUS_MIN_FREE_MB"),
            assigned(&rust_bin, "MJ_MIN_FREE_MB_DEFAULT=")
                .map(|v| (v, "lib/rust_bin.sh MJ_MIN_FREE_MB_DEFAULT".to_string())),
            Some((DEFAULT_MIN_FREE_MB, "compiled default".to_string())),
        ]);
        let (max_builders, max_builders_from) = first_of(&[
            from_env(env, "MAJORDOMUS_MAX_BUILDERS"),
            assigned(&rust_bin, "MJ_MAX_BUILDERS_DEFAULT=")
                .map(|v| (v, "lib/rust_bin.sh MJ_MAX_BUILDERS_DEFAULT".to_string())),
            Some((DEFAULT_MAX_BUILDERS, "compiled default".to_string())),
        ]);
        let (min_available_mem_gib, min_available_mem_gib_from) = first_of(&[
            from_env(env, "MAJORDOMUS_MIN_AVAILABLE_MEM_GIB"),
            assigned(&derive, "min_available_mem_gib:").map(|v| {
                (
                    v,
                    ".ai/repo/offload/derive.yaml min_available_mem_gib".to_string(),
                )
            }),
            Some((
                DEFAULT_MIN_AVAILABLE_MEM_GIB,
                "compiled default".to_string(),
            )),
        ]);
        Limits {
            min_free_mb,
            min_free_mb_from,
            max_builders,
            max_builders_from,
            min_available_mem_gib,
            min_available_mem_gib_from,
        }
    }
}

fn first_of(sources: &[Option<(u64, String)>]) -> (u64, String) {
    sources
        .iter()
        .flatten()
        .next()
        .cloned()
        .unwrap_or((0, "nothing".to_string()))
}

fn from_env(env: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<(u64, String)> {
    env(name)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|v| (v, name.to_string()))
}

/// The number assigned at the start of a line beginning `prefix`: `MJ_X=5`, `key: 7`.
fn assigned(text: &str, prefix: &str) -> Option<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .and_then(|rest| {
            let digits: String = rest
                .trim()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok()
        })
}

/// What a node can say about itself now; `None` for a figure it cannot report.
///
/// ```
/// use majordomus_cli::execution::placement::Observation;
/// let o = Observation { free_mb: Some(1), builders: None, available_mem_mb: None };
/// assert_eq!(serde_json::to_value(&o).unwrap()["free_mb"], 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "NodeObservation")]
pub struct Observation {
    /// Free MiB on the volume the run would build on.
    pub free_mb: Option<u64>,
    /// Builds running on the node.
    pub builders: Option<u64>,
    /// Available MiB of memory.
    pub available_mem_mb: Option<u64>,
}

/// One place a run could go.
///
/// ```
/// use majordomus_cli::execution::placement::{Candidate, Observation};
/// let o = Observation { free_mb: None, builders: None, available_mem_mb: None };
/// let c = Candidate::here("n1", "p2", "1.0.0", o);
/// assert!(c.here && c.asked && c.live && c.conflict.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PlacementCandidate")]
pub struct Candidate {
    /// The node, as the mesh names it (`this node` when it has no mesh identity).
    pub node: String,
    /// Who would work there: a peer of the board (`p3`) or an adapter (`adapter:claude-code`).
    pub worker: String,
    /// Whether the node is this one.
    pub here: bool,
    /// Whether it asked for work. A node that did not is never chosen (I4891 is placement
    /// on a node that did not ask).
    pub asked: bool,
    /// Whether the node is live, as `mesh.nodes` sees it.
    pub live: bool,
    /// The executable version it runs, when known.
    pub version: Option<String>,
    /// A live claim it holds that conflicts with the issue's, naming its holder.
    pub conflict: Option<String>,
    /// What it reports about itself; `None` when nothing does (no outcome record).
    pub observation: Option<Observation>,
}

impl Candidate {
    /// A candidate on this node: it asked, it is live, it runs `version`.
    ///
    /// ```
    /// use majordomus_cli::execution::placement::{Candidate, Observation};
    /// let o = Observation { free_mb: Some(9), builders: Some(0), available_mem_mb: Some(9) };
    /// assert_eq!(Candidate::here("n", "p1", "2.0.0", o).version.as_deref(), Some("2.0.0"));
    /// ```
    pub fn here(node: &str, worker: &str, version: &str, observation: Observation) -> Self {
        Candidate {
            node: node.to_string(),
            worker: worker.to_string(),
            here: true,
            asked: true,
            live: true,
            version: Some(version.to_string()),
            conflict: None,
            observation: Some(observation),
        }
    }
}

/// Why one candidate was not chosen: the node, the limit it is at, what it has, the bound
/// and where the bound was read, and all of that in one sentence.
///
/// ```
/// use majordomus_cli::execution::placement::Refusal;
/// let r = Refusal { node: "n".into(), worker: "p1".into(), limit: "disk floor".into(),
///     observed: "1 MB free".into(), bound: "5120 MB (x)".into(), reason: "n is at its disk floor".into() };
/// assert_eq!(serde_json::to_value(&r).unwrap()["limit"], "disk floor");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PlacementRefusal")]
pub struct Refusal {
    /// The node.
    pub node: String,
    /// The worker that would have worked there.
    pub worker: String,
    /// The limit: `asked`, `liveness`, `version`, `claim`, `report`, `disk floor`,
    /// `builder limit` or `memory gate`.
    pub limit: String,
    /// What the node has.
    pub observed: String,
    /// The bound, with its source.
    pub bound: String,
    /// The refusal in one sentence, naming the node and the limit.
    pub reason: String,
}

/// The answer of [`place`]: the candidate the run goes to with every one passed over before
/// it, or, when none has room, every candidate's refusal naming its node and limit.
///
/// ```
/// use majordomus_cli::execution::placement::{place, Limits, Placement};
/// match place(&[], &Limits::defaults(), "1.0.0") {
///     Placement::Refused { refused } => assert!(refused.is_empty()),
///     other => panic!("{other:?}"),
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "standing", rename_all = "snake_case")]
pub enum Placement {
    /// The run goes to this candidate; `refused` names every one passed over before it.
    Chosen {
        /// The chosen candidate.
        candidate: Candidate,
        /// The candidates before it, and why each was passed over.
        refused: Vec<Refusal>,
    },
    /// No candidate passes; each one's refusal.
    Refused {
        /// Every candidate's refusal, in the order they were asked.
        refused: Vec<Refusal>,
    },
}

impl Placement {
    /// The placement in one sentence: where the run goes, or why it goes nowhere.
    ///
    /// ```
    /// use majordomus_cli::execution::placement::{place, Limits};
    /// let none = place(&[], &Limits::defaults(), "1.0.0");
    /// assert!(none.summary().starts_with("no candidate"));
    /// ```
    pub fn summary(&self) -> String {
        match self {
            Placement::Chosen { candidate, .. } => format!(
                "placed on {} for {}",
                candidate.node, candidate.worker
            ),
            Placement::Refused { refused } if refused.is_empty() => {
                "no candidate: this node has not asked for work (set MAJORDOMUS_WORKER_ADAPTER to the adapter it runs) and no attached peer asked".to_string()
            }
            Placement::Refused { refused } => format!(
                "no candidate has room: {}",
                refused
                    .iter()
                    .map(|r| r.reason.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        }
    }
}

/// The first candidate that passes every bound, or every candidate's refusal. Pure: the
/// same candidates and limits give the same answer on every machine.
///
/// ```
/// use majordomus_cli::execution::placement::{place, Candidate, Limits, Observation, Placement};
/// let o = Observation { free_mb: Some(100_000), builders: Some(5), available_mem_mb: Some(65_536) };
/// match place(&[Candidate::here("n", "p1", "1.0.0", o)], &Limits::defaults(), "1.0.0") {
///     Placement::Refused { refused } => {
///         assert_eq!(refused[0].limit, "builder limit");
///         assert!(refused[0].reason.starts_with("n is at its builder limit: 5 builds running"));
///     }
///     other => panic!("{other:?}"),
/// }
/// ```
pub fn place(candidates: &[Candidate], limits: &Limits, version: &str) -> Placement {
    let mut refused = Vec::new();
    for c in candidates {
        match judge(c, limits, version) {
            None => {
                return Placement::Chosen {
                    candidate: c.clone(),
                    refused,
                }
            }
            Some(r) => refused.push(r),
        }
    }
    Placement::Refused { refused }
}

/// Why `c` may not take the run, or `None` when it may.
fn judge(c: &Candidate, l: &Limits, version: &str) -> Option<Refusal> {
    let refuse = |limit: &str, observed: String, bound: String| {
        let reason = format!("{} is at its {limit}: {observed} against {bound}", c.node);
        Some(Refusal {
            node: c.node.clone(),
            worker: c.worker.clone(),
            limit: limit.to_string(),
            observed,
            bound,
            reason,
        })
    };
    if !c.asked {
        return refuse(
            "asked",
            "it did not ask for work".into(),
            "only a node that asked is placed on (I4891)".into(),
        );
    }
    if !c.live {
        return refuse(
            "liveness",
            "it is absent from mesh.nodes".into(),
            "a live node".into(),
        );
    }
    if c.version.as_deref() != Some(version) {
        return refuse(
            "version",
            format!(
                "it runs {}",
                c.version.as_deref().unwrap_or("an unknown version")
            ),
            format!("this node's {version}"),
        );
    }
    if let Some(holder) = &c.conflict {
        return refuse(
            "claim",
            format!("the issue's scope is claimed by {holder}"),
            "a free exclusive claim".into(),
        );
    }
    let Some(o) = &c.observation else {
        return refuse(
            "report",
            "no outcome record reports its disk, builds and memory".into(),
            "a node that reports them".into(),
        );
    };
    if l.min_free_mb > 0 {
        let floor = format!("floor {} MB ({})", l.min_free_mb, l.min_free_mb_from);
        match o.free_mb {
            None => return refuse("disk floor", "free space unknown".into(), floor),
            Some(free) if free < l.min_free_mb => {
                return refuse("disk floor", format!("{free} MB free"), floor)
            }
            Some(_) => {}
        }
    }
    if l.max_builders > 0 {
        let limit = format!("limit {} ({})", l.max_builders, l.max_builders_from);
        match o.builders {
            None => return refuse("builder limit", "builds running unknown".into(), limit),
            Some(n) if n >= l.max_builders => {
                return refuse("builder limit", format!("{n} builds running"), limit)
            }
            Some(_) => {}
        }
    }
    if l.min_available_mem_gib > 0 {
        let gate = format!(
            "gate {} GiB ({})",
            l.min_available_mem_gib, l.min_available_mem_gib_from
        );
        match o.available_mem_mb {
            None => return refuse("memory gate", "available memory unknown".into(), gate),
            Some(mb) if mb < l.min_available_mem_gib.saturating_mul(1024) => {
                return refuse("memory gate", format!("{mb} MB available"), gate)
            }
            Some(_) => {}
        }
    }
    None
}

// ---------------------------------------------------------------- this node's observation

/// What this node reports about itself now, for a run that would build under `root`: free
/// space on its volume, the cargo builds running (`mj_rust_builders` of `lib/rust_bin.sh`,
/// ported), and the memory available (`vm_stat` where it exists, `/proc/meminfo` otherwise).
/// A figure that cannot be read is `None`, which [`place`] refuses while a bound asks for it.
pub(crate) fn observe_here(root: &Path) -> Observation {
    let ps = output_of(
        std::process::Command::new("ps")
            .args(["-A", "-ww", "-o", "pid=", "-o", "ppid=", "-o", "args="]),
    );
    let vm_stat = output_of(&mut std::process::Command::new("vm_stat"));
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok();
    Observation {
        free_mb: crate::mesh::build_cache::ensure::free_bytes(root).map(|b| b / (1024 * 1024)),
        builders: ps.map(|text| count_builders(&text, std::process::id())),
        available_mem_mb: available_mem_mb(vm_stat.as_deref(), meminfo.as_deref()),
    }
}

/// What `cmd` printed when it ran and succeeded.
fn output_of(cmd: &mut std::process::Command) -> Option<String> {
    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The memory available in MiB: `vm_stat`'s free, inactive and speculative pages where it
/// answered, `/proc/meminfo`'s `MemAvailable` otherwise (I4829's reading).
pub(crate) fn available_mem_mb(vm_stat: Option<&str>, meminfo: Option<&str>) -> Option<u64> {
    if let Some(text) = vm_stat {
        let page = text
            .lines()
            .next()
            .and_then(|l| l.split("page size of ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse::<u64>().ok())?;
        let pages = |label: &str| {
            text.lines()
                .find(|l| l.starts_with(label))
                .and_then(|l| l.rsplit(':').next())
                .and_then(|n| n.trim().trim_end_matches('.').parse::<u64>().ok())
                .unwrap_or(0)
        };
        let free = pages("Pages free") + pages("Pages inactive") + pages("Pages speculative");
        return Some(free.saturating_mul(page) / (1024 * 1024));
    }
    meminfo?
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|kib| kib.parse::<u64>().ok())
        .map(|kib| kib / 1024)
}

/// The cargo builds in a `ps -o pid= -o ppid= -o args=` listing, as `mj_rust_builders` counts
/// them: a cargo whose subcommand compiles, not counted again under a counted cargo, and
/// never one of `me`'s ancestors (a build that asks runs under the cargo that started it).
pub(crate) fn count_builders(ps: &str, me: u32) -> u64 {
    const COMPILES: &[&str] = &[
        "build", "b", "check", "c", "clippy", "doc", "d", "test", "t", "bench", "run", "r",
        "install", "rustc", "rustdoc", "llvm-cov", "nextest",
    ];
    const TAKES_VALUE: &[&str] = &[
        "--manifest-path",
        "--config",
        "--color",
        "--lockfile-path",
        "-Z",
        "-C",
    ];
    let rows: Vec<(u32, u32, Vec<&str>)> = ps
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse().ok()?;
            let ppid = words.next()?.parse().ok()?;
            Some((pid, ppid, words.collect()))
        })
        .collect();
    let parent_of = |pid: u32| rows.iter().find(|r| r.0 == pid).map(|r| r.1);
    let mut ancestors = std::collections::BTreeSet::from([me]);
    let mut at = me;
    while let Some(p) = parent_of(at).filter(|p| *p > 1 && ancestors.insert(*p)) {
        at = p;
    }
    let builds: Vec<(u32, u32)> = rows
        .iter()
        .filter(|(pid, _, args)| {
            let Some(e) = args
                .iter()
                .position(|w| w.rsplit('/').next() == Some("cargo"))
            else {
                return false;
            };
            let mut rest = args[e + 1..].iter();
            let mut sub = None;
            while let Some(w) = rest.next() {
                if TAKES_VALUE.contains(w) {
                    rest.next();
                } else if !w.starts_with('-') && !w.starts_with('+') {
                    sub = Some(*w);
                    break;
                }
            }
            !ancestors.contains(pid) && sub.is_some_and(|s| COMPILES.contains(&s))
        })
        .map(|(pid, ppid, _)| (*pid, *ppid))
        .collect();
    builds
        .iter()
        .filter(|(_, ppid)| !builds.iter().any(|(p, _)| p == ppid))
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_node_reports_what_it_can_read() {
        let dir = tempfile::tempdir().unwrap();
        let o = observe_here(dir.path());
        assert!(
            o.free_mb.is_some(),
            "a temporary directory's volume is measured"
        );
        assert!(o.builders.is_some(), "ps answers here");
        assert!(
            o.available_mem_mb.is_some(),
            "vm_stat or /proc/meminfo answers here"
        );
    }

    #[test]
    fn memory_is_read_from_vm_stat_or_meminfo() {
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:      1024.\nPages active:    9.\nPages inactive:  1024.\nPages speculative: 0.\n";
        assert_eq!(available_mem_mb(Some(vm), None), Some(32));
        let mi = "MemTotal: 16000000 kB\nMemAvailable:    8388608 kB\n";
        assert_eq!(available_mem_mb(None, Some(mi)), Some(8192));
        assert_eq!(available_mem_mb(None, Some("MemTotal: 1 kB\n")), None);
        assert_eq!(available_mem_mb(Some("garbage"), Some(mi)), None);
        assert_eq!(available_mem_mb(None, None), None);
    }

    #[test]
    fn builders_are_counted_as_rust_bin_counts_them() {
        let ps = "\
  1     0 /sbin/launchd
 10     1 /usr/bin/cargo test --lib
 11    10 /usr/bin/cargo test --lib
 12    11 rustc --crate-name x
 20     1 cargo --manifest-path a/Cargo.toml build
 30     1 cargo metadata
 40     1 cargo +nightly -Z unstable check
 50     1 bash
 51    50 cargo build
 52    51 me
 bad line
 60
 61 x cargo build

";
        // 10 counts once (11 is under it), 20 and 40 count, 30 is no build, 51 is my ancestor
        assert_eq!(count_builders(ps, 52), 3);
        assert_eq!(count_builders("", 1), 0);
    }

    #[test]
    fn a_source_with_no_number_falls_through_to_the_next() {
        assert_eq!(assigned("MJ_X=\nMJ_X=7\n", "MJ_X="), None);
        assert_eq!(assigned("key:   12 # c\n", "key:"), Some(12));
        let env = |_: &str| Some("lots".to_string());
        let l = Limits::read_with(Path::new("/nonexistent"), &env);
        assert_eq!(l, Limits::defaults());
        assert_eq!(first_of(&[]), (0, "nothing".to_string()));
    }
}
