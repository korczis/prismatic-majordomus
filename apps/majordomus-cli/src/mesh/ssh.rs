//! SSH between the mesh's machines, declared in the repository and applied by every node
//! (I5130).
//!
//! The mesh's own links are signed by node keys (`trust.allow`), but the people and tools
//! that operate the mesh reach a machine with `ssh`: the monitor's probe, an offloaded
//! build, a hub upgrade. Until this module that access lived in each machine's hand-edited
//! `~/.ssh`, so a new machine, a renamed tailnet host or a rotated key was found broken one
//! machine at a time ("host key unknown", "key refused").
//!
//! The repository now says it once, under `.ai/repo/mesh/ssh/`:
//!
//! - `keys/<label>.pub`: one OpenSSH public key each, a key that may log in to every node.
//!   Adding a file grants, deleting it revokes.
//! - `hosts/<name>.yaml` (`mesh-ssh-host/v1`): one node each, its names, the address it is
//!   dialled at, its other addresses, its login and its host public keys.
//!
//! `majordomus mesh ssh` renders what those files imply for this machine's `~/.ssh` and
//! compares: a managed block in `authorized_keys`, a managed block in `known_hosts`, a
//! generated `config.d/majordomus-mesh` and the one `Include` line that reads it. `apply`
//! writes them; nothing outside the managed blocks is touched. The hub's hourly update runs
//! `apply` after it has fetched the trunk, so a merged key reaches every node within the hour
//! without anybody logging in anywhere.
//!
//! What is applied is read from the trunk, never from the working tree: a branch, or an
//! uncommitted file, grants nothing until it is merged (the rule ADR 0050 gives the mesh
//! declaration, `mesh::root`). The working tree's difference from the trunk is reported as
//! pending, so `enrol` followed by `mesh ssh` says what a commit and a merge will grant.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Where the repository declares SSH access, repository-relative.
pub(crate) const DIR: &str = ".ai/repo/mesh/ssh";
/// The schema of a host file.
pub(crate) const HOST_SCHEMA: &str = "mesh-ssh-host/v1";
/// The first words of a managed block's opening line.
const BEGIN: &str = "# >>> majordomus mesh ssh";
/// A managed block's opening line, in full.
const BEGIN_LINE: &str =
    "# >>> majordomus mesh ssh: generated from .ai/repo/mesh/ssh, edit it there >>>";
/// A managed block's closing line.
const END: &str = "# <<< majordomus mesh ssh <<<";
/// The generated client configuration, relative to `~/.ssh`.
const CONFIG_FILE: &str = "config.d/majordomus-mesh";
/// The key types a declared key may have.
const KEY_TYPES: &[&str] = &[
    "ssh-ed25519",
    "sk-ssh-ed25519@openssh.com",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ecdsa-sha2-nistp256@openssh.com",
    "ssh-rsa",
];

/// A host file as it is written.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostFile {
    schema: String,
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    node: Option<String>,
    address: String,
    #[serde(default)]
    addresses: Vec<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    host_keys: Vec<String>,
}

/// One declared key that may log in to every node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshKey {
    /// The file's stem: who or what the key is.
    pub(crate) label: String,
    /// The file, repository-relative.
    pub(crate) path: String,
    /// The key's type, e.g. `ssh-ed25519`.
    pub(crate) kind: String,
    /// `SHA256:` and the unpadded base64 digest of the key, as `ssh-keygen -l` prints it.
    pub(crate) fingerprint: String,
    /// The key in `authorized_keys` form, its comment replaced by its label.
    #[serde(skip)]
    #[schemars(skip)]
    line: String,
    /// The key's blob, base64: what a private key's `.pub` is matched by.
    #[serde(skip)]
    #[schemars(skip)]
    blob: String,
}

/// One declared node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshHost {
    /// The name it is dialled by: its tailnet name.
    pub(crate) name: String,
    /// Further names that reach it.
    pub(crate) aliases: Vec<String>,
    /// Its mesh node id, when the file names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) node: Option<String>,
    /// The address it is dialled at.
    pub(crate) address: String,
    /// Its other addresses, each trusted with the same host keys.
    pub(crate) addresses: Vec<String>,
    /// The login, when the file names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) user: Option<String>,
    /// The port, 22 when the file names none.
    pub(crate) port: u16,
    /// Each host key's type and fingerprint.
    pub(crate) host_keys: Vec<String>,
    /// The file, repository-relative.
    pub(crate) path: String,
    /// Whether one of its addresses is this machine's.
    pub(crate) this_machine: bool,
    /// The host keys in `known_hosts` form, without patterns.
    #[serde(skip)]
    #[schemars(skip)]
    keys: Vec<String>,
}

/// Which tree was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshSource {
    /// The reference read: the trunk's remote-tracking branch when there is one, else the
    /// local trunk.
    pub(crate) reference: String,
    /// The commit it named.
    pub(crate) commit: String,
    /// What a `--fetch` said, when one ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fetched: Option<String>,
}

/// One file of `~/.ssh` and how it stands against what the repository implies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshFile {
    /// `authorized_keys`, `known_hosts`, `config` (the Include line) or `config.d`.
    pub(crate) role: String,
    /// The file.
    pub(crate) path: String,
    /// `current`, `drifted` or `missing`; after an apply, `written` or `failed: <why>`.
    pub(crate) state: String,
    /// How many lines the managed part holds.
    pub(crate) lines: usize,
}

/// The answer of `mesh ssh`, `mesh ssh apply` and the hub's update step.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshReport {
    /// `plan` or `apply`.
    pub(crate) mode: String,
    /// The tree read, when the repository has a trunk to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<SshSource>,
    /// Whether the trunk declares SSH access at all; without it nothing is managed.
    pub(crate) declared: bool,
    /// The keys that may log in to every node.
    pub(crate) keys: Vec<SshKey>,
    /// The nodes.
    pub(crate) hosts: Vec<SshHost>,
    /// This machine's private keys whose public half is declared: what the generated
    /// configuration logs in with.
    pub(crate) identity_files: Vec<String>,
    /// Files of the working tree that differ from the trunk: what a commit and a merge
    /// would grant or revoke.
    pub(crate) pending: Vec<String>,
    /// Declared files that were not admitted, each with why.
    pub(crate) refused: Vec<String>,
    /// This machine's files.
    pub(crate) files: Vec<SshFile>,
    /// One line for the whole answer.
    pub(crate) verdict: String,
    /// The command or step that moves it on.
    pub(crate) next: String,
    /// Nothing refused, and every file as the repository implies.
    pub(crate) ok: bool,
}

