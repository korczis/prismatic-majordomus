//! Who holds a machine-wide resource: one owner record for slots, locks and services
//! (`majordomus-owner/v1`, I4006, I4670).
//!
//! Many sessions share one workstation. They took its heavy-work slots and locks by
//! convention: a directory made by `mkdir` and an `owner` file of free text. On 2026-11-25
//! three slots of one machine were found dead or without an owner, and each one blocked every
//! build. A script crashed between its `mkdir` and its owner line. A holder's pid died and left
//! its slot. A derive waited 80 minutes at 0% CPU behind a dead slot. Peers asked each other
//! whether a slot was theirs, because no record said who held what, since when, or whether it
//! was alive. A peer reclaimed the slot of a holder that was still alive, and the holder's exit
//! trap then removed the reclaimer's owner file.
//!
//! This module is the record and the judgement. It keeps no store of its own. A slot, a lock or
//! a service writes the record where it keeps its state and calls [`judge`].
//!
//! - **The record is typed.** It holds a random token for compare-and-delete, the host and the
//!   boot it was written in, and the pid with its process start time, so that a reused pid is
//!   told apart. It also holds the session, the purpose and the time. Optional fields name the
//!   worktree, the command, a heartbeat and a service's resource and stop command, which the
//!   service record of the liveness work builds on. Values are checked by the offload owner's
//!   rule ([`crate::offload::owner::owner_value`]): one short word, or no value.
//! - **Death is proven, never assumed.** A pid of this host and boot that no longer runs, or
//!   runs with another start time, is dead. A record of another boot of this host is dead. A
//!   start time that cannot be read is unverified and kept. A pid of another host says nothing
//!   here, so a holder of another host is judged by its heartbeat alone. A pid that is alive is
//!   never reclaimed for its age.
//! - **A legacy owner line is read too.** `<session> <pid> <what>`, as plain scripts write it,
//!   and `<who>:<branch> <pid>` or `pid=<n>`, as the derive lock writes it. The owner's rule of
//!   2026-11-25 decides it. It is dead when it names a pid, that pid does not run, and the file
//!   is older than the declared age. A pid that runs but whose process started after the line
//!   was written was reused, and that holder is dead too. A line that names no pid stays its
//!   owner's.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The record's `schema`.
pub const SCHEMA: &str = "majordomus-owner/v1";

/// The longest free-text value a record keeps (a purpose, a command); longer text is cut.
pub const MAX_TEXT: usize = 256;

/// How long a holder of another host may go without a heartbeat before it is stale, when the
/// caller declares nothing: four beats of thirty seconds.
pub const DEFAULT_HEARTBEAT_TTL: Duration = Duration::from_secs(120);

/// Who holds a resource, as the holder wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnerRecord {
    /// Always [`SCHEMA`].
    pub schema: String,
    /// A random 128-bit value in hex, written once by the taker: a release or a reclaim acts
    /// only on the record whose token it read.
    pub token: String,
    /// The host the holder runs on, its name up to the first dot.
    pub host: String,
    /// The boot of that host the record was written in, when the platform says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot: Option<String>,
    /// The process that holds the resource: the one that lives for the whole work.
    pub pid: u32,
    /// That process's start time, which changes when the pid is reused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid_start: Option<String>,
    /// The session that holds it: a provider's session or a mesh session key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What the holder is doing, in a person's words.
    pub purpose: String,
    /// When the resource was taken (RFC 3339, UTC).
    pub taken_at: String,
    /// The holder's board peer, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
    /// The worktree the holder works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    /// The branch of that worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The command the holder runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// When the holder last said it is alive (RFC 3339, UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heartbeat_at: Option<String>,
    /// When the holder expects to give the resource back (RFC 3339, UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_release: Option<String>,
    /// The holder's process group, stopped as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pgid: Option<u32>,
    /// The process that launched the holder, when that is not the holder itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_pid: Option<u32>,
    /// That launcher's start time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_start: Option<String>,
    /// The resource a service holds, by name (`<stack>:<port>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    /// How the holder is stopped cleanly: a command or a signal name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
}

