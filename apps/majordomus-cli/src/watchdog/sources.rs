//! Gathering what the stall model judges: the trunk's runs from GitHub's REST API, the
//! carrier records of this machine, the mesh's exclusive claims and the release currency.
//!
//! Each source is read on its own and one that cannot be read is a [`SourceState`] with its
//! reason, never an empty answer: a watchdog that reads "nothing is stalled" because `gh`
//! was missing would be the silent stall it exists to end.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mesh::state::{ClaimState, ClaimView};
use crate::peers::parse_rfc3339;
use crate::release::currency::{Currency, Stance};

use super::model::{CarrierRecord, ClaimObservation, Observed, ReleaseObservation, RunObservation};

/// The program GitHub is asked through. A test build names one that does not exist, so that
/// no test of this crate ever reaches the network by accident; a test that wants an answer
/// passes its own program.
#[cfg(not(test))]
pub(crate) const GH: &str = "gh";
#[cfg(test)]
pub(crate) const GH: &str = "majordomus-test-has-no-gh";

/// How long one `gh` call may take.
pub(crate) const BUDGET: Duration = Duration::from_secs(20);

/// How many of the trunk's newest runs are read.
const WINDOW: usize = 50;

/// Whether one source could be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogSource")]
pub struct SourceState {
    /// `github`, `carriers`, `mesh` or `release`.
    pub source: String,
    /// Whether it was read.
    pub read: bool,
    /// Why not, or what was read.
    pub detail: String,
}

/// Now, in Unix seconds.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// This machine's short name, as a carrier record names it.
pub(crate) fn this_host() -> String {
    crate::mesh::cache_provision::host_name().unwrap_or_default()
}

/// Whether process `pid` on `host` lives: `None` when it cannot be told here (another
/// machine's process, or no host recorded).
pub(crate) fn alive(host: &str, pid: u32) -> Option<bool> {
    if host.is_empty() || host != this_host() {
        return None;
    }
    // SAFETY: kill(2) with signal 0 performs the existence and permission checks only.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    Some(rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

/// Where carrier records live, given `MAJORDOMUS_CARRIER_DIR` and the user's state directory:
/// the variable when it is set, else `<state dir>/carriers/`, per user and machine, so that
/// every checkout's watchdog on this machine reads the carriers any of them started.
pub(crate) fn carrier_dir_of(
    variable: Option<OsString>,
    state: Option<PathBuf>,
) -> Option<PathBuf> {
    match variable.filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => state.map(|d| d.join("carriers")),
    }
}

/// Where this process keeps carrier records.
#[cfg(not(test))]
pub(crate) fn carrier_dir() -> Option<PathBuf> {
    carrier_dir_of(
        std::env::var_os("MAJORDOMUS_CARRIER_DIR"),
        crate::mesh::identity::default_state_dir(),
    )
}

/// Where a test build keeps carrier records: one directory of its own for the whole run, never
/// the user's.
#[cfg(test)]
pub(crate) fn carrier_dir() -> Option<PathBuf> {
    Some(testing::state().join("carriers"))
}

#[cfg(test)]
pub(crate) mod testing {
    //! What the watchdog's tests share: a state directory of the test run's own, and a `gh`
    //! that records what it was asked and answers from a script.

    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    /// The test run's state directory, made once.
    pub(crate) fn state() -> PathBuf {
        static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
        DIR.get_or_init(|| tempfile::tempdir().unwrap())
            .path()
            .to_path_buf()
    }

    /// An executable at `dir/name` that appends its arguments to `dir/name.log` and then runs
    /// `body` (POSIX sh, `$*` holds the arguments).
    pub(crate) fn program(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        let log = dir.join(format!("{name}.log"));
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{body}\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// What `program` named `name` in `dir` was asked, one call a line.
    pub(crate) fn asked(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(format!("{name}.log"))).unwrap_or_default()
    }
}