/// Standard base64, decoded; `None` for anything that is not.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || chunk[..4 - pad].contains(&b'=') {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = n << 6 | value(c)?;
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

/// A public key line checked: its type, its blob (which must decode and name the same type)
/// and its fingerprint. `options` are refused: a declared key logs in, nothing more.
fn parse_key(line: &str) -> Result<(String, String, String), String> {
    let mut words = line.split_whitespace();
    let kind = words.next().unwrap_or_default();
    if !KEY_TYPES.contains(&kind) {
        return Err(format!(
            "`{}` is not a public key type this mesh accepts (options are not accepted either)",
            kind.chars().take(40).collect::<String>()
        ));
    }
    let blob = words.next().ok_or("the key has no body")?;
    let bytes = unbase64(blob).ok_or("the key's body is not base64")?;
    let named = bytes
        .get(..4)
        .map(|n| u32::from_be_bytes([n[0], n[1], n[2], n[3]]) as usize)
        .and_then(|len| bytes.get(4..4 + len))
        .map(|t| String::from_utf8_lossy(t).to_string());
    if named.as_deref() != Some(kind) {
        return Err(format!("the key's body is not a {kind} key"));
    }
    let digest = crate::cockpit::base64(&Sha256::digest(&bytes));
    Ok((
        kind.to_string(),
        blob.to_string(),
        format!("SHA256:{}", digest.trim_end_matches('=')),
    ))
}

/// A name, an alias or an address: what a `Host` pattern or `HostName` may hold here. No
/// wildcard, no space, nothing a configuration line could be broken out of with.
fn plain(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 253
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
}

/// A login name.
fn login(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 32
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// The key a `keys/<label>.pub` file declares.
fn read_key(path: &str, text: &str) -> Result<SshKey, String> {
    let label = stem(path, ".pub");
    if !plain(&label) {
        return Err(format!("{path}: `{label}` is not a plain label"));
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let [line] = lines.as_slice() else {
        return Err(format!(
            "{path}: holds {} keys; a file declares exactly one",
            lines.len()
        ));
    };
    let (kind, blob, fingerprint) = parse_key(line).map_err(|e| format!("{path}: {e}"))?;
    Ok(SshKey {
        line: format!("{kind} {blob} majordomus-mesh:{label}"),
        label,
        path: path.to_string(),
        kind,
        fingerprint,
        blob,
    })
}

/// The node a `hosts/<name>.yaml` file declares.
fn read_host(path: &str, text: &str, local: &[Ipv4Addr]) -> Result<SshHost, String> {
    let file: HostFile = crate::metadata::yaml::parse_into(text)
        .map_err(|e| format!("{path}: not a {HOST_SCHEMA} host: {e}"))?;
    if file.schema != HOST_SCHEMA {
        return Err(format!(
            "{path}: schema {} is not {HOST_SCHEMA}",
            file.schema
        ));
    }
    if stem(path, ".yaml") != file.name {
        return Err(format!(
            "{path}: names {} but is not {}.yaml",
            file.name, file.name
        ));
    }
    let words = std::iter::once(&file.name)
        .chain(&file.aliases)
        .chain(std::iter::once(&file.address))
        .chain(&file.addresses);
    if let Some(bad) = words.into_iter().find(|w| !plain(w)) {
        return Err(format!("{path}: `{bad}` is not a plain name or address"));
    }
    if let Some(user) = file.user.as_deref().filter(|u| !login(u)) {
        return Err(format!("{path}: `{user}` is not a login name"));
    }
    if file.host_keys.is_empty() {
        return Err(format!("{path}: declares no host key"));
    }
    let mut keys = Vec::new();
    let mut shown = Vec::new();
    for line in &file.host_keys {
        let (kind, blob, fingerprint) = parse_key(line).map_err(|e| format!("{path}: {e}"))?;
        keys.push(format!("{kind} {blob}"));
        shown.push(format!("{kind} {fingerprint}"));
    }
    let this_machine = std::iter::once(&file.address)
        .chain(&file.addresses)
        .filter_map(|a| a.parse::<Ipv4Addr>().ok())
        .any(|a| local.contains(&a));
    Ok(SshHost {
        name: file.name,
        aliases: file.aliases,
        node: file.node,
        address: file.address,
        addresses: file.addresses,
        user: file.user,
        port: file.port.unwrap_or(22),
        host_keys: shown,
        path: path.to_string(),
        this_machine,
        keys,
    })
}

/// A path's file name without `suffix`.
fn stem(path: &str, suffix: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(suffix).unwrap_or(name).to_string()
}

/// The declared files of one tree, by repository-relative path: `keys/*.pub` and
/// `hosts/*.yaml` directly under [`DIR`], nothing else.
fn declared(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')) else {
        return false;
    };
    match rest.split_once('/') {
        Some(("keys", name)) => !name.contains('/') && name.ends_with(".pub"),
        Some(("hosts", name)) => !name.contains('/') && name.ends_with(".yaml"),
        _ => false,
    }
}

/// Run git read-only in `root`: its output when it succeeded.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    crate::git::read_only(root)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
}

