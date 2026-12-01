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
//! Nothing secret is written. An input reaches the store already redacted by its schema
//! ([`super::redact`]), the worker scrubs what it prints before a line is an event, and every
//! string of every line passes [`crate::redaction::redact_secrets`] once more on its way to
//! the disk, so a credential the redactor knows never reaches this file whatever produced it.

use std::io::Write;
use std::path::{Path, PathBuf};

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
    /// fails an execution; it is counted here and logged.
    pub write_failures: usize,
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
    /// The reporter's sequence the store held everything up to, for an execution another
    /// process reported here; `None` when the file says nothing of one.
    pub reported: Option<u64>,
}

/// The journal of one checkout's executions.
#[derive(Debug)]
pub struct ExecutionJournal {
    dir: PathBuf,
}

impl ExecutionJournal {
    /// The journal in `dir`, created when it is not there.
    pub fn in_dir(dir: &Path) -> std::io::Result<ExecutionJournal> {
        std::fs::create_dir_all(dir)?;
        Ok(ExecutionJournal {
            dir: dir.to_path_buf(),
        })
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
    pub fn accept(&self, snapshot: &Execution, accepted: u64) -> std::io::Result<()> {
        self.replace(&snapshot.id, &snapshot_line(snapshot, accepted))
    }

    /// Write `text` as an execution's whole file: into `<id>.jsonl.partial`, synced, renamed
    /// over the file, and the directory synced, so that a crash at any point leaves either the
    /// file as it was or the file as it is now, and never an empty one where a snapshot was.
    fn replace(&self, id: &ExecutionId, text: &str) -> std::io::Result<()> {
        let partial = self.dir.join(format!("{id}.jsonl.partial"));
        let mut file = std::fs::File::create(&partial)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&partial, self.file(id))?;
        // a directory that cannot be synced (a file system that does not support it) still
        // holds the rename; the file's own data was synced above
        if let Ok(dir) = std::fs::File::open(&self.dir) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    /// Append one event to its execution's file, which [`Self::accept`] must have started:
    /// an execution with no file is an error, never a file begun mid-stream.
    pub fn append_event(&self, event: &ExecutionEvent) -> std::io::Result<()> {
        self.append(
            &event.execution_id,
            &Line {
                journal: JOURNAL_VERSION,
                snapshot: None,
                accepted: None,
                event: Some(event.clone()),
                reported: None,
            },
        )
    }

    /// Append the snapshot as it stands now.
    pub fn append_snapshot(&self, snapshot: &Execution, accepted: u64) -> std::io::Result<()> {
        self.append_text(&snapshot.id, &snapshot_line(snapshot, accepted))
    }

    /// Append the reporter's sequence the store now holds everything up to, for an execution
    /// another process runs and reports here.
    pub fn append_reported(&self, id: &ExecutionId, through: u64) -> std::io::Result<()> {
        self.append_text(id, &reported_line(through))
    }

    fn append(&self, id: &ExecutionId, line: &Line) -> std::io::Result<()> {
        self.append_text(id, &render(line))
    }

    /// Append one line. A file that does not end with a newline — an append cut short by a
    /// full disk or a kill — is ended first, so the new line is a line of its own and the torn
    /// bytes are one damaged line rather than the ruin of this one.
    fn append_text(&self, id: &ExecutionId, text: &str) -> std::io::Result<()> {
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
        file.write_all(text.as_bytes())
    }

    /// Write an execution's file again: `snapshot`, the reporter's sequence when the file
    /// held one, then the newest `keep` of the events the file holds. Written beside it and
    /// renamed over it ([`Self::replace`]), so a reader never sees half a file. Answers how
    /// many events the file holds afterwards.
    pub fn compact(
        &self,
        snapshot: &Execution,
        accepted: u64,
        keep: usize,
    ) -> std::io::Result<usize> {
        let (held, reported) = self
            .read(&snapshot.id)?
            .map(|r| (r.events, r.reported))
            .unwrap_or_default();
        let kept = &held[held.len().saturating_sub(keep)..];
        let mut text = snapshot_line(snapshot, accepted);
        if let Some(through) = reported {
            text.push_str(&reported_line(through));
        }
        for event in kept {
            text.push_str(&render(&Line {
                journal: JOURNAL_VERSION,
                snapshot: None,
                accepted: None,
                event: Some(event.clone()),
                reported: None,
            }));
        }
        self.replace(&snapshot.id, &text).map(|()| kept.len())
    }

    /// Remove an execution's file: the store has forgotten it.
    pub fn forget(&self, id: &ExecutionId) -> std::io::Result<()> {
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
    })
}