impl OwnerRecord {
    /// A record for `pid` on this host, now: a fresh token, this host and boot, the pid's
    /// start, and the session and worktree this process can name. `purpose` is cut to
    /// [`MAX_TEXT`] and stripped of control characters.
    pub fn for_process(pid: u32, purpose: &str) -> Self {
        OwnerRecord {
            schema: SCHEMA.into(),
            token: new_token(),
            host: host_name().unwrap_or_else(|| "unknown".into()),
            boot: boot_id(),
            pid,
            pid_start: process_start(pid),
            session: session_from_env(),
            purpose: text(purpose),
            taken_at: rfc3339(SystemTime::now()),
            peer: std::env::var("MAJORDOMUS_OWNER_PEER")
                .ok()
                .and_then(|v| crate::offload::owner::owner_value(&v)),
            worktree: std::env::current_dir()
                .ok()
                .map(|d| text(&d.display().to_string())),
            branch: None,
            command: std::env::var("MAJORDOMUS_OWNER_COMMAND")
                .ok()
                .map(|c| text(&c))
                .filter(|c| !c.is_empty()),
            heartbeat_at: None,
            expected_release: None,
            pgid: None,
            launcher_pid: None,
            launcher_start: None,
            resource: None,
            stop: None,
        }
    }

    /// The record read from JSON, or `None` when it is not a `majordomus-owner/v1` record.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice::<OwnerRecord>(bytes)
            .ok()
            .filter(|r| r.schema == SCHEMA && !r.token.is_empty())
    }

    /// The one line a plain script reads from an `owner` file: `<session> <pid> <purpose>`,
    /// the form a shell convention writes and its reclaim test reads.
    pub fn legacy_line(&self) -> String {
        let who = self
            .session
            .clone()
            .unwrap_or_else(|| format!("majordomus-{}", self.host));
        format!("{who} {} {}", self.pid, self.purpose)
    }

    /// Whether `other` names the same holder: the same token, or, for a caller that knows no
    /// token, the same host, pid and pid start.
    pub fn same_holder(&self, pid: u32, pid_start: Option<&str>, token: Option<&str>) -> bool {
        match token {
            Some(t) => t == self.token,
            None => {
                self.host == host_name().unwrap_or_else(|| "unknown".into())
                    && self.pid == pid
                    && self.pid_start.as_deref() == pid_start
            }
        }
    }
}

/// What a reader concludes about a holder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
// one schema component per name: the health capability publishes a `Liveness` of its own
#[schemars(rename = "HolderLiveness")]
pub enum Liveness {
    /// The holder is proven alive.
    Alive,
    /// The holder may be alive and cannot be checked: its start time could not be read, or its
    /// line names no pid. It is kept, never reclaimed.
    Unverified,
    /// The holder is proven gone: the resource may be reclaimed.
    Dead,
    /// A holder of another host whose heartbeat is older than the declared bound. Its pid says
    /// nothing here; a person or a declared policy decides.
    Stale,
    /// No owner is written at all.
    Ownerless,
}

/// A judgement and the reason for it, in a sentence a peer reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Judgement {
    /// The conclusion.
    pub liveness: Liveness,
    /// Why, in words: `pid 123 is not running`, `pid 123 started after the owner line`.
    pub reason: String,
}

impl Judgement {
    fn of(liveness: Liveness, reason: impl Into<String>) -> Self {
        Judgement {
            liveness,
            reason: reason.into(),
        }
    }
}

/// What a judgement is measured against: the reader's host, boot and clock, and the declared
/// bounds.
#[derive(Debug, Clone)]
pub struct Here {
    /// This host's name.
    pub host: String,
    /// This host's boot.
    pub boot: Option<String>,
    /// The reader's clock.
    pub now: SystemTime,
    /// How long a holder of another host may go without a heartbeat.
    pub heartbeat_ttl: Duration,
    /// How old a legacy owner line whose pid is gone must be before it is dead (the owner's
    /// rule of 2026-11-25 says ten minutes).
    pub legacy_reclaim_after: Duration,
}

impl Here {
    /// This host and boot, now, with the given bounds.
    pub fn now(heartbeat_ttl: Duration, legacy_reclaim_after: Duration) -> Self {
        Here {
            host: host_name().unwrap_or_else(|| "unknown".into()),
            boot: boot_id(),
            now: SystemTime::now(),
            heartbeat_ttl,
            legacy_reclaim_after,
        }
    }
}