/// The trunk's tree to read, after a fetch when `fetch`: the remote-tracking branch when the
/// repository has one (what the forge's protected trunk says, which is what revokes in
/// time), else the local trunk. `None` when no trunk can be named or resolved.
fn source(root: &Path, fetch: bool) -> Option<SshSource> {
    let trunk = crate::worktree::RepositoryIdentity::discover(root)
        .ok()
        .and_then(|identity| identity.trunk().branch.clone())?;
    let fetched = fetch.then(|| {
        let out = Command::new("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .arg("-C")
            .arg(root)
            .args(["fetch", "--quiet", "origin", &trunk])
            .output();
        match out {
            Ok(o) if o.status.success() => format!("fetched origin {trunk}"),
            Ok(o) => format!(
                "fetch failed, reading what is here: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ),
            Err(e) => format!("fetch did not run, reading what is here: {e}"),
        }
    });
    [
        format!("refs/remotes/origin/{trunk}"),
        format!("refs/heads/{trunk}"),
    ]
    .into_iter()
    .find_map(|reference| {
        let commit = git(root, &["rev-parse", "--verify", "--quiet", &reference])?;
        Some(SshSource {
            reference: reference
                .trim_start_matches("refs/remotes/")
                .trim_start_matches("refs/heads/")
                .to_string(),
            commit: commit.trim().to_string(),
            fetched: fetched.clone(),
        })
    })
}

/// The declared files at `commit`, by path.
fn at_commit(root: &Path, commit: &str) -> BTreeMap<String, String> {
    let listing =
        git(root, &["ls-tree", "-r", "--name-only", commit, "--", DIR]).unwrap_or_default();
    listing
        .lines()
        .filter(|p| declared(p))
        .filter_map(|p| {
            Some((
                p.to_string(),
                git(root, &["show", &format!("{commit}:{p}")])?,
            ))
        })
        .collect()
}

/// The declared files of the working tree, by path.
fn in_working_tree(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sub in ["keys", "hosts"] {
        let dir = root.join(DIR).join(sub);
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = format!("{DIR}/{sub}/{}", entry.file_name().to_string_lossy());
            if declared(&path) {
                if let Ok(text) = std::fs::read_to_string(entry.path()) {
                    out.insert(path, text);
                }
            }
        }
    }
    out
}

/// Each path whose working-tree copy differs from the trunk's, said as what merging it does.
fn pending(trunk: &BTreeMap<String, String>, work: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for (path, text) in work {
        match trunk.get(path) {
            None => out.push(format!("{path}: added here, not on the trunk")),
            Some(t) if t != text => out.push(format!("{path}: changed here, not on the trunk")),
            Some(_) => {}
        }
    }
    for path in trunk.keys().filter(|p| !work.contains_key(*p)) {
        out.push(format!("{path}: removed here, still on the trunk"));
    }
    out
}

/// This machine's private keys whose public half is one of `keys`, as `~/.ssh/<name>`.
fn identity_files(ssh: &Path, keys: &[SshKey]) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(ssh)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let private = name.strip_suffix(".pub")?.to_string();
            let text = std::fs::read_to_string(entry.path()).ok()?;
            let blob = text.split_whitespace().nth(1)?.to_string();
            (keys.iter().any(|k| k.blob == blob) && ssh.join(&private).is_file())
                .then(|| format!("~/.ssh/{private}"))
        })
        .collect();
    crate::order::canonical_strings(&mut out);
    out
}

/// The managed lines of `authorized_keys`.
fn authorized_lines(keys: &[SshKey]) -> Vec<String> {
    keys.iter().map(|k| k.line.clone()).collect()
}

/// The managed lines of `known_hosts`: every name and address of a node, once per host key.
fn known_lines(hosts: &[SshHost]) -> Vec<String> {
    let mut out = Vec::new();
    for h in hosts {
        let patterns: Vec<String> = std::iter::once(&h.name)
            .chain(&h.aliases)
            .chain(std::iter::once(&h.address))
            .chain(&h.addresses)
            .map(|p| {
                if h.port == 22 {
                    p.clone()
                } else {
                    format!("[{p}]:{}", h.port)
                }
            })
            .collect();
        for key in &h.keys {
            out.push(format!("{} {key}", patterns.join(",")));
        }
    }
    out
}

/// The generated client configuration: one `Host` block per node.
fn config_text(hosts: &[SshHost], identities: &[String]) -> String {
    let mut out = format!(
        "{BEGIN_LINE}\n# Rendered by `majordomus mesh ssh apply` from the trunk; rewritten whole on every apply.\n"
    );
    for h in hosts {
        let names: Vec<&str> = std::iter::once(h.name.as_str())
            .chain(h.aliases.iter().map(String::as_str))
            .collect();
        out.push_str(&format!(
            "Host {}\n    HostName {}\n",
            names.join(" "),
            h.address
        ));
        if let Some(user) = &h.user {
            out.push_str(&format!("    User {user}\n"));
        }
        if h.port != 22 {
            out.push_str(&format!("    Port {}\n", h.port));
        }
        if !identities.is_empty() {
            out.push_str("    IdentitiesOnly yes\n");
            for i in identities {
                out.push_str(&format!("    IdentityFile {i}\n"));
            }
        }
        out.push_str("    ConnectTimeout 20\n    ServerAliveInterval 15\n");
    }
    out.push_str(END);
    out.push('\n');
    out
}

/// `existing` with its managed block replaced by `block`, or the block added — at the top
/// when `top` (an `Include` must come before the first `Host`), else at the end. Refused
/// when the block is opened and never closed: what follows would be a guess.
fn splice(existing: &str, block: &[String], top: bool) -> Result<String, String> {
    let mut managed = vec![BEGIN_LINE.to_string()];
    managed.extend(block.iter().cloned());
    managed.push(END.to_string());
    let lines: Vec<&str> = existing.lines().collect();
    let begin = lines.iter().position(|l| l.starts_with(BEGIN));
    let end = lines.iter().position(|l| l.trim_end() == END);
    let out: Vec<String> = match (begin, end) {
        (Some(b), Some(e)) if b < e => {
            let mut out: Vec<String> = lines[..b].iter().map(|l| l.to_string()).collect();
            out.extend(managed);
            out.extend(lines[e + 1..].iter().map(|l| l.to_string()));
            out
        }
        (None, None) if top => {
            let mut out = managed;
            out.extend(lines.iter().map(|l| l.to_string()));
            out
        }
        (None, None) => {
            let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            out.extend(managed);
            out
        }
        _ => return Err("its managed block is opened and not closed; fix it by hand".into()),
    };
    Ok(out.join("\n") + "\n")
}

/// One file to bring to `wanted`.
struct Plan {
    role: &'static str,
    path: PathBuf,
    wanted: Result<String, String>,
    lines: usize,
}

