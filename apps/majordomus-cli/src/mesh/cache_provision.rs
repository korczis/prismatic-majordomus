//! A node provisioned as the mesh build cache's S3 provider (I2674, ADR 0157).
//!
//! The reviewed host layer of the build host — a disk guard, services that restart always,
//! a bounded journal and container log, a bounded MinIO bucket with expiry and a
//! least-privilege identity per node, and the rustc wrapper that makes a node's own builds
//! use the cache — as one declared policy
//! (`apps/majordomus-cli/assets/mesh-cache-provider/policy.json`) and the files it installs,
//! instead of a shell script an operator runs once. The files live inside the package
//! because they are compiled in, and the image's builder stage compiles the package alone.
//!
//! [`plan`] is a pure function of the policy and what was observed on the host: it names
//! every file, edit and command the host still owes and changes nothing. [`observe`] reads
//! the host (never a secret's content), and [`apply`] carries the plan out: files only under
//! a root that is not `/` (so a test or a staging directory needs no privilege), and files,
//! credentials and commands under `/`, as root, refusing without it. A second apply finds
//! every file current and changes nothing.
//!
//! No secret is declared here, printed, logged or returned: a node's credential is generated
//! on the host into a mode 0600 file outside the repository, and every report names its path
//! only.
//!
//! No secret travels on a command line either (I3996): an argument is readable by every user
//! of the host in `ps` and `/proc/<pid>/cmdline` for as long as the command runs. A node's
//! identity is made with `mc admin user add <alias> <access key>`, and its secret is the
//! command's standard input. That is mc's own documented form: in `cmd/admin-user-add.go`
//! (`fetchUserKeys`, minio/mc master at 77f82e18b54) a call with the alias and the access
//! key alone, on a standard input that is not a terminal, reads the secret as the first line
//! of that input, and the command's help shows it piped ("using piped keys"). Standard input
//! was chosen over `MC_HOST_<alias>`, which would carry the admin's credential in the
//! environment of the child, and over an alias file, which would put a secret on disk for the
//! length of the call.
//!
//! The build host is also the mesh's CI runner host (I4352). On 2026-10-28 `/` on lundra
//! filled with the runners' cargo build directories, under homes the disk guard did not
//! search, and the guard itself had never been installed. The runner units stayed active the
//! whole time: inside each one `runsvc.sh` relaunched a crashing listener every five seconds,
//! so systemd had nothing to restart while GitHub showed the runners offline. The policy
//! therefore declares the runners' homes, which the disk guard reads from a file the plan
//! renders, so that it reclaims their idle cargo output between jobs. It also declares the
//! runners' unit name patterns. Every observed unit that matches one and is not masked gets a
//! drop-in that restarts it always, without a start limit. That drop-in covers only
//! `runsvc.sh` itself exiting. It does not recover a listener that crash-loops inside an
//! active unit (I4345's watchdog does that), and it does not bound a build directory during a
//! job (I4344). [`doctor_check`] reports what the host still owes in `mesh doctor`, as a
//! warning. The check that fails while the guard is not observed live is I4343, and the rule
//! that keeps CI off such a host is I4359.
//!

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::doctor::DoctorCheck;

/// The declared policy, embedded from `assets/mesh-cache-provider/policy.json` in the package.
const POLICY: &str = include_str!("../../assets/mesh-cache-provider/policy.json");
const CRITICAL: &str = include_str!("../../assets/mesh-cache-provider/critical.conf");
const JOURNALD: &str = include_str!("../../assets/mesh-cache-provider/journald.conf");
const DAEMON: &str = include_str!("../../assets/mesh-cache-provider/daemon.json");
const GUARD: &str = include_str!("../../assets/mesh-cache-provider/disk-guard");
const GUARD_SERVICE: &str = include_str!("../../assets/mesh-cache-provider/disk-guard.service");
const GUARD_TIMER: &str = include_str!("../../assets/mesh-cache-provider/disk-guard.timer");
const OBSERVE_SERVICE: &str =
    include_str!("../../assets/mesh-cache-provider/build-host-observe.service");
const OBSERVE_TIMER: &str =
    include_str!("../../assets/mesh-cache-provider/build-host-observe.timer");
const RW_POLICY: &str = include_str!("../../assets/mesh-cache-provider/mesh-build-cache-rw.json");
const WRAPPER: &str = include_str!("../../assets/mesh-cache-provider/sccache-mesh");
const RUNNER: &str = include_str!("../../assets/mesh-cache-provider/runner.conf");

/// Where disk-guard.service tells the guard the liveness predicate's executable is (I4346):
/// the executable that applies the provisioning is installed there, and the guard removes no
/// build directory while nothing executable is.
pub(crate) const GUARD_LIVENESS: &str = "/usr/local/libexec/majordomus/majordomus";

/// The file the disk guard reads its homes from (`HOMES_FILE` in the script), rendered from
/// the policy.
const GUARD_HOMES: &str = "/etc/majordomus/disk-guard.homes";

/// Where the drop-in that keeps a CI runner serving goes, under `<unit>.d/`. It is not the
/// critical services' `50-build-host.conf`, whose `OOMScoreAdjust` a runner's jobs would
/// inherit. A unit that is both (gitlab-runner) keeps both; this one is read after it, so its
/// `RestartSec=10` overrides the critical `RestartSec=3` and the rest is the same.
const RUNNER_DROP_IN: &str = "majordomus-runner.conf";

/// Where systemd unit files are observed: the administrator's directory, then the packages'.
/// A drop-in always goes under the first.
const UNIT_DIRS: [&str; 3] = [
    "/etc/systemd/system",
    "/lib/systemd/system",
    "/usr/lib/systemd/system",
];

/// Where the per-node credentials and environments live on the provider, outside any
/// repository and readable by root alone.
const NODE_DIR: &str = "/etc/majordomus/mesh-build-cache";

/// What the provisioning declares: who runs the builds, which store, how bounded, which
/// nodes receive an identity.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// The user whose builds use the cache on this host.
    pub user: String,
    /// That user's home directory.
    pub home: String,
    /// The store this host serves and provisions, when it serves one. The mesh's store is the
    /// NAS-backed one homenet provisions (its ADR 0005), so the declared policy has none: a
    /// canonical file names no machine as the store (ADR 0157 decision 1, amended
    /// 2026-12-14). A host that serves a store of its own declares it here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<ProvisionedStore>,
    /// The node this host is: its builds use the loopback endpoint.
    pub local_node: String,
    /// The services that restart always and are the last the OOM killer takes.
    pub critical_services: Vec<String>,
    /// The homes of the CI runners' users: the disk guard reclaims the cargo build output
    /// anywhere under them, with the same safety as under `home`.
    pub runner_homes: Vec<String>,
    /// The CI runner services, as unit name patterns (`*` matches any run of characters):
    /// every observed unit that matches one restarts always, without a start limit.
    pub runner_units: Vec<String>,
    /// The build host's baseline tenants (I4343): a path and the size, in GiB, it must not
    /// outgrow. Observed, never reclaimed by this: which homes disk-guard itself sweeps is
    /// I4352's.
    #[serde(default)]
    pub build_host_tenants: Vec<Tenant>,
}

impl ProvisionedStore {
    fn endpoint(&self, node: &str, local_node: &str) -> String {
        if node == local_node {
            format!("http://127.0.0.1:{}", self.port)
        } else {
            format!("http://{}:{}", self.tailnet_address, self.port)
        }
    }

    fn node_env(&self, node: &str, local_node: &str) -> String {
        format!(
            "MESH_CACHE_ENDPOINT={}\nMESH_CACHE_BUCKET={}\nMESH_CACHE_REGION={}\nMESH_CACHE_ACCESS_KEY={}\n",
            self.endpoint(node, local_node),
            self.bucket,
            self.region,
            Policy::identity(node)
        )
    }
}

/// A store a build host serves itself: its bucket, bounds, and an identity per node.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProvisionedStore {
    /// The `mc` alias of the store.
    pub alias: String,
    /// The address other nodes reach the store at: the host's own fact, written by whoever
    /// declares a store here, never by this repository's canonical policy.
    pub tailnet_address: String,
    /// The store's port.
    pub port: u16,
    /// The cache bucket.
    pub bucket: String,
    /// The region sccache signs for.
    pub region: String,
    /// Days after which an entry expires.
    pub expire_days: u32,
    /// The cache bucket's hard quota, in GiB.
    pub bucket_quota_gib: u32,
    /// The CI cache bucket this host already serves, bounded the same way.
    pub gitlab_bucket: String,
    /// Its quota, in GiB.
    pub gitlab_quota_gib: u32,
    /// The name of the least-privilege policy every node identity carries.
    pub policy_name: String,
    /// Every node that receives an identity.
    pub nodes: Vec<String>,
}

/// One baseline tenant of the build host, observed against its bound (I4343).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tenant {
    /// A short name for what lives at `path`: `korczis home`, `docker`, `minio`, `swap`.
    pub name: String,
    /// The path observed, repository-unrelated: a host path such as `/home/korczis`.
    pub path: String,
    /// The size, in GiB, this tenant must not exceed.
    pub bound_gib: u64,
}

impl Policy {
    /// The policy this repository declares.
    pub fn declared() -> Policy {
        serde_json::from_str(POLICY).expect("assets/mesh-cache-provider/policy.json parses")
    }

    fn identity(node: &str) -> String {
        format!("mesh-cache-{node}")
    }

    fn cargo_config(&self) -> String {
        format!("{}/.cargo/config.toml", self.home)
    }

    fn old_wrapper(&self) -> String {
        format!("rustc-wrapper = \"{}/.cargo/bin/sccache\"", self.home)
    }

    fn new_wrapper(&self) -> String {
        format!("rustc-wrapper = \"{}/.local/bin/sccache-mesh\"", self.home)
    }

    /// The disk guard's homes as the script sources them: the build user's, and the runners'.
    fn guard_homes(&self) -> String {
        let words = |v: &[String]| {
            v.iter()
                .map(|h| shell_word(h))
                .collect::<Vec<_>>()
                .join(" ")
        };
        format!(
            "# The disk guard's homes, rendered from the declared policy by\n\
             # `majordomus mesh build-cache provision`; the next apply undoes an edit here.\n\
             HOMES=({})\nRUNNER_HOMES=({})\n",
            words(std::slice::from_ref(&self.home)),
            words(&self.runner_homes)
        )
    }

    /// A unit is a runner's when its name matches a declared pattern, whether or not it is
    /// also a critical service: the two drop-ins have their own names.
    fn is_runner_unit(&self, unit: &str) -> bool {
        self.runner_units.iter().any(|p| wildcard(p, unit))
    }
}

/// `s` single-quoted for a shell.
fn shell_word(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Whether `name` matches `pattern`, where `*` matches any run of characters and every other
/// character matches itself.
fn wildcard(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, rest) = parts.split_first().expect("split yields one part at least");
    let Some(mut tail) = name.strip_prefix(first) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return tail.is_empty();
    };
    for part in middle {
        match tail.find(part) {
            Some(i) => tail = &tail[i + part.len()..],
            None => return false,
        }
    }
    tail.len() >= last.len() && tail.ends_with(last)
}

/// The runner units among the observed unit files, by name, once each.
fn runner_units(policy: &Policy, observed: &BTreeMap<String, Observed>) -> Vec<String> {
    let mut units: Vec<String> = observed
        .iter()
        .filter(|(_, o)| o.exists)
        .filter_map(|(path, _)| {
            let (dir, name) = path.rsplit_once('/')?;
            (UNIT_DIRS.contains(&dir) && policy.is_runner_unit(name)).then(|| name.to_string())
        })
        .collect();
    crate::order::canonical(&mut units);
    units.dedup();
    units
}

/// What a file's content is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Content {
    /// Text the repository declares.
    Text(String),
    /// A secret generated on the host when the file is missing; never declared.
    Generated,
    /// A copy of another file of the host (the local node's credential into its home).
    CopyOf(String),
}

/// One file the provisioning owns.
struct Want {
    path: String,
    mode: u32,
    owner: Option<String>,
    content: Content,
    source: String,
}

/// What a file is on the host, as far as it was readable. A secret's content is never
/// carried: only whether it exists, its mode, and whether it equals its source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Observed {
    /// The path exists.
    pub exists: bool,
    /// Its mode bits, when it exists.
    pub mode: Option<u32>,
    /// Its text, for a declared (non-secret) file.
    pub text: Option<String>,
    /// For a copy: whether it equals its source; for a secret: nothing.
    pub same_as_source: Option<bool>,
    /// The host would not let this process look (a root-only directory).
    pub unreadable: bool,
}

/// Where a file stands against what the policy wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// Absent.
    Missing,
    /// Present with other content.
    Different,
    /// Right content, wrong mode.
    Mode,
    /// As wanted.
    Current,
    /// Could not be observed by this process; apply as root decides.
    Unobservable,
}

/// One file of the plan.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FileAction {
    /// The path on the host.
    pub path: String,
    /// The mode it must have, in octal.
    pub mode: String,
    /// The owner it must have, when not root.
    pub owner: Option<String>,
    /// Where its content comes from: `declared`, `generated` or `copy:<path>`. Never the content.
    pub source: String,
    /// Where it stands.
    pub state: FileState,
}

/// A line edit the plan owes: the cargo config of the build user.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EditAction {
    /// The file edited.
    pub path: String,
    /// The line replaced.
    pub from: String,
    /// The line it becomes.
    pub to: String,
    /// The edit is still owed.
    pub owed: bool,
}

/// A command the apply runs once the files are in place, as root.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Step {
    /// A stable name.
    pub id: String,
    /// The command as it is run. A node's secret is never on it: `<secret of NODE>` names
    /// what the command reads on its standard input.
    pub line: String,
    /// Run only when a file of the named group changed (`systemd`, `journald`, `docker`), or always.
    pub when: String,
}

/// The plan: every file, edit and command the host still owes.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Plan {
    /// Every file the policy owns.
    pub files: Vec<FileAction>,
    /// The line edits.
    pub edits: Vec<EditAction>,
    /// The commands, in the order they run.
    pub steps: Vec<Step>,
    /// The CI runner units observed on the host, each owed its drop-in and started.
    pub runners: Vec<String>,
    /// How many files are missing, different or of the wrong mode, plus edits owed.
    pub changes: usize,
    /// How many files this process could not observe.
    pub unobservable: usize,
}