/// Judge a typed record.
///
/// - Another host: alive while its `heartbeat_at` (else `taken_at`) is younger than the bound,
///   stale after; its pid is never consulted.
/// - This host, another boot: dead.
/// - This host and boot: dead when the pid does not run or runs with another start time,
///   unverified when the start time cannot be read on either side, alive otherwise.
pub fn judge(record: &OwnerRecord, here: &Here) -> Judgement {
    if record.host != here.host {
        let beat = record
            .heartbeat_at
            .as_deref()
            .or(Some(record.taken_at.as_str()))
            .and_then(parse_rfc3339);
        return match beat {
            Some(at) => {
                let age = here.now.duration_since(at).unwrap_or(Duration::ZERO);
                if age <= here.heartbeat_ttl {
                    Judgement::of(
                        Liveness::Alive,
                        format!(
                            "a holder of host {} that beat {}s ago",
                            record.host,
                            age.as_secs()
                        ),
                    )
                } else {
                    Judgement::of(
                        Liveness::Stale,
                        format!(
                            "a holder of host {} silent for {}s, past the {}s bound; its pid says nothing here",
                            record.host,
                            age.as_secs(),
                            here.heartbeat_ttl.as_secs()
                        ),
                    )
                }
            }
            None => Judgement::of(
                Liveness::Stale,
                format!(
                    "a holder of host {} with no readable heartbeat",
                    record.host
                ),
            ),
        };
    }
    if let (Some(theirs), Some(ours)) = (&record.boot, &here.boot) {
        if theirs != ours {
            return Judgement::of(
                Liveness::Dead,
                format!("written in another boot of this host ({theirs})"),
            );
        }
    }
    judge_pid(record.pid, record.pid_start.as_deref())
}

/// Judge a pid of this host against the start time a record names.
pub fn judge_pid(pid: u32, recorded_start: Option<&str>) -> Judgement {
    if !crate::lease::alive(pid) {
        return Judgement::of(Liveness::Dead, format!("pid {pid} is not running"));
    }
    match (recorded_start, process_start(pid)) {
        (Some(then), Some(now)) if then != now => Judgement::of(
            Liveness::Dead,
            format!("pid {pid} runs with another start time ({now}, not {then}): it was reused"),
        ),
        (Some(_), Some(_)) => Judgement::of(Liveness::Alive, format!("pid {pid} runs")),
        _ => Judgement::of(
            Liveness::Unverified,
            format!("pid {pid} runs and its start time cannot be compared"),
        ),
    }
}