/// Gather everything, as of now, asking GitHub through `program` and reading carriers from
/// `carriers`.
pub(crate) fn gather(
    ctx: &crate::capability::handler::Context,
    program: &str,
    carriers_in: Option<PathBuf>,
) -> (Observed, Vec<SourceState>) {
    let root = Path::new(&ctx.index.repository.root);
    let mut observed = Observed {
        now: now(),
        ..Observed::default()
    };
    let mut states = Vec::new();

    match trunk_runs(program, root) {
        Ok(runs) => {
            states.push(ok("github", format!("{} runs on master", runs.len())));
            observed.runs = runs;
        }
        Err(why) => states.push(not_read("github", why)),
    }

    match carriers_in {
        Some(dir) => {
            let (records, unreadable) = carriers(&dir);
            let mut detail = format!("{} records in {}", records.len(), dir.display());
            if unreadable > 0 {
                detail.push_str(&format!(", {unreadable} unreadable"));
            }
            states.push(ok("carriers", detail));
            observed.carriers = records;
        }
        None => states.push(not_read(
            "carriers",
            "no state directory: neither XDG_STATE_HOME nor HOME is set".into(),
        )),
    }

    match ctx.mesh.cooperation() {
        Some(c) => {
            let claims = claims(&c.state().claims);
            states.push(ok("mesh", format!("{} exclusive claims", claims.len())));
            observed.claims = claims;
        }
        None => states.push(not_read(
            "mesh",
            ctx.mesh.cooperation_status().reason.unwrap_or_default(),
        )),
    }

    let currency = crate::release::currency::measure(root, &ctx.index.objects, SystemTime::now());
    let (state, release) = release(currency);
    states.push(state);
    observed.release = release;
    (observed, states)
}

fn ok(source: &str, detail: String) -> SourceState {
    SourceState {
        source: source.into(),
        read: true,
        detail,
    }
}

fn not_read(source: &str, detail: String) -> SourceState {
    SourceState {
        source: source.into(),
        read: false,
        detail,
    }
}

/// The release currency as a source: read unless it is unknown, and then what it observed.
fn release(currency: Currency) -> (SourceState, Option<ReleaseObservation>) {
    if currency.stance == Stance::Unknown {
        return (not_read("release", currency.summary), None);
    }
    let stance = currency.stance.as_str().to_string();
    (
        ok("release", stance.clone()),
        Some(ReleaseObservation {
            stance,
            waited: currency.waited_seconds,
            summary: currency.summary,
        }),
    )
}

/// One `gh api` call, bounded by [`BUDGET`], its stdout parsed as JSON.
pub(crate) fn gh(program: &str, root: &Path, args: &[&str]) -> Result<Value, String> {
    gh_within(program, root, args, BUDGET)
}

/// [`gh`], bounded by `budget`.
pub(crate) fn gh_within(
    program: &str,
    root: &Path,
    args: &[&str],
    budget: Duration,
) -> Result<Value, String> {
    let run = crate::process::run_bounded(
        Command::new(program)
            .arg("api")
            .args(args)
            .current_dir(root),
        budget,
        Duration::from_millis(25),
    );
    let run = match run {
        Ok(run) => run,
        Err(e) => return Err(format!("{program} could not be started: {e}")),
    };
    let Some(status) = run.status else {
        return Err(format!(
            "{program} api took longer than {}s",
            budget.as_secs()
        ));
    };
    if !status.success() {
        let err = String::from_utf8_lossy(&run.stderr);
        let reason = err
            .lines()
            .next()
            .unwrap_or("no reason given")
            .trim()
            .to_string();
        return Err(format!(
            "{program} api {} failed: {reason}",
            args.first().unwrap_or(&"")
        ));
    }
    let out = String::from_utf8_lossy(&run.stdout);
    if out.trim().is_empty() {
        return Ok(Value::Null);
    }
    match serde_json::from_str(&out) {
        Ok(v) => Ok(v),
        Err(e) => Err(format!("{program} api printed no JSON: {e}")),
    }
}

/// The trunk's newest runs.
fn trunk_runs(program: &str, root: &Path) -> Result<Vec<RunObservation>, String> {
    let path = format!("repos/{{owner}}/{{repo}}/actions/runs?branch=master&per_page={WINDOW}");
    Ok(parse_runs(&gh(program, root, &[&path])?))
}

/// The runs of one `actions/runs` answer.
pub(crate) fn parse_runs(v: &Value) -> Vec<RunObservation> {
    let text = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_string();
    let time = |r: &Value, k: &str| r[k].as_str().and_then(parse_rfc3339);
    let mut runs = Vec::new();
    for r in v["workflow_runs"].as_array().into_iter().flatten() {
        let (Some(id), Some(created)) = (r["id"].as_u64(), time(r, "created_at")) else {
            continue;
        };
        runs.push(RunObservation {
            id,
            workflow: text(r, "name"),
            status: text(r, "status"),
            conclusion: r["conclusion"].as_str().map(str::to_string),
            created,
            started: time(r, "run_started_at"),
            updated: time(r, "updated_at"),
            attempt: r["run_attempt"].as_u64().unwrap_or(1),
            head_sha: text(r, "head_sha"),
            url: r["html_url"].as_str().map(str::to_string),
        });
    }
    runs
}