fn wants(policy: &Policy, runners: &[String]) -> Vec<Want> {
    let declared = |path: String, mode: u32, text: &str, src: &str| Want {
        path,
        mode,
        owner: None,
        content: Content::Text(text.to_string()),
        source: format!("declared:{src}"),
    };
    let mut out = vec![
        declared(
            "/usr/local/libexec/majordomus/disk-guard".into(),
            0o755,
            GUARD,
            "disk-guard",
        ),
        declared(
            "/etc/systemd/system/disk-guard.service".into(),
            0o644,
            GUARD_SERVICE,
            "disk-guard.service",
        ),
        declared(
            "/etc/systemd/system/disk-guard.timer".into(),
            0o644,
            GUARD_TIMER,
            "disk-guard.timer",
        ),
        declared(
            "/etc/systemd/system/build-host-observe.service".into(),
            0o644,
            OBSERVE_SERVICE,
            "build-host-observe.service",
        ),
        declared(
            "/etc/systemd/system/build-host-observe.timer".into(),
            0o644,
            OBSERVE_TIMER,
            "build-host-observe.timer",
        ),
        declared(
            "/etc/systemd/journald.conf.d/50-build-host.conf".into(),
            0o644,
            JOURNALD,
            "journald.conf",
        ),
        declared(
            "/etc/docker/daemon.json".into(),
            0o644,
            DAEMON,
            "daemon.json",
        ),
        Want {
            path: GUARD_HOMES.into(),
            mode: 0o644,
            owner: None,
            content: Content::Text(policy.guard_homes()),
            source: "declared:policy".into(),
        },
    ];
    for unit in &policy.critical_services {
        out.push(declared(
            format!("/etc/systemd/system/{unit}.service.d/50-build-host.conf"),
            0o644,
            CRITICAL,
            "critical.conf",
        ));
    }
    for unit in runners {
        out.push(declared(
            format!("/etc/systemd/system/{unit}.d/{RUNNER_DROP_IN}"),
            0o644,
            RUNNER,
            "runner.conf",
        ));
    }
    let home = &policy.home;
    if let Some(store) = &policy.store {
        let local = &policy.local_node;
        out.push(declared(
            format!("{NODE_DIR}/{}.json", store.policy_name),
            0o644,
            RW_POLICY,
            "mesh-build-cache-rw.json",
        ));
        for node in &store.nodes {
            let env = store.node_env(node, local);
            out.push(Want {
                path: format!("{NODE_DIR}/{node}/credentials"),
                mode: 0o600,
                owner: None,
                content: Content::Generated,
                source: "generated".into(),
            });
            out.push(Want {
                path: format!("{NODE_DIR}/{node}/env"),
                mode: 0o600,
                owner: None,
                content: Content::Text(env),
                source: "declared:policy".into(),
            });
        }
        out.push(Want {
            path: format!("{home}/.config/mesh-build-cache/env"),
            mode: 0o644,
            owner: Some(policy.user.clone()),
            content: Content::Text(store.node_env(local, local)),
            source: "declared:policy".into(),
        });
        out.push(Want {
            path: format!("{home}/.config/mesh-build-cache/credentials"),
            mode: 0o600,
            owner: Some(policy.user.clone()),
            content: Content::CopyOf(format!("{NODE_DIR}/{local}/credentials")),
            source: format!("copy:{NODE_DIR}/{local}/credentials"),
        });
    }
    out.push(Want {
        path: format!("{home}/.local/bin/sccache-mesh"),
        mode: 0o755,
        owner: Some(policy.user.clone()),
        content: Content::Text(WRAPPER.to_string()),
        source: "declared:sccache-mesh".into(),
    });
    out
}

fn state_of(want: &Want, seen: Option<&Observed>) -> FileState {
    let Some(o) = seen else {
        return FileState::Missing;
    };
    if o.unreadable {
        return FileState::Unobservable;
    }
    if !o.exists {
        return FileState::Missing;
    }
    let same = match &want.content {
        Content::Text(t) => o.text.as_deref() == Some(t.as_str()),
        Content::Generated => true,
        Content::CopyOf(_) => o.same_as_source == Some(true),
    };
    if !same {
        return FileState::Different;
    }
    if o.mode.map(|m| m & 0o777) != Some(want.mode) {
        return FileState::Mode;
    }
    FileState::Current
}

/// The plan, a pure function of the policy and what was observed. An absent observation is
/// a missing file; a file the process could not look at is `unobservable`, counted apart and
/// never as a change.
pub fn plan(policy: &Policy, observed: &BTreeMap<String, Observed>) -> Plan {
    let runners = runner_units(policy, observed);
    let mut files = Vec::new();
    for w in wants(policy, &runners) {
        let state = state_of(&w, observed.get(&w.path));
        files.push(FileAction {
            path: w.path,
            mode: format!("{:04o}", w.mode),
            owner: w.owner,
            source: w.source,
            state,
        });
    }
    let cfg = policy.cargo_config();
    let owed = observed
        .get(&cfg)
        .and_then(|o| o.text.as_deref())
        .is_some_and(|t| t.lines().any(|l| l == policy.old_wrapper()));
    let edits = vec![EditAction {
        path: cfg,
        from: policy.old_wrapper(),
        to: policy.new_wrapper(),
        owed,
    }];
    let changes = files
        .iter()
        .filter(|f| {
            matches!(
                f.state,
                FileState::Missing | FileState::Different | FileState::Mode
            )
        })
        .count()
        + edits.iter().filter(|e| e.owed).count();
    let unobservable = files
        .iter()
        .filter(|f| f.state == FileState::Unobservable)
        .count();
    Plan {
        files,
        edits,
        steps: steps(policy, &runners),
        runners,
        changes,
        unobservable,
    }
}

/// This host's name up to its first dot, when the system tells it.
fn host_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for writes of its whole length, which is the length passed;
    // gethostname writes at most that many bytes and the result is read up to its first NUL.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    short_host_name((rc == 0).then_some(&buf[..]))
}

/// The name in `raw`, the buffer gethostname filled (`None` when it failed), read up to its
/// first NUL and then up to its first dot; `None` when nothing is left.
fn short_host_name(raw: Option<&[u8]>) -> Option<String> {
    let raw = raw?;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    let name = String::from_utf8_lossy(&raw[..end]);
    let short = name.split('.').next().unwrap_or("").trim().to_string();
    (!short.is_empty()).then_some(short)
}

/// The command that brings this host to the policy, as root: the executable by its own path
/// (the installer's launcher when this process was started through it), because `sudo`
/// does not search a user's PATH.
fn apply_command() -> String {
    apply_command_for(
        std::env::var("MAJORDOMUS_LAUNCHER").ok(),
        std::env::current_exe().ok(),
    )
}

/// [`apply_command`] for a given launcher variable and executable path: a non-empty launcher
/// first, then the executable, and the bare name only when neither is known.
fn apply_command_for(launcher: Option<String>, exe: Option<PathBuf>) -> String {
    let exe = launcher
        .filter(|l| !l.is_empty())
        .or_else(|| exe.map(|p| p.display().to_string()))
        .unwrap_or_else(|| "majordomus".into());
    format!(
        "sudo {} mesh build-cache provision --apply",
        shell_word(&exe)
    )
}

/// The `build_host` check of `mesh doctor` (I4352), asked only on the host the policy names
/// as its local node (`None` anywhere else): a plan that owes nothing passes, and one that
/// owes a change passes with a remediation, which the report shows as a warning, naming how
/// many changes, the first of them, and `command`, the one to run.
pub(crate) fn doctor_check(
    host: &str,
    policy: &Policy,
    plan: &Plan,
    command: &str,
) -> Option<DoctorCheck> {
    if host != policy.local_node {
        return None;
    }
    let runners = if plan.runners.is_empty() {
        "no CI runner unit observed".to_string()
    } else {
        format!("CI runner unit(s) {}", plan.runners.join(", "))
    };
    let unseen = if plan.unobservable == 0 {
        String::new()
    } else {
        format!(
            "; {} file(s) this process may not read, judged by an apply as root",
            plan.unobservable
        )
    };
    if plan.changes == 0 {
        return Some(DoctorCheck {
            check: "build_host".into(),
            ok: true,
            detail: format!("{host} holds the build host's provisioning; {runners}{unseen}"),
            impact: None,
            remediation: None,
        });
    }
    let owed: Vec<&str> = plan
        .files
        .iter()
        .filter(|f| {
            matches!(
                f.state,
                FileState::Missing | FileState::Different | FileState::Mode
            )
        })
        .map(|f| f.path.as_str())
        .chain(
            plan.edits
                .iter()
                .filter(|e| e.owed)
                .map(|e| e.path.as_str()),
        )
        .collect();
    let first: Vec<&str> = owed.iter().take(4).copied().collect();
    let more = owed.len().saturating_sub(first.len());
    Some(DoctorCheck {
        check: "build_host".into(),
        ok: true,
        detail: format!(
            "{host} owes {} provisioning change(s): {}{}; {runners}{unseen}",
            plan.changes,
            first.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ),
        impact: Some(
            "a build host without its provisioning has no disk guard over its CI runners' idle \
             build output: on 2026-10-28 / filled under the runners' homes and every lundra \
             runner's listener crash-looped offline"
                .into(),
        ),
        remediation: Some(format!(
            "run `{command}` in a checkout of this repository (without --apply it only plans)"
        )),
    })
}

/// [`doctor_check`] for this host, read under `/`.
pub(crate) fn this_host_check() -> Option<DoctorCheck> {
    host_check(host_name(), Path::new("/"))
}

/// [`doctor_check`] for the host named `host` (`None` when it could not be told), read under
/// `root`. A host other than the policy's local node is never observed.
fn host_check(host: Option<String>, root: &Path) -> Option<DoctorCheck> {
    let policy = Policy::declared();
    let host = host?;
    if host != policy.local_node {
        return None;
    }
    let planned = plan(&policy, &observe(&policy, root));
    doctor_check(&host, &policy, &planned, &apply_command())
}

fn mc(policy: &Policy, rest: &str) -> String {
    format!("runuser -u {} -- mc --quiet {rest}", policy.user)
}

fn steps(policy: &Policy, runners: &[String]) -> Vec<Step> {
    let s = |id: &str, line: String, when: &str| Step {
        id: id.into(),
        line,
        when: when.into(),
    };
    let mut v = vec![
        s(
            "systemd-reload",
            "systemctl daemon-reload".into(),
            "systemd",
        ),
        s(
            "journald-restart",
            "systemctl restart systemd-journald".into(),
            "journald",
        ),
        s(
            "docker-validate",
            "dockerd --validate --config-file /etc/docker/daemon.json".into(),
            "docker",
        ),
        s(
            "docker-restart",
            "systemctl restart docker (only when no container runs)".into(),
            "docker",
        ),
        s(
            "guard-timer",
            "systemctl enable --now disk-guard.timer".into(),
            "always",
        ),
    ];
    // a runner unit that has stopped stays stopped when only its restart policy changes, so
    // start it; on an active unit this does nothing
    if !runners.is_empty() {
        v.push(s(
            "runners-start",
            format!("systemctl start {}", runners.join(" ")),
            "always",
        ));
    }
    v.push(s(
        "observe-timer",
        "systemctl enable --now build-host-observe.timer".into(),
        "always",
    ));
    // the store's own steps, only on a host that serves one
    let Some(store) = &policy.store else {
        return finish(v, &s);
    };
    let a = &store.alias;
    let b = &store.bucket;
    v.extend([
        s(
            "ci-cache-quota",
            mc(
                policy,
                &format!(
                    "quota set {a}/{} --size {}GiB",
                    store.gitlab_bucket, store.gitlab_quota_gib
                ),
            ),
            "always",
        ),
        s(
            "bucket",
            mc(policy, &format!("mb --ignore-existing {a}/{b}")),
            "always",
        ),
        s(
            "expiry",
            mc(
                policy,
                &format!(
                    "ilm rule add --expire-days {} {a}/{b} (only when no such rule)",
                    store.expire_days
                ),
            ),
            "always",
        ),
        s(
            "quota",
            mc(
                policy,
                &format!("quota set {a}/{b} --size {}GiB", store.bucket_quota_gib),
            ),
            "always",
        ),
        s(
            "policy",
            mc(
                policy,
                &format!(
                    "admin policy create {a} {} {NODE_DIR}/{}.json",
                    store.policy_name, store.policy_name
                ),
            ),
            "always",
        ),
    ]);
    for node in &store.nodes {
        let id = Policy::identity(node);
        v.push(s(
            &format!("identity-{node}"),
            mc(
                policy,
                &format!("admin user add {a} {id} (standard input: <secret of {node}>)"),
            ),
            "always",
        ));
        v.push(s(
            &format!("attach-{node}"),
            mc(
                policy,
                &format!("admin policy attach {a} {} --user {id}", store.policy_name),
            ),
            "always",
        ));
    }
    finish(v, &s)
}

/// The last steps of every provisioning: the guard's liveness predicate, then its first run.
fn finish(mut v: Vec<Step>, s: &dyn Fn(&str, String, &str) -> Step) -> Vec<Step> {
    v.push(s(
        "guard-liveness",
        install_liveness_line(std::env::current_exe().ok()),
        "always",
    ));
    v.push(s(
        "guard-run",
        "systemctl start disk-guard.service".into(),
        "always",
    ));
    v
}

/// The step that puts the liveness predicate where disk-guard.service names it: the
/// executable applying the provisioning, or the one on the path when that is unknown.
fn install_liveness_line(exe: Option<PathBuf>) -> String {
    let exe = exe.map_or("majordomus".to_string(), |p| p.display().to_string());
    format!("install -D -m 0755 {exe} {GUARD_LIVENESS}")
}

fn physical(root: &Path, logical: &str) -> PathBuf {
    root.join(logical.trim_start_matches('/'))
}

fn mode_of(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .ok()
        .map(|m| m.permissions().mode() & 0o777)
}

