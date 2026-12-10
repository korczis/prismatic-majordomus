//! What `mesh top` keeps between frames, in its state directory (`MESHMON_STATE`, else
//! `$XDG_STATE_HOME/mesh-monitor`, else `~/.local/state/mesh-monitor`):
//!
//! - `history.jsonl`, one [`Sample`] a minute, the newest 240, which the trends draw;
//! - `last.json`, the [`Facts`] of the last recorded minute, and `changes.log`, the dated
//!   lines of what changed from one recorded minute to the next;
//! - `coordination.log`, which the coordinator writes and the page only reads.
//!
//! Every file is replaced whole or appended to, never half written, and a directory that
//! cannot be made or written leaves the page drawn and nothing remembered.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::Sample;

/// The samples kept.
const HISTORY: usize = 240;
/// The change log's lines read.
const CHANGES: usize = 200;
/// The coordinator's lines read.
const COORDINATION: usize = 40;

/// Unix seconds now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The state directory: where history and the change log are kept, or none.
#[derive(Debug, Clone, Default)]
pub struct Store {
    dir: Option<PathBuf>,
}

/// What the change log compares from one recorded minute to the next.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// Open pull requests: number to title.
    pub prs: BTreeMap<String, String>,
    /// Finished runs: id to workflow, branch and conclusion.
    pub runs: BTreeMap<String, [String; 3]>,
    /// Working sessions: `host/id` to client and intent.
    pub sessions: BTreeMap<String, String>,
    /// Machines with a live runtime.
    pub hosts: Vec<String>,
    /// The trunk's head and subject.
    pub master: Option<(String, String)>,
    /// The trunk's name; a minute recorded before it was is read as `master`.
    pub trunk: String,
    /// The last release.
    pub tag: Option<String>,
    /// Whether the mesh's nodes and the tailnet answered: what the machines are named by.
    pub named_by: [bool; 2],
}

impl Facts {
    /// These facts and the ones before them, `old`, with what only a silent source would
    /// change taken out: runs, the trunk and the release that did not answer are still the last
    /// ones known, and machines named by other sources than before are not compared.
    pub(super) fn since(mut self, mut old: Facts, runs_answered: bool) -> (Facts, Facts) {
        if !runs_answered {
            self.runs = old.runs.clone();
        }
        self.master = self.master.or_else(|| old.master.clone());
        self.tag = self.tag.or_else(|| old.tag.clone());
        if self.named_by != old.named_by {
            old.hosts = self.hosts.clone();
            old.sessions = self.sessions.clone();
        }
        (old, self)
    }
}

impl Store {
    /// A store in `dir`; `None` keeps nothing.
    #[cfg(test)]
    pub fn at(dir: Option<PathBuf>) -> Store {
        Store { dir }
    }

    /// The directory `MESHMON_STATE`, `XDG_STATE_HOME` or `HOME` names.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Store {
        let dir = env("MESHMON_STATE")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env("XDG_STATE_HOME")
                    .filter(|s| !s.is_empty())
                    .map(|x| Path::new(&x).join("mesh-monitor"))
            })
            .or_else(|| {
                env("HOME")
                    .filter(|s| !s.is_empty())
                    .map(|h| Path::new(&h).join(".local/state/mesh-monitor"))
            });
        Store { dir }
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(name))
    }

    fn lines(&self, name: &str, keep: usize) -> Vec<String> {
        let Some(text) = self
            .file(name)
            .and_then(|p| std::fs::read_to_string(p).ok())
        else {
            return Vec::new();
        };
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines[lines.len().saturating_sub(keep)..].to_vec()
    }

    /// Replace `name` whole: written beside it and renamed into place.
    fn replace(&self, name: &str, body: &str) -> bool {
        let Some(path) = self.file(name) else {
            return false;
        };
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let ok = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .and_then(|()| std::fs::write(&tmp, body))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
        }
        ok
    }

    /// The recorded samples, oldest first; a line a writer left half written, or one that is
    /// not a sample, is passed over.
    pub fn history(&self) -> Vec<Sample> {
        self.lines("history.jsonl", HISTORY)
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v.get("t").is_some_and(Value::is_u64))
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect()
    }

    /// Keep the newest samples of `hist`.
    pub fn write_history(&self, hist: &[Sample]) -> bool {
        let keep = &hist[hist.len().saturating_sub(HISTORY)..];
        let body: String = keep
            .iter()
            .map(|s| serde_json::to_string(s).unwrap_or_default() + "\n")
            .collect();
        self.replace("history.jsonl", &body)
    }

    /// The facts of the last recorded minute.
    pub fn last(&self) -> Option<Facts> {
        let text = std::fs::read_to_string(self.file("last.json")?).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Record this minute's facts.
    pub fn write_last(&self, facts: &Facts) -> bool {
        self.replace(
            "last.json",
            &serde_json::to_string(facts).unwrap_or_default(),
        )
    }

    /// Append dated lines to the change log.
    pub fn append_changes(&self, lines: &[String]) -> bool {
        use std::io::Write;
        let Some(path) = self.file("changes.log") else {
            return false;
        };
        if lines.is_empty() {
            return true;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| f.write_all((lines.join("\n") + "\n").as_bytes()))
            .is_ok()
    }

    /// The newest lines of the change log.
    pub fn changes(&self) -> Vec<String> {
        self.lines("changes.log", CHANGES)
    }

    /// The coordinator's newest acts.
    pub fn coordination(&self) -> Vec<String> {
        self.lines("coordination.log", COORDINATION)
    }
}