impl Plan {
    fn state(&self) -> String {
        match (&self.wanted, std::fs::read_to_string(&self.path)) {
            (Err(why), _) => format!("refused: {why}"),
            (Ok(_), Err(_)) => "missing".into(),
            (Ok(w), Ok(have)) if *w == have => "current".into(),
            (Ok(_), Ok(_)) => "drifted".into(),
        }
    }
}

/// Write `text` over `path` through a sibling temporary file, keeping an existing file's
/// mode (a new one is `0600`), in a `0700` directory made when missing.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or(Path::new("."));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mode = std::fs::metadata(&target)
        .map(|m| m.permissions().mode() & 0o777)
        .unwrap_or(0o600);
    let tmp = dir.join(format!(
        ".{}.majordomus-{}",
        target.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&tmp, text)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
    std::fs::rename(&tmp, &target)
}

/// What the repository at `root` implies for the `~/.ssh` under `home`, compared, and with
/// `apply` written. `fetch` brings the trunk's remote-tracking branch current first.
pub(crate) fn run(root: &Path, home: &Path, fetch: bool, apply: bool) -> SshReport {
    let local: Vec<Ipv4Addr> = crate::mesh::address::interfaces()
        .into_iter()
        .map(|(_, ip)| ip)
        .collect();
    report(root, home, fetch, apply, &local)
}

fn report(root: &Path, home: &Path, fetch: bool, apply: bool, local: &[Ipv4Addr]) -> SshReport {
    let mut out = SshReport {
        mode: if apply { "apply" } else { "plan" }.into(),
        source: source(root, fetch),
        declared: false,
        keys: Vec::new(),
        hosts: Vec::new(),
        identity_files: Vec::new(),
        pending: Vec::new(),
        refused: Vec::new(),
        files: Vec::new(),
        verdict: String::new(),
        next: String::new(),
        ok: true,
    };
    let trunk = out
        .source
        .as_ref()
        .map(|s| at_commit(root, &s.commit))
        .unwrap_or_default();
    out.pending = pending(&trunk, &in_working_tree(root));
    out.declared = !trunk.is_empty();
    if !out.declared {
        out.verdict = match &out.source {
            None => "no trunk to read: SSH access is applied only from a committed trunk".into(),
            Some(s) => format!(
                "{} declares no SSH access ({DIR}); nothing here is managed",
                s.reference
            ),
        };
        out.ok = out.pending.is_empty();
        out.next = next(&out);
        return out;
    }
    for (path, text) in &trunk {
        let read = if path.ends_with(".pub") {
            read_key(path, text).map(|k| out.keys.push(k))
        } else {
            read_host(path, text, local).map(|h| out.hosts.push(h))
        };
        if let Err(why) = read {
            out.refused.push(why);
        }
    }
    let ssh = home.join(".ssh");
    out.identity_files = identity_files(&ssh, &out.keys);
    let config = config_text(&out.hosts, &out.identity_files);
    let mut plans = vec![
        Plan {
            role: "authorized_keys",
            path: ssh.join("authorized_keys"),
            lines: out.keys.len(),
            wanted: splice(
                &std::fs::read_to_string(ssh.join("authorized_keys")).unwrap_or_default(),
                &authorized_lines(&out.keys),
                false,
            ),
        },
        Plan {
            role: "known_hosts",
            path: ssh.join("known_hosts"),
            lines: known_lines(&out.hosts).len(),
            wanted: splice(
                &std::fs::read_to_string(ssh.join("known_hosts")).unwrap_or_default(),
                &known_lines(&out.hosts),
                false,
            ),
        },
        Plan {
            role: "config.d",
            path: ssh.join(CONFIG_FILE),
            lines: config.lines().count(),
            wanted: Ok(config),
        },
    ];
    plans.push(Plan {
        role: "config",
        path: ssh.join("config"),
        lines: 1,
        wanted: splice(
            &std::fs::read_to_string(ssh.join("config")).unwrap_or_default(),
            &[format!("Include {CONFIG_FILE}")],
            true,
        ),
    });
    for plan in &plans {
        let mut state = plan.state();
        if apply && matches!(state.as_str(), "missing" | "drifted") {
            if let Ok(text) = &plan.wanted {
                state = match write(&plan.path, text) {
                    Ok(()) => "written".into(),
                    Err(e) => format!("failed: {e}"),
                };
            }
        }
        out.files.push(SshFile {
            role: plan.role.into(),
            path: plan.path.display().to_string(),
            state,
            lines: plan.lines,
        });
    }
    let unsettled: Vec<&SshFile> = out
        .files
        .iter()
        .filter(|f| !matches!(f.state.as_str(), "current" | "written"))
        .collect();
    out.ok = out.refused.is_empty() && unsettled.is_empty();
    out.verdict = if out.ok {
        format!(
            "{} key(s) and {} host(s) from {} are in force here",
            out.keys.len(),
            out.hosts.len(),
            out.source
                .as_ref()
                .map(|s| s.reference.as_str())
                .unwrap_or("?")
        )
    } else if !out.refused.is_empty() {
        format!("{} declared file(s) refused (see above)", out.refused.len())
    } else {
        format!(
            "{} file(s) of ~/.ssh differ from the trunk: run `majordomus mesh ssh apply`",
            unsettled.len()
        )
    };
    out.next = next(&out);
    out
}

/// The step that moves a report on, named as a command where one does it.
fn next(r: &SshReport) -> String {
    if !r.pending.is_empty() {
        format!("commit {DIR} and merge it: every node's hourly hub update applies the trunk")
    } else if !r.declared {
        "declare this machine: `majordomus mesh ssh enrol`, then commit and merge".into()
    } else if !r.refused.is_empty() {
        "fix the refused files on a branch and merge them".into()
    } else if !r.ok {
        "`majordomus mesh ssh apply --fetch`".into()
    } else {
        "nothing: the hub's hourly update brings a merged change here (`majordomus mesh ssh apply --fetch` does it now)".into()
    }
}

