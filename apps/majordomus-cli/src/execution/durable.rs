//! The execution journal (I4480): what a server accepted, and every event it published, kept
//! on disk so that the server that starts next can still answer for them.
//!
//! One file per execution, `<id>.jsonl`, under `.ai/local/state/executions/` of the checkout
//! (the convention of `.ai/local/state/served/`: checkout state, never tracked). Each line is
//! one JSON object with `journal: 1` and exactly one of
//!
//! ```text
//!   { "journal": 1, "snapshot": <Execution>,       the record as it stood: at acceptance, when
//!     "accepted": <ns> }                           its input was placed, at its outcome, and
//!                                                  at the head of a compacted file; `accepted`
//!                                                  orders executions a second apart or less
//!   { "journal": 1, "event": <ExecutionEvent> }    one event, exactly as the stream carried it
//! ```
//!
//! An execution another process runs and reports here adds a third kind of line,
//! `{ "journal": 1, "reported": <n> }`: the reporter's sequence the store holds everything up
//! to, so that a server started while the reporter still runs resumes its report where it was.
//!
//! A reader takes the last snapshot and folds the events after its `last_sequence` into it,
//! which is how the store itself builds a snapshot, so the record a restart answers is the
//! one the stream described. A line that does not parse — the torn last line of a process
//! that was killed mid-write, or bytes that are not UTF-8 — is counted and passed over, never
//! fatal: every complete line before and after it still counts, an append starts on a line of
//! its own whatever the file ends with, and the file is written again whole at the next start.
//! A gap in the events (lines lost between two that were kept) is kept as it is: the events
//! before it still count, and a page of the history stops at it, so the next page names the
//! missing sequences as dropped rather than running over them.
//!
//! Bounded like the store. A file holds at most [`super::Limits::max_events`] lines after its
//! head: the append that reaches the bound compacts the file to its newest three quarters
//! behind a fresh snapshot, so a long run costs a constant amount of disk and the head of the
//! file says from which sequence its events are kept. The number of files is the store's
//! number of executions: a record the store forgets is removed from disk in the same step. A
//! file is replaced only by writing beside it, syncing, renaming over it and syncing the
//! directory, so a crash leaves the old file or the new one, never an empty one; and a file
//! nothing can be rebuilt from is set aside as `<id>.jsonl.damaged`, never deleted.
//!
//! Durable at the moments that decide (I4885). A line written is in the operating system's
//! cache, and a power loss takes what the cache had not handed to the disk. Every snapshot
//! line, every event that moves the execution's state (accepted, queued, claimed, started,
//! verifying, cancelling, and each outcome) and the first line written after
//! [`SYNC_INTERVAL`] without one are followed by `fdatasync`; a file that is created or
//! replaced is followed by an `fsync` of the directory, so its name survives too. Between two
//! such lines a run's output lines are not synced one by one: the measured cost of a sync per
//! line (docs/EXECUTIONS.md) is paid under the store's lock, by every execution, and a power
//! loss then takes at most the output of the last second, never a transition. On macOS the
//! standard library's sync asks `F_FULLFSYNC`, which is what makes a sync cost milliseconds
//! there.
//!
//! The digest of a keyed start's input (I4885) is kept on the snapshot lines, as `digest`, when
//! the input the journal holds is the whole input the digest was taken over — nothing of it was
//! redacted — so that it says nothing the file does not already say. A key read back with its
//! digest answers a repeated start with its execution, as it did before the restart; one read
//! back without (an input with a redacted value) still refuses it as a conflict naming it.
//!
//! The worker a run spawned (I4885) is named beside its file, `<id>.worker.pid`: the process
//! group's leader, the boot it ran in and its start time as `ps` gives it. A server that is
//! killed leaves that group running with nobody reading its output; the next server reads the
//! file of every execution it finds unfinished and stops the group by that exact pid, only
//! when the pid still leads its group and started when the file says ([`settle`]), never by a
//! pattern, and says on the execution what it found.
//!
//! Nothing secret is written. An input reaches the store already redacted by its schema
//! ([`super::redact`]), the worker scrubs what it prints before a line is an event, and every
//! string of every line passes [`crate::redaction::redact_secrets`] once more on its way to
//! the disk, so a credential the redactor knows never reaches this file whatever produced it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::event::ExecutionEvent;
use super::model::{Execution, ExecutionId};

/// Where the journal lives, relative to the checkout's root.
pub const JOURNAL_DIR: &str = ".ai/local/state/executions";

/// The version of the journal's line format. A reader passes over a line of another version
/// as damaged rather than misreading it.
pub const JOURNAL_VERSION: u32 = 1;

/// The longest a journal file holds appended lines that were not made durable (I4885): the
/// first line written after this long without a sync is synced, with every line before it.
///
/// ```
/// assert_eq!(majordomus_cli::execution::SYNC_INTERVAL.as_secs(), 1);
/// ```
pub const SYNC_INTERVAL: Duration = Duration::from_secs(1);

/// One line of a journal file.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    journal: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot: Option<Execution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accepted: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event: Option<ExecutionEvent>,
    /// On a snapshot line, the digest a keyed start's input was taken with, when the journal
    /// may keep it (I4885): what a repeated start after a restart is matched against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
    /// The reporter's sequence the store holds everything up to, for an execution another
    /// process runs and reports here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reported: Option<u64>,
}

/// What the journal said when the store opened it, for `executions.list` and the log.
///
/// ```
/// use majordomus_cli::execution::JournalStatus;
/// let status = JournalStatus::default();
/// assert_eq!((status.recovered, status.damaged_lines), (0, 0));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JournalStatus {
    /// The directory, relative to the checkout's root.
    pub path: String,
    /// How many executions were read back when this server started.
    pub recovered: usize,
    /// How many of those had not finished and now read `unknown_outcome`: the process that
    /// accepted them ended, and whether their work happened is not known.
    pub unknown_outcome: usize,
    /// How many lines could not be read (a torn last line, a line of another version) and
    /// were passed over.
    pub damaged_lines: usize,
    /// How many files held nothing an execution could be rebuilt from, or could not be read,
    /// and were set aside beside the journal as `<id>.jsonl.damaged`.
    pub unreadable_files: usize,
    /// How many writes to the journal failed since this server started. A failed write never
    /// fails an execution; it is counted here and logged, and the first one of each execution
    /// is said on it as an `execution.diagnostic` `journal_write_failed` (I4885).
    pub write_failures: usize,
    /// Why this server stopped writing its journal, once it did (I4885): it no longer holds
    /// its checkout's lease, so the journal is its successor's to write. Absent while it
    /// writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<String>,
}