/// The unit files under `root` whose names match a runner pattern, each as an observation
/// that exists. A directory the process cannot read holds none it can name. A unit masked
/// in any unit directory (a link to `/dev/null`) is left out under every directory, so the
/// apply never tries to start it and never reports a failure for it.
fn observe_units(policy: &Policy, root: &Path) -> BTreeMap<String, Observed> {
    let mut found = Vec::new();
    let mut masked = std::collections::BTreeSet::new();
    for dir in UNIT_DIRS {
        let Ok(entries) = std::fs::read_dir(physical(root, dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !policy.is_runner_unit(&name) {
                continue;
            }
            if std::fs::read_link(entry.path()).is_ok_and(|t| t == Path::new("/dev/null")) {
                masked.insert(name);
            } else if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                found.push((dir, name));
            }
        }
    }
    found
        .into_iter()
        .filter(|(_, name)| !masked.contains(name))
        .map(|(dir, name)| {
            let o = Observed {
                exists: true,
                ..Observed::default()
            };
            (format!("{dir}/{name}"), o)
        })
        .collect()
}

/// The host refused this process a look: a permission, not an absence.
fn denied(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied
}

/// Read the host under `root` for every path of the policy, and every runner unit it holds.
/// A secret file's content is never kept; a copy is compared in this process and only the
/// verdict is returned. A file whose directory may be entered but whose content may not be
/// read (root's 0600 file, or a copy of one) is as unobservable as one behind a closed
/// directory: it is judged by an apply as root, never counted as owed (I5016).
pub fn observe(policy: &Policy, root: &Path) -> BTreeMap<String, Observed> {
    let mut seen = observe_units(policy, root);
    let all = wants(policy, &runner_units(policy, &seen));
    for w in &all {
        let p = physical(root, &w.path);
        let mut o = Observed::default();
        match std::fs::symlink_metadata(&p) {
            Ok(_) => {
                o.exists = true;
                o.mode = mode_of(&p);
                match &w.content {
                    Content::Text(_) => match std::fs::read_to_string(&p) {
                        Ok(text) => o.text = Some(text),
                        Err(e) => o.unreadable = denied(&e),
                    },
                    Content::Generated => {}
                    Content::CopyOf(from) => {
                        match (std::fs::read(&p), std::fs::read(physical(root, from))) {
                            (Ok(a), Ok(b)) => o.same_as_source = Some(a == b),
                            (Err(e), _) | (_, Err(e)) => o.unreadable = denied(&e),
                        }
                    }
                }
            }
            Err(e) if denied(&e) => o.unreadable = true,
            Err(_) => {}
        }
        seen.insert(w.path.clone(), o);
    }
    let cfg = policy.cargo_config();
    let p = physical(root, &cfg);
    let o = Observed {
        exists: p.exists(),
        mode: mode_of(&p),
        text: std::fs::read_to_string(&p).ok(),
        ..Observed::default()
    };
    seen.insert(cfg, o);
    seen
}

/// How old a build host's own disk-guard.json may be before the observation calls it stale:
/// three times the timer's five-minute period, so one missed or slow run is not a false
/// alarm (I4343).
pub const BUILD_HOST_STATE_MAX_AGE: Duration = Duration::from_secs(15 * 60);

/// What a build host's own guard was observed to be, as far as this process could tell: the
/// timer's own activity, the ballast, the age of its last state, every declared drop-in, and
/// every declared tenant's size against its bound. Pure data:
/// [`build_host_check`](super::doctor::build_host_check) is what judges it.
///
/// ```
/// use std::time::Duration;
/// use majordomus_cli::mesh::BuildHostObserved;
///
/// let bound = Duration::from_secs(15 * 60); // BUILD_HOST_STATE_MAX_AGE
/// // nothing observed is nothing held: every item is named
/// let nothing = BuildHostObserved::default();
/// assert!(!nothing.ok(bound));
/// assert_eq!(nothing.failing(bound).len(), 4);
///
/// let held = BuildHostObserved {
///     guard_timer_active: true,
///     observe_timer_active: true,
///     ballast_present: true,
///     state_age: Some(Duration::from_secs(60)),
///     ..Default::default()
/// };
/// assert!(held.ok(bound));
/// assert!(held.failing(bound).is_empty());
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct BuildHostObserved {
    /// `disk-guard.timer` is active.
    pub guard_timer_active: bool,
    /// `build-host-observe.timer` is active (so this observation itself keeps running).
    pub observe_timer_active: bool,
    /// The ballast file (`/var/lib/majordomus/ballast`) exists.
    pub ballast_present: bool,
    /// How long ago disk-guard last wrote its state, when it ever has.
    pub state_age: Option<Duration>,
    /// Every declared critical-service drop-in the policy wants that is missing.
    pub missing_drop_ins: Vec<String>,
    /// Every declared tenant found over its bound, as `"<name> is <over>G over its <bound>G
    /// bound"`.
    pub tenants_over_bound: Vec<String>,
}

impl BuildHostObserved {
    /// Every item held: the guard observes nothing wrong (I4343's acceptance criteria 1-2).
    /// A state older than `max_state_age`, or one never written, is not held: a guard that
    /// stopped writing is a guard that stopped guarding.
    ///
    /// ```
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::BuildHostObserved;
    ///
    /// let mut o = BuildHostObserved {
    ///     guard_timer_active: true,
    ///     observe_timer_active: true,
    ///     ballast_present: true,
    ///     state_age: Some(Duration::from_secs(20 * 60)),
    ///     ..Default::default()
    /// };
    /// assert!(o.ok(Duration::from_secs(30 * 60)));
    /// assert!(!o.ok(Duration::from_secs(15 * 60)), "a stale state is not held");
    /// o.tenants_over_bound.push("ci is 3G over its 40G bound".into());
    /// assert!(!o.ok(Duration::from_secs(30 * 60)));
    /// ```
    pub fn ok(&self, max_state_age: Duration) -> bool {
        self.guard_timer_active
            && self.observe_timer_active
            && self.ballast_present
            && self.state_age.is_some_and(|a| a <= max_state_age)
            && self.missing_drop_ins.is_empty()
            && self.tenants_over_bound.is_empty()
    }

    /// Every item that fails, one line each, naming what is missing or over its bound; empty
    /// exactly when [`Self::ok`] holds. These lines are what the `build_host_observed` event
    /// carries and what `monitor` shows.
    ///
    /// ```
    /// use std::time::Duration;
    /// use majordomus_cli::mesh::BuildHostObserved;
    ///
    /// let o = BuildHostObserved {
    ///     guard_timer_active: true,
    ///     observe_timer_active: true,
    ///     ballast_present: false,
    ///     state_age: Some(Duration::from_secs(40 * 60)),
    ///     missing_drop_ins: vec!["sshd.service".into()],
    ///     ..Default::default()
    /// };
    /// assert_eq!(
    ///     o.failing(Duration::from_secs(15 * 60)),
    ///     vec![
    ///         "the ballast is missing".to_string(),
    ///         "disk-guard.json is 40m old, over the 15m bound".to_string(),
    ///         "the drop-in of sshd.service is missing".to_string(),
    ///     ]
    /// );
    /// ```
    pub fn failing(&self, max_state_age: Duration) -> Vec<String> {
        let mut out = Vec::new();
        if !self.guard_timer_active {
            out.push("disk-guard.timer is not active".into());
        }
        if !self.observe_timer_active {
            out.push("build-host-observe.timer is not active".into());
        }
        if !self.ballast_present {
            out.push("the ballast is missing".into());
        }
        match self.state_age {
            None => out.push("disk-guard.json has never been written".into()),
            Some(age) if age > max_state_age => out.push(format!(
                "disk-guard.json is {}m old, over the {}m bound",
                age.as_secs() / 60,
                max_state_age.as_secs() / 60
            )),
            Some(_) => {}
        }
        for unit in &self.missing_drop_ins {
            out.push(format!("the drop-in of {unit} is missing"));
        }
        out.extend(self.tenants_over_bound.iter().cloned());
        out
    }
}

/// Whether a systemd unit is active, shelled to `systemctl is-active --quiet`. The default
/// the live observation uses; a test injects a closure instead, so no fixture needs systemd.
pub fn systemctl_is_active(unit: &str) -> bool {
    is_active_by("systemctl", unit)
}

/// [`systemctl_is_active`] with the program named: one that cannot be started, or that
/// exits non-zero, says the unit is not active.
fn is_active_by(program: &str, unit: &str) -> bool {
    Command::new(program)
        .args(["is-active", "--quiet", unit])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// A path's size, in GiB, shelled to `du -sx`; `None` when the path does not exist or `du`
/// could not read it. The default the live observation uses; a test injects a closure.
pub fn du_gib(path: &Path) -> Option<u64> {
    du_gib_by("du", path)
}

/// [`du_gib`] with the program named: one that cannot be started, exits non-zero or prints
/// no size is no size.
fn du_gib_by(program: &str, path: &Path) -> Option<u64> {
    if !path.exists() {
        return None;
    }
    let out = Command::new(program)
        .args(["-sx", "-BG"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    gib_of_du(&String::from_utf8_lossy(&out.stdout))
}

/// The size `du -sx -BG` prints first, `<n>G<tab><path>`, as a number of GiB.
fn gib_of_du(text: &str) -> Option<u64> {
    text.split_whitespace()
        .next()?
        .trim_end_matches('G')
        .parse()
        .ok()
}

/// Observe a build host's own guard under `root` (the live host is `/`; a test gives a
/// fixture directory), reading `is_active` for each systemd unit and `size_gib` for each
/// declared tenant rather than shelling out itself, so a fixture needs no real systemd or
/// host filesystem to walk (I4343).
pub fn observe_build_host(
    policy: &Policy,
    root: &Path,
    is_active: &dyn Fn(&str) -> bool,
    size_gib: &dyn Fn(&Path) -> Option<u64>,
) -> BuildHostObserved {
    let state = physical(root, "/var/lib/majordomus/disk-guard.json");
    let state_age = std::fs::metadata(&state)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok());
    let ballast_present = physical(root, "/var/lib/majordomus/ballast").exists();
    let missing_drop_ins = policy
        .critical_services
        .iter()
        .filter(|unit| {
            !physical(
                root,
                &format!("/etc/systemd/system/{unit}.service.d/50-build-host.conf"),
            )
            .exists()
        })
        .cloned()
        .collect();
    let tenants_over_bound = policy
        .build_host_tenants
        .iter()
        .filter_map(|t| {
            let used = size_gib(&physical(root, &t.path))?;
            (used > t.bound_gib).then(|| {
                format!(
                    "{} is {}G over its {}G bound",
                    t.name,
                    used - t.bound_gib,
                    t.bound_gib
                )
            })
        })
        .collect();
    BuildHostObserved {
        guard_timer_active: is_active("disk-guard.timer"),
        observe_timer_active: is_active("build-host-observe.timer"),
        ballast_present,
        state_age,
        missing_drop_ins,
        tenants_over_bound,
    }
}

/// Write the build host's own verdict to `/var/lib/majordomus/build-host.json` under `root`
/// (the live host is `/`, as for [`observe_build_host`]): the time, whether the check held,
/// and what failed, each one line — mirroring disk-guard's own `$STATE` write so both files
/// share a reader (I4343). Never a secret; nothing it reads is one.
pub fn write_build_host_state(
    root: &Path,
    observed: &BuildHostObserved,
    ok: bool,
) -> std::io::Result<()> {
    let failing = observed.failing(BUILD_HOST_STATE_MAX_AGE);
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let body = serde_json::json!({ "at": at, "ok": ok, "failing": failing });
    write_file(
        &physical(root, "/var/lib/majordomus/build-host.json"),
        serde_json::to_string(&body).unwrap_or_default().as_bytes(),
        0o644,
    )
}

/// What an apply did.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApplyReport {
    /// Nothing failed and nothing was refused.
    pub ok: bool,
    /// Why nothing was done, when it was refused.
    pub refused: Option<String>,
    /// The root the files were written under.
    pub root: String,
    /// Paths written or corrected, never their content.
    pub written: Vec<String>,
    /// Paths of credentials this run generated.
    pub generated: Vec<String>,
    /// The command lines that ran, each with its outcome.
    pub ran: Vec<Ran>,
    /// Commands that did not run, and why.
    pub skipped: Vec<String>,
    /// The plan after the apply: `changes` is 0 when the host now holds the policy.
    pub after: Option<Plan>,
}

/// One command that ran.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Ran {
    /// The line, with a secret as a placeholder.
    pub line: String,
    /// It exited zero.
    pub ok: bool,
    /// Its output when it failed (a secret removed).
    pub output: String,
}

fn is_root() -> bool {
    // SAFETY: geteuid reads the effective user id and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

fn write_file(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    // a path without a parent (`/`, or an empty one) has nothing to make: "" is made already
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("")))?;
    let tmp = path.with_extension(format!("mj-tmp-{}", std::process::id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))
        .and_then(|()| std::fs::rename(&tmp, path))
}

fn secret_hex() -> Result<String, String> {
    secret_from(getrandom::getrandom)
}

/// 24 bytes from `fill` as 48 hex digits; a refusal to fill is "no entropy".
fn secret_from<E: std::fmt::Display>(
    fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
) -> Result<String, String> {
    let mut b = [0u8; 24];
    fill(&mut b).map_err(|e| format!("no entropy: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn secret_of(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("aws_secret_access_key = "))
        .map(str::to_string)
}

/// Carry the plan out. Under a root other than `/` it writes the files alone and needs no
/// privilege; under `/` it needs root, refuses without it (before touching anything), and
/// also installs ownership and runs the commands. Idempotent: a current file is not
/// rewritten, an existing credential is never regenerated, and the report's `after` plan is
/// the host re-observed.
pub fn apply(policy: &Policy, root: &Path) -> ApplyReport {
    apply_with(policy, root, is_root(), &run_command)
}

/// Runs one argv, with what its standard input carries (a secret travels there and never in
/// the argv), and answers whether it succeeded and what it said.
type Runner<'a> = &'a dyn Fn(&[String], Option<&str>) -> (bool, String);

fn run_command(argv: &[String], stdin: Option<&str>) -> (bool, String) {
    use std::process::Stdio;
    let Some((program, args)) = argv.split_first() else {
        return (false, "empty command".into());
    };
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = cmd.spawn().and_then(|mut child| {
        // the input is written and its pipe closed before the wait, so a child that reads to
        // the end sees the end; a child that exits without reading is not an error here
        if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let _ = pipe.write_all(input.as_bytes());
        }
        child.wait_with_output()
    });
    match output {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, e.to_string()),
    }
}

