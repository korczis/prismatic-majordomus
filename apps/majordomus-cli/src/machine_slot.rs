//! The machine slot: a counting, machine-wide admission for heavy work (I4006, I4670).
//!
//! On 2026-10-22 eleven cargo processes from eleven worktrees of one Mac queued for 47
//! minutes and more at 0% CPU on one shared build lock, each of them then rebuilding the
//! crate; pre-push hooks timed out at 900 s and 2400 s inside that queue, the load stood
//! between 50 and 120, and five cold private builds started because the lock was held, which
//! pushed free disk under 35 GiB. Rule `project.the-cooperation-model-is-the-owners-word`
//! clause 7 already said what should have happened: at most five builders run at once on one
//! machine, and none starts while less than 35 GiB is free. Nothing held a build to it.
//!
//! On 2026-11-25 a second failure followed from the conventions built to hold it. The build
//! slots of one shared workstation were directories taken with `mkdir` and owned by a
//! free-text `owner` file. Three of them were found dead or without an owner in one day, and
//! each blocked every build: a script crashed between its `mkdir` and its owner line, a
//! holder's pid died and left its slot, and a derive waited 80 minutes at 0% CPU behind a
//! dead slot. A session polling every 30 s lost the slot three times to faster pollers. A peer
//! reclaimed a slot whose holder was alive, and the holder's exit trap then removed the
//! reclaimer's owner file.
//!
//! So a slot is that same directory, and every caller shares it, the tool and plain scripts
//! alike:
//!
//! - **A slot is a directory** `<home>/<prefix><k>`, `k` in `1..=slots`, in the directory
//!   every checkout of the machine agrees on: the one holding the primary checkout (beside the
//!   derive lock of `lib/machine_lock.sh`), or where `MAJORDOMUS_MACHINE_SLOTS` says. The tool
//!   takes one by building `<prefix><k>.tmp.<token>/` with both owner files in it and renaming
//!   it onto the slot's name with a rename that never replaces (`renamex_np(RENAME_EXCL)`,
//!   `renameat2(RENAME_NOREPLACE)`), so a slot of the tool is never seen without its owner. A
//!   plain rename would replace an empty directory, which is a script's slot between its
//!   `mkdir` and its owner line. Where the filesystem has no such rename the tool makes the
//!   directory with `mkdir` and writes the owner line first, and the answer says so.
//! - **The owner is typed and also legible to a script.** `owner.json` is a
//!   [`crate::owner::OwnerRecord`] (`majordomus-owner/v1`), and `owner` is the one line a
//!   script reads, `<session> <pid> <purpose>`. A script's slot, with only a line, is judged by
//!   the owner's rule of 2026-11-25 (see [`crate::owner::judge_legacy`]).
//! - **Death is proven, never assumed.** A holder is reclaimed only when it is proven gone:
//!   its pid no longer runs, runs with another start time, or belongs to another boot. A line
//!   whose pid is gone must also be older than the declared age. A holder whose start time
//!   cannot be read, a line that names no pid, a directory with no owner file and a holder of
//!   another host are kept and reported. A pid that is alive is never reclaimed for its age.
//! - **Every reclaim is logged before it is made.** The record that is removed is appended,
//!   whole, as one line of `<prefix>reclaimed.log` (and, where the policy names one, of a
//!   legacy log in the form a person's reclaim writes). It is re-read just before the
//!   removal, so a slot that changed hands since it was judged is left alone.
//! - **A release is compare-and-delete.** Only the holder whose token, or whose pid and pid
//!   start, the record names gives a slot back. Any other release is refused, naming the
//!   holder.
//! - **The wait is fair and visible.** A waiter writes a record naming itself, what it waits
//!   for and since when; [`status`] lists them. Waiters are admitted in arrival order. A
//!   script polling with `mkdir` cannot be made to wait its turn, but it cannot be admitted on
//!   top of a holder either.
//! - **A refusal is an answer.** Past the bound, or below the disk floor, the caller gets a
//!   typed refusal naming every holder, never an error and never a silent wait. The lock every
//!   change is made under is taken against a deadline, and a timeout names the pid inside it.
//!
//! The module is the crate's own (`pub(crate)`): it is reached through the `machine` capabilities,
//! and its unit tests below drive it against real processes and a directory of their own.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::owner::{self, Here, OwnerRecord};

/// The rule whose numbers the slot holds.
pub const RULE: &str = "project.the-cooperation-model-is-the-owners-word";
/// Where in the policy those numbers are declared.
pub const POLICY_KEY: &str = "machine.heavy_work";
/// The variable that names the slot directory instead of the one beside the primary checkout.
pub const DIRECTORY_ENV: &str = "MAJORDOMUS_MACHINE_SLOTS";
/// The prefix of a slot's name when the policy declares none: `.machine-slot-1`, ...
pub const DEFAULT_PREFIX: &str = ".machine-slot-";
/// How old an owner line whose pid is gone must be before its slot is reclaimed when the
/// policy declares nothing: the owner's rule of 2026-11-25 says ten minutes.
pub const DEFAULT_LEGACY_RECLAIM_SECONDS: u64 = 600;
/// What a waiter is said to be waiting on, the word a progress report carries.
pub const WAITING_ON: &str = "machine.slot";
/// The typed owner record's file in a slot.
pub const OWNER_JSON: &str = "owner.json";
/// The owner line's file in a slot, the one a script reads.
pub const OWNER_LINE: &str = "owner";
/// How long a change waits for the lock it is made under before it says who holds it.
pub const LOCK_DEADLINE: Duration = Duration::from_secs(30);

/// The limits an admission is judged by, and where they were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotLimits {
    /// How many holders the machine admits at once; absent admits every caller.
    pub slots: Option<u32>,
    /// GiB that must be free; absent refuses nobody for disk.
    pub min_free_gib: Option<u64>,
    /// How long a caller that names no bound waits, in seconds; absent waits not at all.
    pub wait_seconds: Option<u64>,
    /// The prefix of a slot's directory name.
    pub prefix: String,
    /// How old an owner line whose pid is gone must be before its slot is reclaimed.
    pub legacy_reclaim_after_seconds: u64,
    /// A second log, in the slot directory, that a reclaim also writes one plain line to.
    pub legacy_log: Option<String>,
    /// The rule whose numbers these are.
    pub rule: String,
    /// Where they are declared: the policy file and the key.
    pub declared_in: String,
}

impl SlotLimits {
    /// SlotLimits as a policy declares them, at the policy's canonical place, with the default
    /// prefix and the owner's reclaim age.
    pub fn declared(slots: Option<u32>, min_free_gib: Option<u64>, wait: Option<u64>) -> Self {
        SlotLimits {
            slots,
            min_free_gib,
            wait_seconds: wait,
            prefix: DEFAULT_PREFIX.into(),
            legacy_reclaim_after_seconds: DEFAULT_LEGACY_RECLAIM_SECONDS,
            legacy_log: None,
            rule: RULE.into(),
            declared_in: format!(".ai/repo/policy.yaml {POLICY_KEY}"),
        }
    }