/// The pid a legacy owner line names: `pid=<n>` anywhere, else the first word after the first
/// that is a number (`<session> <pid> <what>`), else the last word when it is a number
/// (`<who>:<branch> <pid>`). `None` when the line names no number.
pub fn legacy_pid(line: &str) -> Option<u32> {
    if let Some(i) = line.find("pid=") {
        let digits: String = line[i + 4..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(p) = digits.parse() {
            return Some(p);
        }
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    words
        .iter()
        .skip(1)
        .find_map(|w| w.parse::<u32>().ok())
        .or_else(|| words.last().and_then(|w| w.parse::<u32>().ok()))
}

/// Judge a legacy owner line of this host, written at `written` (the file's mtime).
///
/// The owner's rule of 2026-11-25: dead when the line names a pid, that pid does not run, and
/// the file is older than `here.legacy_reclaim_after`. Also dead when the pid runs but its
/// process started after the line was written: the pid was reused. A line naming no pid, or a
/// pid gone for less than the bound, is unverified and kept.
pub fn judge_legacy(line: &str, written: SystemTime, here: &Here) -> Judgement {
    let line = line.trim();
    if line.is_empty() {
        return Judgement::of(Liveness::Ownerless, "the owner file is empty");
    }
    let Some(pid) = legacy_pid(line) else {
        return Judgement::of(
            Liveness::Unverified,
            format!("the owner line names no pid, so it stays its owner's: {line}"),
        );
    };
    let age = here.now.duration_since(written).unwrap_or(Duration::ZERO);
    if !crate::lease::alive(pid) {
        return if age > here.legacy_reclaim_after {
            Judgement::of(
                Liveness::Dead,
                format!(
                    "pid {pid} is not running and the owner line is {}s old, past {}s",
                    age.as_secs(),
                    here.legacy_reclaim_after.as_secs()
                ),
            )
        } else {
            Judgement::of(
                Liveness::Unverified,
                format!(
                    "pid {pid} is not running, and the owner line is {}s old, inside {}s",
                    age.as_secs(),
                    here.legacy_reclaim_after.as_secs()
                ),
            )
        };
    }
    match process_started_at(pid) {
        Some(started) if started > written + Duration::from_secs(1) => Judgement::of(
            Liveness::Dead,
            format!("pid {pid} started after the owner line was written: it was reused"),
        ),
        _ => Judgement::of(Liveness::Alive, format!("pid {pid} runs")),
    }
}

/// A file's modification time, or `None` when it cannot be read.
pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// A fresh random token, 128 bits in hex; a clock-and-pid value when the system offers no
/// randomness.
pub fn new_token() -> String {
    let mut b = [0u8; 16];
    if getrandom::getrandom(&mut b).is_err() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        b = (n ^ (u128::from(std::process::id()) << 64)).to_be_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Free text as a record keeps it: control characters become spaces, the text is trimmed and
/// cut to [`MAX_TEXT`] characters.
pub fn text(v: &str) -> String {
    v.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_TEXT)
        .collect()
}

/// The session this process belongs to: `MAJORDOMUS_OWNER_SESSION`, else the provider's
/// session id (`CLAUDE_SESSION_ID`, `CODEX_SESSION_ID`), as one word.
fn session_from_env() -> Option<String> {
    [
        "MAJORDOMUS_OWNER_SESSION",
        "CLAUDE_SESSION_ID",
        "CODEX_SESSION_ID",
    ]
    .iter()
    .find_map(|k| {
        std::env::var(k)
            .ok()
            .and_then(|v| crate::offload::owner::owner_value(&v))
    })
}

/// This host's name up to its first dot.
pub fn host_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for writes of its whole length, which is the length passed.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..end]);
    let short = name.split('.').next().unwrap_or("").trim().to_string();
    (!short.is_empty()).then_some(short)
}

/// This host's boot, as a string that changes at every boot.
pub fn boot_id() -> Option<String> {
    platform_boot()
}

#[cfg(target_os = "linux")]
fn platform_boot() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "macos")]
fn platform_boot() -> Option<String> {
    // SAFETY: timeval is plain old data; sysctlbyname writes at most `size` bytes into it.
    let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::timeval>();
    let name = c"kern.boottime";
    // SAFETY: the name is NUL-terminated and the buffer is a timeval of `size` bytes.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut tv as *mut libc::timeval).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0).then(|| format!("{}.{:06}", tv.tv_sec, tv.tv_usec))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn platform_boot() -> Option<String> {
    None
}

/// The start time of a process, as a string that changes when the pid is reused; `None` when
/// the platform cannot say it or the process is gone.
pub fn process_start(pid: u32) -> Option<String> {
    platform_start(pid).map(|(text, _)| text)
}

/// The start time of a process on the wall clock, when the platform can say it.
pub fn process_started_at(pid: u32) -> Option<SystemTime> {
    platform_start(pid).and_then(|(_, at)| at)
}

#[cfg(target_os = "macos")]
fn platform_start(pid: u32) -> Option<(String, Option<SystemTime>)> {
    let pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: proc_bsdinfo is plain old data, so all zeroes is a valid value of it.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: the buffer is a proc_bsdinfo of exactly `size` bytes, owned by this frame.
    let n = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (n == size).then(|| {
        let at = UNIX_EPOCH
            + Duration::from_secs(info.pbi_start_tvsec)
            + Duration::from_micros(info.pbi_start_tvusec);
        (
            format!("{}.{:06}", info.pbi_start_tvsec, info.pbi_start_tvusec),
            Some(at),
        )
    })
}

#[cfg(target_os = "linux")]
fn platform_start(pid: u32) -> Option<(String, Option<SystemTime>)> {
    // field 22 of /proc/<pid>/stat, counted after the command name, which may hold spaces
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 1..];
    let ticks: u64 = rest.split_whitespace().nth(19)?.parse().ok()?;
    // the wall clock of the start: boot time plus the ticks, when both are readable
    let at = linux_boot_time().and_then(|boot| {
        // SAFETY: sysconf reads a constant of the running system and touches no memory.
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        u64::try_from(hz)
            .ok()
            .filter(|h| *h > 0)
            .map(|h| boot + Duration::from_millis(ticks.saturating_mul(1000) / h))
    });
    Some((format!("boot+{ticks}"), at))
}