/// Every carrier record in `dir`, and how many files there could not be read as one.
pub(crate) fn carriers(dir: &Path) -> (Vec<CarrierRecord>, usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (Vec::new(), 0);
    };
    let mut records = Vec::new();
    let mut unreadable = 0;
    // A record whose name is not UTF-8 cannot be ordered with the others and is not one this
    // tool wrote: it is counted as unreadable rather than skipped in silence.
    let mut paths: Vec<String> = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let is_record = path.extension().and_then(|e| e.to_str()) == Some("json");
        match path.into_os_string().into_string() {
            Ok(p) => paths.push(p),
            Err(_) if is_record => unreadable += 1,
            Err(_) => {}
        }
    }
    crate::order::canonical_strings(&mut paths);
    for path in paths.into_iter().map(PathBuf::from) {
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        match serde_json::from_str::<CarrierRecord>(&text) {
            Ok(r) => records.push(r),
            Err(_) => unreadable += 1,
        }
    }
    (records, unreadable)
}

/// The exclusive claims of a folded mesh state that are held or suspended.
fn claims(views: &[ClaimView]) -> Vec<ClaimObservation> {
    let mut out = Vec::new();
    for c in views {
        if c.mode != crate::mesh::journal::ClaimMode::Exclusive {
            continue;
        }
        let (state, reason) = match &c.state {
            ClaimState::Held => ("held", None),
            ClaimState::Suspended(why) => ("suspended", Some(why.clone())),
            _ => continue,
        };
        out.push(ClaimObservation {
            key: c.key.clone(),
            session: c.session.clone(),
            scope: c.scope.clone(),
            state: state.into(),
            reason,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rest_answer_becomes_runs_and_a_run_without_an_id_or_creation_is_skipped() {
        let v = json!({"workflow_runs": [
            {"id": 47113579011u64, "name": "validate", "status": "queued", "conclusion": null,
             "created_at": "2026-12-03T10:00:00Z", "updated_at": "2026-12-03T10:00:00Z",
             "run_attempt": 1, "head_sha": "ee6581a1e02", "html_url": "https://x/1"},
            {"name": "broken", "status": "queued", "created_at": "2026-12-03T10:00:00Z"}
        ]});
        let runs = parse_runs(&v);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, 47113579011);
        assert_eq!(
            runs[0].created,
            parse_rfc3339("2026-12-03T10:00:00Z").unwrap()
        );
        assert_eq!(runs[0].started, None);
    }

    #[test]
    fn carriers_are_read_from_their_directory_and_a_bad_file_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.json"),
            json!({"name": "a", "state": "s", "entered": 1, "deadline": 2}).to_string(),
        )
        .unwrap();
        std::fs::write(dir.path().join("b.json"), "not json").unwrap();
        std::fs::write(dir.path().join("c.txt"), "ignored").unwrap();
        let (records, bad) = carriers(dir.path());
        assert_eq!((records.len(), bad), (1, 1));
        assert_eq!(carriers(&dir.path().join("absent")), (Vec::new(), 0));
    }

    /// A file whose name is not UTF-8 is not one this tool wrote: a `.json` one is counted as
    /// unreadable, any other is passed over. Linux only, where a name is bytes; APFS refuses
    /// such a name, so on macOS there is nothing to read.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_record_whose_name_is_not_utf8_is_counted_and_another_file_is_passed_over() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let name = |bytes: &[u8]| dir.path().join(std::ffi::OsStr::from_bytes(bytes));
        std::fs::write(name(b"r\xff.json"), "{}").unwrap();
        std::fs::write(name(b"n\xfe.txt"), "ignored").unwrap();
        std::fs::write(
            dir.path().join("a.json"),
            json!({"name": "a", "state": "s", "entered": 1, "deadline": 2}).to_string(),
        )
        .unwrap();
        let (records, bad) = carriers(dir.path());
        assert_eq!((records.len(), bad), (1, 1));
    }

    #[test]
    fn this_machine_s_process_is_told_and_another_machine_s_is_not() {
        assert_eq!(alive("", 1), None);
        assert_eq!(alive("certainly-not-this-host", 1), None);
        let here = this_host();
        assert_eq!(alive(&here, std::process::id()), Some(true));
        // a pid above the kernel's limit names no process
        assert_eq!(alive(&here, 999_999_999), Some(false));
        assert!(now() > 1_700_000_000);
    }

    #[test]
    fn the_carrier_directory_is_the_variable_else_the_state_directory() {
        let state = Some(PathBuf::from("/s"));
        assert_eq!(
            carrier_dir_of(Some("/v".into()), state.clone()),
            Some(PathBuf::from("/v"))
        );
        assert_eq!(
            carrier_dir_of(Some("".into()), state.clone()),
            Some(PathBuf::from("/s/carriers"))
        );
        assert_eq!(carrier_dir_of(None, None), None);
        assert!(carrier_dir().unwrap().starts_with(testing::state()));
    }

    #[test]
    fn every_way_a_gh_call_can_end_is_its_own_answer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |body: &str, budget| {
            let p = testing::program(root, "gh", body);
            gh_within(p.to_str().unwrap(), root, &["x"], budget)
        };
        let long = Duration::from_secs(10);
        assert_eq!(run("echo '{\"a\": 1}'", long), Ok(json!({"a": 1})));
        assert_eq!(run("true", long), Ok(Value::Null));
        let e = run("echo 'not json'", long).unwrap_err();
        assert!(e.contains("printed no JSON"), "{e}");
        let e = run("echo 'HTTP 404' >&2; exit 1", long).unwrap_err();
        assert!(e.ends_with("api x failed: HTTP 404"), "{e}");
        let e = run("exit 1", long).unwrap_err();
        assert!(e.ends_with("failed: no reason given"), "{e}");
        let e = run("sleep 5", Duration::from_millis(200)).unwrap_err();
        assert!(e.contains("took longer than"), "{e}");
        let e = gh(GH, root, &["x"]).unwrap_err();
        assert!(e.contains("could not be started"), "{e}");
        assert!(testing::asked(root, "gh").starts_with("api x\n"));
    }

    fn claim(key: &str, mode: &str, state: Value) -> ClaimView {
        serde_json::from_value(json!({
            "key": key, "stream": format!("{}-{}-{}", "a".repeat(32), "b".repeat(16), "c".repeat(16)),
            "runtime": "aa-bb", "session": "s",
            "scope": ["x"], "mode": mode, "acquired_lamport": 1, "acquired_seq": 1,
            "state": state,
        }))
        .unwrap()
    }

    #[test]
    fn only_held_or_suspended_exclusive_claims_are_watched() {
        let views = [
            claim("h", "exclusive", json!({"state": "held"})),
            claim(
                "s",
                "exclusive",
                json!({"state": "suspended", "detail": "no beat"}),
            ),
            claim("r", "exclusive", json!({"state": "released"})),
            claim("a", "advisory", json!({"state": "held"})),
        ];
        let seen = claims(&views);
        let keys: Vec<(&str, &str)> = seen
            .iter()
            .map(|c| (c.key.as_str(), c.state.as_str()))
            .collect();
        assert_eq!(keys, vec![("h", "held"), ("s", "suspended")]);
        assert_eq!(seen[1].reason.as_deref(), Some("no beat"));
    }

    #[test]
    fn the_release_currency_is_a_source_unless_it_is_unknown() {
        let unknown = crate::release::currency::measure(
            tempfile::tempdir().unwrap().path(),
            &[],
            SystemTime::now(),
        );
        let (state, seen) = release(unknown.clone());
        assert!(!state.read && seen.is_none());
        let owed = Currency {
            stance: Stance::Owed,
            waited_seconds: Some(60),
            ..unknown
        };
        let (state, seen) = release(owed);
        assert!(state.read);
        assert_eq!(seen.unwrap().stance, "owed");
    }

    #[test]
    fn everything_is_gathered_and_what_cannot_be_read_says_why() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = crate::monitor::testing::context(&repo);
        let bin = tempfile::tempdir().unwrap();
        let gh = testing::program(
            bin.path(),
            "gh",
            r#"echo '{"workflow_runs": [{"id": 1, "name": "validate", "status": "queued", "created_at": "2026-12-03T10:00:00Z"}]}'"#,
        );
        let carriers = tempfile::tempdir().unwrap();
        std::fs::write(carriers.path().join("bad.json"), "x").unwrap();
        let (seen, states) = gather(&ctx, gh.to_str().unwrap(), Some(carriers.path().into()));
        assert_eq!(seen.runs.len(), 1);
        let detail = |s: &str| states.iter().find(|x| x.source == s).unwrap().clone();
        assert!(detail("github").read);
        assert!(
            detail("carriers").detail.ends_with(", 1 unreadable"),
            "{states:?}"
        );
        assert!(!detail("mesh").read);
        assert!(
            !detail("release").read,
            "a synthetic repository has no trunk"
        );

        let c = crate::monitor::testing::cooperation();
        ctx.mesh.attach_cooperation(c);
        let (_, states) = gather(&ctx, GH, None);
        let detail = |s: &str| states.iter().find(|x| x.source == s).unwrap().clone();
        assert!(!detail("github").read);
        assert!(!detail("carriers").read);
        assert_eq!(detail("mesh").detail, "0 exclusive claims");
    }
}