/// Whether a change-log line starts with its minute (`YYYY-MM-DD HH:MM `).
pub fn dated(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() > 17
        && b[..16].iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 => *c == b':',
            _ => c.is_ascii_digit(),
        })
        && b[16] == b' '
}

/// What changed between two recorded minutes, one dated line each: `+` good news, `-` bad
/// news, `·` neither.
pub fn diff(old: &Facts, now: &Facts, t: &str) -> Vec<String> {
    let mut ev = Vec::new();
    if let (Some((was, _)), Some((sha, subject))) = (&old.master, &now.master) {
        if was != sha {
            let trunk = if now.trunk.is_empty() {
                "master"
            } else {
                &now.trunk
            };
            ev.push(format!("{t} + {trunk} moved to {sha}: {subject}"));
        }
    }
    if let (Some(was), Some(tag)) = (&old.tag, &now.tag) {
        if was != tag {
            ev.push(format!("{t} + released {tag}"));
        }
    }
    for h in now.hosts.iter().filter(|h| !old.hosts.contains(h)) {
        ev.push(format!("{t} + machine {h} joined the mesh"));
    }
    for h in old.hosts.iter().filter(|h| !now.hosts.contains(h)) {
        ev.push(format!("{t} - machine {h} left the mesh"));
    }
    let by_number = |m: &BTreeMap<String, String>, other: &BTreeMap<String, String>| {
        m.iter()
            .filter(|(k, _)| !other.contains_key(*k))
            .map(|(k, v)| (k.parse().unwrap_or(0), v.clone()))
            .collect::<BTreeMap<u64, String>>()
    };
    for (n, title) in by_number(&old.prs, &now.prs) {
        ev.push(format!("{t} + PR #{n} merged or closed: {title}"));
    }
    for (n, title) in by_number(&now.prs, &old.prs) {
        ev.push(format!("{t} · PR #{n} opened: {title}"));
    }
    for (k, [name, branch, conclusion]) in &now.runs {
        if old.runs.contains_key(k) {
            continue;
        }
        match conclusion.as_str() {
            "success" => ev.push(format!("{t} + CI {name} passed on {branch}")),
            "failure" => ev.push(format!("{t} - CI {name} FAILED on {branch}")),
            _ => {}
        }
    }
    for (k, what) in now
        .sessions
        .iter()
        .filter(|(k, _)| !old.sessions.contains_key(*k))
    {
        ev.push(format!("{t} · session {k} started: {what}"));
    }
    for k in old
        .sessions
        .keys()
        .filter(|k| !now.sessions.contains_key(*k))
    {
        ev.push(format!("{t} · session {k} ended"));
    }
    ev
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            prs: [("9".into(), "old".into()), ("10".into(), "kept".into())].into(),
            runs: [("1".into(), ["ci".into(), "master".into(), "success".into()])].into(),
            sessions: [("alpha/s1".into(), "codex a".into())].into(),
            hosts: vec!["alpha".into(), "bravo".into()],
            master: Some(("aaa".into(), "one".into())),
            tag: Some("v1.0.0".into()),
            trunk: String::new(),
            named_by: [true, true],
        }
    }

    #[test]
    fn every_kind_of_change_is_one_dated_line() {
        let old = facts();
        let mut now = facts();
        now.prs.remove("9");
        now.prs.insert("11".into(), "new".into());
        now.runs
            .insert("2".into(), ["ci".into(), "x".into(), "failure".into()]);
        now.runs.insert(
            "3".into(),
            ["docs".into(), "master".into(), "success".into()],
        );
        now.runs
            .insert("4".into(), ["docs".into(), "y".into(), "cancelled".into()]);
        now.sessions = [("bravo/s2".into(), "cli b".into())].into();
        now.hosts = vec!["bravo".into(), "charlie".into()];
        now.master = Some(("bbb".into(), "two".into()));
        now.tag = Some("v1.1.0".into());
        let t = "2026-12-04 12:00";
        assert_eq!(
            diff(&old, &now, t),
            [
                "2026-12-04 12:00 + master moved to bbb: two",
                "2026-12-04 12:00 + released v1.1.0",
                "2026-12-04 12:00 + machine charlie joined the mesh",
                "2026-12-04 12:00 - machine alpha left the mesh",
                "2026-12-04 12:00 + PR #9 merged or closed: old",
                "2026-12-04 12:00 · PR #11 opened: new",
                "2026-12-04 12:00 - CI ci FAILED on x",
                "2026-12-04 12:00 + CI docs passed on master",
                "2026-12-04 12:00 · session bravo/s2 started: cli b",
                "2026-12-04 12:00 · session alpha/s1 ended",
            ]
        );
        assert!(
            diff(&old, &old, t).is_empty(),
            "nothing changed, nothing said"
        );
        let mut same_head = facts();
        same_head.prs.clear();
        assert_eq!(
            diff(&old, &same_head, t).len(),
            2,
            "only the pull requests moved"
        );
        let first = diff(&Facts::default(), &facts(), t);
        assert!(
            first
                .iter()
                .all(|l| !l.contains("master moved") && !l.contains("released")),
            "{first:?}"
        );
        let mut on_main = facts();
        on_main.trunk = "main".into();
        on_main.master = Some(("ccc".into(), "three".into()));
        assert_eq!(
            diff(&old, &on_main, t),
            ["2026-12-04 12:00 + main moved to ccc: three"],
            "the trunk is named as the collection named it"
        );
        assert!(dated("2026-12-04 12:00 + x"));
        assert!(!dated("2026-12-04 12:00"));
        assert!(!dated("2026-12-04T12:00 + x"));
        assert!(!dated("not a change at all"));
    }

    #[test]
    fn the_store_keeps_whole_files_and_passes_over_broken_lines() {
        let dir = std::env::temp_dir().join(format!("mesh-top-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::at(Some(dir.join("state")));
        assert!(store.history().is_empty());
        assert!(store.last().is_none());
        assert!(store.append_changes(&[]), "nothing to append is done");
        let hist: Vec<Sample> = (0..250)
            .map(|t| Sample {
                t,
                ..Sample::default()
            })
            .collect();
        assert!(store.write_history(&hist));
        let read = store.history();
        assert_eq!(read.len(), HISTORY);
        assert_eq!(read[0].t, 10);
        std::fs::write(
            dir.join("state/history.jsonl"),
            "{\"t\": 1, \"sess\n[1, 2]\n{\"t\": \"x\"}\n{\"t\": 5, \"load\": 3}\n{\"t\": 7}\n",
        )
        .unwrap();
        assert_eq!(store.history().iter().map(|s| s.t).collect::<Vec<_>>(), [7]);
        assert!(store.write_last(&facts()));
        assert_eq!(store.last(), Some(facts()));
        assert!(store.append_changes(&["2026-12-04 12:00 + a".into()]));
        assert!(store.append_changes(&["2026-12-04 12:01 + b".into()]));
        assert_eq!(store.changes().len(), 2);
        std::fs::write(dir.join("state/coordination.log"), "12:00 one\n12:01 two\n").unwrap();
        assert_eq!(store.coordination(), ["12:00 one", "12:01 two"]);
        // a directory that cannot be made keeps nothing, and says so
        std::fs::write(dir.join("afile"), "").unwrap();
        let nowhere = Store::at(Some(dir.join("afile/state")));
        assert!(!nowhere.write_history(&hist));
        assert!(!nowhere.write_last(&facts()));
        assert!(!nowhere.append_changes(&["x".into()]));
        let none = Store::at(None);
        assert!(!none.write_history(&hist));
        assert!(!none.append_changes(&["x".into()]));
        assert!(none.last().is_none());
        assert!(none.changes().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_directory_is_the_first_the_environment_names() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        let dir = |s: Store| s.dir.map(|p| p.display().to_string());
        assert_eq!(
            dir(Store::from_env(&env(&[
                ("MESHMON_STATE", "/s"),
                ("HOME", "/h")
            ]))),
            Some("/s".into())
        );
        assert_eq!(
            dir(Store::from_env(&env(&[
                ("XDG_STATE_HOME", "/x"),
                ("HOME", "/h")
            ]))),
            Some("/x/mesh-monitor".into())
        );
        assert_eq!(
            dir(Store::from_env(&env(&[
                ("MESHMON_STATE", ""),
                ("HOME", "/h")
            ]))),
            Some("/h/.local/state/mesh-monitor".into())
        );
        assert_eq!(dir(Store::from_env(&env(&[]))), None);
        assert!(now() > 1_700_000_000);
    }
}