    /// The limits of a policy file's `machine.heavy_work` block.
    pub fn from_policy(policy: &crate::policy::HeavyWorkPolicy, policy_path: &str) -> Self {
        SlotLimits {
            declared_in: format!("{policy_path} {POLICY_KEY}"),
            prefix: policy
                .prefix
                .clone()
                .filter(|p| valid_name(p))
                .unwrap_or_else(|| DEFAULT_PREFIX.into()),
            legacy_reclaim_after_seconds: policy
                .legacy_reclaim_after_seconds
                .unwrap_or(DEFAULT_LEGACY_RECLAIM_SECONDS),
            legacy_log: policy.legacy_log.clone().filter(|l| valid_name(l)),
            ..SlotLimits::declared(policy.slots, policy.min_free_gib, policy.wait_seconds)
        }
    }
}

/// A prefix or a log name is one file name: no separator, no `..`, not empty.
pub fn valid_name(p: &str) -> bool {
    !p.is_empty() && !p.contains('/') && p != "." && p != ".." && !p.contains('\0')
}

/// Whether a holder's process is still the one that took the slot.
pub use crate::owner::Liveness as SlotLiveness;

/// One holder of a slot, as a reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotHolder {
    /// The slot's directory name.
    pub slot: String,
    /// The process that holds the slot; 0 when its owner names none.
    pub pid: u32,
    /// What it said it is doing.
    pub purpose: String,
    /// When it was admitted (RFC 3339, UTC).
    pub since: String,
    /// Seconds since then.
    pub age_seconds: u64,
    /// Whether that process still runs.
    pub liveness: SlotLiveness,
    /// Why the liveness is what it is, in a sentence.
    pub reason: String,
    /// Whether the owner is a typed record (`owner.json`) or only a line a script wrote.
    pub typed: bool,
    /// The host the holder runs on, when its record says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The session that holds it, when its record says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// One waiter for a slot, as a reader sees it: the progress a waiting session reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotWaiter {
    /// The process that waits.
    pub pid: u32,
    /// What it will do once admitted.
    pub purpose: String,
    /// When it started waiting (RFC 3339, UTC).
    pub since: String,
    /// Seconds it has waited.
    pub waiting_seconds: u64,
    /// What it waits on, in the words a progress report carries: `machine.slot: 5 of 5 held`.
    pub waiting_on: String,
}

/// The slot directory as it stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SlotStatus {
    /// The directory the slots are kept in.
    pub directory: String,
    /// The limits, and where they were read.
    pub limits: SlotLimits,
    /// MiB free on the volume measured; absent when it could not be measured.
    pub free_mib: Option<u64>,
    /// The volume measured: the work's own path, or the slot directory.
    pub volume: String,
    /// The machine's load average over one and five minutes, when the system says it.
    pub load: Option<[f64; 2]>,
    /// How many processors the machine has, when the system says it.
    pub cpus: Option<u32>,
    /// How many holders are not proven gone.
    pub held: usize,
    /// Every holder, by slot name.
    pub holders: Vec<SlotHolder>,
    /// Every waiter, in the order they will be admitted.
    pub waiters: Vec<SlotWaiter>,
    /// One line: held of slots, free against the floor, the waiters, the load.
    pub summary: String,
}

/// What an acquisition came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlotVerdict {
    /// A slot was taken for the caller's process.
    Admitted,
    /// The caller's process already held one; nothing was taken.
    AlreadyHeld,
    /// Refused; the refusal says why and who holds the slots.
    Refused,
}

/// Why an acquisition was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlotRefusalReason {
    /// Every slot stayed held for the whole wait.
    SlotsFull,
    /// Less than the floor is free on the volume the work writes to.
    DiskFloor,
}

/// A refusal, with what it measured and what to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotRefusal {
    /// Which limit refused.
    pub reason: SlotRefusalReason,
    /// The measured values and every holder, in a sentence.
    pub detail: String,
    /// What the caller can do instead.
    pub remedy: String,
}

/// The answer to an acquisition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SlotAnswer {
    /// Admitted, already held, or refused.
    pub verdict: SlotVerdict,
    /// Present when refused.
    pub refusal: Option<SlotRefusal>,
    /// The slot the caller holds, when it holds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// The token of the caller's owner record when this call took the slot: what a release
    /// names to prove it is the holder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// How the slot was taken: `rename` (never seen without its owner) or `mkdir`, where the
    /// filesystem has no rename that refuses to replace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_by: Option<String>,
    /// Seconds the caller waited in the queue.
    pub waited_seconds: u64,
    /// Holders reclaimed on the way, because their process was proven gone.
    pub reclaimed: Vec<SlotHolder>,
    /// The slot directory as it stood when the answer was given.
    pub status: SlotStatus,
}

/// The answer to a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SlotRelease {
    /// Whether the process held a slot that is now free.
    pub released: bool,
    /// The record that was removed, or the other holder's when the release was refused.
    pub holder: Option<SlotHolder>,
    /// Whether a waiter record of the process was withdrawn as well.
    pub withdrew_waiter: bool,
    /// Present when a slot names that pid but another holder: nothing was removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// What a caller asks for.
#[derive(Debug, Clone)]
pub struct Request {
    /// The process that will hold the slot; it must be running.
    pub pid: u32,
    /// What it is about to do, in a person's words.
    pub purpose: String,
    /// How long to wait for a slot; `None` waits as long as the limits say.
    pub wait: Option<Duration>,
    /// How often to look again while waiting.
    pub poll: Duration,
    /// The path the work writes to, whose volume the floor is judged on.
    pub volume: Option<PathBuf>,
}

impl Request {
    /// A request with the limits' wait, a look every second and the slot directory's volume.
    pub fn new(pid: u32, purpose: &str) -> Self {
        Request {
            pid,
            purpose: purpose.into(),
            wait: None,
            poll: Duration::from_secs(1),
            volume: None,
        }
    }
}

/// A waiter's record on disk: one file per process under `<prefix>queue/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Waiter {
    pid: u32,
    /// The process's start time when the record was written, when the platform says it.
    started: Option<String>,
    purpose: String,
    /// Seconds since the epoch.
    since: u64,
    /// The pid as text, the order's tie-breaker; filled in when the record is read.
    #[serde(skip)]
    identity: String,
}

/// Arrival order: the oldest record first, the pid breaking a tie within one second.
impl crate::order::Ordered for Waiter {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        let since = i64::try_from(self.since).unwrap_or(i64::MAX);
        crate::order::OrderKey::plain("", &self.identity).ranked(since)
    }
}

/// The slot directory for a checkout: `MAJORDOMUS_MACHINE_SLOTS`, else the directory holding
/// the primary checkout, where the derive lock is. `None` outside git.
pub fn directory(root: &Path) -> Option<PathBuf> {
    directory_from(std::env::var_os(DIRECTORY_ENV), root)
}

/// [`directory`] with the environment's value handed in; an empty value is no value.
fn directory_from(named: Option<std::ffi::OsString>, root: &Path) -> Option<PathBuf> {
    match named.filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => crate::capability::builtin::brief::primary_home(root),
    }
}

/// The start time of a process, as a string that changes when the pid is reused.
pub fn process_start(pid: u32) -> Option<String> {
    owner::process_start(pid)
}