/// What `enrol` found on this machine.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    /// The name the machine is dialled by.
    pub(crate) name: String,
    /// The address it is dialled at.
    pub(crate) address: String,
    /// Its other private addresses.
    pub(crate) addresses: Vec<String>,
    /// The login.
    pub(crate) user: String,
    /// Its mesh node id, when it has an identity.
    pub(crate) node: Option<String>,
    /// Its host public keys.
    pub(crate) host_keys: Vec<String>,
    /// The operator's public key to grant, with its label.
    pub(crate) key: Option<(String, String)>,
}

/// The answer of `mesh ssh enrol`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SshEnrolment {
    /// The files written, repository-relative, each with `written` or `unchanged`.
    pub(crate) files: Vec<String>,
    /// What to do next.
    pub(crate) next: String,
    /// Nothing was refused.
    pub(crate) ok: bool,
    /// Why not, when not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) refused: Option<String>,
}

/// The host file `facts` imply.
fn host_yaml(facts: &Facts) -> String {
    let mut out = format!(
        "schema: {HOST_SCHEMA}\n# written by `majordomus mesh ssh enrol` on this node; a merge to the trunk trusts it everywhere\nname: {}\n",
        facts.name
    );
    if let Some(node) = &facts.node {
        out.push_str(&format!("node: \"{node}\"\n"));
    }
    out.push_str(&format!("address: \"{}\"\n", facts.address));
    if !facts.addresses.is_empty() {
        out.push_str("addresses:\n");
        for a in &facts.addresses {
            out.push_str(&format!("  - \"{a}\"\n"));
        }
    }
    out.push_str(&format!("user: {}\nhost_keys:\n", facts.user));
    for k in &facts.host_keys {
        out.push_str(&format!("  - \"{k}\"\n"));
    }
    out
}

/// Write this machine's host file, and its operator key when it has one, into the working
/// tree at `root`. Each is checked as the trunk would read it before it is written.
pub(crate) fn enrol(root: &Path, facts: &Facts) -> SshEnrolment {
    let refuse = |why: String| SshEnrolment {
        files: Vec::new(),
        next: "nothing was written".into(),
        ok: false,
        refused: Some(why),
    };
    let host_path = format!("{DIR}/hosts/{}.yaml", facts.name);
    let host = host_yaml(facts);
    if let Err(why) = read_host(&host_path, &host, &[]) {
        return refuse(why);
    }
    let mut wanted = vec![(host_path, host)];
    if let Some((label, line)) = &facts.key {
        let path = format!("{DIR}/keys/{label}.pub");
        let text = format!("{}\n", line.trim());
        let blob = match read_key(&path, &text) {
            Ok(k) => k.blob,
            Err(why) => return refuse(why),
        };
        // a key declared under another label already grants: a second file is noise
        let elsewhere = in_working_tree(root).into_iter().any(|(p, t)| {
            p != path && p.ends_with(".pub") && t.split_whitespace().nth(1) == Some(&blob)
        });
        if !elsewhere {
            wanted.push((path, text));
        }
    }
    let mut files = Vec::new();
    for (path, text) in wanted {
        let full = root.join(&path);
        if std::fs::read_to_string(&full).ok().as_deref() == Some(text.as_str()) {
            files.push(format!("{path} unchanged"));
            continue;
        }
        let written = full
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&full, &text));
        match written {
            Ok(()) => files.push(format!("{path} written")),
            Err(e) => return refuse(format!("{path}: {e}")),
        }
    }
    SshEnrolment {
        files,
        next: format!(
            "commit {DIR} and merge it: every node's hourly hub update applies it, or run `majordomus mesh ssh apply` there"
        ),
        ok: true,
        refused: None,
    }
}

/// One command's first line of output, when it ran and succeeded.
fn first_line(program: &str, args: &[&str]) -> Option<String> {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(|l| l.trim().to_string())
        })
        .filter(|l| !l.is_empty())
}

/// Whether `ip` is an address another node may reach this one at.
fn reachable(ip: &Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private() || (a == 100 && (64..128).contains(&b))
}

