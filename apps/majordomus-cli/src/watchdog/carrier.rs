//! Carriers: the detached processes that carry a release or a landing through its states
//! (`waiting for master ci`, `tagging`, `waiting for the release run`).
//!
//! A carrier records the state it is in, with the deadline it declares for that state, in
//! a file of this user's state directory, where every checkout's watchdog on the machine
//! reads it. The record is what makes a carrier watchable: on 2026-12-03 the v1.5.0
//! carrier sat 18 hours in one state, beat nobody, held no claim and died only into a
//! local log.
//!
//! Progress is a change of state. Recording the state a carrier is already in keeps the
//! moment it entered it, so a carrier that re-records `waiting for master ci` every minute
//! still reads overdue once that state outlasts its deadline: a beat proves the process
//! lives, never that the work moves.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::model::{CarrierRecord, CARRIER_DEFAULT};
use super::sources::{carrier_dir, now, this_host};

/// What a carrier asks to record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WatchdogCarrierInput")]
pub struct CarrierInput {
    /// The carrier's name: `release-v1.5.0`, `landing-3430`. Letters, digits, `.`, `-`, `_`.
    pub name: String,
    /// The state it is entering or is in, one line. Absent with `done`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// How long it may stay in that state: seconds, or `90m`, `4h`. Default 3h.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    /// The process that carries it (default: none recorded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The mesh session it beats and claims under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The carrier has finished; its record stays, read as done.
    #[serde(default)]
    pub done: bool,
}

/// What was recorded, and whether it was progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogCarrierRecorded")]
pub struct Recorded {
    /// The record as it now stands.
    pub record: CarrierRecord,
    /// Where it is kept.
    pub path: String,
    /// Whether the state changed: a repeated state is a beat, not progress.
    pub progressed: bool,
}

/// `30`, `90s`, `45m`, `4h` as seconds.
pub(crate) fn parse_duration(text: &str) -> Result<u64, String> {
    let t = text.trim();
    let (digits, unit) = t.split_at(t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len()));
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("{text:?} is not a duration: write 30, 90s, 45m or 4h"))?;
    let scale = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => {
            return Err(format!(
                "{text:?} is not a duration: the units are s, m and h"
            ))
        }
    };
    Ok(n * scale)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !name.starts_with('.')
}

/// The file `name`'s record is kept in, under `dir`.
pub(crate) fn path_in(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.json"))
}

/// Record `input` in `dir` as of `at`, keeping the moment the state was entered when the
/// state did not change.
pub(crate) fn record_in(dir: &Path, input: &CarrierInput, at: u64) -> Result<Recorded, String> {
    if !valid_name(&input.name) {
        return Err(format!(
            "{:?} is not a carrier name: letters, digits, '.', '-' and '_', at most 80",
            input.name
        ));
    }
    let path = path_in(dir, &input.name);
    let previous: Option<CarrierRecord> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let state = match (&input.state, &previous, input.done) {
        (Some(s), _, _) if !s.trim().is_empty() => s.trim().to_string(),
        (_, Some(p), true) => p.state.clone(),
        (_, _, true) => "done".into(),
        _ => return Err("a carrier records a state, or that it is done".into()),
    };
    let deadline = match &input.deadline {
        Some(d) => parse_duration(d)?,
        None => previous
            .as_ref()
            .filter(|p| p.state == state)
            .map_or(CARRIER_DEFAULT, |p| p.deadline),
    };
    let same = previous
        .as_ref()
        .is_some_and(|p| p.state == state && !p.done);
    let record = CarrierRecord {
        name: input.name.clone(),
        entered: if same {
            previous.as_ref().map_or(at, |p| p.entered)
        } else {
            at
        },
        state,
        deadline,
        pid: input
            .pid
            .or_else(|| previous.as_ref().and_then(|p| p.pid).filter(|_| same)),
        host: this_host(),
        done: input.done,
        session: input
            .session
            .clone()
            .or_else(|| previous.as_ref().and_then(|p| p.session.clone())),
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(&record).unwrap_or_default();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Recorded {
        progressed: !same,
        path: path.display().to_string(),
        record,
    })
}