/// A snapshot line.
fn snapshot_line(snapshot: &Execution, accepted: u64) -> String {
    render(&Line {
        journal: JOURNAL_VERSION,
        snapshot: Some(snapshot.clone()),
        accepted: Some(accepted),
        event: None,
        reported: None,
    })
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

    #[test]
    fn a_file_reads_back_its_last_snapshot_and_its_events_and_counts_what_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(&dir.path().join("executions")).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(&snapshot(&id), 1).unwrap();
        for n in 1..=3 {
            journal.append_event(&log(&id, n)).unwrap();
        }
        let mut later = snapshot(&id);
        later.last_sequence = 3;
        journal.append_snapshot(&later, 7).unwrap();
        // what a reader passes over: a repeat, another execution's event, another version,
        // and a torn last line
        journal.append_event(&log(&id, 2)).unwrap();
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
        journal.accept(&snapshot(&id), 1).unwrap();
        for n in [1, 2, 5, 6, 7] {
            journal.append_event(&log(&id, n)).unwrap();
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
        assert_eq!(journal.compact(&now, 1, 2).unwrap(), 2);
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
        journal.accept(&snapshot(&kept), 1).unwrap();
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
        journal.accept(&accepted, 1).unwrap();
        journal
            .append_event(&ExecutionEvent::new(
                id.clone(),
                1,
                EventPayload::Log {
                    stream: LogStream::Stdout,
                    message: format!("the worker sees GH_TOKEN={token}"),
                },
            ))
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
            journal.append_event(&log(&id, 1)).is_err(),
            "no file to append to"
        );
        std::fs::create_dir(journal.file(&id)).unwrap();
        assert!(
            journal.read(&id).is_err(),
            "a directory where the file belongs"
        );
        assert!(journal.forget(&id).is_err());
        // a compaction that cannot read the file
        assert!(journal.compact(&snapshot(&id), 1, 1).is_err());
        // reading every file is not stopped by one that cannot be read: it is set aside
        let (found, unreadable) = journal.read_all().unwrap();
        assert_eq!((found.len(), unreadable), (0, 1));
        assert!(dir.path().join(format!("{id}.jsonl.damaged")).is_dir());
        // a compaction, or an accept, that cannot write beside the file
        let other = ExecutionId::fresh();
        journal.accept(&snapshot(&other), 1).unwrap();
        std::fs::create_dir(dir.path().join(format!("{other}.jsonl.partial"))).unwrap();
        assert!(journal.compact(&snapshot(&other), 1, 1).is_err());
        assert!(journal.accept(&snapshot(&other), 1).is_err());
        // the directory itself gone from under the journal
        let gone = ExecutionJournal::in_dir(&dir.path().join("gone")).unwrap();
        std::fs::remove_dir(gone.dir()).unwrap();
        assert!(gone.read_all().is_err());
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "a file").unwrap();
        assert!(ExecutionJournal::in_dir(&blocked.join("executions")).is_err());
    }

    /// Bytes that are not UTF-8 — a disk that filled in the middle of a character — damage
    /// the line they are in and nothing else: reading the whole file as text failed it, and
    /// with it every restart of the server.
    #[test]
    fn a_line_that_is_not_utf8_is_one_damaged_line_and_never_fails_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let journal = ExecutionJournal::in_dir(dir.path()).unwrap();
        let id = ExecutionId::fresh();
        journal.accept(&snapshot(&id), 1).unwrap();
        journal.append_event(&log(&id, 1)).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(journal.file(&id))
            .unwrap();
        file.write_all(b"{\"journal\":1,\"event\":\"\xff\xfe\"}\n")
            .unwrap();
        drop(file);
        journal.append_event(&log(&id, 2)).unwrap();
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
        journal.accept(&snapshot(&id), 1).unwrap();
        journal.append_event(&log(&id, 1)).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(journal.file(&id))
            .unwrap();
        file.write_all(b"{\"journal\":1,\"ev").unwrap();
        drop(file);
        journal.append_event(&log(&id, 2)).unwrap();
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
        journal.accept(&snapshot(&id), 1).unwrap();
        journal.append_event(&log(&id, 1)).unwrap();
        let before = std::fs::read_to_string(journal.file(&id)).unwrap();
        std::fs::create_dir(dir.path().join(format!("{id}.jsonl.partial"))).unwrap();
        assert!(journal.accept(&snapshot(&id), 2).is_err());
        assert_eq!(std::fs::read_to_string(journal.file(&id)).unwrap(), before);
        std::fs::remove_dir(dir.path().join(format!("{id}.jsonl.partial"))).unwrap();
        journal.accept(&snapshot(&id), 2).unwrap();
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
        journal.accept(&snapshot(&id), 1).unwrap();
        assert_eq!(journal.read(&id).unwrap().unwrap().reported, None);
        for n in 1..=3 {
            journal.append_event(&log(&id, n)).unwrap();
            journal.append_reported(&id, n + 1).unwrap();
        }
        let read = journal.read(&id).unwrap().unwrap();
        assert_eq!((read.reported, read.damaged), (Some(4), 0));
        assert_eq!(journal.compact(&snapshot(&id), 1, 1).unwrap(), 1);
        let compacted = journal.read(&id).unwrap().unwrap();
        assert_eq!(compacted.reported, Some(4));
        assert_eq!(compacted.events.len(), 1);
    }
}