fn apply_with(policy: &Policy, root: &Path, root_user: bool, run: Runner<'_>) -> ApplyReport {
    let system = root == Path::new("/");
    if system && !root_user {
        return refused_without_root(root);
    }
    apply_in(policy, root, system, run, &secret_hex)
}

fn refused_without_root(root: &Path) -> ApplyReport {
    ApplyReport {
        ok: false,
        refused: Some(
            "provisioning this host needs root: run `sudo majordomus mesh build-cache provision --apply` (or give --root a staging directory)"
                .into(),
        ),
        root: root.display().to_string(),
        written: Vec::new(),
        generated: Vec::new(),
        ran: Vec::new(),
        skipped: Vec::new(),
        after: None,
    }
}

/// Carry the policy out under `root`; `system` says the files are the host's own, so
/// ownership is installed and the commands run, and `secret` makes a new credential's secret.
fn apply_in(
    policy: &Policy,
    root: &Path,
    system: bool,
    run: Runner<'_>,
    secret: &dyn Fn() -> Result<String, String>,
) -> ApplyReport {
    let mut report = ApplyReport {
        ok: true,
        refused: None,
        root: root.display().to_string(),
        written: Vec::new(),
        generated: Vec::new(),
        ran: Vec::new(),
        skipped: Vec::new(),
        after: None,
    };
    let before = observe(policy, root);
    let mut groups: Vec<&str> = Vec::new();
    for w in wants(policy, &runner_units(policy, &before)) {
        let state = state_of(&w, before.get(&w.path));
        if state == FileState::Current {
            continue;
        }
        let p = physical(root, &w.path);
        let result = match &w.content {
            Content::Text(t) => write_file(&p, t.as_bytes(), w.mode),
            Content::Generated => match (state, secret()) {
                (FileState::Mode, _) => set_mode(&p, w.mode),
                (_, Ok(secret)) => {
                    let body = format!(
                        "[mesh-build-cache]\naws_access_key_id = {}\naws_secret_access_key = {secret}\n",
                        Policy::identity(w.path.rsplit('/').nth(1).unwrap_or(""))
                    );
                    report.generated.push(w.path.clone());
                    write_file(&p, body.as_bytes(), w.mode)
                }
                (_, Err(e)) => Err(std::io::Error::other(e)),
            },
            Content::CopyOf(from) => match std::fs::read(physical(root, from)) {
                Ok(bytes) => write_file(&p, &bytes, w.mode),
                Err(e) => Err(e),
            },
        };
        match result {
            Ok(()) => {
                report.written.push(w.path.clone());
                for (needle, group) in [
                    ("/systemd/system/", "systemd"),
                    ("/journald.conf.d/", "journald"),
                    ("/docker/daemon.json", "docker"),
                ] {
                    if w.path.contains(needle) && !groups.contains(&group) {
                        groups.push(group);
                    }
                }
                if system {
                    if let Some(owner) = &w.owner {
                        let (ok, out) = run(
                            &["chown".into(), format!("{owner}:{owner}"), w.path.clone()],
                            None,
                        );
                        report.ran.push(Ran {
                            line: format!("chown {owner}:{owner} {}", w.path),
                            ok,
                            output: out,
                        });
                        report.ok &= ok;
                    }
                }
            }
            Err(e) => {
                report.ok = false;
                report.skipped.push(format!("{}: {e}", w.path));
            }
        }
    }
    edit_cargo(policy, root, &mut report);
    if system {
        run_steps(policy, root, &groups, run, &mut report);
    } else {
        report.skipped.push(format!(
            "commands: the root is {}, not /, so only files are written",
            report.root
        ));
    }
    report.after = Some(plan(policy, &observe(policy, root)));
    report.ok &= report.after.as_ref().is_some_and(|p| p.changes == 0);
    report
}

fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