/// One execution as its file holds it.
#[derive(Debug, Clone)]
pub struct Recovered {
    /// The snapshot the last snapshot line held. The events after its `last_sequence` are
    /// still to be folded into it.
    pub snapshot: Execution,
    /// When it was accepted, in nanoseconds since the epoch: what orders two executions whose
    /// `created_at` (to the second) is the same.
    pub accepted: u64,
    /// The events the file holds, oldest first and in order, at most the bound; a gap is
    /// kept as it is, never closed by dropping what came before it.
    pub events: Vec<ExecutionEvent>,
    /// How many lines of the file could not be read.
    pub damaged: usize,
    /// The digest of a keyed start's input, when the last snapshot line kept it.
    pub digest: Option<String>,
    /// The reporter's sequence the store held everything up to, for an execution another
    /// process reported here; `None` when the file says nothing of one.
    pub reported: Option<u64>,
}

/// What a snapshot line is written with: the record, when it was accepted, and the digest of
/// a keyed start's input when the journal may keep it.
#[derive(Debug, Clone, Copy)]
pub struct Head<'a> {
    /// The record as it stands.
    pub snapshot: &'a Execution,
    /// When it was accepted, in nanoseconds since the epoch.
    pub accepted: u64,
    /// The digest a keyed start's input was taken with, when nothing of the input was
    /// redacted.
    pub digest: Option<&'a str>,
}

/// The journal of one checkout's executions.
#[derive(Debug)]
pub struct ExecutionJournal {
    dir: PathBuf,
    /// How many times a file or the directory was synced: what the cost of durability is
    /// counted in.
    syncs: AtomicU64,
}

impl ExecutionJournal {
    /// The journal in `dir`, created when it is not there.
    pub fn in_dir(dir: &Path) -> std::io::Result<ExecutionJournal> {
        std::fs::create_dir_all(dir)?;
        Ok(ExecutionJournal {
            dir: dir.to_path_buf(),
            syncs: AtomicU64::new(0),
        })
    }

    /// How many syncs this journal asked for since it was opened (I4885): what the tests count
    /// the cost of durability in.
    #[cfg(test)]
    pub fn syncs(&self) -> u64 {
        self.syncs.load(Ordering::Relaxed)
    }

    /// The file a run's worker is named in: `<id>.worker.pid` beside the journal file.
    pub fn worker_file(&self, id: &ExecutionId) -> PathBuf {
        self.dir.join(format!("{id}.worker.pid"))
    }