/// MiB free on the volume holding `path`, measured at its nearest existing ancestor.
pub fn free_mib(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let existing = path.ancestors().find(|a| a.exists())?;
    let c = std::ffi::CString::new(existing.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs is plain old data; the path is a NUL-terminated string this frame owns.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then_some(())?;
    #[allow(clippy::unnecessary_cast)] // the field widths differ between platforms
    let bytes = (s.f_bavail as u64).saturating_mul(s.f_frsize as u64);
    Some(bytes / (1024 * 1024))
}

/// The load average over one and five minutes.
pub fn load_average() -> Option<[f64; 2]> {
    let mut l = [0f64; 3];
    // SAFETY: getloadavg writes at most the number of elements passed into the buffer.
    let n = unsafe { libc::getloadavg(l.as_mut_ptr(), 3) };
    (n >= 2).then_some([l[0], l[1]])
}

fn now() -> u64 {
    epoch_of(SystemTime::now())
}

fn stamp(secs: u64) -> String {
    crate::peers::rfc3339(UNIX_EPOCH + Duration::from_secs(secs))
}

fn epoch_of(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Rename `from` onto `to` only when `to` does not exist: `Ok(true)` when renamed,
/// `Ok(false)` when `to` exists, an error of kind `Unsupported` when the filesystem cannot.
fn rename_no_replace(from: &Path, to: &Path) -> io::Result<bool> {
    use std::os::unix::ffi::OsStrExt;
    let f = std::ffi::CString::new(from.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let t = std::ffi::CString::new(to.as_os_str().as_bytes()).map_err(io::Error::other)?;
    match platform_rename_no_replace(&f, &t) {
        Ok(()) => Ok(true),
        Err(e) => match e.raw_os_error() {
            Some(libc::EEXIST) | Some(libc::ENOTEMPTY) => Ok(false),
            Some(libc::ENOTSUP) | Some(libc::EINVAL) | Some(libc::ENOSYS) => {
                Err(io::Error::new(io::ErrorKind::Unsupported, e))
            }
            _ => Err(e),
        },
    }
}

#[cfg(target_os = "macos")]
fn platform_rename_no_replace(from: &std::ffi::CStr, to: &std::ffi::CStr) -> io::Result<()> {
    // SAFETY: both paths are NUL-terminated strings owned by the caller.
    let rc = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn platform_rename_no_replace(from: &std::ffi::CStr, to: &std::ffi::CStr) -> io::Result<()> {
    // SAFETY: both paths are NUL-terminated strings owned by the caller; AT_FDCWD resolves
    // them as rename(2) would.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
fn platform_rename_no_replace(_: &std::ffi::CStr, _: &std::ffi::CStr) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no rename that refuses to replace on this platform",
    ))
}

/// One slot directory as read: its owner record or line, and when they were written.
#[derive(Debug, Clone)]
struct Entry {
    name: String,
    path: PathBuf,
    record: Option<OwnerRecord>,
    /// The bytes of `owner.json` and `owner`, as read: a removal acts only on these.
    seen: (Option<Vec<u8>>, Option<Vec<u8>>),
    line: Option<String>,
    written: SystemTime,
}

/// The slot directory, the prefix, and the lock every change is made under.
struct Slots {
    dir: PathBuf,
    prefix: String,
}

impl Slots {
    fn open(dir: &Path, prefix: &str) -> io::Result<Self> {
        fs::create_dir_all(dir.join(format!("{prefix}queue")))?;
        Ok(Slots {
            dir: dir.to_path_buf(),
            prefix: prefix.into(),
        })
    }

    fn slot_name(&self, k: u32) -> String {
        format!("{}{k}", self.prefix)
    }

    fn queue(&self) -> PathBuf {
        self.dir.join(format!("{}queue", self.prefix))
    }

    fn log(&self) -> PathBuf {
        self.dir.join(format!("{}reclaimed.log", self.prefix))
    }

    /// The exclusive lock every read-modify-write of the slots is made under, taken against
    /// [`LOCK_DEADLINE`]; released when the returned file is dropped.
    fn lock(&self) -> io::Result<File> {
        self.lock_within(LOCK_DEADLINE)
    }

    /// The lock, taken against `deadline`. The holder writes its pid into the file, so a
    /// caller that times out names who is inside.
    fn lock_within(&self, deadline: Duration) -> io::Result<File> {
        use std::os::unix::io::AsRawFd;
        let path = self.dir.join(format!("{}lock", self.prefix));
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        let until = Instant::now() + deadline;
        loop {
            // SAFETY: flock(2) on a descriptor this frame owns; no memory is touched.
            if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                f.set_len(0)?;
                let _ = writeln!(f, "pid {}", std::process::id());
                return Ok(f);
            }
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::WouldBlock && e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
            if Instant::now() >= until {
                let inside = fs::read_to_string(&path).unwrap_or_default();
                let who = match inside.trim() {
                    "" => "a holder that wrote no pid".to_string(),
                    who => who.to_string(),
                };
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the slot lock {} stayed held for {}s, by {who}",
                        path.display(),
                        deadline.as_secs()
                    ),
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Every slot directory under this prefix, whatever its number: one above the declared
    /// count still counts as held until its holder gives it back.
    fn entries(&self) -> Vec<Entry> {
        let Ok(dir) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        // keyed by the slot's number, so that slot 10 follows slot 9 and the map, not a sort
        // beside the renderer, is what orders them
        let out: std::collections::BTreeMap<(u64, String), Entry> = dir
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let k: u64 = name.strip_prefix(&self.prefix)?.parse().ok()?;
                let path = e.path();
                // the name breaks a tie: `-01` and `-1` are two directories, both counted
                path.is_dir()
                    .then(|| ((k, name.clone()), read_entry(name, path)))
            })
            .collect();
        out.into_values().collect()
    }

    fn waiters(&self) -> Vec<Waiter> {
        let Ok(entries) = fs::read_dir(self.queue()) else {
            return Vec::new();
        };
        let mut out: Vec<Waiter> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
            .filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<Waiter>(&b).ok())
            .map(|r| Waiter {
                identity: r.pid.to_string(),
                ..r
            })
            .collect();
        crate::order::canonical(&mut out);
        out
    }

    fn waiter_path(&self, pid: u32) -> PathBuf {
        self.queue().join(format!("{pid}.json"))
    }

    fn write_waiter(&self, w: &Waiter) -> io::Result<()> {
        let path = self.waiter_path(w.pid);
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(w).map_err(io::Error::other)?)?;
        fs::rename(&tmp, &path)
    }

    fn remove_waiter(&self, pid: u32) -> bool {
        fs::remove_file(self.waiter_path(pid)).is_ok()
    }

    /// Take slot `k` for `record`: `Ok(Some(how))` when taken, `Ok(None)` when it is held.
    fn take(&self, k: u32, record: &OwnerRecord) -> io::Result<Option<&'static str>> {
        self.take_via(k, record, rename_no_replace)
    }

    /// [`Slots::take`] with the rename handed in, so that a test can be a filesystem that has
    /// no rename refusing to replace.
    fn take_via(
        &self,
        k: u32,
        record: &OwnerRecord,
        rename: fn(&Path, &Path) -> io::Result<bool>,
    ) -> io::Result<Option<&'static str>> {
        let slot = self.dir.join(self.slot_name(k));
        if slot.exists() {
            return Ok(None);
        }
        let json = serde_json::to_vec_pretty(record).map_err(io::Error::other)?;
        let line = format!("{}\n", record.legacy_line());
        let tmp = self
            .dir
            .join(format!("{}.tmp.{}", self.slot_name(k), record.token));
        fs::create_dir(&tmp)?;
        let written = fs::write(tmp.join(OWNER_LINE), &line)
            .and_then(|()| fs::write(tmp.join(OWNER_JSON), &json));
        if let Err(e) = written {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        let renamed = rename(&tmp, &slot);
        if !matches!(renamed, Ok(true)) {
            let _ = fs::remove_dir_all(&tmp);
        }
        match renamed {
            Ok(true) => Ok(Some("rename")),
            Ok(false) => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::Unsupported => match fs::create_dir(&slot) {
                Ok(()) => {
                    // the line first: a script's reclaim test reads it, and a crash before the
                    // record leaves a slot a person can still read
                    fs::write(slot.join(OWNER_LINE), &line)?;
                    fs::write(slot.join(OWNER_JSON), &json)?;
                    Ok(Some("mkdir"))
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    /// Remove a slot whose owner files are still exactly what was read: the owner files, then
    /// the directory. `false` when they changed, or the directory holds anything else.
    fn remove_as_seen(&self, e: &Entry) -> bool {
        let now = read_entry(e.name.clone(), e.path.clone());
        let only_owner_files = fs::read_dir(&e.path).is_ok_and(|d| {
            d.flatten().all(|f| {
                let n = f.file_name();
                n == OWNER_JSON || n == OWNER_LINE
            })
        });
        if now.seen != e.seen || !only_owner_files {
            return false;
        }
        let _ = fs::remove_file(e.path.join(OWNER_JSON));
        let _ = fs::remove_file(e.path.join(OWNER_LINE));
        fs::remove_dir(&e.path).is_ok()
    }

    /// Append one line to a log in one `write(2)`, so that two writers never interleave.
    fn append(&self, path: &Path, line: &str) {
        let mut l: String = line.replace('\n', " ").chars().take(4000).collect();
        l.push('\n');
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(l.as_bytes());
        }
    }

    /// Reclaim every slot whose holder is proven gone, logging each before it is removed;
    /// the holders reclaimed.
    fn reclaim(&self, limits: &SlotLimits, here: &Here) -> Vec<SlotHolder> {
        let at = epoch_of(here.now);
        let mut gone = Vec::new();
        for e in self.entries() {
            let h = holder_view(&e, here, at);
            if h.liveness != SlotLiveness::Dead {
                continue;
            }
            let record = e
                .record
                .as_ref()
                .and_then(|r| serde_json::to_value(r).ok())
                .unwrap_or(serde_json::Value::Null);
            let entry = serde_json::json!({
                "at": stamp(at),
                "event": "reclaimed",
                "slot": e.name,
                "reason": h.reason,
                "by_pid": std::process::id(),
                "by_host": here.host,
                "record": record,
                "line": e.line,
            });
            self.append(&self.log(), &entry.to_string());
            if let Some(legacy) = &limits.legacy_log {
                let line = e.line.clone().unwrap_or_else(|| "(no owner line)".into());
                self.append(
                    &self.dir.join(legacy),
                    &format!(
                        "{} reclaimed by majordomus pid {}: {line}",
                        stamp(at),
                        std::process::id()
                    ),
                );
            }
            if self.remove_as_seen(&e) {
                gone.push(h);
            } else {
                let left = serde_json::json!({
                    "at": stamp(now()),
                    "event": "left",
                    "slot": e.name,
                    "reason": "the slot changed between its judgement and its removal, or holds other files",
                });
                self.append(&self.log(), &left.to_string());
            }
        }
        gone
    }
}

fn read_entry(name: String, path: PathBuf) -> Entry {
    let json = fs::read(path.join(OWNER_JSON)).ok();
    let line_bytes = fs::read(path.join(OWNER_LINE)).ok();
    let record = json.as_deref().and_then(OwnerRecord::parse);
    let line = line_bytes.as_deref().map(|b| {
        String::from_utf8_lossy(b)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    });
    let written = owner::modified(&path.join(OWNER_LINE))
        .or_else(|| owner::modified(&path))
        .unwrap_or(UNIX_EPOCH);
    Entry {
        name,
        path,
        record,
        seen: (json, line_bytes),
        line,
        written,
    }
}

fn holder_view(e: &Entry, here: &Here, at: u64) -> SlotHolder {
    if let Some(r) = &e.record {
        let j = owner::judge(r, here);
        let since = owner::parse_rfc3339(&r.taken_at)
            .map(epoch_of)
            .unwrap_or_else(|| epoch_of(e.written));
        return SlotHolder {
            slot: e.name.clone(),
            pid: r.pid,
            purpose: r.purpose.clone(),
            since: stamp(since),
            age_seconds: at.saturating_sub(since),
            liveness: j.liveness,
            reason: j.reason,
            typed: true,
            host: Some(r.host.clone()),
            session: r.session.clone(),
        };
    }
    let since = epoch_of(e.written);
    let j = match &e.line {
        Some(line) => owner::judge_legacy(line, e.written, here),
        None => owner::Judgement {
            liveness: SlotLiveness::Ownerless,
            reason: "the slot has no owner file; it stays held until a person decides".into(),
        },
    };
    SlotHolder {
        slot: e.name.clone(),
        pid: e.line.as_deref().and_then(owner::legacy_pid).unwrap_or(0),
        purpose: e.line.clone().unwrap_or_else(|| "(no owner file)".into()),
        since: stamp(since),
        age_seconds: at.saturating_sub(since),
        liveness: j.liveness,
        reason: j.reason,
        typed: false,
        host: None,
        session: None,
    }
}

fn here_for(limits: &SlotLimits) -> Here {
    Here::now(
        owner::DEFAULT_HEARTBEAT_TTL,
        Duration::from_secs(limits.legacy_reclaim_after_seconds),
    )
}

fn snapshot(slots: &Slots, limits: &SlotLimits, volume: &Path) -> SlotStatus {
    let here = here_for(limits);
    let at = epoch_of(here.now);
    let holders: Vec<SlotHolder> = slots
        .entries()
        .iter()
        .map(|e| holder_view(e, &here, at))
        .collect();
    let held = holders
        .iter()
        .filter(|h| h.liveness != SlotLiveness::Dead)
        .count();
    let free = free_mib(volume);
    let waiting_on = waiting_on(held, limits);
    let waiters: Vec<SlotWaiter> = slots
        .waiters()
        .iter()
        .filter(|w| waiter_alive(w))
        .map(|r| SlotWaiter {
            pid: r.pid,
            purpose: r.purpose.clone(),
            since: stamp(r.since),
            waiting_seconds: at.saturating_sub(r.since),
            waiting_on: waiting_on.clone(),
        })
        .collect();
    let load = load_average();
    let cpus = std::thread::available_parallelism()
        .ok()
        .and_then(|n| u32::try_from(n.get()).ok());
    let load_clause = match (load, cpus) {
        (Some([one, _]), Some(n)) => format!("; load {one:.1} on {n} cpus"),
        _ => String::new(),
    };
    let summary = format!(
        "{}; {}; {} waiting{load_clause}",
        waiting_on.trim_start_matches(&format!("{WAITING_ON}: ")),
        match (free, limits.min_free_gib) {
            (Some(f), Some(g)) => format!("{} GiB free, floor {g} GiB", f / 1024),
            (Some(f), None) => format!("{} GiB free, no floor declared", f / 1024),
            (None, _) => "free space not measured".into(),
        },
        waiters.len()
    );
    SlotStatus {
        directory: slots.dir.display().to_string(),
        limits: limits.clone(),
        free_mib: free,
        volume: volume.display().to_string(),
        load,
        cpus,
        held,
        holders,
        waiters,
        summary,
    }
}

fn waiter_alive(w: &Waiter) -> bool {
    owner::judge_pid(w.pid, w.started.as_deref()).liveness != SlotLiveness::Dead
}

fn waiting_on(held: usize, limits: &SlotLimits) -> String {
    match limits.slots {
        Some(n) => format!("{WAITING_ON}: {held} of {n} held"),
        None => format!("{WAITING_ON}: {held} held, no limit declared"),
    }
}

/// The holders not proven gone, in one clause: `pid 123 (cargo build, 4m 2s, alive), ...`.
fn named(holders: &[SlotHolder]) -> String {
    let live: Vec<String> = holders
        .iter()
        .filter(|h| h.liveness != SlotLiveness::Dead)
        .map(|h| {
            let liveness = serde_json::to_value(h.liveness)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            format!(
                "pid {} ({}, {}m {}s, {liveness})",
                h.pid,
                h.purpose,
                h.age_seconds / 60,
                h.age_seconds % 60
            )
        })
        .collect();
    if live.is_empty() {
        "no holder".into()
    } else {
        live.join(", ")
    }
}

/// The slot directory as it stands, for a work whose files go to `volume` (the slot
/// directory's own when `None`). Reads only: a dead holder is reported, not removed.
pub fn status(dir: &Path, limits: &SlotLimits, volume: Option<&Path>) -> io::Result<SlotStatus> {
    // a read creates nothing: a directory nobody has taken a slot in yet holds no record
    let slots = Slots {
        dir: dir.to_path_buf(),
        prefix: limits.prefix.clone(),
    };
    Ok(snapshot(&slots, limits, volume.unwrap_or(dir)))
}

/// Take a slot for `request.pid`, waiting in arrival order up to the request's bound.
///
/// Errors are only the directory's: it could not be created, locked within the deadline, or
/// written. Every judgement — admitted, already held, refused for disk or for a full machine —
/// is a [`SlotAnswer`].
pub fn acquire(dir: &Path, limits: &SlotLimits, request: &Request) -> io::Result<SlotAnswer> {
    if !crate::lease::alive(request.pid) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "pid {} is not a running process, so it cannot hold a slot",
                request.pid
            ),
        ));
    }
    let slots = Slots::open(dir, &limits.prefix)?;
    let volume = request.volume.clone().unwrap_or_else(|| dir.to_path_buf());
    let wait = request
        .wait
        .unwrap_or_else(|| Duration::from_secs(limits.wait_seconds.unwrap_or(0)));
    let started = Instant::now();
    let mine = OwnerRecord::for_process(request.pid, &request.purpose);
    let queued = Waiter {
        pid: request.pid,
        started: mine.pid_start.clone(),
        purpose: mine.purpose.clone(),
        since: now(),
        identity: request.pid.to_string(),
    };
    let mut reclaimed = Vec::new();
    loop {
        let decided = {
            let _guard = slots.lock()?;
            let here = here_for(limits);
            reclaimed.extend(slots.reclaim(limits, &here));
            for w in slots.waiters() {
                if !waiter_alive(&w) {
                    slots.remove_waiter(w.pid);
                }
            }
            admit(&slots, limits, &mine, &queued, &volume, &here)?
        };
        let waited = started.elapsed().as_secs();
        match decided {
            Admission::Decided(verdict, refusal, taken) => {
                let _guard = slots.lock()?;
                slots.remove_waiter(mine.pid);
                let (slot, taken_by) = match taken {
                    Some((s, how)) => (Some(s), how),
                    None => (None, None),
                };
                let token = taken_by.as_ref().map(|_| mine.token.clone());
                return Ok(SlotAnswer {
                    verdict,
                    refusal,
                    slot,
                    token,
                    taken_by,
                    waited_seconds: waited,
                    reclaimed,
                    status: snapshot(&slots, limits, &volume),
                });
            }
            Admission::Wait if started.elapsed() >= wait => {
                let _guard = slots.lock()?;
                slots.remove_waiter(mine.pid);
                let status = snapshot(&slots, limits, &volume);
                let refusal = SlotRefusal {
                    reason: SlotRefusalReason::SlotsFull,
                    detail: format!(
                        "{} of {} machine slots stayed held for {waited}s: {}; the limit is rule {} clause 7, declared at {}",
                        status.held,
                        limits.slots.unwrap_or_default(),
                        named(&status.holders),
                        limits.rule,
                        limits.declared_in
                    ),
                    remedy: "wait for a holder to finish and ask again (a longer wait), or run the work on another machine (majordomus offload)".into(),
                };
                return Ok(SlotAnswer {
                    verdict: SlotVerdict::Refused,
                    refusal: Some(refusal),
                    slot: None,
                    token: None,
                    taken_by: None,
                    waited_seconds: waited,
                    reclaimed,
                    status,
                });
            }
            Admission::Wait => std::thread::sleep(
                request
                    .poll
                    .min(wait.saturating_sub(started.elapsed()))
                    .max(Duration::from_millis(50)),
            ),
        }
    }
}