fn edit_cargo(policy: &Policy, root: &Path, report: &mut ApplyReport) {
    let cfg = policy.cargo_config();
    let p = physical(root, &cfg);
    let Ok(text) = std::fs::read_to_string(&p) else {
        return;
    };
    if !text.lines().any(|l| l == policy.old_wrapper()) {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = PathBuf::from(format!("{}.bak.{stamp}", p.display()));
    let edited: Vec<String> = text
        .lines()
        .map(|l| {
            if l == policy.old_wrapper() {
                policy.new_wrapper()
            } else {
                l.to_string()
            }
        })
        .collect();
    let mode = mode_of(&p).unwrap_or(0o644);
    let done = std::fs::copy(&p, &backup)
        .and_then(|_| write_file(&p, format!("{}\n", edited.join("\n")).as_bytes(), mode));
    match done {
        Ok(()) => report.written.push(cfg),
        Err(e) => {
            report.ok = false;
            report.skipped.push(format!("{cfg}: {e}"));
        }
    }
}

fn run_steps(
    policy: &Policy,
    root: &Path,
    groups: &[&str],
    run: Runner<'_>,
    report: &mut ApplyReport,
) {
    // `secret`, when there is one, is the command's standard input and is redacted from what
    // it said; it is never an element of `argv`
    let push = |report: &mut ApplyReport, line: &str, argv: Vec<String>, secret: Option<&str>| {
        let stdin = secret.map(|s| format!("{s}\n"));
        let (ok, out) = run(&argv, stdin.as_deref());
        let out = match secret {
            Some(s) if !s.is_empty() => out.replace(s, "<redacted>"),
            _ => out,
        };
        report.ok &= ok;
        report.ran.push(Ran {
            line: line.to_string(),
            ok,
            output: if ok {
                String::new()
            } else {
                out.trim().to_string()
            },
        });
        (ok, out)
    };
    let sh = |s: &str| -> Vec<String> { s.split_whitespace().map(String::from).collect() };
    let mcv = |rest: &str| -> Vec<String> {
        let mut v = sh(&format!("runuser -u {} -- mc --quiet", policy.user));
        v.extend(sh(rest));
        v
    };
    let runners = runner_units(policy, &observe_units(policy, root));
    for step in steps(policy, &runners) {
        let due = step.when == "always" || groups.contains(&step.when.as_str());
        if !due {
            report
                .skipped
                .push(format!("{}: no file of its group changed", step.id));
            continue;
        }
        // a store's steps are planned only when the policy declares one
        let store = policy.store.as_ref();
        let a = store.map_or("", |s| s.alias.as_str());
        let b = store.map_or("", |s| s.bucket.as_str());
        let expire_days = store.map_or(0, |s| s.expire_days);
        match step.id.as_str() {
            "docker-restart" => {
                let (ok, out) = run(&sh("docker ps -q"), None);
                if ok && out.trim().is_empty() {
                    push(
                        report,
                        "systemctl restart docker",
                        sh("systemctl restart docker"),
                        None,
                    );
                } else {
                    report.skipped.push(
                        "docker-restart: a job is running; daemon.json applies on its next restart"
                            .into(),
                    );
                }
            }
            "expiry" => {
                let (_, out) = run(&mcv(&format!("ilm rule ls {a}/{b}")), None);
                if out.contains(&format!("{expire_days} ")) {
                    report
                        .skipped
                        .push("expiry: the rule is already there".into());
                } else {
                    push(
                        report,
                        &step.line,
                        mcv(&format!("ilm rule add --expire-days {expire_days} {a}/{b}")),
                        None,
                    );
                }
            }
            id if id.starts_with("identity-") => {
                let node = &id["identity-".len()..];
                let cred = physical(root, &format!("{NODE_DIR}/{node}/credentials"));
                let Some(secret) = secret_of(&cred) else {
                    report.ok = false;
                    report
                        .skipped
                        .push(format!("{id}: the credential file has no secret"));
                    continue;
                };
                // the alias and the access key alone: mc reads the secret from its standard
                // input (cmd/admin-user-add.go, fetchUserKeys), so it is in no process's argv
                let argv = mcv(&format!("admin user add {a} {}", Policy::identity(node)));
                push(report, &step.line, argv, Some(&secret));
            }
            _ => {
                let argv = if step.line.starts_with("runuser") {
                    let rest = step.line.split("mc --quiet").nth(1).unwrap_or("");
                    // the lines that carry a note in parentheses are handled above
                    mcv(rest.split(" (").next().unwrap_or(rest))
                } else {
                    sh(step.line.split(" (").next().unwrap_or(&step.line))
                };
                push(report, &step.line, argv, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;

    fn scratch(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("mj-cache-provision-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The declared policy with a store of its own, as a host that serves one would declare
    /// it: the provisioning of a store is proved against this. Its address is a documentation
    /// address (RFC 5737); the declared policy itself names no store (ADR 0157, amended
    /// 2026-12-14).
    fn with_store() -> Policy {
        let mut p = Policy::declared();
        p.store = Some(ProvisionedStore {
            alias: "vtminio".into(),
            tailnet_address: "192.0.2.10".into(),
            port: 9000,
            bucket: "mesh-build-cache".into(),
            region: "us-east-1".into(),
            expire_days: 30,
            bucket_quota_gib: 120,
            gitlab_bucket: "prismatic-gitlab-cache".into(),
            gitlab_quota_gib: 80,
            policy_name: "mesh-build-cache-rw".into(),
            nodes: ["lundra", "mbp", "mb2", "imac", "jetson"]
                .map(String::from)
                .to_vec(),
        });
        p
    }

    /// Rule 1 of ADR 0157, enforced on the canonical policy: the store is a capability a node
    /// offers or is provisioned for, never a machine this repository names. The declared
    /// provisioning serves no store, carries no address, and plans no store identity, bucket
    /// or client env; the mesh's store is the NAS-backed one homenet provisions (ADR 0005).
    #[test]
    fn the_declared_policy_names_no_machine_as_the_store() {
        let p = Policy::declared();
        assert!(
            p.store.is_none(),
            "the canonical policy declares a store: {:?}",
            p.store
        );
        let text = POLICY.to_ascii_lowercase();
        for forbidden in [
            "tailnet_address",
            "endpoint",
            "\"alias\"",
            "\"bucket\"",
            ":9000",
            "100.",
        ] {
            assert!(!text.contains(forbidden), "policy.json carries {forbidden}");
        }
        let planned = plan(&p, &BTreeMap::new());
        assert!(
            !planned.files.iter().any(|f| f.path.starts_with(NODE_DIR)
                || f.path.ends_with("/.config/mesh-build-cache/env")
                || f.path.ends_with("/.config/mesh-build-cache/credentials")),
            "a plan without a store writes no store identity and no client env"
        );
        assert!(!planned.steps.iter().any(|s| s.line.contains(" mc ")));
        // the build host's own guard is still planned
        assert!(planned.files.iter().any(|f| f.path == GUARD_HOMES));
    }

    #[test]
    fn a_policy_with_a_store_names_every_node_with_its_own_identity() {
        let p = with_store();
        let planned = plan(&p, &BTreeMap::new());
        for node in &p.store.as_ref().unwrap().nodes {
            assert!(planned
                .files
                .iter()
                .any(|f| f.path == format!("{NODE_DIR}/{node}/credentials")));
            assert!(planned
                .steps
                .iter()
                .any(|s| s.id == format!("identity-{node}")));
        }
        assert_eq!(planned.unobservable, 0);
    }

    #[test]
    fn a_plan_never_carries_a_secret_or_a_credential_content() {
        let p = with_store();
        let json = serde_json::to_string(&plan(&p, &BTreeMap::new())).unwrap();
        assert!(!json.contains("aws_secret_access_key"));
        assert!(json.contains("<secret of jetson>"));
        // credentials are generated, not declared
        assert!(
            plan(&p, &BTreeMap::new())
                .files
                .iter()
                .filter(|f| f.path.ends_with("/credentials") && f.source == "generated")
                .count()
                == p.store.as_ref().unwrap().nodes.len()
        );
    }

    #[test]
    fn an_unreadable_file_is_not_a_change() {
        let p = with_store();
        let mut seen = BTreeMap::new();
        let path = format!("{NODE_DIR}/lundra/credentials");
        seen.insert(
            path.clone(),
            Observed {
                unreadable: true,
                ..Observed::default()
            },
        );
        let planned = plan(&p, &seen);
        assert_eq!(planned.unobservable, 1);
        assert_eq!(
            planned.files.iter().find(|f| f.path == path).unwrap().state,
            FileState::Unobservable
        );
    }

    #[test]
    fn a_wrong_mode_on_a_credential_is_a_change() {
        let p = with_store();
        let w = wants(&p, &[])
            .into_iter()
            .find(|w| w.content == Content::Generated)
            .unwrap();
        let o = Observed {
            exists: true,
            mode: Some(0o644),
            ..Observed::default()
        };
        assert_eq!(state_of(&w, Some(&o)), FileState::Mode);
        let ok = Observed {
            exists: true,
            mode: Some(0o600),
            ..Observed::default()
        };
        assert_eq!(state_of(&w, Some(&ok)), FileState::Current);
    }

    #[test]
    fn apply_into_a_staging_root_is_idempotent_and_keeps_credentials() {
        let root = scratch("idem");
        let p = with_store();
        let first = apply(&p, &root);
        assert!(first.ok, "{first:?}");
        assert_eq!(first.generated.len(), p.store.as_ref().unwrap().nodes.len());
        let cred = physical(&root, &format!("{NODE_DIR}/mbp/credentials"));
        assert_eq!(
            std::fs::metadata(&cred).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let secret = std::fs::read_to_string(&cred).unwrap();
        let second = apply(&p, &root);
        assert!(
            second.ok && second.written.is_empty() && second.generated.is_empty(),
            "{second:?}"
        );
        assert_eq!(second.after.as_ref().unwrap().changes, 0);
        assert_eq!(std::fs::read_to_string(&cred).unwrap(), secret);
        // the local node's home copy equals its provider copy
        let home_cred = physical(
            &root,
            &format!("{}/.config/mesh-build-cache/credentials", p.home),
        );
        let local = physical(&root, &format!("{NODE_DIR}/{}/credentials", p.local_node));
        assert_eq!(
            std::fs::read(home_cred).unwrap(),
            std::fs::read(local).unwrap()
        );
        let json = serde_json::to_string(&first).unwrap();
        assert!(
            !json.contains("aws_secret_access_key")
                && !json.contains(secret.lines().nth(2).unwrap())
        );
    }

    #[test]
    fn apply_repairs_drift_and_edits_the_cargo_wrapper_once() {
        let root = scratch("drift");
        let p = with_store();
        apply(&p, &root);
        let daemon = physical(&root, "/etc/docker/daemon.json");
        std::fs::write(&daemon, "{}").unwrap();
        let cfg = physical(&root, &p.cargo_config());
        std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        std::fs::write(&cfg, format!("[build]\n{}\n", p.old_wrapper())).unwrap();
        let planned = plan(&p, &observe(&p, &root));
        assert_eq!(planned.changes, 2);
        let r = apply(&p, &root);
        assert!(r.ok, "{r:?}");
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert!(text.contains(&p.new_wrapper()) && !text.contains(&p.old_wrapper()));
        assert_eq!(std::fs::read_to_string(&daemon).unwrap(), DAEMON);
        assert!(apply(&p, &root).written.is_empty());
    }

    #[test]
    fn the_system_root_is_refused_without_root_before_anything_is_touched() {
        let called = RefCell::new(0);
        let run = |_: &[String], _: Option<&str>| {
            *called.borrow_mut() += 1;
            (true, String::new())
        };
        let r = apply_with(&with_store(), Path::new("/"), false, &run);
        assert!(!r.ok && r.refused.is_some() && r.written.is_empty());
        assert_eq!(*called.borrow(), 0);
    }

    #[test]
    fn steps_run_in_order_with_the_secret_redacted_from_every_record() {
        let root = scratch("steps");
        let p = with_store();
        // files first, so the credentials exist; then only the steps run through a recorder
        apply(&p, &root);
        let lines = RefCell::new(Vec::<String>::new());
        let secret = secret_of(&physical(&root, &format!("{NODE_DIR}/imac/credentials"))).unwrap();
        let run = |argv: &[String], _: Option<&str>| {
            lines.borrow_mut().push(argv.join(" "));
            (true, format!("echo {secret}"))
        };
        let mut report = apply_with(&p, &root, true, &run);
        run_steps(&p, &root, &["systemd", "docker"], &run, &mut report);
        let recorded = serde_json::to_string(&report).unwrap();
        assert!(!recorded.contains(&secret));
        let all = lines.borrow().join("\n");
        assert!(all.contains("systemctl daemon-reload"));
        assert!(all.contains("admin user add vtminio mesh-cache-imac"));
        let reload = all.find("daemon-reload").unwrap();
        let attach = all.find("admin policy attach").unwrap();
        assert!(reload < attach);
    }

    /// I3996: every node's secret is the standard input of its own `admin user add`, and no
    /// argv of any command the apply runs carries any node's secret.
    #[test]
    fn a_node_secret_is_the_standard_input_of_its_identity_step_and_in_no_argv() {
        let (root, p) = staged("stdin");
        let secrets: Vec<(String, String)> = p
            .store
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .map(|n| {
                let cred = physical(&root, &format!("{NODE_DIR}/{n}/credentials"));
                (n.clone(), secret_of(&cred).unwrap())
            })
            .collect();
        let calls = RefCell::new(Vec::<(Vec<String>, Option<String>)>::new());
        let run = |argv: &[String], stdin: Option<&str>| {
            calls
                .borrow_mut()
                .push((argv.to_vec(), stdin.map(str::to_string)));
            (true, String::new())
        };
        let mut report = apply_with(&p, &root, true, &run);
        run_steps(&p, &root, &[], &run, &mut report);
        let calls = calls.into_inner();
        for (_, secret) in &secrets {
            assert!(
                calls
                    .iter()
                    .all(|(argv, _)| argv.iter().all(|a| !a.contains(secret.as_str()))),
                "a secret is in an argv"
            );
        }
        for (node, secret) in &secrets {
            let id = Policy::identity(node);
            let tail = [
                "add".to_string(),
                p.store.as_ref().unwrap().alias.clone(),
                id.clone(),
            ];
            let add: Vec<_> = calls
                .iter()
                .filter(|(argv, _)| argv.ends_with(&tail))
                .collect();
            // a staging root runs no command of its own: the steps run once, from run_steps
            assert_eq!(add.len(), 1, "{node}: its identity step runs once");
            for (argv, stdin) in add {
                // mc's form with the secret read from standard input: alias and access key only
                assert_eq!(
                    &argv[argv.len() - 5..argv.len() - 2],
                    ["admin", "user", "add"]
                );
                assert_eq!(stdin.as_deref(), Some(format!("{secret}\n").as_str()));
            }
        }
        // every other command reads nothing
        assert!(calls
            .iter()
            .filter(|(argv, _)| !argv.iter().any(|a| a == "add"))
            .all(|(_, stdin)| stdin.is_none()));
        // and the plan says where the secret goes, by name only
        let step = steps(&p, &[])
            .into_iter()
            .find(|s| s.id == "identity-mbp")
            .unwrap();
        assert!(step.line.ends_with("(standard input: <secret of mbp>)"));
    }

    /// The real runner hands the input to a stand-in `mc` on its standard input and nothing
    /// else on its command line; a command given no input reads an empty, closed stdin.
    #[test]
    fn the_runner_gives_the_secret_to_the_childs_stdin_and_never_to_its_argv() {
        let dir = scratch("standin");
        let mc = dir.join("mc");
        let argv_log = dir.join("argv");
        let stdin_log = dir.join("stdin");
        std::fs::write(
            &mc,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat > '{}'\necho done\n",
                argv_log.display(),
                stdin_log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&mc, std::fs::Permissions::from_mode(0o755)).unwrap();
        let secret = secret_from(|b| {
            b.fill(0x5a);
            Ok::<(), String>(())
        })
        .unwrap();
        let mut argv = vec![mc.display().to_string()];
        argv.extend(
            ["admin", "user", "add", "vtminio", "mesh-cache-mbp"]
                .iter()
                .map(|s| s.to_string()),
        );
        let (ok, out) = run_command(&argv, Some(&format!("{secret}\n")));
        assert!(ok, "{out}");
        assert_eq!(out.trim(), "done");
        let seen_argv = std::fs::read_to_string(&argv_log).unwrap();
        assert_eq!(seen_argv, "admin\nuser\nadd\nvtminio\nmesh-cache-mbp\n");
        assert!(!seen_argv.contains(&secret));
        assert_eq!(
            std::fs::read_to_string(&stdin_log).unwrap(),
            format!("{secret}\n")
        );
        // no input: the child's stdin is empty, never the parent's
        let (ok, _) = run_command(&argv, None);
        assert!(ok);
        assert_eq!(std::fs::read_to_string(&stdin_log).unwrap(), "");
        // a child that exits without reading its input is not an error of the runner
        let (ok, _) = run_command(&["true".into()], Some("unread\n"));
        assert!(ok);
    }

    fn staged(name: &str) -> (PathBuf, Policy) {
        let root = scratch(name);
        let p = with_store();
        apply(&p, &root);
        (root, p)
    }

    fn run_all(
        root: &Path,
        p: &Policy,
        groups: &[&str],
        answer: impl Fn(&str, Option<&str>) -> (bool, String),
    ) -> (ApplyReport, Vec<String>) {
        let lines = RefCell::new(Vec::<String>::new());
        let run = |argv: &[String], stdin: Option<&str>| {
            let line = argv.join(" ");
            let out = answer(&line, stdin);
            lines.borrow_mut().push(line);
            out
        };
        let mut report = apply_with(p, root, true, &run);
        report.skipped.clear();
        report.ran.clear();
        report.ok = true;
        run_steps(p, root, groups, &run, &mut report);
        (report, lines.into_inner())
    }

    #[test]
    fn docker_restarts_only_when_no_container_runs() {
        let (root, p) = staged("docker");
        let (idle, lines) = run_all(&root, &p, &["docker"], |_, _| (true, String::new()));
        assert!(lines.iter().any(|l| l == "systemctl restart docker"));
        assert!(idle
            .ran
            .iter()
            .any(|r| r.line == "systemctl restart docker"));
        let (busy, lines) = run_all(&root, &p, &["docker"], |l, _| {
            if l == "docker ps -q" {
                (true, "abc123\n".into())
            } else {
                (true, String::new())
            }
        });
        assert!(!lines.iter().any(|l| l == "systemctl restart docker"));
        assert!(busy.skipped.iter().any(|s| s.starts_with("docker-restart")));
    }

    #[test]
    fn the_expiry_rule_is_added_once() {
        let (root, p) = staged("expiry");
        let has = format!("{} ", p.store.as_ref().unwrap().expire_days);
        let (present, lines) = run_all(&root, &p, &[], |l, _| {
            if l.contains("ilm rule ls") {
                (true, format!("rule {has}days"))
            } else {
                (true, String::new())
            }
        });
        assert!(!lines.iter().any(|l| l.contains("ilm rule add")));
        assert!(present.skipped.iter().any(|s| s.starts_with("expiry")));
        let (_, lines) = run_all(&root, &p, &[], |_, _| (true, String::new()));
        assert!(lines
            .iter()
            .any(|l| l.contains("ilm rule add --expire-days")));
    }

    #[test]
    fn a_failing_command_is_reported_without_the_secret_and_fails_the_report() {
        let (root, p) = staged("fail");
        let secret = secret_of(&physical(&root, &format!("{NODE_DIR}/mbp/credentials"))).unwrap();
        // a failing mc that repeats what it read: the secret reaches the output and must not
        // reach the report
        let (report, _) = run_all(&root, &p, &[], |l, stdin| {
            if l.contains("admin user add") {
                (false, format!("denied for {}", stdin.unwrap_or("").trim()))
            } else {
                (true, String::new())
            }
        });
        assert!(!report.ok);
        let bad: Vec<_> = report.ran.iter().filter(|r| !r.ok).collect();
        assert!(!bad.is_empty() && bad.iter().all(|r| r.output.contains("<redacted>")));
        assert!(!serde_json::to_string(&report).unwrap().contains(&secret));
    }

    #[test]
    fn a_credential_without_a_secret_stops_its_identity_step() {
        let (root, p) = staged("nosecret");
        let cred = physical(&root, &format!("{NODE_DIR}/mbp/credentials"));
        std::fs::write(&cred, "[mesh-build-cache]\n").unwrap();
        let (report, lines) = run_all(&root, &p, &[], |_, _| (true, String::new()));
        assert!(!report.ok);
        assert!(report.skipped.iter().any(|s| s.starts_with("identity-mbp")));
        assert!(!lines.iter().any(|l| l.contains("mesh-cache-mbp ")));
    }

    #[test]
    fn a_credential_with_the_wrong_mode_is_repaired_not_regenerated() {
        let (root, p) = staged("mode");
        let cred = physical(&root, &format!("{NODE_DIR}/mbp/credentials"));
        let before = std::fs::read_to_string(&cred).unwrap();
        std::fs::set_permissions(&cred, std::fs::Permissions::from_mode(0o644)).unwrap();
        let r = apply(&p, &root);
        assert!(r.ok && r.generated.is_empty(), "{r:?}");
        assert_eq!(std::fs::read_to_string(&cred).unwrap(), before);
        assert_eq!(mode_of(&cred), Some(0o600));
    }

    #[test]
    fn a_home_copy_that_differs_is_put_back_from_the_provider_copy() {
        let (root, p) = staged("copy");
        let home = physical(
            &root,
            &format!("{}/.config/mesh-build-cache/credentials", p.home),
        );
        std::fs::write(&home, "stale").unwrap();
        let seen = observe(&p, &root);
        let key = format!("{}/.config/mesh-build-cache/credentials", p.home);
        assert_eq!(seen[&key].same_as_source, Some(false));
        let r = apply(&p, &root);
        assert!(r.ok && r.written == vec![key], "{r:?}");
    }

    #[test]
    fn a_directory_the_process_cannot_enter_is_unobservable_not_missing() {
        let root = scratch("denied");
        let p = with_store();
        let etc = root.join("etc");
        std::fs::create_dir_all(&etc).unwrap();
        std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o000)).unwrap();
        let seen = observe(&p, &root);
        std::fs::set_permissions(&etc, std::fs::Permissions::from_mode(0o755)).unwrap();
        if is_root() {
            return;
        }
        let planned = plan(&p, &seen);
        assert!(planned.unobservable > 0);
        assert!(planned
            .files
            .iter()
            .any(|f| f.path == "/etc/docker/daemon.json" && f.state == FileState::Unobservable));
    }

    #[test]
    fn a_file_the_process_may_see_but_not_read_is_unobservable_not_owed() {
        let (root, p) = staged("seen-not-read");
        let local = &p.local_node;
        let mut closed: Vec<PathBuf> = p
            .store
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .map(|n| physical(&root, &format!("{NODE_DIR}/{n}/env")))
            .collect();
        closed.push(physical(&root, &format!("{NODE_DIR}/{local}/credentials")));
        for f in &closed {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        let mut seen = observe(&p, &root);
        for f in &closed {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        if is_root() {
            return;
        }
        // On the host the credentials are root's 0600 file. This process can only make its
        // own file unreadable by clearing the mode bits, which root's file keeps, so its
        // generated (never read) credentials are observed with the mode the host shows.
        let cred = format!("{NODE_DIR}/{local}/credentials");
        seen.get_mut(&cred).unwrap().mode = Some(0o600);
        let planned = plan(&p, &seen);
        assert_eq!(planned.changes, 0, "nothing unread is owed: {planned:?}");
        let state = |path: &str| {
            planned
                .files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.state)
        };
        for n in &p.store.as_ref().unwrap().nodes {
            assert_eq!(
                state(&format!("{NODE_DIR}/{n}/env")),
                Some(FileState::Unobservable)
            );
        }
        assert_eq!(
            state(&format!("{}/.config/mesh-build-cache/credentials", p.home)),
            Some(FileState::Unobservable)
        );
        let check = doctor_check(local, &p, &planned, "sudo majordomus").unwrap();
        assert!(check.ok && check.remediation.is_none(), "{check:?}");
        assert!(!check.detail.contains("owes"), "{}", check.detail);
        assert!(
            check.detail.contains("file(s) this process may not read"),
            "{}",
            check.detail
        );
    }

    #[test]
    fn a_copy_the_process_may_not_read_is_unobservable_though_its_source_is_readable() {
        let (root, p) = staged("copy-not-read");
        let key = format!("{}/.config/mesh-build-cache/credentials", p.home);
        let copy = physical(&root, &key);
        std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o000)).unwrap();
        let seen = observe(&p, &root);
        std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o600)).unwrap();
        if is_root() {
            return;
        }
        assert!(seen[&key].unreadable, "{:?}", seen[&key]);
        assert_eq!(seen[&key].same_as_source, None);
        let planned = plan(&p, &seen);
        assert!(planned
            .files
            .iter()
            .any(|f| f.path == key && f.state == FileState::Unobservable));
    }

    #[test]
    fn a_cargo_config_without_the_old_wrapper_is_left_alone() {
        let (root, p) = staged("cargo");
        let cfg = physical(&root, &p.cargo_config());
        std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        std::fs::write(&cfg, "[build]\njobs = 3\n").unwrap();
        let planned = plan(&p, &observe(&p, &root));
        assert!(planned.edits.iter().all(|e| !e.owed));
        assert!(apply(&p, &root).written.is_empty());
        assert_eq!(
            std::fs::read_to_string(&cfg).unwrap(),
            "[build]\njobs = 3\n"
        );
    }

    #[test]
    fn write_file_and_secret_helpers_hold_their_contracts() {
        let root = scratch("helpers");
        let f = root.join("a/b/c.txt");
        write_file(&f, b"x", 0o600).unwrap();
        assert_eq!(mode_of(&f), Some(0o600));
        assert!(!f
            .with_extension(format!("mj-tmp-{}", std::process::id()))
            .exists());
        let a = secret_hex().unwrap();
        assert_eq!(a.len(), 48);
        assert_ne!(a, secret_hex().unwrap());
        assert_eq!(secret_of(&root.join("missing")), None);
        assert!(!run_command(&[], None).0);
        assert!(!run_command(&["/no/such/program".into()], None).0);
        assert!(run_command(&["true".into()], None).0);
    }

    #[test]
    fn a_secret_is_hex_of_what_the_source_gave_or_no_entropy() {
        assert_eq!(
            secret_from(|b| {
                b.fill(0xab);
                Ok::<(), String>(())
            })
            .unwrap(),
            "ab".repeat(24)
        );
        assert_eq!(
            secret_from(|_| Err("device gone")),
            Err("no entropy: device gone".into())
        );
    }

    #[test]
    fn a_home_copy_whose_provider_copy_cannot_be_read_is_unknown_and_not_written() {
        let (root, p) = staged("nosource");
        let key = format!("{}/.config/mesh-build-cache/credentials", p.home);
        let provider = physical(&root, &format!("{NODE_DIR}/{}/credentials", p.local_node));
        std::fs::remove_file(&provider).unwrap();
        std::fs::create_dir(&provider).unwrap();
        let seen = observe(&p, &root);
        assert_eq!(
            seen[&key].same_as_source, None,
            "unreadable source: no verdict"
        );
        let r = apply(&p, &root);
        assert!(!r.ok, "{r:?}");
        assert!(
            r.skipped.iter().any(|s| s.starts_with(&format!("{key}: "))),
            "the copy that could not be made is named: {r:?}"
        );
        assert!(!r.written.contains(&key));
    }

    #[test]
    fn write_file_reports_a_parent_that_is_a_file_and_a_temp_name_that_is_taken() {
        let root = scratch("writefail");
        let file = root.join("plain");
        std::fs::write(&file, "x").unwrap();
        assert!(
            write_file(&file.join("child"), b"x", 0o600).is_err(),
            "a file cannot be a parent directory"
        );
        let target = root.join("target.txt");
        let tmp = target.with_extension(format!("mj-tmp-{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        assert!(
            write_file(&target, b"x", 0o600).is_err(),
            "a directory sits where the temporary file goes"
        );
        assert!(
            !target.exists(),
            "nothing is renamed into place after a failure"
        );
    }

    #[test]
    fn a_file_that_cannot_be_written_fails_the_report_and_is_named() {
        let root = scratch("applyfail");
        let p = with_store();
        // /etc is a file, so nothing under it can be created
        std::fs::write(root.join("etc"), "x").unwrap();
        let r = apply(&p, &root);
        assert!(!r.ok, "{r:?}");
        assert!(r
            .skipped
            .iter()
            .any(|s| s.starts_with("/etc/docker/daemon.json: ")));
        assert!(!r.written.contains(&"/etc/docker/daemon.json".to_string()));
    }

    #[test]
    fn no_entropy_for_a_new_credential_skips_it_and_fails_the_report() {
        let root = scratch("noentropy");
        let p = with_store();
        let run = |_: &[String], _: Option<&str>| (true, String::new());
        let r = apply_in(&p, &root, false, &run, &|| Err("no entropy: test".into()));
        assert!(!r.ok, "{r:?}");
        assert!(r.generated.is_empty());
        assert!(r
            .skipped
            .iter()
            .any(|s| s.contains("/credentials: no entropy: test")));
    }

    #[test]
    fn the_host_itself_gets_ownership_and_commands_and_a_staging_root_does_not() {
        let root = scratch("system");
        let p = with_store();
        let lines = RefCell::new(Vec::<String>::new());
        let run = |argv: &[String], _: Option<&str>| {
            lines.borrow_mut().push(argv.join(" "));
            (true, String::new())
        };
        let r = apply_in(&p, &root, true, &run, &secret_hex);
        let owner = format!("chown {u}:{u} ", u = p.user);
        let owned: Vec<&Ran> = r
            .ran
            .iter()
            .filter(|x| x.line.starts_with(&owner))
            .collect();
        assert!(!owned.is_empty(), "files with an owner are chowned: {r:?}");
        assert!(owned.iter().all(|x| x.ok));
        assert!(
            lines.borrow().iter().any(|l| l.contains("admin user add")),
            "the steps run on the host"
        );
        assert!(!r
            .skipped
            .iter()
            .any(|s| s.starts_with("commands: the root is")));
        let staged_run = apply(&p, &scratch("system-staged"));
        assert!(staged_run
            .skipped
            .iter()
            .any(|s| s.starts_with("commands: the root is")));
        assert!(staged_run.ran.is_empty());
    }

    #[test]
    fn a_failed_chown_fails_the_report() {
        let root = scratch("chownfail");
        let p = with_store();
        let run =
            |argv: &[String], _: Option<&str>| (argv[0] != "chown", "no such user".to_string());
        let r = apply_in(&p, &root, true, &run, &secret_hex);
        assert!(!r.ok);
        assert!(r.ran.iter().any(|x| x.line.starts_with("chown ") && !x.ok));
    }

    fn unit(observed: &mut BTreeMap<String, Observed>, path: &str) {
        observed.insert(
            path.to_string(),
            Observed {
                exists: true,
                ..Observed::default()
            },
        );
    }

    /// I4352: a unit is a runner's by a declared pattern, a critical service too; a drop-in
    /// directory and an unrelated unit are not.
    #[test]
    fn a_runner_unit_is_named_by_a_declared_pattern() {
        let p = with_store();
        assert!(p.is_runner_unit("actions.runner.korczis-prismatic-majordomus.lundra-1.service"));
        assert!(!p.is_runner_unit("actions.runner.korczis-prismatic-majordomus.lundra-1.service.d"));
        assert!(p.is_runner_unit("gitlab-runner.service"));
        assert!(!p.is_runner_unit("minio.service"));
        assert_ne!(
            RUNNER_DROP_IN, "50-build-host.conf",
            "the runner drop-in is not the critical one"
        );
        assert!(wildcard("a*b*c", "a-b-c") && wildcard("a*", "a") && wildcard("*", ""));
        assert!(!wildcard("a*b", "ab-") && !wildcard("ab", "abc") && !wildcard("a*bb", "ab"));
        assert!(wildcard("a*ba", "aba") && !wildcard("a*aa", "aa"));
    }

    /// I4352: an observed runner unit is owed its drop-in, under the administrator's unit
    /// directory whichever directory holds the unit, and a start after the timer.
    #[test]
    fn the_plan_names_the_drop_in_for_an_observed_runner_unit() {
        let p = with_store();
        let mut seen = BTreeMap::new();
        let one = "actions.runner.korczis-prismatic-majordomus.lundra-1.service";
        let two = "actions.runner.korczis-prismatic-majordomus.lundra-2.service";
        unit(&mut seen, &format!("/etc/systemd/system/{one}"));
        unit(&mut seen, &format!("/usr/lib/systemd/system/{two}"));
        let gitlab = "gitlab-runner.service";
        unit(&mut seen, &format!("/etc/systemd/system/{gitlab}"));
        let planned = plan(&p, &seen);
        assert_eq!(
            planned.runners,
            vec![one.to_string(), two.to_string(), gitlab.to_string()]
        );
        for u in [one, two, gitlab] {
            let f = planned
                .files
                .iter()
                .find(|f| f.path == format!("/etc/systemd/system/{u}.d/majordomus-runner.conf"))
                .unwrap_or_else(|| panic!("no drop-in for {u}: {:?}", planned.files.len()));
            assert_eq!(f.state, FileState::Missing);
            assert_eq!(f.source, "declared:runner.conf");
        }
        // a GitHub runner never gets the critical drop-in; gitlab-runner keeps its own
        assert!(!planned
            .files
            .iter()
            .any(|f| f.path.contains("actions.runner.") && f.source == "declared:critical.conf"));
        assert!(planned.files.iter().any(|f| f.path
            == format!("/etc/systemd/system/{gitlab}.d/50-build-host.conf")
            && f.source == "declared:critical.conf"));
        let ids: Vec<&str> = planned.steps.iter().map(|s| s.id.as_str()).collect();
        let start = ids.iter().position(|i| *i == "runners-start").unwrap();
        assert!(ids.iter().position(|i| *i == "systemd-reload").unwrap() < start);
        assert_eq!(
            planned.steps[start].line,
            format!("systemctl start {one} {two} {gitlab}")
        );
        // no runner, no start step and no drop-in
        let bare = plan(&p, &BTreeMap::new());
        assert!(bare.runners.is_empty() && !bare.steps.iter().any(|s| s.id == "runners-start"));
        // the runner drop-in restarts always without a limit and adjusts no OOM score
        assert!(RUNNER.contains("Restart=always") && RUNNER.contains("StartLimitIntervalSec=0"));
        assert!(!RUNNER
            .lines()
            .any(|l| l.trim_start().starts_with("OOMScoreAdjust")));
    }

    /// I4352: the guard's homes come from the policy and carry the runner homes, in the file
    /// the script reads, as shell the script can source.
    #[test]
    fn the_guard_homes_carry_the_runner_homes() {
        let p = with_store();
        assert!(p.runner_homes.iter().any(|h| h == "/home/ghrunner"));
        assert!(p.runner_homes.iter().any(|h| h == "/home/gitlab-runner"));
        let planned = plan(&p, &BTreeMap::new());
        let f = planned
            .files
            .iter()
            .find(|f| f.path == GUARD_HOMES)
            .unwrap();
        assert_eq!(
            (f.mode.as_str(), f.source.as_str()),
            ("0644", "declared:policy")
        );
        let text = p.guard_homes();
        assert!(text.contains("HOMES=('/home/korczis')"), "{text}");
        assert!(
            text.contains("RUNNER_HOMES=('/home/ghrunner' '/home/gitlab-runner')"),
            "{text}"
        );
        assert!(GUARD.contains(&format!("HOMES_FILE:={GUARD_HOMES}")));
        assert_eq!(shell_word("it's"), "'it'\\''s'");
        // bash parses the guard, and sourcing the rendered file yields both lists
        let dir = scratch("homes");
        let file = dir.join("disk-guard.homes");
        std::fs::write(&file, &text).unwrap();
        let guard = dir.join("disk-guard");
        std::fs::write(&guard, GUARD).unwrap();
        let out = Command::new("bash")
            .arg("-c")
            .arg(r#"bash -n "$2" || exit 9; . "$1"; printf '%s|' "${HOMES[@]}" "${RUNNER_HOMES[@]}""#)
            .arg("bash")
            .arg(&file)
            .arg(&guard)
            .output()
            .expect("bash reads the homes file the guard sources");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "/home/korczis|/home/ghrunner|/home/gitlab-runner|"
        );
    }

    /// The guard sourced into bash, which then defines its functions and changes nothing,
    /// followed by `script` with `$1` the guard and `$2..` `args`. Every tree under `$2` is
    /// aged past every idle window first. Shims stand in for what a host may lack: GNU's
    /// `rm --one-file-system` (BSD), `timeout` (macOS) and lsof. As root, the privilege drop
    /// is no part of these tests, so it is a pass-through. Every host the tests run on has
    /// bash, so a missing one fails the test rather than skipping it.
    fn run_guard(dir: &Path, script: &str, args: &[&Path]) -> std::process::Output {
        let guard = dir.join("disk-guard");
        std::fs::write(&guard, GUARD).unwrap();
        let preamble = r#"
            find "$2" -exec touch -h -t 202001010000 {} + 2>/dev/null
            . "$1" || exit 9
            declare -F reap >/dev/null || exit 9
            command -v timeout >/dev/null || timeout() { shift; "$@"; }
            command -v lsof >/dev/null || lsof() { return 1; }
            rm() { command rm -rf -- "${@: -1}"; }
            size_gib() { echo 1; }
            [ "$(id -u)" -ne 0 ] || as_owner_of() { shift; "$@"; }
            liveness_reclaims() { return 0; }
        "#;
        let mut cmd = Command::new("bash");
        cmd.arg("-c")
            .arg(format!("{preamble}\n{script}"))
            .arg("bash")
            .arg(&guard);
        for a in args {
            cmd.arg(a);
        }
        cmd.output().expect("bash runs the disk guard")
    }

    /// The names left in `dir`, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut left: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        left
    }

    /// I4352: the guard renames an idle build directory aside, checks the aside again and
    /// only then deletes it, so a job that starts after the rename finds a fresh path. It also
    /// removes an idle aside that an interrupted run left behind, and it touches nothing next
    /// to the directory.
    #[test]
    fn the_guard_renames_a_build_directory_aside_before_deleting_it() {
        let dir = scratch("reap");
        let target = dir.join("build-shared");
        std::fs::create_dir_all(target.join("debug")).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), "created by cargo").unwrap();
        let stale = dir.join("build-shared.reaping.1");
        std::fs::create_dir_all(stale.join("debug")).unwrap();
        std::fs::write(dir.join("keep"), "a neighbour").unwrap();
        // the rename leaves the old path free before anything is deleted
        let script = r#"
            mv() { command mv "$@" && [ ! -e "$2" ] && [ -d "$3" ] && echo renamed; }
            reap "$3"
        "#;
        // the whole directory is aged, the stale aside with it
        let out = run_guard(&dir, script, &[&dir, &target]);
        assert!(out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("renamed"),
            "{out:?}"
        );
        assert_eq!(
            names_in(&dir),
            vec!["disk-guard".to_string(), "keep".to_string()]
        );
    }

    /// I4352 (review): a job that started between the idle check and the rename keeps writing
    /// into the aside. The guard sees that, gives the directory back at its path and deletes
    /// nothing.
    #[test]
    fn the_guard_gives_back_a_build_directory_that_came_into_use_while_it_was_reaped() {
        let dir = scratch("reap-busy");
        let target = dir.join("target");
        std::fs::create_dir_all(target.join("debug")).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), "created by cargo").unwrap();
        // a running job writes into the directory it already holds, right after the rename
        let script = r#"
            mv() { command mv "$@" || return; [ -d "$3/debug" ] && : > "$3/debug/by-a-job"; }
            reap "$3" && exit 7
            printf '%s\n' "${actions[@]}"
        "#;
        let out = run_guard(&dir, script, &[&target, &target]);
        assert!(out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("gave back"),
            "{out:?}"
        );
        assert!(target.join("debug/by-a-job").is_file());
        assert!(target.join("CACHEDIR.TAG").is_file());
        assert_eq!(
            names_in(&dir),
            vec!["disk-guard".to_string(), "target".to_string()]
        );
    }

    /// I4346: the guard asks the one liveness predicate before it renames anything. Without
    /// an executable at the path disk-guard.service names it removes no build directory, and
    /// an answer that is not `reclaim` for that very path keeps it; only `reclaim` lets it go.
    #[test]
    fn the_guard_removes_a_build_directory_only_when_the_liveness_predicate_says_reclaim() {
        assert!(
            GUARD_SERVICE.contains(&format!("Environment=LIVENESS_BIN={GUARD_LIVENESS}")),
            "the service names the predicate's executable"
        );
        assert!(GUARD.contains("liveness_reclaims \"$dir\" \"$minutes\" || return 1"));
        assert!(install_liveness_line(None).ends_with(&format!("majordomus {GUARD_LIVENESS}")));
        assert!(
            install_liveness_line(Some("/x/mj".into())).starts_with("install -D -m 0755 /x/mj ")
        );
        let dir = scratch("liveness");
        let target = dir.join("target");
        let fresh = |t: &Path| {
            std::fs::create_dir_all(t.join("debug")).unwrap();
            std::fs::write(t.join("CACHEDIR.TAG"), "created by cargo").unwrap();
        };
        fresh(&target);
        let stub = dir.join("majordomus");
        let mut answers = Vec::new();
        // the stub is asked `worktree liveness --idle 20m -- <dir>`: the path is its sixth word
        for (bin, verdict, path, kept) in [
            ("absent", "", "", true),
            ("stub", "keep", "$6", true),
            ("stub", "reclaim", "/somewhere/else", true),
            ("stub", "reclaim", "$6", false),
        ] {
            fresh(&target);
            std::fs::write(
                &stub,
                format!("#!/bin/sh\nprintf '%s\\t%s\\t%s\\n' {verdict} \"{path}\" 'pid 1 works in it'\n"),
            )
            .unwrap();
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            let bin = if bin == "absent" {
                dir.join("nothing-here")
            } else {
                stub.clone()
            };
            // the guard sourced again: its own liveness_reclaims, not the preamble's
            let script = format!(
                ". \"$1\"; LIVENESS_BIN='{}'; reap \"$3\" 20; printf '%s\\n' \"${{actions[@]+\"${{actions[@]}}\"}}\"",
                bin.display()
            );
            let out = run_guard(&dir, &script, &[&target, &target]);
            assert!(out.status.success(), "{out:?}");
            assert_eq!(
                target.join("CACHEDIR.TAG").is_file(),
                kept,
                "{verdict} {path}: {out:?}"
            );
            answers.push(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        assert!(
            answers[0].contains("no liveness executable"),
            "{}",
            answers[0]
        );
        assert!(answers[1].contains("kept"), "{}", answers[1]);
    }

    /// I4352 (review): a runner home is written by the CI jobs it runs, so a tag planted
    /// there must never make the guard take the runner or anything outside cargo output: not
    /// the home itself, not a directory directly in it, not a runner's installation or a
    /// source tree, and not a directory reached through a symlinked parent. Real build output
    /// deeper in the home is still removed.
    #[test]
    fn a_tag_planted_in_a_runner_home_takes_nothing_but_cargo_output() {
        let dir = scratch("planted");
        let home = dir.join("home");
        let outside = dir.join("outside");
        let tag = "Signature: 8a477f597d28d172789f06886806bc55\n# created by cargo\n";
        for d in [
            "",
            "home-2",
            "actions-runner-1",
            "a/b",
            "src/crate",
            "runner-1/_work/r/r/target/debug",
            "home-3/.cargo/build-shared/x",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        for d in [
            "",
            "home-2",
            "actions-runner-1",
            "a/b",
            "src/crate",
            "runner-1/_work/r/r/target",
            "home-3/.cargo/build-shared",
        ] {
            std::fs::write(home.join(d).join("CACHEDIR.TAG"), tag).unwrap();
        }
        std::fs::write(home.join("actions-runner-1/.runner"), "{}").unwrap();
        std::fs::write(home.join("a/b/.credentials"), "{}").unwrap();
        std::fs::write(home.join("src/crate/Cargo.toml"), "[package]").unwrap();
        std::fs::create_dir_all(outside.join("lib")).unwrap();
        std::fs::write(outside.join("lib/CACHEDIR.TAG"), tag).unwrap();
        std::fs::write(outside.join("lib/libc.so"), "a system file").unwrap();
        std::os::unix::fs::symlink(&outside, home.join("link")).unwrap();
        let script = r#"
            HOMES=(); RUNNER_HOMES=("$3")
            # the symlinked parent, as if swapped in after the search found x/lib
            printf '%s\n' "$3/link/lib/CACHEDIR.TAG" | cargo_of | grep . && exit 7
            reap "$3/link/lib" && exit 8
            reap "$3" && exit 6
            reclaim_cargo 0
            printf '%s\n' "${actions[@]}"
        "#;
        let out = run_guard(&dir, script, &[&dir, &home]);
        assert!(out.status.success(), "{out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        // each removal is one journal line (and its echo in the run's actions)
        assert_eq!(said.matches("<6>removed cargo output").count(), 2, "{said}");
        // the two build directories went, and nothing else did
        assert!(!home.join("runner-1/_work/r/r/target").exists(), "{said}");
        assert!(!home.join("home-3/.cargo/build-shared").exists(), "{said}");
        assert!(home.join("runner-1/_work/r/r").is_dir());
        for kept in [
            "CACHEDIR.TAG",
            "home-2/CACHEDIR.TAG",
            "actions-runner-1/.runner",
            "a/b/.credentials",
            "src/crate/Cargo.toml",
        ] {
            assert!(home.join(kept).is_file(), "{kept} was taken: {said}");
        }
        assert!(outside.join("lib/libc.so").is_file(), "{said}");
        assert!(outside.join("lib/CACHEDIR.TAG").is_file(), "{said}");
        assert_eq!(names_in(&outside), vec!["lib".to_string()]);
    }

    /// I4352: on a runner host the first apply installs every runner's drop-in and the guard's
    /// homes, the plan after it owes nothing, a second apply writes nothing, and the steps on
    /// the host start the runners.
    #[test]
    fn a_runner_host_applied_twice_changes_nothing_the_second_time() {
        let root = scratch("runners");
        let p = with_store();
        let units = physical(&root, "/etc/systemd/system");
        std::fs::create_dir_all(&units).unwrap();
        let one = "actions.runner.korczis-prismatic-majordomus.lundra-1.service";
        std::fs::write(units.join(one), "[Service]\nRestart=no\n").unwrap();
        std::fs::write(units.join("gitlab-runner.service"), "[Service]\n").unwrap();
        // a runner masked in /etc is left out even though its vendor unit file exists
        let masked = "actions.runner.korczis-prismatic-majordomus.lundra-9.service";
        let vendor = physical(&root, "/usr/lib/systemd/system");
        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::write(vendor.join(masked), "[Service]\n").unwrap();
        std::os::unix::fs::symlink("/dev/null", units.join(masked)).unwrap();
        let before = plan(&p, &observe(&p, &root));
        let gitlab = "gitlab-runner.service";
        assert_eq!(before.runners, vec![one.to_string(), gitlab.to_string()]);
        assert!(!before.files.iter().any(|f| f.path.contains(masked)));
        let first = apply(&p, &root);
        assert!(first.ok, "{first:?}");
        let drop_in = format!("/etc/systemd/system/{one}.d/majordomus-runner.conf");
        assert!(first.written.contains(&drop_in), "{first:?}");
        let gitlab_drop_in = format!("/etc/systemd/system/{gitlab}.d/majordomus-runner.conf");
        assert!(first.written.contains(&gitlab_drop_in), "{first:?}");
        assert!(first.written.contains(&GUARD_HOMES.to_string()));
        assert_eq!(
            std::fs::read_to_string(physical(&root, &drop_in)).unwrap(),
            RUNNER
        );
        assert_eq!(first.after.as_ref().unwrap().changes, 0);
        let second = apply(&p, &root);
        assert!(
            second.ok && second.written.is_empty() && second.generated.is_empty(),
            "{second:?}"
        );
        assert_eq!(second.after.unwrap().changes, 0);
        // a drifted drop-in is one change, and put back
        std::fs::write(physical(&root, &drop_in), "[Service]\nRestart=no\n").unwrap();
        assert_eq!(plan(&p, &observe(&p, &root)).changes, 1);
        assert_eq!(apply(&p, &root).written, vec![drop_in]);
        // on the host itself the runners are started
        let (_, lines) = run_all(&root, &p, &["systemd"], |_, _| (true, String::new()));
        let reload = lines
            .iter()
            .position(|l| l == "systemctl daemon-reload")
            .unwrap();
        let start = lines
            .iter()
            .position(|l| l == &format!("systemctl start {one} {gitlab}"))
            .unwrap();
        assert!(reload < start, "{lines:?}");
    }

    /// I4352: `mesh doctor` asks only on the policy's build host; there a plan that owes
    /// changes is a warning naming how many and the command, and one that owes none passes.
    #[test]
    fn the_doctor_warns_on_the_build_host_while_provisioning_is_owed() {
        let p = with_store();
        let owed = plan(&p, &BTreeMap::new());
        assert!(doctor_check("mbp", &p, &owed, "cmd").is_none());
        let warn = doctor_check(&p.local_node, &p, &owed, &apply_command()).unwrap();
        assert!(warn.ok && warn.check == "build_host");
        assert!(
            warn.detail.starts_with(&format!(
                "{} owes {} provisioning change(s): ",
                p.local_node, owed.changes
            )),
            "{}",
            warn.detail
        );
        assert!(warn.detail.contains("more"), "{}", warn.detail);
        assert!(warn
            .remediation
            .as_deref()
            .unwrap()
            .contains("mesh build-cache provision --apply"));
        let root = scratch("doctor");
        std::fs::create_dir_all(physical(&root, "/etc/systemd/system")).unwrap();
        std::fs::write(
            physical(
                &root,
                "/etc/systemd/system/actions.runner.r.lundra-3.service",
            ),
            "",
        )
        .unwrap();
        apply(&p, &root);
        let held = plan(&p, &observe(&p, &root));
        let pass = doctor_check(&p.local_node, &p, &held, "cmd").unwrap();
        assert!(pass.ok && pass.remediation.is_none() && pass.impact.is_none());
        assert!(
            pass.detail.contains("actions.runner.r.lundra-3.service"),
            "{}",
            pass.detail
        );
        // this machine is asked the same way, and only on the build host does it answer
        let here = this_host_check();
        assert_eq!(
            here.is_some(),
            host_name().as_deref() == Some(p.local_node.as_str())
        );
    }

    #[test]
    fn a_cargo_config_that_cannot_be_rewritten_is_reported() {
        let (root, p) = staged("cargofail");
        let cfg = physical(&root, &p.cargo_config());
        std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        std::fs::write(&cfg, format!("[build]\n{}\n", p.old_wrapper())).unwrap();
        // the backup goes next to the config; a directory with that name makes the copy fail
        let stamp_dir_blocker = cfg.parent().unwrap();
        std::fs::set_permissions(stamp_dir_blocker, std::fs::Permissions::from_mode(0o555))
            .unwrap();
        let blocked = std::fs::File::create(stamp_dir_blocker.join("probe")).is_ok();
        let mut report = ApplyReport {
            ok: true,
            refused: None,
            root: root.display().to_string(),
            written: Vec::new(),
            generated: Vec::new(),
            ran: Vec::new(),
            skipped: Vec::new(),
            after: None,
        };
        edit_cargo(&p, &root, &mut report);
        std::fs::set_permissions(stamp_dir_blocker, std::fs::Permissions::from_mode(0o755))
            .unwrap();
        if blocked {
            // running as a user the mode does not bind: the edit simply succeeds
            return;
        }
        assert!(!report.ok);
        assert!(report
            .skipped
            .iter()
            .any(|s| s.starts_with(&p.cargo_config())));
        assert!(report.written.is_empty());
    }

    // --------------------------------------------------- build host observation (I4343)

    fn always(_: &str) -> bool {
        true
    }

    fn never_active(_: &str) -> bool {
        false
    }

    fn no_size(_: &Path) -> Option<u64> {
        None
    }

    fn whole_build_host_policy() -> Policy {
        let mut p = with_store();
        p.critical_services = vec!["minio".into()];
        p.build_host_tenants = vec![Tenant {
            name: "korczis home".into(),
            path: "/home/korczis".into(),
            bound_gib: 100,
        }];
        p
    }

    /// Every signal the timer owns present, every drop-in in place and every tenant under
    /// its bound: the observation owes nothing.
    #[test]
    fn a_whole_build_host_observes_nothing_owed() {
        let root = scratch("build-host-whole");
        let p = whole_build_host_policy();
        std::fs::create_dir_all(root.join("var/lib/majordomus")).unwrap();
        std::fs::write(root.join("var/lib/majordomus/disk-guard.json"), b"{}").unwrap();
        std::fs::write(root.join("var/lib/majordomus/ballast"), b"").unwrap();
        std::fs::create_dir_all(root.join("etc/systemd/system/minio.service.d")).unwrap();
        std::fs::write(
            root.join("etc/systemd/system/minio.service.d/50-build-host.conf"),
            b"",
        )
        .unwrap();
        let size_under = |_: &Path| Some(10u64);
        let observed = observe_build_host(&p, &root, &always, &size_under);
        assert!(observed.ok(BUILD_HOST_STATE_MAX_AGE), "{:?}", observed);
        assert_eq!(
            observed.failing(BUILD_HOST_STATE_MAX_AGE),
            Vec::<String>::new()
        );
    }

    /// Each signal missing on its own fails the check, naming what is missing: the inactive
    /// timer, the missing ballast, the stale state, the missing drop-in and the tenant over
    /// its bound each fail alone (I4343's acceptance criteria 1-2).
    #[test]
    fn each_missing_signal_fails_alone_and_names_itself() {
        let root = scratch("build-host-missing");
        let p = whole_build_host_policy();
        std::fs::create_dir_all(root.join("var/lib/majordomus")).unwrap();
        std::fs::create_dir_all(root.join("etc/systemd/system/minio.service.d")).unwrap();
        std::fs::write(
            root.join("etc/systemd/system/minio.service.d/50-build-host.conf"),
            b"",
        )
        .unwrap();

        // nothing at all: every signal missing
        let observed = observe_build_host(&p, &root, &never_active, &no_size);
        assert!(!observed.ok(BUILD_HOST_STATE_MAX_AGE));
        let failing = observed.failing(BUILD_HOST_STATE_MAX_AGE);
        assert!(failing.iter().any(|f| f.contains("disk-guard.timer")));
        assert!(failing
            .iter()
            .any(|f| f.contains("build-host-observe.timer")));
        assert!(failing.iter().any(|f| f.contains("ballast")));
        assert!(failing.iter().any(|f| f.contains("never been written")));

        // the timer active, the ballast present, but the state 16 minutes old
        std::fs::write(root.join("var/lib/majordomus/ballast"), b"").unwrap();
        let state = root.join("var/lib/majordomus/disk-guard.json");
        std::fs::write(&state, b"{}").unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(16 * 60);
        let file = std::fs::File::open(&state).unwrap();
        file.set_modified(old).unwrap();
        let size_under = |_: &Path| Some(10u64);
        let observed = observe_build_host(&p, &root, &always, &size_under);
        let failing = observed.failing(BUILD_HOST_STATE_MAX_AGE);
        assert_eq!(failing.len(), 1, "{:?}", failing);
        assert!(failing[0].contains("16m old"), "{}", failing[0]);

        // fresh state, but a declared tenant over its 100G bound
        file.set_modified(std::time::SystemTime::now()).unwrap();
        let size_over = |_: &Path| Some(159u64);
        let observed = observe_build_host(&p, &root, &always, &size_over);
        let failing = observed.failing(BUILD_HOST_STATE_MAX_AGE);
        assert_eq!(failing.len(), 1, "{:?}", failing);
        assert!(
            failing[0].contains("korczis home is 59G over its 100G bound"),
            "{}",
            failing[0]
        );
    }

    /// The provision plan installs build-host-observe.service and build-host-observe.timer
    /// and enables the timer; a second plan over the applied fixture owes nothing
    /// (I4343's acceptance criterion 3).
    #[test]
    fn the_provision_plan_installs_and_enables_the_observe_timer() {
        let p = with_store();
        let planned = plan(&p, &BTreeMap::new());
        assert!(planned
            .files
            .iter()
            .any(|f| f.path == "/etc/systemd/system/build-host-observe.service"));
        assert!(planned
            .files
            .iter()
            .any(|f| f.path == "/etc/systemd/system/build-host-observe.timer"));
        assert!(planned
            .steps
            .iter()
            .any(|s| s.id == "observe-timer"
                && s.line.contains("enable --now build-host-observe.timer")));

        let root = scratch("build-host-provision");
        let first = apply(&p, &root);
        assert!(first.ok, "{first:?}");
        let second = apply(&p, &root);
        assert_eq!(
            second.after.as_ref().unwrap().changes,
            0,
            "a second apply owes nothing: {second:?}"
        );
    }

    /// A declared critical-service drop-in that is not in place fails alone and names its
    /// unit.
    #[test]
    fn a_missing_drop_in_fails_alone_and_names_its_unit() {
        let root = scratch("build-host-drop-in");
        let p = whole_build_host_policy();
        std::fs::create_dir_all(root.join("var/lib/majordomus")).unwrap();
        std::fs::write(root.join("var/lib/majordomus/disk-guard.json"), b"{}").unwrap();
        std::fs::write(root.join("var/lib/majordomus/ballast"), b"").unwrap();
        let observed = observe_build_host(&p, &root, &always, &no_size);
        assert_eq!(observed.missing_drop_ins, vec!["minio".to_string()]);
        assert!(!observed.ok(BUILD_HOST_STATE_MAX_AGE));
        assert_eq!(
            observed.failing(BUILD_HOST_STATE_MAX_AGE),
            vec!["the drop-in of minio is missing".to_string()]
        );
    }

    /// The host's own verdict is written under the root it is given, as one JSON document
    /// with the time, the verdict and every failing item; a root that cannot hold it is an
    /// error, not a silent success.
    #[test]
    fn the_build_host_state_is_written_under_its_root() {
        let root = scratch("build-host-state");
        let observed = BuildHostObserved {
            guard_timer_active: true,
            observe_timer_active: true,
            state_age: Some(Duration::from_secs(60)),
            ..Default::default()
        };
        write_build_host_state(&root, &observed, false).unwrap();
        let path = root.join("var/lib/majordomus/build-host.json");
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["ok"], serde_json::json!(false));
        assert_eq!(
            written["failing"],
            serde_json::json!(["the ballast is missing"])
        );
        assert!(written["at"].as_u64().is_some_and(|at| at > 0), "{written}");
        assert_eq!(mode_of(&path), Some(0o644));
        let plain = root.join("plain");
        std::fs::write(&plain, b"").unwrap();
        assert!(write_build_host_state(&plain, &observed, true).is_err());
    }

    /// The live readers say "not active" and "no size" for whatever they cannot read: a
    /// unit no host has, a program that cannot start or fails, an output that is no size.
    #[test]
    fn the_live_readers_answer_nothing_for_what_they_cannot_read() {
        assert!(!systemctl_is_active("mj-no-such-unit-i4343.timer"));
        assert!(is_active_by("true", "disk-guard.timer"));
        assert!(!is_active_by("false", "disk-guard.timer"));
        assert!(!is_active_by(
            "/nonexistent/mj-systemctl",
            "disk-guard.timer"
        ));
        let root = scratch("build-host-du");
        assert_eq!(du_gib(&root.join("absent")), None);
        assert_eq!(du_gib_by("/nonexistent/mj-du", &root), None);
        assert_eq!(du_gib_by("false", &root), None);
        // echo succeeds and prints its arguments, which are no size
        assert_eq!(du_gib_by("echo", &root), None);
        assert_eq!(gib_of_du("12G\t/home/korczis\n"), Some(12));
        assert_eq!(gib_of_du(""), None);
        // GNU du rounds up to whole GiB; a du without -BG (BSD's) reads as no size
        let live = du_gib(&root);
        if cfg!(target_os = "linux") {
            assert!(
                live.is_some_and(|gib| gib <= 1),
                "an almost empty directory is at most 1G rounded up: {live:?}"
            );
        }
    }

    /// I4352: a runner is a unit file that exists under a unit directory. A name observed
    /// without a directory, a unit under a directory systemd is not read from here, an absent
    /// file and a directory named like a unit are none, and a pattern's middle must match.
    #[test]
    fn only_a_unit_file_under_a_unit_directory_is_a_runner() {
        let p = with_store();
        let mut seen = BTreeMap::new();
        unit(&mut seen, "gitlab-runner.service");
        unit(
            &mut seen,
            "/run/systemd/system/actions.runner.r.lundra-5.service",
        );
        seen.insert(
            "/etc/systemd/system/actions.runner.r.lundra-6.service".into(),
            Observed::default(),
        );
        let planned = plan(&p, &seen);
        assert!(planned.runners.is_empty(), "{:?}", planned.runners);
        assert!(!planned.steps.iter().any(|s| s.id == "runners-start"));
        assert!(!planned
            .files
            .iter()
            .any(|f| f.path.ends_with(RUNNER_DROP_IN)));
        assert!(wildcard("a*b*c*d", "a-b-c-d"));
        assert!(!wildcard("a*x*d", "a-b-c-d") && !wildcard("a*b*x*d", "a-b-c-d"));
        // on disk: a directory with a runner's name is not a unit, the file beside it is
        let root = scratch("unit-dirs");
        let units = physical(&root, "/etc/systemd/system");
        std::fs::create_dir_all(units.join("gitlab-runner.service")).unwrap();
        let four = "actions.runner.r.lundra-4.service";
        std::fs::write(units.join(four), "[Service]\n").unwrap();
        let found = observe_units(&p, &root);
        assert_eq!(
            found.keys().cloned().collect::<Vec<_>>(),
            vec![format!("/etc/systemd/system/{four}")]
        );
        assert_eq!(
            plan(&p, &observe(&p, &root)).runners,
            vec![four.to_string()]
        );
    }

    /// I4352: the host's name is the buffer up to its first NUL and its first dot, and a
    /// failed call or an empty name is no name, so `mesh doctor` asks no host.
    #[test]
    fn a_host_name_is_read_up_to_its_first_nul_and_its_first_dot() {
        assert_eq!(short_host_name(None), None);
        assert_eq!(
            short_host_name(Some(b"lundra.tail1234.ts.net\0mbp.local")).as_deref(),
            Some("lundra")
        );
        assert_eq!(short_host_name(Some(b"mb2")).as_deref(), Some("mb2"));
        assert_eq!(short_host_name(Some(b"\0lundra")), None);
        assert_eq!(short_host_name(Some(b" .lundra\0")), None);
        let here = host_name();
        assert!(here
            .as_deref()
            .is_none_or(|h| !h.is_empty() && !h.contains('.')));
    }

    /// I4352: the remediation names a non-empty launcher before the executable, the bare name
    /// only when neither is known, and each as one shell word.
    #[test]
    fn the_apply_command_names_the_launcher_then_the_executable() {
        let exe = Some(PathBuf::from("/opt/it's/majordomus"));
        assert_eq!(
            apply_command_for(Some("/home/u/.local/bin/majordomus".into()), exe.clone()),
            "sudo '/home/u/.local/bin/majordomus' mesh build-cache provision --apply"
        );
        assert_eq!(
            apply_command_for(Some(String::new()), exe),
            "sudo '/opt/it'\\''s/majordomus' mesh build-cache provision --apply"
        );
        assert_eq!(
            apply_command_for(None, None),
            "sudo 'majordomus' mesh build-cache provision --apply"
        );
    }

    /// I4352: on the build host, a plan owing a file and the cargo edit names both and no
    /// more, says no runner was observed, and counts what this process could not read.
    #[test]
    fn the_doctor_names_every_owed_change_and_what_it_could_not_read() {
        let (root, p) = staged("doctor-few");
        let mut seen = observe(&p, &root);
        assert_eq!(plan(&p, &seen).changes, 0, "a staged root owes nothing");
        let cfg = p.cargo_config();
        seen.insert(
            cfg.clone(),
            Observed {
                exists: true,
                mode: Some(0o644),
                text: Some(format!("[build]\n{}\n", p.old_wrapper())),
                ..Observed::default()
            },
        );
        seen.get_mut(GUARD_HOMES).unwrap().text = Some("HOMES=()\n".into());
        seen.insert(
            format!("{NODE_DIR}/lundra/credentials"),
            Observed {
                unreadable: true,
                ..Observed::default()
            },
        );
        let planned = plan(&p, &seen);
        assert_eq!((planned.changes, planned.unobservable), (2, 1));
        let warn = doctor_check(&p.local_node, &p, &planned, "cmd").unwrap();
        assert_eq!(
            warn.detail,
            format!(
                "{} owes 2 provisioning change(s): {GUARD_HOMES}, {cfg}; no CI runner unit \
                 observed; 1 file(s) this process may not read, judged by an apply as root",
                p.local_node
            )
        );
        assert!(warn.ok && warn.impact.is_some());
        assert_eq!(
            warn.remediation.as_deref(),
            Some("run `cmd` in a checkout of this repository (without --apply it only plans)")
        );
    }

    /// I4352: the host check observes only the policy's build host, or none when the name is
    /// unknown; there it passes on a provisioned root and warns on a bare one.
    #[test]
    fn the_host_check_asks_only_the_build_host() {
        let (root, p) = staged("host-check");
        assert!(host_check(None, &root).is_none());
        assert!(host_check(Some("mbp".into()), &root).is_none());
        let pass = host_check(Some(p.local_node.clone()), &root).unwrap();
        assert!(pass.ok && pass.remediation.is_none(), "{pass:?}");
        assert!(
            pass.detail.starts_with(&format!(
                "{} holds the build host's provisioning",
                p.local_node
            )),
            "{}",
            pass.detail
        );
        let bare = scratch("host-check-bare");
        let warn = host_check(Some(p.local_node.clone()), &bare).unwrap();
        assert!(
            warn.remediation
                .as_deref()
                .is_some_and(|r| r.contains("mesh build-cache provision --apply")),
            "{warn:?}"
        );
    }
}