    /// The worker a run named, when its file is there and reads.
    pub fn worker_of(&self, id: &ExecutionId) -> Option<WorkerRecord> {
        let text = std::fs::read_to_string(self.worker_file(id)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Remove a run's worker file: its group ended, or what was left of it was settled.
    pub fn forget_worker(&self, id: &ExecutionId) {
        let _ = std::fs::remove_file(self.worker_file(id));
    }

    /// Sync the directory, so that a file created or renamed in it keeps its name.
    fn sync_dir(&self) -> std::io::Result<()> {
        std::fs::File::open(&self.dir)?.sync_all()?;
        self.syncs.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Write `text` to `path` whole, synced.
    fn write_synced(&self, path: &Path, text: &str) -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(text.as_bytes())?;
        file.sync_data()?;
        self.syncs.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// The directory the files are in, for a message that names where a write failed.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file of one execution: `<id>.jsonl` in the directory, whether it exists or not.
    pub fn file(&self, id: &ExecutionId) -> PathBuf {
        self.dir.join(format!("{id}.jsonl"))
    }

    /// Start an execution's file with its snapshot as accepted, replacing whatever a file of
    /// that id held: written beside it and renamed over it ([`Self::replace`]).
    pub fn accept(&self, head: Head<'_>) -> std::io::Result<()> {
        self.replace(&head.snapshot.id, &snapshot_line(head))
    }

    /// Write `text` as an execution's whole file: into `<id>.jsonl.partial`, synced, renamed
    /// over the file, and the directory synced, so that a crash at any point leaves either the
    /// file as it was or the file as it is now, and never an empty one where a snapshot was. A
    /// sync the disk refuses is an error: durability that did not happen is never assumed.
    fn replace(&self, id: &ExecutionId, text: &str) -> std::io::Result<()> {
        let partial = self.dir.join(format!("{id}.jsonl.partial"));
        self.write_synced(&partial, text)?;
        std::fs::rename(&partial, self.file(id))?;
        self.sync_dir()
    }

    /// Append one event to its execution's file, which [`Self::accept`] must have started:
    /// an execution with no file is an error, never a file begun mid-stream. With `sync`, the
    /// file's data is on the disk before this answers, every earlier line with it.
    pub fn append_event(&self, event: &ExecutionEvent, sync: bool) -> std::io::Result<()> {
        let line = render(&Line {
            journal: JOURNAL_VERSION,
            snapshot: None,
            accepted: None,
            event: Some(event.clone()),
            digest: None,
            reported: None,
        });
        self.append_text(&event.execution_id, &line, sync)
    }

    /// Append the snapshot as it stands now, synced.
    pub fn append_snapshot(&self, head: Head<'_>) -> std::io::Result<()> {
        self.append_text(&head.snapshot.id, &snapshot_line(head), true)
    }

    /// Append the reporter's sequence the store now holds everything up to, for an execution
    /// another process runs and reports here. It waits for the next sync as an output line does:
    /// the file is synced in order, so it is never kept without the events it counts.
    pub fn append_reported(&self, id: &ExecutionId, through: u64) -> std::io::Result<()> {
        self.append_text(id, &reported_line(through), false)
    }

    /// Append one line. A file that does not end with a newline — an append cut short by a
    /// full disk or a kill — is ended first, so the new line is a line of its own and the torn
    /// bytes are one damaged line rather than the ruin of this one.
    fn append_text(&self, id: &ExecutionId, text: &str, sync: bool) -> std::io::Result<()> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .open(self.file(id))?;
        let len = file.metadata()?.len();
        if len > 0 {
            let mut last = [0u8; 1];
            file.seek(SeekFrom::Start(len - 1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                file.write_all(b"\n")?;
            }
        }
        file.write_all(text.as_bytes())?;
        if sync {
            file.sync_data()?;
            self.syncs.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Write an execution's file again: `head`'s snapshot, the reporter's sequence when the file
    /// held one, then the newest `keep` of the events the file holds. Written beside it, synced
    /// and renamed over it ([`Self::replace`]), so a reader never sees half a file and a power
    /// loss leaves the old file or the new one. Answers how many events the file holds
    /// afterwards.
    pub fn compact(&self, head: Head<'_>, keep: usize) -> std::io::Result<usize> {
        let id = &head.snapshot.id;
        let (held, reported) = self
            .read(id)?
            .map(|r| (r.events, r.reported))
            .unwrap_or_default();
        let kept = &held[held.len().saturating_sub(keep)..];
        let mut text = snapshot_line(head);
        if let Some(through) = reported {
            text.push_str(&reported_line(through));
        }
        for event in kept {
            text.push_str(&render(&Line {
                journal: JOURNAL_VERSION,
                snapshot: None,
                accepted: None,
                event: Some(event.clone()),
                digest: None,
                reported: None,
            }));
        }
        self.replace(id, &text).map(|()| kept.len())
    }

    /// Remove an execution's file, and its worker's: the store has forgotten it.
    pub fn forget(&self, id: &ExecutionId) -> std::io::Result<()> {
        self.forget_worker(id);
        match std::fs::remove_file(self.file(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// One execution's file, read as bytes, line by line. `None` when there is no file, or
    /// nothing in it an execution can be rebuilt from (no snapshot line).
    pub fn read(&self, id: &ExecutionId) -> std::io::Result<Option<Recovered>> {
        let bytes = match std::fs::read(self.file(id)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(parse(id, &bytes))
    }

    /// Every execution the journal holds, and how many files held nothing readable. Such a
    /// file — no snapshot of this version, or one that cannot be read at all — is set aside as
    /// `<id>.jsonl.damaged`, where no later read takes it for a journal file and a person can
    /// still look at it: a file a newer server wrote is not an older one's to destroy. A
    /// leftover `.partial` of a compaction that did not finish is removed: the file it was to
    /// replace is still whole. Only a directory that cannot be listed is an error.
    pub fn read_all(&self) -> std::io::Result<(Vec<Recovered>, usize)> {
        let mut found = Vec::new();
        let mut unreadable = 0usize;
        // an entry the directory cannot name is not one of this journal's files
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if name.ends_with(".jsonl.partial") {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            let Some(id) = name.strip_suffix(".jsonl").and_then(ExecutionId::parse) else {
                continue;
            };
            match self.read(&id) {
                Ok(Some(recovered)) => found.push(recovered),
                Ok(None) | Err(_) => {
                    unreadable += 1;
                    let _ = std::fs::rename(&path, path.with_extension("jsonl.damaged"));
                }
            }
        }
        Ok((found, unreadable))
    }
}

/// Parse one file's bytes: the last snapshot of `id`, its events in order by sequence, the
/// reporter's last sequence, and the lines that could not be read. Each line is parsed on its
/// own, so bytes that are not UTF-8 damage the line they are in and nothing else.
fn parse(id: &ExecutionId, bytes: &[u8]) -> Option<Recovered> {
    let mut snapshot: Option<Execution> = None;
    let mut digest: Option<String> = None;
    let mut accepted = 0u64;
    let mut events: Vec<ExecutionEvent> = Vec::new();
    let mut damaged = 0usize;
    let mut reported = None;
    let lines = bytes
        .split(|b| *b == b'\n')
        .filter(|l| !l.iter().all(u8::is_ascii_whitespace));
    for raw in lines {
        let line = match serde_json::from_slice::<Line>(raw) {
            Ok(line) if line.journal == JOURNAL_VERSION => line,
            _ => {
                damaged += 1;
                continue;
            }
        };
        match (line.snapshot, line.event, line.reported) {
            (Some(s), None, None) if &s.id == id => {
                accepted = line.accepted.unwrap_or(accepted);
                digest = line.digest;
                snapshot = Some(s);
            }
            (None, Some(e), None) if &e.execution_id == id => {
                // in order: a line that repeats or goes back is passed over; one after a gap
                // is kept with everything before it, and the gap is a page's to name
                match events.last().map(|l| l.sequence) {
                    Some(last) if e.sequence <= last => damaged += 1,
                    _ => events.push(e),
                }
            }
            (None, None, Some(through)) => reported = Some(through),
            _ => damaged += 1,
        }
    }
    snapshot.map(|snapshot| Recovered {
        snapshot,
        accepted,
        events,
        damaged,
        digest,
        reported,
    })
}

/// A line of the reporter's sequence.
fn reported_line(through: u64) -> String {
    render(&Line {
        journal: JOURNAL_VERSION,
        snapshot: None,
        accepted: None,
        event: None,
        reported: Some(through),
        digest: None,
    })
}

/// A snapshot line.
fn snapshot_line(head: Head<'_>) -> String {
    render(&Line {
        journal: JOURNAL_VERSION,
        snapshot: Some(head.snapshot.clone()),
        accepted: Some(head.accepted),
        event: None,
        digest: head.digest.map(str::to_string),
        reported: None,
    })
}

/// The worker a run spawned, as its file names it (I4885): the leader of the process group
/// the run started it in, the boot of this machine it ran in, and its start time as `ps`
/// gives it, which together tell that process from a later one handed the same pid.
///
/// ```
/// use majordomus_cli::execution::WorkerRecord;
/// let me = WorkerRecord::of(std::process::id(), std::path::Path::new("/wt"));
/// assert_eq!(me.pid, std::process::id());
/// assert_eq!(me.worktree, "/wt");
/// let file = tempfile::NamedTempFile::new().unwrap();
/// me.write(file.path()).unwrap();
/// let read: WorkerRecord = serde_json::from_str(&std::fs::read_to_string(file.path()).unwrap()).unwrap();
/// assert_eq!(read, me);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerRecord {
    /// The leader's pid, which is the group's id.
    pub pid: u32,
    /// The boot it ran in, as the system names it (Linux's `boot_id`, macOS's boot session),
    /// when it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot: Option<String>,
    /// Its start time, as `ps -o lstart= -p <pid>` printed it when it was spawned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    /// The worktree it worked in.
    pub worktree: String,
}

impl WorkerRecord {
    /// The record of the process `pid`, spawned now in `worktree`.
    ///
    /// ```
    /// use majordomus_cli::execution::WorkerRecord;
    /// let me = WorkerRecord::of(std::process::id(), std::path::Path::new("/wt"));
    /// assert_eq!((me.pid, me.worktree.as_str()), (std::process::id(), "/wt"));
    /// assert!(me.started.is_some(), "ps names this process's start");
    /// ```
    pub fn of(pid: u32, worktree: &Path) -> WorkerRecord {
        WorkerRecord {
            pid,
            boot: crate::process::boot_id(),
            started: started_of(pid),
            worktree: worktree.display().to_string(),
        }
    }

    /// Write it to `path`, synced: a worker the next server cannot read about is a worker it
    /// cannot stop.
    ///
    /// ```
    /// use majordomus_cli::execution::WorkerRecord;
    /// let dir = tempfile::tempdir().unwrap();
    /// let me = WorkerRecord::of(std::process::id(), dir.path());
    /// me.write(&dir.path().join("x.worker.pid")).unwrap();
    /// assert!(me.write(&dir.path().join("missing").join("x.worker.pid")).is_err());
    /// ```
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(serde_json::to_string(self).unwrap_or_default().as_bytes())?;
        file.sync_data()
    }
}

/// The start time of process `pid`, as `ps -o lstart= -p <pid>` prints it: asked of that one
/// pid, never of a pattern. `None` when `ps` cannot say.
pub(crate) fn started_of(pid: u32) -> Option<String> {
    started_by("ps", pid)
}

/// [`started_of`] asked of `program`: a parameter so that a test can be a machine where the
/// program cannot be started.
fn started_by(program: &str, pid: u32) -> Option<String> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(["-o", "lstart=", "-p", &pid.to_string()]);
    let ran =
        crate::process::run_bounded(&mut cmd, Duration::from_secs(5), Duration::from_millis(20))
            .ok()?;
    let text = String::from_utf8_lossy(&ran.stdout).trim().to_string();
    (ran.status.is_some_and(|s| s.success()) && !text.is_empty()).then_some(text)
}

/// What a restart found of a worker an earlier server left behind (I4885).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftBehind {
    /// It was still running, and is the process the file names: its whole group was stopped.
    Stopped,
    /// Nothing runs under that pid any more, or the machine has restarted since.
    Gone(String),
    /// The pid names another process now, or one whose identity cannot be confirmed: it is
    /// left alone, and the reason is said.
    Unconfirmed(String),
}

impl LeftBehind {
    /// The diagnostic a restart says it with on the execution.
    pub fn diagnostic(&self, worker: &WorkerRecord) -> super::model::ExecutionDiagnostic {
        let pid = worker.pid;
        let (severity, code, summary) = match self {
            LeftBehind::Stopped => (
                crate::model::Severity::Warning,
                "worker_stopped",
                format!(
                    "the worker this run spawned (process group {pid}, in {}) was still running after the server that read its output ended, and was stopped",
                    worker.worktree
                ),
            ),
            LeftBehind::Gone(why) => (
                crate::model::Severity::Info,
                "worker_gone",
                format!("the worker this run spawned (process {pid}) had ended: {why}"),
            ),
            LeftBehind::Unconfirmed(why) => (
                crate::model::Severity::Warning,
                "worker_unconfirmed",
                format!("process {pid} was left alone: {why}"),
            ),
        };
        super::model::ExecutionDiagnostic {
            severity,
            code: code.into(),
            summary,
            detail: None,
            suggestion: None,
        }
    }
}

/// Settle the worker an earlier server left behind (I4885): stop its group when, and only
/// when, `worker.pid` still runs in the same boot, still leads its own process group and
/// started when the record says. A pid that answers otherwise is left alone and the reason
/// is said: a process is never stopped by a pattern, and never by a pid that may have been
/// handed to somebody else.
pub(crate) fn settle(worker: &WorkerRecord) -> LeftBehind {
    let pid = worker.pid;
    if let (Some(then), Some(now)) = (&worker.boot, crate::process::boot_id()) {
        if *then != now {
            return LeftBehind::Gone("this machine has restarted since it ran".into());
        }
    }
    if !crate::lease::alive(pid) {
        return LeftBehind::Gone("no process runs under its pid".into());
    }
    if leader_of(pid) != Some(pid) {
        return LeftBehind::Unconfirmed(format!(
            "it no longer leads process group {pid}, so it is not the worker that was spawned"
        ));
    }
    match (&worker.started, started_of(pid)) {
        (Some(then), Some(now)) if *then == now => {}
        (Some(then), Some(now)) => {
            return LeftBehind::Unconfirmed(format!(
                "it started at {now}, and the worker started at {then}"
            ))
        }
        _ => {
            return LeftBehind::Unconfirmed(
                "its start time cannot be read, so it cannot be told from a later process with the same pid".into(),
            )
        }
    }
    stop_group(pid);
    LeftBehind::Stopped
}

/// The group process `pid` leads now, as `getpgid` answers it.
fn leader_of(pid: u32) -> Option<u32> {
    let pid = libc::pid_t::try_from(pid).ok()?;
    // SAFETY: getpgid(2) reads the group of a process by its exact pid and changes nothing.
    let group = unsafe { libc::getpgid(pid) };
    u32::try_from(group).ok()
}

/// Stop the group `pid` leads: asked to end, then ended after a grace of two seconds.
fn stop_group(pid: u32) {
    let Ok(group) = libc::pid_t::try_from(pid) else {
        return;
    };
    // SAFETY: killpg(2) on the group the record names, confirmed by [`settle`] to be led by the
    // process it spawned; a group that has gone answers ESRCH, which is ignored.
    unsafe { libc::killpg(group, libc::SIGTERM) };
    let until = std::time::Instant::now() + Duration::from_secs(2);
    while crate::lease::alive(pid) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    // SAFETY: as above; a member that ignored the request is ended
    unsafe { libc::killpg(group, libc::SIGKILL) };
}

/// One line as written: its strings scrubbed of every credential the redactor knows, then a
/// newline.
fn render(line: &Line) -> String {
    let mut value = serde_json::to_value(line).unwrap_or(Value::Null);
    scrub(&mut value);
    let mut text = value.to_string();
    text.push('\n');
    text
}

/// Replace every credential in every string of `value`.
fn scrub(value: &mut Value) {
    match value {
        Value::String(text) => {
            let redacted = crate::redaction::redact_secrets(text);
            if redacted.text != *text {
                *text = redacted.text;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(scrub),
        Value::Object(map) => map.values_mut().for_each(scrub),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::event::EventPayload;
    use crate::execution::model::{Actor, ActorKind, ExecutionState, LogStream, RepositoryRef};

    fn snapshot(id: &ExecutionId) -> Execution {
        Execution {
            id: id.clone(),
            capability: "demo.x".into(),
            title: "Demo".into(),
            state: ExecutionState::Queued,
            created_at: "2026-12-01T00:00:00Z".into(),
            started_at: None,
            finished_at: None,
            duration_ms: None,
            input: serde_json::json!({}),
            output: None,
            error: None,
            progress: None,
            steps: Vec::new(),
            diagnostics: Vec::new(),
            last_sequence: 0,
            event_count: 0,
            events_truncated: false,
            cancellable: true,
            actor: Actor::of(ActorKind::Internal),
            repository: RepositoryRef {
                name: "r".into(),
                id: "id".into(),
                branch: None,
            },
            correlation_id: id.to_string(),
            idempotency_key: None,
            issue_claim: None,
        }
    }

    fn head(snapshot: &Execution, accepted: u64) -> Head<'_> {
        Head {
            snapshot,
            accepted,
            digest: None,
        }
    }

    fn log(id: &ExecutionId, sequence: u64) -> ExecutionEvent {
        ExecutionEvent::new(
            id.clone(),
            sequence,
            EventPayload::Log {
                stream: LogStream::Handler,
                message: format!("line {sequence}"),
            },
        )
    }

    /// A machine whose `ps` cannot be started says nothing about a start time, rather than
    /// guessing; this process's own start time is read where `ps` runs.
    #[test]
    fn a_start_time_is_none_when_ps_cannot_run() {
        assert_eq!(started_by("/no/such/ps", std::process::id()), None);
        assert!(started_of(std::process::id()).is_some_and(|t| !t.is_empty()));
    }

    #[test]
    fn a_file_reads_back_its_last_snapshot_and_its_events_and_counts_what_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(&dir.path().join("executions")).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        for n in 1..=3 {
            journal.append_event(&log(&id, n), false).unwrap();
        }
        let mut later = snapshot(&id);
        later.last_sequence = 3;
        journal.append_snapshot(head(&later, 7)).unwrap();
        // what a reader passes over: a repeat, another execution's event, another version,
        // and a torn last line
        journal.append_event(&log(&id, 2), true).unwrap();
        let path = journal.file(&id);
        let mut text = std::fs::read_to_string(&path).unwrap();
        let stranger = serde_json::json!({ "journal": 1, "event": log(&ExecutionId::fresh(), 4) });
        text.push_str(&format!("{stranger}\n"));
        text.push_str("{\"journal\":2,\"event\":null}\n{\"journal\":1,\"ev");
        std::fs::write(&path, text).unwrap();

        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(read.snapshot.last_sequence, 3, "the last snapshot");
        assert_eq!(read.accepted, 7);
        let sequences: Vec<u64> = read.events.iter().map(|e| e.sequence).collect();
        assert_eq!(sequences, [1, 2, 3]);
        assert_eq!(read.damaged, 4);
        assert!(
            journal.read(&ExecutionId::fresh()).unwrap().is_none(),
            "no file"
        );
    }

    /// A gap (lines lost between two that were kept) keeps every event before it: dropping
    /// them, as the reader once did, lost them for good at the next compaction.
    #[test]
    fn a_gap_keeps_the_events_before_it_and_compaction_keeps_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        for n in [1, 2, 5, 6, 7] {
            journal.append_event(&log(&id, n), false).unwrap();
        }
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(
            read.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [1, 2, 5, 6, 7],
            "the events on both sides of the gap"
        );
        assert_eq!(read.damaged, 0, "a gap is not a damaged line");
        let mut now = snapshot(&id);
        now.last_sequence = 7;
        assert_eq!(journal.compact(head(&now, 1), 2).unwrap(), 2);
        let compacted = journal.read(&id).unwrap().unwrap();
        assert_eq!(compacted.snapshot.last_sequence, 7);
        assert_eq!(
            compacted
                .events
                .iter()
                .map(|e| e.sequence)
                .collect::<Vec<_>>(),
            [6, 7]
        );
        assert_eq!(compacted.damaged, 0);
        assert_eq!(
            std::fs::read_to_string(journal.file(&id))
                .unwrap()
                .lines()
                .count(),
            3,
            "one snapshot and two events"
        );
    }

    #[test]
    fn read_all_skips_strangers_removes_leftovers_and_sets_aside_files_with_no_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let kept = ExecutionId::fresh();
        journal.accept(head(&snapshot(&kept), 1)).unwrap();
        let headless = ExecutionId::fresh();
        std::fs::write(journal.file(&headless), "{\"journal\":1,\"ev").unwrap();
        std::fs::write(dir.path().join(format!("{kept}.jsonl.partial")), "x").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "not a journal").unwrap();
        std::fs::write(dir.path().join("x-nope.jsonl"), "not an id").unwrap();

        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].snapshot.id, kept);
        assert_eq!(unreadable, 1);
        assert!(
            !journal.file(&headless).exists(),
            "no longer a journal file"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join(format!("{headless}.jsonl.damaged"))).unwrap(),
            "{\"journal\":1,\"ev",
            "set aside as it was, never deleted"
        );
        assert!(!dir.path().join(format!("{kept}.jsonl.partial")).exists());
        assert!(
            dir.path().join("notes.txt").exists(),
            "a stranger is left alone"
        );

        journal.forget(&kept).unwrap();
        journal.forget(&kept).unwrap();
        assert!(!journal.file(&kept).exists());
        assert_eq!(journal.dir(), dir.path());
    }