/// A slot that was taken: its name and how it was taken (`None` when it was held already).
type Taken = Option<(String, Option<String>)>;

enum Admission {
    Decided(SlotVerdict, Option<SlotRefusal>, Taken),
    Wait,
}

/// One look, under the lock: admit, refuse, or enter (or stay in) the queue.
fn admit(
    slots: &Slots,
    limits: &SlotLimits,
    mine: &OwnerRecord,
    queued: &Waiter,
    volume: &Path,
    here: &Here,
) -> io::Result<Admission> {
    let at = epoch_of(here.now);
    let entries = slots.entries();
    let own = entries.iter().find(|e| {
        e.record
            .as_ref()
            .is_some_and(|r| r.same_holder(mine.pid, mine.pid_start.as_deref(), None))
    });
    if let Some(own) = own {
        return Ok(Admission::Decided(
            SlotVerdict::AlreadyHeld,
            None,
            Some((own.name.clone(), None)),
        ));
    }
    let views: Vec<SlotHolder> = entries.iter().map(|e| holder_view(e, here, at)).collect();
    if let Some(floor) = limits.min_free_gib {
        if let Some(free) = free_mib(volume) {
            if free < floor.saturating_mul(1024) {
                return Ok(Admission::Decided(
                    SlotVerdict::Refused,
                    Some(SlotRefusal {
                        reason: SlotRefusalReason::DiskFloor,
                        detail: format!(
                            "{} GiB ({free} MiB) free on the volume of {}, under the floor of {floor} GiB (rule {} clause 7, declared at {}); holders: {}",
                            free / 1024,
                            volume.display(),
                            limits.rule,
                            limits.declared_in,
                            named(&views)
                        ),
                        remedy: "free space first (scripts/reap-orphans --targets, then --reclaim), or run the work on another machine (majordomus offload)".into(),
                    }),
                    None,
                ));
            }
        }
    }
    let held = views
        .iter()
        .filter(|h| h.liveness != SlotLiveness::Dead)
        .count();
    // arrival order: the waiters that came before this one are admitted before it
    let waiters = slots.waiters();
    let since = waiters
        .iter()
        .find(|w| w.pid == mine.pid)
        .map_or(queued.since, |q| q.since);
    let ahead = waiters
        .iter()
        .filter(|w| w.pid != mine.pid && (w.since, w.pid) < (since, mine.pid))
        .count();
    let candidates: Vec<u32> = match limits.slots {
        // the highest number first: the low numbers a script knows stay free longest
        Some(n) if held + ahead < n as usize => (1..=n).rev().collect(),
        Some(_) => Vec::new(),
        None => {
            let next = u32::try_from(entries.len()).unwrap_or(u32::MAX - 1) + 1;
            (1..=next).collect()
        }
    };
    for k in candidates {
        if let Some(how) = slots.take(k, mine)? {
            return Ok(Admission::Decided(
                SlotVerdict::Admitted,
                None,
                Some((slots.slot_name(k), Some(how.to_string()))),
            ));
        }
    }
    if !waiters.iter().any(|w| w.pid == mine.pid) {
        slots.write_waiter(queued)?;
    }
    Ok(Admission::Wait)
}