/// Record `input` in this user's carrier directory, as of now.
pub(crate) fn record(input: &CarrierInput) -> Result<Recorded, String> {
    record_into(carrier_dir(), input)
}

/// Record `input` in `dir`, as of now; no directory is an error that says why.
pub(crate) fn record_into(dir: Option<PathBuf>, input: &CarrierInput) -> Result<Recorded, String> {
    match dir {
        Some(dir) => record_in(&dir, input, now()),
        None => Err("no state directory: neither XDG_STATE_HOME nor HOME is set".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(state: &str) -> CarrierInput {
        CarrierInput {
            name: "release-v1.5.0".into(),
            state: Some(state.into()),
            deadline: Some("4h".into()),
            ..CarrierInput::default()
        }
    }

    #[test]
    fn durations_are_read_in_seconds_minutes_and_hours() {
        assert_eq!(parse_duration("30"), Ok(30));
        assert_eq!(parse_duration("45m"), Ok(2700));
        assert_eq!(parse_duration("4h"), Ok(14_400));
        assert!(parse_duration("4d").is_err());
        assert!(parse_duration("h").is_err());
    }

    #[test]
    fn a_repeated_state_is_a_beat_and_keeps_when_it_was_entered() {
        let dir = tempfile::tempdir().unwrap();
        let first = record_in(dir.path(), &input("waiting for master ci"), 100).unwrap();
        assert!(first.progressed);
        let beat = record_in(dir.path(), &input("waiting for master ci"), 5000).unwrap();
        assert!(!beat.progressed);
        assert_eq!(beat.record.entered, 100, "a beat is not progress");
        let next = record_in(dir.path(), &input("tagging"), 6000).unwrap();
        assert!(next.progressed);
        assert_eq!(next.record.entered, 6000);
        let done = record_in(
            dir.path(),
            &CarrierInput {
                name: "release-v1.5.0".into(),
                done: true,
                ..CarrierInput::default()
            },
            7000,
        )
        .unwrap();
        assert!(done.record.done);
        assert_eq!(done.record.state, "tagging");
    }

    #[test]
    fn a_name_that_could_leave_the_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["../x", "", ".hidden", "a/b"] {
            let mut i = input("s");
            i.name = bad.into();
            assert!(record_in(dir.path(), &i, 1).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_cannot_be_recorded_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let bare = |state: Option<&str>, done, deadline: Option<&str>| CarrierInput {
            name: "c".into(),
            state: state.map(str::to_string),
            deadline: deadline.map(str::to_string),
            done,
            ..CarrierInput::default()
        };
        let done = record_in(dir.path(), &bare(None, true, None), 1).unwrap();
        assert_eq!(
            done.record.state, "done",
            "a carrier that ends before any state"
        );
        assert!(record_in(dir.path(), &bare(Some(" "), false, None), 1).is_err());
        assert!(record_in(dir.path(), &bare(Some("s"), false, Some("4d")), 1).is_err());
        // a directory that cannot be made, and a record whose place is a directory
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        let e = record_in(&file.join("sub"), &bare(Some("s"), false, None), 1).unwrap_err();
        assert!(e.contains("sub"), "{e}");
        std::fs::create_dir_all(dir.path().join("taken.json").join("x")).unwrap();
        let mut taken = bare(Some("s"), false, None);
        taken.name = "taken".into();
        assert!(record_in(dir.path(), &taken, 1)
            .unwrap_err()
            .contains("taken.json"));
        assert!(record_into(None, &taken)
            .unwrap_err()
            .contains("no state directory"));
        let mut kept = bare(Some("s"), false, None);
        kept.name = "carrier-module-test".into();
        assert!(record(&kept)
            .unwrap()
            .path
            .ends_with("carrier-module-test.json"));
    }
}