/// This machine's facts, as `enrol` writes them: the tailnet's name and address when the
/// tailnet answers, else the host name and the first private address; the host keys under
/// `/etc/ssh`; and `key`, or the first default public key under `home`.
pub(crate) fn gather(home: &Path, name: Option<String>, key: Option<PathBuf>) -> Facts {
    let tail = first_line("tailscale", &["ip", "-4"]);
    let dns = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| {
            v.pointer("/Self/DNSName")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .and_then(|d| d.split('.').next().map(str::to_string))
        .filter(|d| !d.is_empty());
    let host = first_line("hostname", &["-s"]).map(|h| h.to_lowercase());
    let private: Vec<String> = crate::mesh::address::interfaces()
        .into_iter()
        .map(|(_, ip)| ip)
        .filter(reachable)
        .map(|ip| ip.to_string())
        .collect();
    let address = tail
        .or_else(|| private.first().cloned())
        .unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    let name = name.or(dns).or(host).unwrap_or_default();
    let host_keys: Vec<String> = ["ed25519", "ecdsa", "rsa"]
        .iter()
        .filter_map(|t| std::fs::read_to_string(format!("/etc/ssh/ssh_host_{t}_key.pub")).ok())
        .filter_map(|t| {
            let mut w = t.split_whitespace();
            Some(format!("{} {}", w.next()?, w.next()?))
        })
        .collect();
    let key = key
        .or_else(|| {
            ["id_ed25519.pub", "id_ecdsa.pub", "id_rsa.pub"]
                .iter()
                .map(|f| home.join(".ssh").join(f))
                .find(|p| p.is_file())
        })
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|line| (format!("{user}@{name}"), line));
    let node = crate::mesh::default_identity_path()
        .filter(|p| p.is_file())
        .and_then(|p| crate::mesh::NodeIdentity::load_or_create(&p).ok())
        .map(|i| i.public.display_name);
    Facts {
        addresses: private.into_iter().filter(|a| *a != address).collect(),
        name,
        address,
        user,
        node,
        host_keys,
        key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ed25519 public key's blob for `seed`: the length-prefixed type and 32 key bytes.
    fn key(seed: u8) -> String {
        let mut b = Vec::new();
        b.extend_from_slice(&11u32.to_be_bytes());
        b.extend_from_slice(b"ssh-ed25519");
        b.extend_from_slice(&32u32.to_be_bytes());
        b.extend_from_slice(&[seed; 32]);
        format!("ssh-ed25519 {}", crate::cockpit::base64(&b))
    }

    fn host(name: &str, address: &str, seed: u8) -> String {
        format!(
            "schema: mesh-ssh-host/v1\nname: {name}\naliases: [{name}-lan]\naddress: \"{address}\"\naddresses: [\"192.168.1.{seed}\"]\nuser: me\nhost_keys:\n  - \"{}\"\n",
            key(seed)
        )
    }

    /// A repository whose trunk, `master`, holds `files`; the working tree holds them too.
    fn repo(files: &[(&str, String)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .args(["-c", "user.email=t@t.invalid", "-c", "user.name=t"])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
        };
        git(&["init", "-q", "-b", "master"]);
        std::fs::write(dir.path().join("README.md"), "r\n").unwrap();
        for (path, text) in files {
            let full = dir.path().join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        git(&["add", "-A"]);
        git(&["commit", "-qm", "one"]);
        dir
    }

    #[test]
    fn base64_decodes_what_encodes_and_refuses_the_rest() {
        for raw in [&b"f"[..], b"fo", b"foo", b"foobar", &[0, 255, 7, 9]] {
            assert_eq!(unbase64(&crate::cockpit::base64(raw)).unwrap(), raw);
        }
        assert_eq!(unbase64(""), None);
        assert_eq!(unbase64("abc"), None);
        assert_eq!(unbase64("a=bc"), None);
        assert_eq!(unbase64("a==="), None);
        assert_eq!(unbase64("ab!c"), None);
    }

    #[test]
    fn a_key_is_checked_by_its_type_its_body_and_the_type_inside_it() {
        let (kind, _, fp) = parse_key(&format!("{} me@there", key(1))).unwrap();
        assert_eq!(kind, "ssh-ed25519");
        assert!(fp.starts_with("SHA256:") && !fp.ends_with('='), "{fp}");
        let opts = parse_key(&format!("command=\"x\" {}", key(1))).unwrap_err();
        assert!(opts.contains("options are not accepted"), "{opts}");
        assert_eq!(parse_key("ssh-ed25519").unwrap_err(), "the key has no body");
        assert!(parse_key("ssh-ed25519 !!!!")
            .unwrap_err()
            .contains("not base64"));
        let rsa_named = key(1).replace("ssh-ed25519 ", "ssh-rsa ");
        assert!(parse_key(&rsa_named)
            .unwrap_err()
            .contains("not a ssh-rsa key"));
    }

    #[test]
    fn names_logins_and_files_are_plain_or_refused() {
        assert!(plain("imac-4") && plain("100.1.2.3") && plain("fe80::1"));
        assert!(!plain("") && !plain("a b") && !plain("*") && !plain("x\nProxyCommand"));
        assert!(login("korczis") && !login("") && !login("a b"));
        assert!(declared(".ai/repo/mesh/ssh/keys/a.pub"));
        assert!(declared(".ai/repo/mesh/ssh/hosts/a.yaml"));
        assert!(!declared(".ai/repo/mesh/ssh/keys/x/a.pub"));
        assert!(!declared(".ai/repo/mesh/ssh/README.md"));
        assert!(!declared(".ai/repo/mesh/majordomus.yaml"));
        assert!(!declared(".ai/repo/mesh/sshx/keys/a.pub"));
    }

    #[test]
    fn a_key_file_declares_exactly_one_plain_labelled_key() {
        let k = read_key(
            ".ai/repo/mesh/ssh/keys/me.pub",
            &format!("# me\n{}\n", key(2)),
        )
        .unwrap();
        assert_eq!(k.label, "me");
        assert!(k.line.ends_with(" majordomus-mesh:me"));
        let two = format!("{}\n{}\n", key(2), key(3));
        assert!(read_key("k/me.pub", &two)
            .unwrap_err()
            .contains("holds 2 keys"));
        assert!(read_key("k/a b.pub", &key(2))
            .unwrap_err()
            .contains("not a plain label"));
        assert!(read_key("k/me.pub", "nope x").is_err());
    }

    #[test]
    fn a_host_file_is_refused_for_every_way_it_can_be_wrong() {
        let p = ".ai/repo/mesh/ssh/hosts/a.yaml";
        let ok = read_host(
            p,
            &host("a", "100.64.0.1", 4),
            &["192.168.1.4".parse().unwrap()],
        );
        let ok = ok.unwrap();
        assert!(ok.this_machine);
        assert_eq!(ok.port, 22);
        assert_eq!(ok.host_keys.len(), 1);
        let wrong = |text: String| read_host(p, &text, &[]).unwrap_err();
        assert!(wrong("[]".into()).contains("not a mesh-ssh-host/v1 host"));
        assert!(wrong(host("a", "1.2.3.4", 4).replace("/v1", "/v9")).contains("schema"));
        assert!(wrong(host("b", "1.2.3.4", 4)).contains("is not b.yaml"));
        assert!(wrong(host("a", "1.2.3.4 x", 4)).contains("not a plain name"));
        assert!(
            wrong(host("a", "1.2.3.4", 4).replace("user: me", "user: \"a b\"")).contains("login")
        );
        let keyless =
            format!("schema: {HOST_SCHEMA}\nname: a\naddress: \"1.2.3.4\"\nhost_keys: []\n");
        assert!(wrong(keyless).contains("no host key"));
        assert!(
            wrong(host("a", "1.2.3.4", 4).replace("ssh-ed25519 ", "ssh-dss ")).contains("type")
        );
        let extra = format!("{}surprise: 1\n", host("a", "1.2.3.4", 4));
        assert!(wrong(extra).contains("surprise"));
    }

    #[test]
    fn known_hosts_lists_every_name_and_a_port_other_than_22_is_bracketed() {
        let mut h = read_host("h/a.yaml", &host("a", "10.0.0.1", 5), &[]).unwrap();
        let lines = known_lines(std::slice::from_ref(&h));
        assert!(
            lines[0].starts_with("a,a-lan,10.0.0.1,192.168.1.5 ssh-ed25519 "),
            "{lines:?}"
        );
        h.port = 2222;
        let lines = known_lines(&[h.clone()]);
        assert!(lines[0].starts_with("[a]:2222,[a-lan]:2222,"), "{lines:?}");
        let config = config_text(&[h], &["~/.ssh/k".into()]);
        assert!(
            config.contains("Host a a-lan\n    HostName 10.0.0.1\n    User me\n    Port 2222\n")
        );
        assert!(config.contains("    IdentitiesOnly yes\n    IdentityFile ~/.ssh/k\n"));
        assert!(config.starts_with(BEGIN) && config.trim_end().ends_with(END));
    }

    #[test]
    fn the_managed_block_is_replaced_added_or_refused_and_nothing_else_moves() {
        let block = ["x".to_string()];
        let added = splice("mine\n", &block, false).unwrap();
        assert_eq!(added, format!("mine\n{BEGIN_LINE}\nx\n{END}\n"));
        let on_top = splice("Host *\n", &block, true).unwrap();
        assert!(on_top.starts_with(BEGIN_LINE) && on_top.ends_with("Host *\n"));
        let replaced = splice(&format!("a\n{added}b\n"), &["y".to_string()], false).unwrap();
        assert_eq!(replaced, format!("a\nmine\n{BEGIN_LINE}\ny\n{END}\nb\n"));
        let broken = format!("{BEGIN_LINE}\nx\n");
        assert!(splice(&broken, &block, false)
            .unwrap_err()
            .contains("not closed"));
    }

    #[test]
    fn a_repository_without_a_trunk_or_a_declaration_manages_nothing() {
        let home = tempfile::tempdir().unwrap();
        let nowhere = tempfile::tempdir().unwrap();
        let r = report(nowhere.path(), home.path(), false, true, &[]);
        assert!(r.source.is_none() && !r.declared && r.ok && r.files.is_empty());
        assert!(r.verdict.contains("no trunk"));
        let bare = repo(&[]);
        let r = report(bare.path(), home.path(), true, true, &[]);
        assert!(
            r.verdict.contains("declares no SSH access"),
            "{}",
            r.verdict
        );
        assert!(r.source.unwrap().fetched.unwrap().contains("fetch failed"));
        assert!(!home.path().join(".ssh").exists(), "nothing was written");
    }

    #[test]
    fn the_trunk_is_applied_the_working_tree_is_pending_and_a_second_apply_writes_nothing() {
        let repo = repo(&[
            (".ai/repo/mesh/ssh/keys/me.pub", format!("{} me\n", key(7))),
            (".ai/repo/mesh/ssh/hosts/a.yaml", host("a", "100.64.0.1", 8)),
            (
                ".ai/repo/mesh/ssh/hosts/bad.yaml",
                host("other", "100.64.0.2", 9),
            ),
        ]);
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(ssh.join("authorized_keys"), "ssh-ed25519 MINE own\n").unwrap();
        std::fs::write(ssh.join("config"), "Host *\n    User x\n").unwrap();
        std::fs::write(ssh.join("cluster"), "private").unwrap();
        std::fs::write(ssh.join("cluster.pub"), format!("{} c\n", key(7))).unwrap();
        std::fs::write(ssh.join("stray.pub"), "\n").unwrap();
        // a key added in the working tree only is pending, never applied
        std::fs::write(
            repo.path().join(".ai/repo/mesh/ssh/keys/new.pub"),
            format!("{}\n", key(10)),
        )
        .unwrap();
        std::fs::remove_file(repo.path().join(".ai/repo/mesh/ssh/hosts/bad.yaml")).unwrap();
        std::fs::write(repo.path().join(".ai/repo/mesh/ssh/hosts/a.yaml"), "x").unwrap();

        let plan = report(repo.path(), home.path(), false, false, &[]);
        assert_eq!(plan.source.as_ref().unwrap().reference, "master");
        assert!(plan.declared && !plan.ok);
        assert_eq!(plan.keys.len(), 1);
        assert_eq!(plan.hosts.len(), 1);
        assert_eq!(plan.refused.len(), 1, "{:?}", plan.refused);
        assert_eq!(plan.identity_files, ["~/.ssh/cluster"]);
        assert_eq!(plan.pending.len(), 3, "{:?}", plan.pending);
        let states: Vec<&str> = plan.files.iter().map(|f| f.state.as_str()).collect();
        assert_eq!(states, ["drifted", "missing", "missing", "drifted"]);
        assert!(plan.verdict.contains("refused"));

        let applied = report(repo.path(), home.path(), false, true, &[]);
        assert!(
            applied.files.iter().all(|f| f.state == "written"),
            "{:?}",
            applied.files
        );
        let auth = std::fs::read_to_string(ssh.join("authorized_keys")).unwrap();
        assert!(auth.starts_with("ssh-ed25519 MINE own\n") && auth.contains("majordomus-mesh:me"));
        assert!(!auth.contains(&key(10)), "the working tree grants nothing");
        let config = std::fs::read_to_string(ssh.join("config")).unwrap();
        assert!(
            config.starts_with(BEGIN_LINE) && config.contains("Include config.d/majordomus-mesh")
        );
        assert!(config.ends_with("Host *\n    User x\n"));
        let known = std::fs::read_to_string(ssh.join("known_hosts")).unwrap();
        assert!(known.contains("a,a-lan,100.64.0.1,192.168.1.8 ssh-ed25519 "));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(ssh.join("known_hosts"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);

        let again = report(repo.path(), home.path(), false, true, &[]);
        assert!(
            again.files.iter().all(|f| f.state == "current"),
            "{:?}",
            again.files
        );
    }

    #[test]
    fn a_clean_declaration_is_ok_and_a_broken_block_is_refused_without_writing() {
        let repo = repo(&[(".ai/repo/mesh/ssh/keys/me.pub", format!("{}\n", key(11)))]);
        let home = tempfile::tempdir().unwrap();
        let ok = report(repo.path(), home.path(), false, true, &[]);
        assert!(ok.ok, "{:?}", ok.files);
        assert!(
            ok.verdict.contains("1 key(s) and 0 host(s) from master"),
            "{}",
            ok.verdict
        );
        let clean = report(repo.path(), home.path(), false, false, &[]);
        assert!(clean.ok && clean.pending.is_empty());
        let auth = home.path().join(".ssh/authorized_keys");
        std::fs::write(&auth, format!("{BEGIN_LINE}\nhalf\n")).unwrap();
        let broken = report(repo.path(), home.path(), false, true, &[]);
        assert!(!broken.ok);
        assert!(
            broken.files[0].state.starts_with("refused"),
            "{:?}",
            broken.files
        );
        assert!(broken.verdict.contains("differ from the trunk"));
        assert_eq!(
            std::fs::read_to_string(&auth).unwrap(),
            format!("{BEGIN_LINE}\nhalf\n")
        );
    }

    #[test]
    fn a_failed_write_is_reported_as_failed() {
        let repo = repo(&[(".ai/repo/mesh/ssh/keys/me.pub", format!("{}\n", key(12)))]);
        let home = tempfile::tempdir().unwrap();
        // `.ssh` is a file: nothing under it can be written
        std::fs::write(home.path().join(".ssh"), "").unwrap();
        let r = report(repo.path(), home.path(), false, true, &[]);
        assert!(
            r.files.iter().all(|f| f.state.starts_with("failed")),
            "{:?}",
            r.files
        );
        assert!(!r.ok);
    }

    #[test]
    fn enrol_writes_a_host_and_a_key_once_and_refuses_what_the_trunk_would() {
        let repo = repo(&[]);
        let facts = Facts {
            name: "n1".into(),
            address: "100.64.0.9".into(),
            addresses: vec!["192.168.1.9".into()],
            user: "me".into(),
            node: Some("abcd1234".into()),
            host_keys: vec![key(20)],
            key: Some(("me@n1".into(), format!("{} me", key(21)))),
        };
        let first = enrol(repo.path(), &facts);
        assert!(
            first.ok && first.files.iter().all(|f| f.ends_with("written")),
            "{first:?}"
        );
        let text = std::fs::read_to_string(repo.path().join(".ai/repo/mesh/ssh/hosts/n1.yaml"));
        let host = read_host("hosts/n1.yaml", &text.unwrap(), &[]).unwrap();
        assert_eq!(host.node.as_deref(), Some("abcd1234"));
        assert_eq!(host.addresses, ["192.168.1.9"]);
        let again = enrol(repo.path(), &facts);
        assert!(
            again.files.iter().all(|f| f.ends_with("unchanged")),
            "{again:?}"
        );
        // the same key under another label is not declared twice
        let relabelled = Facts {
            key: Some(("other@n1".into(), key(21))),
            ..facts.clone()
        };
        let r = enrol(repo.path(), &relabelled);
        assert_eq!(r.files.len(), 1, "{r:?}");
        let bad_name = Facts {
            name: "a b".into(),
            ..facts.clone()
        };
        assert!(enrol(repo.path(), &bad_name).refused.is_some());
        let bad_key = Facts {
            key: Some(("me@n1".into(), "nope".into())),
            ..facts.clone()
        };
        assert!(enrol(repo.path(), &bad_key)
            .refused
            .unwrap()
            .contains("not a public key type"));
        let blocked = tempfile::tempdir().unwrap();
        std::fs::write(blocked.path().join(".ai"), "").unwrap();
        assert!(enrol(blocked.path(), &facts).refused.is_some());
    }

    #[test]
    fn gathered_facts_name_this_machine_and_a_given_key_is_read() {
        let home = tempfile::tempdir().unwrap();
        let pubkey = home.path().join("k.pub");
        std::fs::write(&pubkey, key(30)).unwrap();
        let facts = gather(home.path(), Some("given".into()), Some(pubkey));
        assert_eq!(facts.name, "given");
        assert_eq!(facts.key.unwrap().0, format!("{}@given", facts.user));
        let defaults = home.path().join(".ssh");
        std::fs::create_dir_all(&defaults).unwrap();
        std::fs::write(defaults.join("id_ed25519.pub"), key(31)).unwrap();
        assert!(gather(home.path(), None, None).key.is_some());
        assert!(reachable(&"100.100.1.1".parse().unwrap()));
        assert!(reachable(&"10.0.0.1".parse().unwrap()));
        assert!(!reachable(&"8.8.8.8".parse().unwrap()));
        assert!(first_line("git", &["--version"]).is_some());
        assert!(first_line("git", &["no-such-command"]).is_none());
    }

    #[test]
    fn each_state_names_its_next_step() {
        let repo = repo(&[(".ai/repo/mesh/ssh/hosts/x.yaml", "schema: nope\n".into())]);
        let home = tempfile::tempdir().unwrap();
        let refused = report(repo.path(), home.path(), false, false, &[]);
        assert!(
            refused.next.contains("fix the refused files"),
            "{}",
            refused.next
        );
        let none = repo_without();
        let r = report(none.path(), home.path(), false, false, &[]);
        assert!(r.next.contains("mesh ssh enrol"), "{}", r.next);
        let k = self::repo(&[(".ai/repo/mesh/ssh/keys/k.pub", key(40))]);
        let drift = report(k.path(), home.path(), false, false, &[]);
        assert_eq!(drift.next, "`majordomus mesh ssh apply --fetch`");
        report(k.path(), home.path(), false, true, &[]);
        let done = report(k.path(), home.path(), false, false, &[]);
        assert!(done.next.starts_with("nothing"), "{}", done.next);
    }

    fn repo_without() -> tempfile::TempDir {
        repo(&[])
    }

    /// Rule project.mesh-ssh-access-is-declared-once: every key and host file this
    /// repository declares is one `mesh::ssh` admits, and every node declares host keys.
    #[test]
    fn the_repositorys_own_declaration_is_admitted() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = in_working_tree(&root);
        for (path, text) in &files {
            if path.ends_with(".pub") {
                read_key(path, text).unwrap();
            } else {
                assert!(
                    !read_host(path, text, &[]).unwrap().keys.is_empty(),
                    "{path}"
                );
            }
        }
    }

    #[test]
    fn run_reads_this_machines_interfaces() {
        let home = tempfile::tempdir().unwrap();
        let nowhere = tempfile::tempdir().unwrap();
        assert!(run(nowhere.path(), home.path(), false, false).ok);
    }
}