#[cfg(target_os = "linux")]
fn linux_boot_time() -> Option<SystemTime> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let secs: u64 = stat
        .lines()
        .find_map(|l| l.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(secs))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn platform_start(_: u32) -> Option<(String, Option<SystemTime>)> {
    None
}

/// A time as RFC 3339, UTC, to the second.
pub fn rfc3339(t: SystemTime) -> String {
    crate::peers::rfc3339(t)
}

/// An RFC 3339 UTC time to the second (`2026-11-25T06:51:16Z`), as [`rfc3339`] writes it;
/// `None` for anything else.
pub fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    let s = s.trim().strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.splitn(3, ':');
    let h: i64 = t.next()?.parse().ok()?;
    let mi: i64 = t.next()?.parse().ok()?;
    // fractional seconds, if any, are dropped
    let sec: i64 = t.next()?.split('.').next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // days-from-civil, Howard Hinnant's algorithm: the inverse of the one rfc3339 uses
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + mi * 60 + sec;
    u64::try_from(secs)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn sleeper() -> Child {
        Command::new("sleep")
            .arg("300")
            .spawn()
            .expect("sleep runs")
    }

    fn dead_pid() -> u32 {
        let mut child = Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        child.id()
    }

    fn here() -> Here {
        Here::now(Duration::from_secs(120), Duration::from_secs(600))
    }

    #[test]
    fn a_record_names_its_holder_and_reads_back_as_written() {
        let r = OwnerRecord::for_process(std::process::id(), "cargo build\nsecond line");
        assert_eq!(r.schema, SCHEMA);
        assert_eq!(r.token.len(), 32, "128 bits in hex: {}", r.token);
        assert_ne!(
            r.token,
            OwnerRecord::for_process(1, "x").token,
            "tokens differ"
        );
        assert_eq!(
            r.purpose, "cargo build second line",
            "control characters become spaces"
        );
        assert!(r.pid_start.is_some(), "this process's start is readable");
        let bytes = serde_json::to_vec(&r).unwrap();
        assert_eq!(OwnerRecord::parse(&bytes), Some(r.clone()));
        assert_eq!(
            OwnerRecord::parse(b"cargo 123 build"),
            None,
            "a legacy line is not a record"
        );
        assert_eq!(
            OwnerRecord::parse(br#"{"schema":"other/v1","token":"t","host":"h","pid":1,"purpose":"p","taken_at":"x"}"#),
            None,
            "another schema is not a record"
        );
        assert!(r
            .legacy_line()
            .ends_with(&format!(" {} cargo build second line", r.pid)));
    }

    #[test]
    fn a_holder_is_the_same_by_token_or_by_host_pid_and_start() {
        let r = OwnerRecord::for_process(std::process::id(), "x");
        assert!(r.same_holder(0, None, Some(&r.token)));
        assert!(!r.same_holder(r.pid, r.pid_start.as_deref(), Some("other")));
        assert!(r.same_holder(r.pid, r.pid_start.as_deref(), None));
        assert!(
            !r.same_holder(r.pid, Some("1.000000"), None),
            "another start is another holder"
        );
        assert!(!r.same_holder(r.pid + 1, r.pid_start.as_deref(), None));
    }

    #[test]
    fn a_live_holder_is_alive_a_dead_one_dead_and_a_reused_pid_dead() {
        let mut s = sleeper();
        let live = OwnerRecord::for_process(s.id(), "build");
        assert_eq!(judge(&live, &here()).liveness, Liveness::Alive);
        let reused = OwnerRecord {
            pid_start: Some("1.000000".into()),
            ..live.clone()
        };
        let j = judge(&reused, &here());
        assert_eq!(j.liveness, Liveness::Dead);
        assert!(j.reason.contains("reused"), "{}", j.reason);
        let unknown = OwnerRecord {
            pid_start: None,
            ..live.clone()
        };
        assert_eq!(judge(&unknown, &here()).liveness, Liveness::Unverified);
        let other_boot = OwnerRecord {
            boot: Some("another-boot".into()),
            ..live.clone()
        };
        let mut h = here();
        if h.boot.is_none() {
            h.boot = Some("this-boot".into());
        }
        assert_eq!(judge(&other_boot, &h).liveness, Liveness::Dead);
        s.kill().unwrap();
        s.wait().unwrap();
        let j = judge(&live, &here());
        assert_eq!(j.liveness, Liveness::Dead);
        assert!(j.reason.contains("is not running"), "{}", j.reason);
    }

    #[test]
    fn a_holder_of_another_host_is_judged_by_its_heartbeat_alone() {
        let mut r = OwnerRecord::for_process(dead_pid(), "build");
        r.host = "another-host".into();
        r.heartbeat_at = Some(rfc3339(SystemTime::now()));
        let j = judge(&r, &here());
        assert_eq!(
            j.liveness,
            Liveness::Alive,
            "a dead local pid says nothing: {}",
            j.reason
        );
        r.heartbeat_at = Some(rfc3339(SystemTime::now() - Duration::from_secs(600)));
        let j = judge(&r, &here());
        assert_eq!(j.liveness, Liveness::Stale);
        assert!(j.reason.contains("another-host"), "{}", j.reason);
        r.heartbeat_at = None;
        r.taken_at = "not a time".into();
        assert_eq!(judge(&r, &here()).liveness, Liveness::Stale);
    }

    #[test]
    fn a_legacy_line_names_its_pid_in_each_form_scripts_write() {
        assert_eq!(
            legacy_pid("strategy-agent 32550 cargo test --release"),
            Some(32550)
        );
        assert_eq!(legacy_pid("derive:decision/fabric 59681"), Some(59681));
        assert_eq!(legacy_pid("who pid=77 doing"), Some(77));
        assert_eq!(legacy_pid("FREE / PAUSED"), None);
        assert_eq!(legacy_pid("one-word"), None);
    }

    #[test]
    fn a_legacy_line_is_judged_by_the_owners_rule() {
        let h = here();
        let old = SystemTime::now() - Duration::from_secs(900);
        let fresh = SystemTime::now() - Duration::from_secs(60);
        let gone = dead_pid();
        let line = format!("session-a {gone} cargo build");
        assert_eq!(judge_legacy(&line, old, &h).liveness, Liveness::Dead);
        assert_eq!(
            judge_legacy(&line, fresh, &h).liveness,
            Liveness::Unverified,
            "a pid gone for less than ten minutes is kept"
        );
        assert_eq!(
            judge_legacy("FREE / PAUSED", old, &h).liveness,
            Liveness::Unverified
        );
        assert_eq!(judge_legacy("  ", old, &h).liveness, Liveness::Ownerless);
        let mut s = sleeper();
        let live = format!("session-b {} cargo build", s.id());
        // written after the process started, as a script writes its own line
        let written = SystemTime::now() + Duration::from_secs(1);
        assert_eq!(judge_legacy(&live, written, &h).liveness, Liveness::Alive);
        // written before the process started: the pid was reused
        let j = judge_legacy(&live, UNIX_EPOCH + Duration::from_secs(1), &h);
        assert_eq!(j.liveness, Liveness::Dead, "{}", j.reason);
        assert!(j.reason.contains("reused"));
        s.kill().unwrap();
        s.wait().unwrap();
    }

    #[test]
    fn times_and_text_read_back_as_written() {
        let t = UNIX_EPOCH + Duration::from_secs(1_795_000_000);
        assert_eq!(parse_rfc3339(&rfc3339(t)), Some(t));
        assert_eq!(
            parse_rfc3339("2026-11-25T06:51:16.250Z").map(|_| ()),
            Some(())
        );
        for bad in [
            "",
            "2026-11-25 06:51:16",
            "2026-13-01T00:00:00Z",
            "xT00:00:00Z",
        ] {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
        assert_eq!(text(&"a".repeat(400)).len(), MAX_TEXT);
        assert!(host_name().is_some());
        assert!(boot_id().is_some(), "macOS and Linux both say the boot");
        assert!(process_started_at(std::process::id()).is_some());
        assert_eq!(process_start(dead_pid()), None);
        assert!(modified(Path::new("/")).is_some());
        assert_eq!(modified(Path::new("/no/such/path")), None);
    }
}