/// Give back the slot `pid` holds, and withdraw it from the queue if it waits.
///
/// Compare-and-delete: a slot is removed only when its owner record names this holder — the
/// `token` when one is given, else this host, `pid` and the pid's current start time — and
/// only while its owner files are exactly what was read. A slot that names `pid` with another
/// start time, or another token, is another holder's and is left, and the answer says whose.
pub fn release(
    dir: &Path,
    limits: &SlotLimits,
    pid: u32,
    token: Option<&str>,
) -> io::Result<SlotRelease> {
    let slots = Slots::open(dir, &limits.prefix)?;
    let _guard = slots.lock()?;
    let here = here_for(limits);
    let at = epoch_of(here.now);
    let start = process_start(pid);
    let entries = slots.entries();
    let withdrew_waiter = slots.remove_waiter(pid);
    let mine = entries.iter().find(|e| {
        e.record
            .as_ref()
            .is_some_and(|r| r.same_holder(pid, start.as_deref(), token))
    });
    if let Some(e) = mine {
        let view = holder_view(e, &here, at);
        let released = slots.remove_as_seen(e);
        let refused = (!released).then(|| {
            format!(
                "{} changed while it was being given back; left as it is",
                e.name
            )
        });
        return Ok(SlotRelease {
            released,
            holder: Some(view),
            withdrew_waiter,
            refused,
        });
    }
    let other = entries
        .iter()
        .find(|e| e.record.as_ref().is_some_and(|r| r.pid == pid))
        .map(|e| holder_view(e, &here, at));
    let refused = other.as_ref().map(|h| {
        format!(
            "{} names pid {pid} of another holder ({}, since {}); only that holder gives it back",
            h.slot, h.reason, h.since
        )
    });
    Ok(SlotRelease {
        released: false,
        holder: other,
        withdrew_waiter,
        refused,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("mj-slot-{name}-{}-{}", std::process::id(), now()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// A process of this machine that runs until it is killed.
    fn sleeper() -> Child {
        Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs")
    }

    fn dead_pid() -> u32 {
        let mut c = Command::new("true").spawn().unwrap();
        c.wait().unwrap();
        c.id()
    }

    fn quick(pid: u32, purpose: &str, wait_ms: u64) -> Request {
        Request {
            pid,
            purpose: purpose.into(),
            wait: Some(Duration::from_millis(wait_ms)),
            poll: Duration::from_millis(50),
            volume: None,
        }
    }

    fn stop(mut c: Child) {
        let _ = c.kill();
        let _ = c.wait();
    }

    /// A slot as a plain script takes it: `mkdir`, then a line, written `age` ago.
    fn script_slot(d: &Path, name: &str, line: Option<&str>, age: Duration) {
        let p = d.join(name);
        fs::create_dir_all(&p).unwrap();
        if let Some(l) = line {
            fs::write(p.join(OWNER_LINE), format!("{l}\n")).unwrap();
            let f = File::options()
                .write(true)
                .open(p.join(OWNER_LINE))
                .unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
        }
    }

    #[test]
    fn n_holders_are_admitted_and_the_next_waits_its_bound_and_is_refused_naming_them() {
        let d = dir("full");
        let limits = SlotLimits::declared(Some(2), None, None);
        let (a, b, c) = (sleeper(), sleeper(), sleeper());
        for (p, what) in [(&a, "build a"), (&b, "build b")] {
            let got = acquire(&d, &limits, &quick(p.id(), what, 0)).unwrap();
            assert_eq!(got.verdict, SlotVerdict::Admitted, "{what}");
            assert_eq!(got.taken_by.as_deref(), Some("rename"));
            assert_eq!(got.token.as_ref().map(String::len), Some(32));
            let slot = d.join(got.slot.unwrap());
            let line = fs::read_to_string(slot.join(OWNER_LINE)).unwrap();
            assert!(line.contains(&format!(" {} {what}", p.id())), "{line}");
            assert!(OwnerRecord::parse(&fs::read(slot.join(OWNER_JSON)).unwrap()).is_some());
        }
        assert!(
            d.join(".machine-slot-2").is_dir(),
            "the highest number first"
        );
        assert!(d.join(".machine-slot-1").is_dir());
        let t = Instant::now();
        let third = acquire(&d, &limits, &quick(c.id(), "build c", 300)).unwrap();
        assert!(
            t.elapsed() >= Duration::from_millis(300),
            "it waited its bound"
        );
        assert!(t.elapsed() < Duration::from_secs(5), "and no longer");
        assert_eq!(third.verdict, SlotVerdict::Refused);
        let r = third.refusal.expect("a refusal");
        assert_eq!(r.reason, SlotRefusalReason::SlotsFull);
        assert!(
            r.detail.contains(&format!("pid {} (build a", a.id())),
            "{}",
            r.detail
        );
        assert!(
            r.detail.contains(&format!("pid {} (build b", b.id())),
            "{}",
            r.detail
        );
        assert!(r.detail.contains(RULE), "{}", r.detail);
        assert!(
            third.status.waiters.is_empty(),
            "a refused waiter leaves the queue"
        );
        for p in [a, b, c] {
            stop(p);
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_dead_holder_is_reclaimed_logged_and_named() {
        let d = dir("dead");
        let limits = SlotLimits {
            legacy_log: Some(".build-slots.reclaimed".into()),
            ..SlotLimits::declared(Some(1), None, None)
        };
        let a = sleeper();
        let pid = a.id();
        let first = acquire(&d, &limits, &quick(pid, "gone soon", 0)).unwrap();
        assert_eq!(first.verdict, SlotVerdict::Admitted);
        stop(a);
        assert_eq!(
            status(&d, &limits, None).unwrap().holders[0].liveness,
            SlotLiveness::Dead,
            "reported, not removed, by a read"
        );
        let b = sleeper();
        let got = acquire(&d, &limits, &quick(b.id(), "next", 0)).unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted);
        assert_eq!(got.reclaimed.len(), 1);
        assert_eq!(got.reclaimed[0].pid, pid);
        assert!(got.reclaimed[0].reason.contains("is not running"));
        assert_eq!(got.status.held, 1);
        let log = fs::read_to_string(d.join(".machine-slot-reclaimed.log")).unwrap();
        let entry: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
        assert_eq!(entry["event"], "reclaimed");
        assert_eq!(
            entry["record"]["pid"], pid,
            "the whole record is logged: {log}"
        );
        let legacy = fs::read_to_string(d.join(".build-slots.reclaimed")).unwrap();
        assert!(legacy.contains(&format!(" {pid} gone soon")), "{legacy}");
        stop(b);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_live_pid_with_another_start_time_is_a_reused_pid_and_is_reclaimed() {
        let d = dir("reused");
        let limits = SlotLimits::declared(Some(1), None, None);
        let slots = Slots::open(&d, &limits.prefix).unwrap();
        // this test's own pid runs, but not since the time this record says
        let mut forged = OwnerRecord::for_process(std::process::id(), "an earlier process");
        forged.pid_start = Some("1.000000".into());
        assert!(slots.take(1, &forged).unwrap().is_some());
        let b = sleeper();
        let got = acquire(&d, &limits, &quick(b.id(), "after reuse", 0)).unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted);
        assert_eq!(got.reclaimed[0].purpose, "an earlier process");
        stop(b);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_scripts_slot_is_counted_and_judged_by_the_owners_rule() {
        let d = dir("script");
        let limits = SlotLimits::declared(Some(4), None, None);
        let gone = dead_pid();
        let live = sleeper();
        let old = Duration::from_secs(1200);
        let recent = Duration::from_secs(30);
        // dead past ten minutes: reclaimed; dead inside: kept; no pid: kept; no owner: kept
        script_slot(
            &d,
            ".machine-slot-1",
            Some(&format!("s1 {gone} cargo test")),
            old,
        );
        script_slot(
            &d,
            ".machine-slot-2",
            Some(&format!("s2 {gone} cargo test")),
            recent,
        );
        script_slot(&d, ".machine-slot-3", Some("FREE / PAUSED"), old);
        script_slot(&d, ".machine-slot-7", None, old);
        script_slot(&d, ".machine-slot-x", Some("not a slot"), old);
        let s = status(&d, &limits, None).unwrap();
        let by: std::collections::BTreeMap<&str, SlotLiveness> = s
            .holders
            .iter()
            .map(|h| (h.slot.as_str(), h.liveness))
            .collect();
        assert_eq!(by[".machine-slot-1"], SlotLiveness::Dead);
        assert_eq!(by[".machine-slot-2"], SlotLiveness::Unverified);
        assert_eq!(by[".machine-slot-3"], SlotLiveness::Unverified);
        assert_eq!(
            by[".machine-slot-7"],
            SlotLiveness::Ownerless,
            "above N it still counts"
        );
        assert!(!by.contains_key(".machine-slot-x"));
        assert_eq!(s.held, 3);
        assert!(s.holders.iter().all(|h| !h.typed));
        let got = acquire(&d, &limits, &quick(live.id(), "after a script", 0)).unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted, "{got:?}");
        assert_eq!(
            got.slot.as_deref(),
            Some(".machine-slot-4"),
            "the highest free number"
        );
        assert_eq!(got.reclaimed.len(), 1);
        assert_eq!(got.reclaimed[0].slot, ".machine-slot-1");
        assert!(
            !d.join(".machine-slot-1").exists(),
            "the dead script's slot is gone"
        );
        assert!(
            d.join(".machine-slot-7").is_dir(),
            "an ownerless slot is never removed"
        );
        stop(live);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_release_is_compare_and_delete_and_never_frees_another_holders_slot() {
        let d = dir("release");
        let limits = SlotLimits::declared(Some(2), None, None);
        let a = sleeper();
        let got = acquire(&d, &limits, &quick(a.id(), "mine", 0)).unwrap();
        let token = got.token.clone().unwrap();
        // another token is another holder: refused, nothing removed
        let wrong = release(&d, &limits, a.id(), Some("not-the-token")).unwrap();
        assert!(!wrong.released);
        assert!(wrong.refused.unwrap().contains("another holder"));
        assert_eq!(status(&d, &limits, None).unwrap().held, 1);
        // a pid nobody holds: nothing to do, nothing refused
        let none = release(&d, &limits, dead_pid(), None).unwrap();
        assert!(!none.released && none.refused.is_none() && none.holder.is_none());
        // a slot whose files changed since they were read is left
        let slots = Slots::open(&d, &limits.prefix).unwrap();
        let e = slots.entries().remove(0);
        let mut changed = e.clone();
        changed.seen.1 = Some(b"someone else 1 took it\n".to_vec());
        assert!(!slots.remove_as_seen(&changed));
        // the holder's own token gives it back
        let ok = release(&d, &limits, a.id(), Some(&token)).unwrap();
        assert!(ok.released, "{ok:?}");
        assert_eq!(status(&d, &limits, None).unwrap().held, 0);
        // and by pid and start, without a token
        let again = acquire(&d, &limits, &quick(a.id(), "mine again", 0)).unwrap();
        assert_eq!(again.verdict, SlotVerdict::Admitted);
        assert!(release(&d, &limits, a.id(), None).unwrap().released);
        stop(a);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_disk_floor_refuses_at_once_naming_the_measurement() {
        let d = dir("floor");
        let limits = SlotLimits::declared(Some(5), Some(u64::MAX / 4096), None);
        let t = Instant::now();
        let got = acquire(&d, &limits, &quick(std::process::id(), "too big", 10_000)).unwrap();
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "a disk refusal does not wait"
        );
        assert_eq!(got.verdict, SlotVerdict::Refused);
        let r = got.refusal.unwrap();
        assert_eq!(r.reason, SlotRefusalReason::DiskFloor);
        assert!(r.detail.contains("MiB) free"), "{}", r.detail);
        assert_eq!(got.status.held, 0, "nothing was taken");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_waiter_is_listed_with_what_it_waits_on_and_is_admitted_in_turn() {
        let d = dir("queue");
        let limits = SlotLimits::declared(Some(1), None, None);
        let (a, b) = (sleeper(), sleeper());
        acquire(&d, &limits, &quick(a.id(), "first", 0)).unwrap();
        let (dd, l2, bp) = (d.clone(), limits.clone(), b.id());
        let waiting =
            std::thread::spawn(move || acquire(&dd, &l2, &quick(bp, "second", 10_000)).unwrap());
        let mut seen = None;
        for _ in 0..100 {
            let s = status(&d, &limits, None).unwrap();
            if let Some(w) = s.waiters.first() {
                seen = Some(w.clone());
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let w = seen.expect("the waiter is listed");
        assert_eq!((w.pid, w.purpose.as_str()), (b.id(), "second"));
        assert_eq!(w.waiting_on, "machine.slot: 1 of 1 held");
        assert!(release(&d, &limits, a.id(), None).unwrap().released);
        let got = waiting.join().unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted);
        assert!(got.status.waiters.is_empty());
        for p in [a, b] {
            stop(p);
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_dead_waiter_is_dropped_from_the_queue() {
        let d = dir("deadwaiter");
        let limits = SlotLimits::declared(Some(1), None, None);
        let slots = Slots::open(&d, &limits.prefix).unwrap();
        let gone = dead_pid();
        let w = Waiter {
            pid: gone,
            started: None,
            purpose: "a waiter that died".into(),
            since: 1,
            identity: String::new(),
        };
        slots.write_waiter(&w).unwrap();
        assert!(
            status(&d, &limits, None).unwrap().waiters.is_empty(),
            "not listed"
        );
        let a = sleeper();
        let got = acquire(&d, &limits, &quick(a.id(), "after it", 0)).unwrap();
        assert_eq!(
            got.verdict,
            SlotVerdict::Admitted,
            "a dead waiter is not ahead"
        );
        assert!(!slots.waiter_path(gone).exists());
        stop(a);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn undeclared_limits_admit_and_say_so() {
        let d = dir("undeclared");
        let limits = SlotLimits::declared(None, None, None);
        let (a, b) = (sleeper(), sleeper());
        let got = acquire(&d, &limits, &quick(a.id(), "anything", 0)).unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted);
        let got = acquire(&d, &limits, &quick(b.id(), "and more", 0)).unwrap();
        assert_eq!(got.verdict, SlotVerdict::Admitted);
        assert_eq!(got.status.held, 2);
        let summary = &got.status.summary;
        assert!(summary.contains("no limit declared"), "{summary}");
        assert!(summary.contains("no floor declared"), "{summary}");
        stop(a);
        stop(b);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_pid_that_does_not_run_cannot_hold_a_slot() {
        let d = dir("nopid");
        let limits = SlotLimits::declared(Some(1), None, None);
        let err = acquire(&d, &limits, &quick(dead_pid(), "x", 0)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_process_that_holds_a_slot_and_asks_again_is_told_it_holds_one_not_two() {
        let d = dir("again");
        let limits = SlotLimits::declared(Some(2), None, None);
        let a = sleeper();
        let first = acquire(&d, &limits, &quick(a.id(), "a build", 0)).unwrap();
        assert_eq!(first.verdict, SlotVerdict::Admitted);
        let again = acquire(&d, &limits, &quick(a.id(), "a build", 0)).unwrap();
        assert_eq!(again.verdict, SlotVerdict::AlreadyHeld);
        assert_eq!(again.slot, first.slot);
        assert_eq!(again.token, None, "the token is given once, to the taker");
        assert_eq!(again.status.held, 1, "one slot, not two");
        stop(a);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_floor_the_disk_meets_admits_and_a_volume_that_cannot_be_measured_is_not_judged() {
        let d = dir("met");
        let met = SlotLimits::declared(Some(5), Some(0), None);
        let got = acquire(&d, &met, &quick(std::process::id(), "small", 0)).unwrap();
        assert_eq!(
            got.verdict,
            SlotVerdict::Admitted,
            "every disk has 0 GiB free"
        );
        assert!(
            release(&d, &met, std::process::id(), None)
                .unwrap()
                .released
        );
        let nowhere = PathBuf::from(format!("mj-slot-nowhere-{}/work", std::process::id()));
        assert_eq!(free_mib(&nowhere), None);
        let unmet = SlotLimits::declared(Some(5), Some(u64::MAX / 4096), None);
        let request = Request {
            volume: Some(nowhere),
            ..quick(std::process::id(), "unmeasured", 0)
        };
        let got = acquire(&d, &unmet, &request).unwrap();
        assert_eq!(
            got.verdict,
            SlotVerdict::Admitted,
            "no measurement, no refusal"
        );
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_directory_named_by_the_environment_wins_and_an_empty_name_is_none() {
        let root = dir("named");
        fs::create_dir_all(&root).unwrap();
        let named = std::ffi::OsString::from("/somewhere/slots");
        assert_eq!(
            directory_from(Some(named), &root),
            Some(PathBuf::from("/somewhere/slots"))
        );
        assert_eq!(directory_from(None, &root), None);
        assert_eq!(directory_from(Some("".into()), &root), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_held_lock_times_out_naming_who_is_inside() {
        let d = dir("lock");
        let slots = Slots::open(&d, DEFAULT_PREFIX).unwrap();
        let held = slots.lock().unwrap();
        // flock is per open file description: a second open in this process contends
        let err = slots.lock_within(Duration::from_millis(100)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        let me = format!("pid {}", std::process::id());
        assert!(err.to_string().contains(&me), "{err}");
        drop(held);
        // given back, it is taken again; the bound is generous because a child another test
        // forks holds a copy of the descriptor until it execs, which a loaded machine delays
        let again = slots.lock_within(Duration::from_secs(10));
        assert!(again.is_ok(), "{:?}", again.err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_name_from_the_policy_is_one_file_name_and_the_load_is_measured() {
        assert!(valid_name(".build-slot-"));
        for bad in ["", "a/b", "..", ".", "x\0y"] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        let p = crate::policy::HeavyWorkPolicy {
            prefix: Some("../escape".into()),
            legacy_log: Some(".build-slots.reclaimed".into()),
            legacy_reclaim_after_seconds: Some(60),
            ..Default::default()
        };
        let l = SlotLimits::from_policy(&p, ".ai/repo/policy.yaml");
        assert_eq!(l.prefix, DEFAULT_PREFIX, "a path is not a prefix");
        assert_eq!(l.legacy_log.as_deref(), Some(".build-slots.reclaimed"));
        assert_eq!(l.legacy_reclaim_after_seconds, 60);
        assert!(load_average().is_some());
        assert!(process_start(std::process::id()).is_some());
    }

    #[test]
    fn a_slot_taken_already_is_not_taken_twice_and_an_empty_one_is_not_replaced() {
        let d = dir("twice");
        let slots = Slots::open(&d, DEFAULT_PREFIX).unwrap();
        let r = OwnerRecord::for_process(std::process::id(), "first");
        assert_eq!(slots.take(1, &r).unwrap(), Some("rename"));
        let other = OwnerRecord::for_process(std::process::id(), "second");
        assert_eq!(slots.take(1, &other).unwrap(), None);
        // an empty directory a script just made is not replaced either
        fs::create_dir(d.join(".machine-slot-2")).unwrap();
        let tmp = d.join("tmp-dir");
        fs::create_dir(&tmp).unwrap();
        assert!(!rename_no_replace(&tmp, &d.join(".machine-slot-2")).unwrap());
        assert!(tmp.is_dir(), "nothing moved");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn without_a_rename_that_refuses_to_replace_the_slot_is_made_and_its_line_written_first() {
        let d = dir("mkdir");
        let slots = Slots::open(&d, DEFAULT_PREFIX).unwrap();
        let unsupported: fn(&Path, &Path) -> io::Result<bool> =
            |_, _| Err(io::Error::new(io::ErrorKind::Unsupported, "not here"));
        let r = OwnerRecord::for_process(std::process::id(), "on a plain filesystem");
        assert_eq!(slots.take_via(1, &r, unsupported).unwrap(), Some("mkdir"));
        let slot = d.join(".machine-slot-1");
        assert!(slot.join(OWNER_LINE).is_file() && slot.join(OWNER_JSON).is_file());
        assert_eq!(
            slots.take_via(1, &r, unsupported).unwrap(),
            None,
            "held is held"
        );
        let leftovers = fs::read_dir(&d)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .count();
        assert_eq!(leftovers, 0, "the staging directory is removed");
        let broken: fn(&Path, &Path) -> io::Result<bool> =
            |_, _| Err(io::Error::from_raw_os_error(libc::EACCES));
        assert!(
            slots.take_via(2, &r, broken).is_err(),
            "another failure is an error"
        );
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_dead_slot_holding_other_files_is_logged_and_left() {
        let d = dir("left");
        let limits = SlotLimits::declared(Some(2), None, None);
        let gone = dead_pid();
        let old = Duration::from_secs(1200);
        script_slot(
            &d,
            ".machine-slot-1",
            Some(&format!("s {gone} cargo test")),
            old,
        );
        fs::write(d.join(".machine-slot-1/notes"), "a file of the holder's").unwrap();
        let slots = Slots::open(&d, &limits.prefix).unwrap();
        let gone_now = slots.reclaim(&limits, &here_for(&limits));
        assert!(gone_now.is_empty(), "nothing was removed");
        assert!(d.join(".machine-slot-1/notes").is_file());
        assert!(
            d.join(".machine-slot-1/owner").is_file(),
            "its owner line is kept too"
        );
        let log = fs::read_to_string(slots.log()).unwrap();
        assert!(log.contains("\"event\":\"reclaimed\""), "{log}");
        assert!(log.contains("\"event\":\"left\""), "{log}");
        fs::remove_dir_all(&d).unwrap();
    }
}