    #[test]
    fn no_credential_the_redactor_knows_reaches_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let token = format!("{}{}", "ghp_", "a".repeat(36));
        let id = ExecutionId::fresh();
        let mut accepted = snapshot(&id);
        accepted.input = serde_json::json!({ "note": token, "list": [token, 1, null, true] });
        journal.accept(head(&accepted, 1)).unwrap();
        journal
            .append_event(
                &ExecutionEvent::new(
                    id.clone(),
                    1,
                    EventPayload::Log {
                        stream: LogStream::Stdout,
                        message: format!("the worker sees GH_TOKEN={token}"),
                    },
                ),
                false,
            )
            .unwrap();
        let text = std::fs::read_to_string(journal.file(&id)).unwrap();
        assert!(!text.contains(&token), "{text}");
        assert!(text.contains("[redacted:github-token]"), "{text}");
        assert_eq!(journal.read(&id).unwrap().unwrap().damaged, 0, "still JSON");
    }

    #[test]
    fn a_failure_to_read_or_write_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        assert!(
            journal.append_event(&log(&id, 1), false).is_err(),
            "no file to append to"
        );
        std::fs::create_dir(journal.file(&id)).unwrap();
        assert!(
            journal.read(&id).is_err(),
            "a directory where the file belongs"
        );
        assert!(journal.forget(&id).is_err());
        // a compaction that cannot read the file, and an accept that cannot take its name
        assert!(journal.compact(head(&snapshot(&id), 1), 1).is_err());
        assert!(
            journal.accept(head(&snapshot(&id), 1)).is_err(),
            "a directory holds its name"
        );
        // reading every file is not stopped by one that cannot be read: it is set aside
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!((found.len(), unreadable), (0, 1));
        assert!(dir.path().join(format!("{id}.jsonl.damaged")).is_dir());
        // a compaction, or an accept, that cannot write beside the file
        let other = ExecutionId::fresh();
        journal.accept(head(&snapshot(&other), 1)).unwrap();
        std::fs::create_dir(dir.path().join(format!("{other}.jsonl.partial"))).unwrap();
        assert!(journal.compact(head(&snapshot(&other), 1), 1).is_err());
        assert!(journal.accept(head(&snapshot(&other), 1)).is_err());
        // a directory that cannot be synced
        let left = ExecutionJournal::in_dir(&dir.path().join("left")).unwrap();
        let mut moved = std::path::PathBuf::from(left.dir());
        moved.set_extension("moved");
        std::fs::rename(left.dir(), &moved).unwrap();
        assert!(
            left.sync_dir().is_err(),
            "the directory is no longer where it was"
        );
        // the directory itself gone from under the journal
        let gone = ExecutionJournal::in_dir(&dir.path().join("gone")).unwrap();
        std::fs::remove_dir(gone.dir()).unwrap();
        assert!(gone.read_all().is_err());
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "a file").unwrap();
        assert!(ExecutionJournal::in_dir(&blocked.join("executions")).is_err());
    }

    /// A file that takes the bytes but cannot keep them (the null device, which no sync
    /// reaches) fails a write that asks for durability, and a directory that cannot be synced
    /// fails the sync of its names: durability that did not happen is an error, never assumed.
    #[test]
    fn a_sync_the_disk_refuses_is_an_error_not_a_durable_write() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        let partial = dir.path().join(format!("{id}.jsonl.partial"));
        std::os::unix::fs::symlink("/dev/null", &partial).unwrap();
        std::os::unix::fs::symlink("/dev/null", journal.file(&id)).unwrap();
        assert!(
            journal.accept(head(&snapshot(&id), 1)).is_err(),
            "the file's data cannot be synced"
        );
        assert!(
            journal.append_event(&log(&id, 1), false).is_ok(),
            "a line that asks for no sync is written"
        );
        assert!(journal.append_event(&log(&id, 2), true).is_err());
        assert_eq!(journal.syncs(), 0, "no sync is counted that did not happen");

        let unsyncable = ExecutionJournal {
            dir: PathBuf::from("/dev/null"),
            syncs: AtomicU64::new(0),
        };
        assert!(
            unsyncable.sync_dir().is_err(),
            "it opens, and does not sync"
        );
        assert_eq!(unsyncable.syncs(), 0);
        assert!(WorkerRecord::of(1, dir.path())
            .write(Path::new("/dev/null"))
            .is_err());
    }

    /// A disk that is full fails every write of the journal and of a worker's file as an
    /// error: the accepted snapshot, an appended line and the worker's name (Linux, whose
    /// `/dev/full` is such a disk).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_fails_every_write_as_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        let partial = dir.path().join(format!("{id}.jsonl.partial"));
        std::os::unix::fs::symlink("/dev/full", partial).unwrap();
        std::os::unix::fs::symlink("/dev/full", journal.file(&id)).unwrap();
        let accepted = journal.accept(head(&snapshot(&id), 1)).unwrap_err();
        assert_eq!(accepted.raw_os_error(), Some(28), "ENOSPC: {accepted}");
        let appended = journal.append_event(&log(&id, 1), false).unwrap_err();
        assert_eq!(appended.raw_os_error(), Some(28), "ENOSPC: {appended}");
        assert_eq!(journal.syncs(), 0);
        let named = WorkerRecord::of(1, dir.path())
            .write(Path::new("/dev/full"))
            .unwrap_err();
        assert_eq!(named.raw_os_error(), Some(28), "ENOSPC: {named}");
    }

    /// A compaction whose new file is written but cannot take the old one's name (the
    /// directory no longer admits a change of names) is an error, and the old file is still
    /// the whole one.
    #[test]
    fn a_compaction_that_cannot_rename_leaves_the_old_file_whole() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(&dir.path().join("executions")).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        journal.append_event(&log(&id, 1), true).unwrap();
        // the partial is there before the directory is closed to new names, so it can be
        // written again; only the rename then needs what the directory refuses
        let partial = journal.dir().join(format!("{id}.jsonl.partial"));
        std::fs::write(&partial, "").unwrap();
        let mode = |m: u32| std::fs::Permissions::from_mode(m);
        std::fs::set_permissions(journal.dir(), mode(0o555)).unwrap();
        let probe = journal.dir().join("probe");
        if std::fs::File::create(&probe).is_ok() {
            // a privileged user ignores the directory's mode: nothing to provoke here
            let _ = std::fs::remove_file(&probe);
            std::fs::set_permissions(journal.dir(), mode(0o755)).unwrap();
            return;
        }
        let mut now = snapshot(&id);
        now.last_sequence = 1;
        let refused = journal.compact(head(&now, 1), 0);
        std::fs::set_permissions(journal.dir(), mode(0o755)).unwrap();
        let refused = refused.unwrap_err();
        assert_eq!(
            refused.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{refused}"
        );
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(
            read.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [1],
            "the old file, whole"
        );
    }

    #[test]
    fn a_transition_and_a_snapshot_are_synced_and_a_log_line_waits_for_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        let mut keyed = snapshot(&id);
        keyed.idempotency_key = Some("k".into());
        journal
            .accept(Head {
                snapshot: &keyed,
                accepted: 3,
                digest: Some("d1"),
            })
            .unwrap();
        assert_eq!(
            journal.syncs(),
            2,
            "the file, then the directory that names it"
        );
        journal.append_event(&log(&id, 1), false).unwrap();
        assert_eq!(
            journal.syncs(),
            2,
            "a line that is not asked to sync is not synced"
        );
        journal.append_event(&log(&id, 2), true).unwrap();
        assert_eq!(journal.syncs(), 3);
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(
            read.digest.as_deref(),
            Some("d1"),
            "the digest the head kept"
        );
        assert_eq!(journal.compact(head(&keyed, 3), 8).unwrap(), 2);
        assert_eq!(
            journal.syncs(),
            5,
            "the new file, then the directory after the rename"
        );
        assert_eq!(
            journal.read(&id).unwrap().unwrap().digest,
            None,
            "a head written without it keeps none"
        );
    }

    #[test]
    fn a_worker_is_named_beside_its_file_and_forgotten_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        assert!(journal.worker_of(&id).is_none(), "none named yet");
        let me = WorkerRecord::of(std::process::id(), dir.path());
        me.write(&journal.worker_file(&id)).unwrap();
        assert_eq!(journal.worker_of(&id), Some(me));
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!(
            (found.len(), unreadable),
            (1, 0),
            "a worker file is not a journal"
        );
        journal.forget(&id).unwrap();
        assert!(
            !journal.worker_file(&id).exists(),
            "forgotten with its execution"
        );
        assert!(WorkerRecord::of(1, dir.path())
            .write(&dir.path().join("none").join("x"))
            .is_err());
    }

    /// A group the record names and that is still the process spawned is stopped; one whose
    /// pid is gone, whose boot is another, that no longer leads its group or that started at
    /// another time is not, and says why.
    #[test]
    fn a_left_behind_worker_is_stopped_only_when_it_is_the_one_spawned() {
        use std::os::unix::process::CommandExt;
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 600 & wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        // its parent is this test: reaped here once stopped, as init reaps a killed server's
        let reaper = std::thread::spawn(move || child.wait());
        let mut worker = WorkerRecord::of(pid, dir.path());
        assert!(worker.started.is_some(), "ps names its start");

        let mut other = worker.clone();
        other.started = Some("Thu Jan  1 00:00:00 1970".into());
        assert!(
            matches!(settle(&other), LeftBehind::Unconfirmed(why) if why.contains("started at"))
        );
        other.started = None;
        assert!(
            matches!(settle(&other), LeftBehind::Unconfirmed(why) if why.contains("cannot be read"))
        );
        let mut elsewhere = worker.clone();
        elsewhere.boot = Some("another boot".into());
        assert!(matches!(settle(&elsewhere), LeftBehind::Gone(why) if why.contains("restarted")));
        // a process in this test's group leads none of its own: never stopped
        let mut stranger = std::process::Command::new("sleep")
            .arg("600")
            .spawn()
            .unwrap();
        let mut member = WorkerRecord::of(stranger.id(), dir.path());
        assert!(
            matches!(settle(&member), LeftBehind::Unconfirmed(why) if why.contains("no longer leads"))
        );
        assert!(crate::lease::alive(member.pid), "left alone");
        stranger.kill().unwrap();
        stranger.wait().unwrap();
        member.pid = u32::MAX;
        assert!(
            matches!(settle(&member), LeftBehind::Gone(_)),
            "a pid no process has"
        );
        assert_eq!(leader_of(u32::MAX), None);

        assert_eq!(settle(&worker), LeftBehind::Stopped);
        let status = reaper.join().unwrap().unwrap();
        assert!(!status.success(), "ended by the stop: {status:?}");
        worker.boot = None;
        assert!(matches!(settle(&worker), LeftBehind::Gone(why) if why.contains("no process")));
        for fate in [
            LeftBehind::Stopped,
            LeftBehind::Gone("g".into()),
            LeftBehind::Unconfirmed("u".into()),
        ] {
            let said = fate.diagnostic(&worker);
            assert!(said.summary.contains(&pid.to_string()), "{}", said.summary);
            assert!(said.code.starts_with("worker_"));
        }
        assert_eq!(started_of(u32::MAX), None);
        stop_group(u32::MAX);
    }

    /// The cost the sync policy was chosen by (I4885, docs/EXECUTIONS.md "Durability"): the
    /// same 2 000 event lines appended with no sync, with a sync each, and as the store
    /// appends them (a sync at most every SYNC_INTERVAL). Printed, not judged: a machine's disk
    /// decides the numbers, and what the test holds is the number of syncs each way.
    #[test]
    fn the_cost_of_a_sync_per_line_is_measured() {
        const LINES: u64 = 2_000;
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let timed = |each: &dyn Fn(u64, std::time::Instant) -> bool| {
            let id = ExecutionId::fresh();
            journal.accept(head(&snapshot(&id), 1)).unwrap();
            let before = journal.syncs();
            let started = std::time::Instant::now();
            let mut last = started;
            for n in 1..=LINES {
                let sync = each(n, last);
                journal.append_event(&log(&id, n), sync).unwrap();
                if sync {
                    last = std::time::Instant::now();
                }
            }
            (started.elapsed(), journal.syncs() - before)
        };
        let (none, unsynced) = timed(&|_, _| false);
        let (every, synced) = timed(&|_, _| true);
        let (policy, interval) = timed(&|n, last| n == 1 || last.elapsed() >= SYNC_INTERVAL);
        assert_eq!((unsynced, synced), (0, LINES));
        assert!(
            (1..=2 + policy.as_secs()).contains(&interval),
            "{interval} syncs in {policy:?}"
        );
        let per = |d: std::time::Duration| d.as_secs_f64() * 1e6 / LINES as f64;
        eprintln!(
            "journal append, {LINES} lines: no sync {:.1} us/line; sync per line {:.1} us/line ({:.0}x); the policy {:.1} us/line with {interval} sync(s)",
            per(none),
            per(every),
            per(every) / per(none).max(0.001),
            per(policy)
        );
    }

    /// Bytes that are not UTF-8 — a disk that filled in the middle of a character — damage
    /// the line they are in and nothing else: reading the whole file as text failed it, and
    /// with it every restart of the server.
    #[test]
    fn a_line_that_is_not_utf8_is_one_damaged_line_and_never_fails_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        journal.append_event(&log(&id, 1), false).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(journal.file(&id))
            .unwrap();
        file.write_all(b"{\"journal\":1,\"event\":\"\xff\xfe\"}\n")
            .unwrap();
        drop(file);
        journal.append_event(&log(&id, 2), false).unwrap();
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(
            read.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(read.damaged, 1);
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!((found.len(), unreadable), (1, 0));
    }

    /// An append after one cut short — half a line and no newline — starts a line of its
    /// own: glued onto the torn bytes, it was lost with them.
    #[test]
    fn an_append_after_a_torn_write_starts_on_a_line_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        journal.append_event(&log(&id, 1), false).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(journal.file(&id))
            .unwrap();
        file.write_all(b"{\"journal\":1,\"ev").unwrap();
        drop(file);
        journal.append_event(&log(&id, 2), false).unwrap();
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!(
            read.events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            [1, 2],
            "the event after the torn bytes is read"
        );
        assert_eq!(read.damaged, 1, "the torn bytes alone");
    }

    /// A file a newer server wrote (another line version), or one with no snapshot, is set
    /// aside as `.damaged` rather than deleted, and is not read again as a journal file.
    #[test]
    fn a_file_of_another_version_is_set_aside_and_never_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        let newer = format!(
            "{}\n",
            serde_json::json!({ "journal": 2, "snapshot": snapshot(&id), "accepted": 1 })
        );
        std::fs::write(journal.file(&id), &newer).unwrap();
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!((found.len(), unreadable), (0, 1));
        assert!(!journal.file(&id).exists());
        let aside = dir.path().join(format!("{id}.jsonl.damaged"));
        assert_eq!(
            std::fs::read_to_string(&aside).unwrap(),
            newer,
            "kept whole"
        );
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!(
            (found.len(), unreadable),
            (0, 0),
            "not a journal file any more"
        );
        assert!(aside.exists());
    }

    /// An accept replaces a file by writing beside it and renaming: one that cannot write
    /// beside it fails and leaves the file whole, where writing in place truncated it first.
    #[test]
    fn an_accept_writes_beside_the_file_and_never_truncates_it_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        journal.append_event(&log(&id, 1), false).unwrap();
        let before = std::fs::read_to_string(journal.file(&id)).unwrap();
        std::fs::create_dir(dir.path().join(format!("{id}.jsonl.partial"))).unwrap();
        assert!(journal.accept(head(&snapshot(&id), 2)).is_err());
        assert_eq!(std::fs::read_to_string(journal.file(&id)).unwrap(), before);
        std::fs::remove_dir(dir.path().join(format!("{id}.jsonl.partial"))).unwrap();
        journal.accept(head(&snapshot(&id), 2)).unwrap();
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!((read.accepted, read.events.len()), (2, 0), "replaced whole");
        assert!(!dir.path().join(format!("{id}.jsonl.partial")).exists());
    }

    /// The reporter's sequence is read back, and a compaction keeps it.
    #[test]
    fn the_reporters_sequence_is_read_back_and_kept_by_a_compaction() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(head(&snapshot(&id), 1)).unwrap();
        assert_eq!(journal.read(&id).unwrap().unwrap().reported, None);
        for n in 1..=3 {
            journal.append_event(&log(&id, n), false).unwrap();
            journal.append_reported(&id, n + 1).unwrap();
        }
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!((read.reported, read.damaged), (Some(4), 0));
        assert_eq!(journal.compact(head(&snapshot(&id), 1), 1).unwrap(), 1);
        let compacted = journal.read(&id).unwrap().unwrap();
        assert_eq!(compacted.reported, Some(4));
        assert_eq!(compacted.events.len(), 1);
    }
}
