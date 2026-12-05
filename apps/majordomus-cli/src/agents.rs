//! The Claude Code agent roster, derived, and every reference to an agent type judged
//! against it (I5087).
//!
//! An orchestration prompt that names `feature-dev:code-reviewer` works only while the
//! `feature-dev` plugin is enabled. On 2026-12-05 the owner's `/orchestrate` command still
//! carried a hand-typed "enforced" registry of thirteen agent types; between 2026-08-17 and
//! 2026-09-09 nine of them had gone (their plugins disabled in `enabledPlugins`, still
//! installed in the plugin cache) and one, `Bash`, never was an agent type. Nothing compared
//! the list with what the client offers, so automatic agent selection stopped working and
//! nobody was told. This module is that comparison.
//!
//! The roster is what Claude Code itself would offer:
//!
//! - its built-in agent types ([`BUILTIN_AGENTS`], the one place they are written);
//! - every `~/.claude/agents/*.md` and `<repository>/.claude/agents/*.md` whose front
//!   matter carries `name` and `description` (a file without them is never loaded);
//! - the agents of every plugin enabled in `enabledPlugins` across the user's, the
//!   project's and the local settings, read from the install path `installed_plugins.json`
//!   records and named `<plugin>:<agent>`.
//!
//! Three findings refuse:
//!
//! - `agents.unknown_reference`: a command, skill or agent names an agent type the roster
//!   does not hold, outside a preference chain (`a` -> `b` on one line) that has a present
//!   member;
//! - `agents.no_front_matter`: an agent file Claude Code will never load;
//! - `agents.missing_path`: an agent that names this repository points at a path this
//!   checkout does not have.
//!
//! Reads files only; no build, no network, no process.
//!
//! ```
//! use majordomus_cli::agents;
//! let dir = tempfile::tempdir().unwrap();
//! let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
//! std::fs::create_dir_all(home.join(".claude/commands")).unwrap();
//! std::fs::create_dir_all(&repo).unwrap();
//! std::fs::write(
//!     home.join(".claude/commands/review.md"),
//!     "Launch it with `subagent_type: \"feature-dev:code-reviewer\"`.\n",
//! )
//! .unwrap();
//! let report = agents::check(Some(&home), &repo);
//! assert!(!report.passes);
//! assert_eq!(report.findings[0].subject, "feature-dev:code-reviewer");
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The schema of [`AgentReport`].
pub const SCHEMA: &str = "agent-roster/v1";

/// The client release the built-in list was read from.
pub const VERIFIED_AGAINST: &str = "Claude Code 2.1";

/// Claude Code's built-in agent types. This list tracks the client: when Claude Code adds,
/// renames or drops a built-in, it changes here and nowhere else. `fork` is the Agent
/// tool's own word for a copy of the calling conversation.
pub const BUILTIN_AGENTS: &[&str] = &[
    "general-purpose",
    "Explore",
    "Plan",
    "statusline-setup",
    "claude-code-guide",
    "claude",
    "web-fetch",
    "fork",
];

/// The repository directories an agent's path may point into and be judged.
const JUDGED_ROOTS: &[&str] = &[
    ".ai/", ".claude/", "apps/", "bin/", "docs/", "lib/", "scripts/", "share/", "site/",
];

/// How deep a scanned directory is walked.
const MAX_DEPTH: usize = 8;

/// Where an agent type of the roster comes from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AgentSource {
    /// Built into the client.
    Builtin,
    /// A file under `~/.claude/agents/`.
    User,
    /// A file under the repository's `.claude/agents/`.
    Project,
    /// An agent of an enabled plugin.
    Plugin,
}

/// One agent type the client offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RosterAgent {
    /// The name the Agent tool takes as `subagent_type`.
    pub name: String,
    /// Where it comes from.
    pub source: AgentSource,
    /// The file that declares it; absent for a built-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// A plugin that is installed but not enabled, with the agents it would add: why a name
/// the owner remembers is not in the roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DisabledPlugin {
    /// `<plugin>@<marketplace>`, as `enabledPlugins` keys it.
    pub plugin: String,
    /// The agent types it would add, `<plugin>:<agent>`.
    pub agents: Vec<String>,
}

/// What a finding is about.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum FindingCode {
    /// A reference to an agent type the roster does not hold.
    #[serde(rename = "agents.unknown_reference")]
    UnknownReference,
    /// An agent file the client never loads.
    #[serde(rename = "agents.no_front_matter")]
    NoFrontMatter,
    /// An agent that points at a path this checkout does not have.
    #[serde(rename = "agents.missing_path")]
    MissingPath,
}

impl FindingCode {
    /// The code as it is written in the report.
    ///
    /// ```
    /// use majordomus_cli::agents::FindingCode;
    /// assert_eq!(FindingCode::UnknownReference.as_str(), "agents.unknown_reference");
    /// assert_eq!(FindingCode::NoFrontMatter.as_str(), "agents.no_front_matter");
    /// assert_eq!(FindingCode::MissingPath.as_str(), "agents.missing_path");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            FindingCode::UnknownReference => "agents.unknown_reference",
            FindingCode::NoFrontMatter => "agents.no_front_matter",
            FindingCode::MissingPath => "agents.missing_path",
        }
    }
}

/// One finding: where, about what, why, and what to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentFinding {
    /// What the finding is about.
    pub code: FindingCode,
    /// The file, `~/`-relative under the home directory, repository-relative inside it.
    pub path: String,
    /// The line, from 1, when the finding is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// The agent type or the path the finding names.
    pub subject: String,
    /// Why it is a finding.
    pub reason: String,
    /// What to do about it.
    pub remedy: String,
}

/// The roster and every finding: what `majordomus agents check` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentReport {
    /// [`SCHEMA`].
    pub schema: String,
    /// [`VERIFIED_AGAINST`].
    pub verified_against: String,
    /// Whether a home directory was read; without one only the built-ins and the
    /// repository's own files are judged.
    pub home_read: bool,
    /// Every agent type the client offers, by source then name.
    pub roster: Vec<RosterAgent>,
    /// Plugins installed but not enabled, with the agents they would add.
    pub disabled: Vec<DisabledPlugin>,
    /// How many files were scanned for references.
    pub scanned: usize,
    /// Every finding, by path, line and subject.
    pub findings: Vec<AgentFinding>,
    /// `true` when nothing was found.
    pub passes: bool,
}

/// Derive the roster for `home` (the user's home directory, when there is one) and the
/// repository at `repo`, and judge every reference against it.
pub fn check(home: Option<&Path>, repo: &Path) -> AgentReport {
    let shown = Shown { home, repo };
    let mut findings = Vec::new();
    let mut roster: Vec<RosterAgent> = BUILTIN_AGENTS
        .iter()
        .map(|name| RosterAgent {
            name: (*name).to_string(),
            source: AgentSource::Builtin,
            path: None,
        })
        .collect();

    // agent files: the user's, then the project's
    let mut loaded: Vec<(PathBuf, String)> = Vec::new();
    let mut dirs: Vec<(PathBuf, AgentSource)> = Vec::new();
    if let Some(home) = home {
        dirs.push((home.join(".claude/agents"), AgentSource::User));
    }
    dirs.push((repo.join(".claude/agents"), AgentSource::Project));
    for (dir, source) in &dirs {
        for file in markdown_files(dir, 1) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            match front_matter_identity(&text) {
                Some(name) => {
                    roster.push(RosterAgent {
                        name,
                        source: *source,
                        path: Some(shown.path(&file)),
                    });
                    loaded.push((file, text));
                }
                None => findings.push(AgentFinding {
                    code: FindingCode::NoFrontMatter,
                    path: shown.path(&file),
                    line: None,
                    subject: stem(&file),
                    reason: "has no front matter carrying `name` and `description`, so Claude \
                             Code never loads it as an agent"
                        .into(),
                    remedy: "add the front matter, or delete the file when nothing uses it".into(),
                }),
            }
        }
    }

    // plugins: enabled ones join the roster, installed but disabled ones explain absences
    let enabled = enabled_plugins(home, repo);
    let mut disabled = Vec::new();
    let mut disabled_agents: BTreeMap<String, String> = BTreeMap::new();
    if let Some(home) = home {
        for (key, dir) in installed_plugins(home) {
            let plugin = key.split('@').next().unwrap_or(&key).to_string();
            let agents: Vec<(String, PathBuf)> = markdown_files(&dir.join("agents"), 1)
                .into_iter()
                .map(|file| {
                    let text = std::fs::read_to_string(&file).unwrap_or_default();
                    let name = front_matter_identity(&text).unwrap_or_else(|| stem(&file));
                    (format!("{plugin}:{name}"), file)
                })
                .collect();
            if agents.is_empty() {
                continue;
            }
            if enabled.get(&key).copied().unwrap_or(false) {
                for (name, file) in agents {
                    roster.push(RosterAgent {
                        name,
                        source: AgentSource::Plugin,
                        path: Some(shown.path(&file)),
                    });
                }
            } else {
                for (name, _) in &agents {
                    disabled_agents.insert(name.clone(), key.clone());
                }
                disabled.push(DisabledPlugin {
                    plugin: key.clone(),
                    agents: agents.into_iter().map(|(name, _)| name).collect(),
                });
            }
        }
    }
    roster.sort_by(|a, b| (a.source, &a.name).cmp(&(b.source, &b.name)));
    roster.dedup_by(|a, b| a.name == b.name);
    let names: BTreeSet<&str> = roster.iter().map(|a| a.name.as_str()).collect();

    // references: every command, skill and loaded agent
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        roots.push(home.join(".claude/commands"));
        roots.push(home.join(".claude/skills"));
    }
    roots.push(repo.join(".claude/commands"));
    roots.push(repo.join(".claude/skills"));
    roots.push(repo.join(".ai/repo/skills"));
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    for root in &roots {
        for file in markdown_files(root, MAX_DEPTH) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            files.push((file, text));
        }
    }
    files.extend(loaded.iter().cloned());
    let scanned = files.len();
    for (file, text) in &files {
        for (line, subject) in unknown_references(text, &names, &disabled_agents) {
            let (reason, remedy) = match disabled_agents.get(&subject) {
                Some(plugin) => (
                    format!(
                        "names `{subject}`, an agent of {plugin}, which is installed but not \
                         enabled in enabledPlugins"
                    ),
                    "enable the plugin, or route by role with a fallback the roster has \
                     (a preference chain on one line: `preferred` -> `fallback`)"
                        .to_string(),
                ),
                None => (
                    format!(
                        "names `{subject}`, which no built-in, agent file or enabled plugin \
                         provides"
                    ),
                    "name an agent type of the roster (majordomus agents check lists it), or \
                     route by role with a fallback the roster has"
                        .to_string(),
                ),
            };
            findings.push(AgentFinding {
                code: FindingCode::UnknownReference,
                path: shown.path(file),
                line: Some(line),
                subject,
                reason,
                remedy,
            });
        }
    }

    // paths a loaded agent of this repository points at
    let repo_names = repository_names(repo);
    for (file, text) in &loaded {
        let ours = file.starts_with(repo) || repo_names.iter().any(|n| text.contains(n.as_str()));
        if !ours {
            continue;
        }
        for (line, path) in judged_paths(text) {
            if !repo.join(&path).exists() {
                findings.push(AgentFinding {
                    code: FindingCode::MissingPath,
                    path: shown.path(file),
                    line: Some(line),
                    subject: path.clone(),
                    reason: format!("points at `{path}`, which this checkout does not have"),
                    remedy: "land the path on the trunk, or point the agent at what the trunk has"
                        .into(),
                });
            }
        }
    }

    findings.sort_by(|a, b| (&a.path, a.line, &a.subject).cmp(&(&b.path, b.line, &b.subject)));
    findings.dedup();
    AgentReport {
        schema: SCHEMA.into(),
        verified_against: VERIFIED_AGAINST.into(),
        home_read: home.is_some(),
        roster,
        disabled,
        scanned,
        passes: findings.is_empty(),
        findings,
    }
}

/// How a path is shown: `~/`-relative under the home directory, repository-relative inside
/// the repository, whole elsewhere.
struct Shown<'a> {
    home: Option<&'a Path>,
    repo: &'a Path,
}

impl Shown<'_> {
    fn path(&self, file: &Path) -> String {
        if let Ok(rel) = file.strip_prefix(self.repo) {
            return rel.display().to_string();
        }
        if let Some(rel) = self.home.and_then(|h| file.strip_prefix(h).ok()) {
            return format!("~/{}", rel.display());
        }
        file.display().to_string()
    }
}

/// The file's name without `.md`.
fn stem(file: &Path) -> String {
    file.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Every `*.md` file under `dir`, `depth` levels deep at most, in path order. Hidden
/// directories (`.trash`, `.git`) and symbolic links to directories are not entered.
fn markdown_files(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, depth, &mut out);
    out.sort();
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !name.starts_with('.') {
                walk(&path, depth - 1, out);
            }
        } else if name.ends_with(".md") && path.is_file() {
            out.push(path);
        }
    }
}

/// The agent's `name` when its front matter carries a non-empty `name` and `description`.
///
/// ```
/// use majordomus_cli::agents::front_matter_identity;
/// let agent = "---\nname: mesh-monitor\ndescription: Draws the mesh.\ntools: Bash\n---\nbody\n";
/// assert_eq!(front_matter_identity(agent).as_deref(), Some("mesh-monitor"));
/// assert_eq!(front_matter_identity("# Evolution Orchestrator\n"), None);
/// assert_eq!(front_matter_identity("---\nname: x\n---\n"), None, "no description");
/// ```
pub fn front_matter_identity(text: &str) -> Option<String> {
    let front = crate::metadata::frontmatter::split(text).ok()?.front?;
    let value = |key: &str| {
        front.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?.strip_prefix(':')?;
            let v = rest.trim().trim_matches(['"', '\'']).trim();
            (!v.is_empty()).then(|| v.to_string())
        })
    };
    let name = value("name")?;
    value("description")?;
    Some(name)
}

/// The value of every `enabledPlugins` entry, the user's settings first and the project's
/// local settings last, a later file overriding an earlier one.
fn enabled_plugins(home: Option<&Path>, repo: &Path) -> BTreeMap<String, bool> {
    let mut files = Vec::new();
    if let Some(home) = home {
        files.push(home.join(".claude/settings.json"));
        files.push(home.join(".claude/settings.local.json"));
    }
    files.push(repo.join(".claude/settings.json"));
    files.push(repo.join(".claude/settings.local.json"));
    let mut out = BTreeMap::new();
    for file in files {
        let Some(doc) = read_json(&file) else {
            continue;
        };
        if let Some(map) = doc.get("enabledPlugins").and_then(|v| v.as_object()) {
            for (key, value) in map {
                out.insert(key.clone(), value.as_bool().unwrap_or(false));
            }
        }
    }
    out
}

/// Every installed plugin, `<plugin>@<marketplace>`, with its install directory: the
/// `installPath` `installed_plugins.json` records, else the cache directory of its
/// recorded version.
fn installed_plugins(home: &Path) -> Vec<(String, PathBuf)> {
    let plugins = home.join(".claude/plugins");
    let Some(doc) = read_json(&plugins.join("installed_plugins.json")) else {
        return Vec::new();
    };
    let Some(map) = doc
        .get("plugins")
        .and_then(|v| v.as_object())
        .or_else(|| doc.as_object())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, installs) in map {
        let Some(install) = installs.as_array().and_then(|a| a.first()) else {
            continue;
        };
        let dir = match install.get("installPath").and_then(|v| v.as_str()) {
            Some(path) => PathBuf::from(path),
            None => {
                let (plugin, market) = key.split_once('@').unwrap_or((key.as_str(), ""));
                let version = install
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                plugins
                    .join("cache")
                    .join(market)
                    .join(plugin)
                    .join(version)
            }
        };
        out.push((key.clone(), dir));
    }
    out
}

fn read_json(file: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Whether a token has the shape of an agent type: `name` or `plugin:name`.
fn agent_shaped(token: &str) -> bool {
    let mut parts = token.splitn(2, ':');
    let word = |w: &str| {
        !w.is_empty()
            && w.len() <= 64
            && w.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    parts.next().is_some_and(word) && parts.next().is_none_or(word)
}

/// The text between each pair of backticks on a line.
fn backticked(line: &str) -> Vec<&str> {
    line.split('`').skip(1).step_by(2).collect()
}

/// The names `subagent_type` is given on a line: `subagent_type: "x"`, `subagent_type="x"`,
/// and `subagent_type: x` as a key opening the line. A mention with no `:` or `=` after it,
/// and an unquoted value in prose, give nothing.
fn assigned(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("subagent_type") {
        rest = &rest[at + "subagent_type".len()..];
        let after = rest.trim_start_matches(['"', '\'', '`']);
        let Some(value) = after
            .trim_start()
            .strip_prefix(':')
            .or_else(|| after.trim_start().strip_prefix('='))
        else {
            continue;
        };
        let value = value.trim_start();
        let quoted = value.starts_with(['"', '\'', '`']);
        // an unquoted value counts only as a key at the start of a line (`subagent_type: x`
        // in YAML), never in prose (`subagent_type: the agent to use`)
        if !quoted && !line.trim_start().starts_with("subagent_type") {
            continue;
        }
        let value = value.trim_start_matches(['"', '\'', '`']);
        let name: String = value
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
            .collect();
        if agent_shaped(&name) {
            out.push(name);
        }
    }
    out
}

/// Every agent type a text names that the roster does not hold, with its line.
///
/// A reference is a name given to `subagent_type`; on a line that mentions `subagent_type`,
/// every backticked agent-shaped word; and anywhere, a backticked `plugin:agent` of an
/// installed plugin. A line that is a preference chain (`a` -> `b`) is satisfied by any
/// member the roster holds.
fn unknown_references(
    text: &str,
    roster: &BTreeSet<&str>,
    disabled: &BTreeMap<String, String>,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let mut refs: Vec<String> = assigned(line);
        if !fenced {
            let mentions = line.contains("subagent_type");
            for token in backticked(line) {
                let token = token.trim();
                if token == "subagent_type" || !agent_shaped(token) {
                    continue;
                }
                let plugin_agent =
                    token.contains(':') && (disabled.contains_key(token) || roster.contains(token));
                if mentions || plugin_agent {
                    refs.push(token.to_string());
                }
            }
        }
        if refs.is_empty() {
            continue;
        }
        let chain = line.contains("->") || line.contains('→');
        if chain
            && backticked(line)
                .into_iter()
                .chain(refs.iter().map(String::as_str))
                .any(|member| roster.contains(member.trim()))
        {
            continue;
        }
        let mut seen = BTreeSet::new();
        for r in refs {
            if !roster.contains(r.as_str()) && seen.insert(r.clone()) {
                out.push((index + 1, r));
            }
        }
    }
    out
}

/// The repository paths an agent's text points at, backticked, with their lines: the first
/// word of a backticked span that starts in a judged directory.
fn judged_paths(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        for span in backticked(line) {
            let Some(word) = span.split_whitespace().next() else {
                continue;
            };
            let word = word.trim_end_matches([',', '.', ';', ')']);
            if JUDGED_ROOTS.iter().any(|root| word.starts_with(root))
                && !word.contains(['*', '<', '>', '$', '{'])
            {
                out.push((index + 1, word.to_string()));
            }
        }
    }
    out
}

/// The names this repository is known by: its directory's, and the primary checkout's when
/// this is a linked worktree (`.git` is a file naming `<primary>/.git/worktrees/<name>`).
fn repository_names(repo: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(name) = repo.file_name() {
        names.push(name.to_string_lossy().into_owned());
    }
    if let Ok(git) = std::fs::read_to_string(repo.join(".git")) {
        if let Some(dir) = git.trim().strip_prefix("gitdir:") {
            if let Some((primary, _)) = dir.trim().split_once("/.git/") {
                if let Some(name) = Path::new(primary).file_name() {
                    names.push(name.to_string_lossy().into_owned());
                }
            }
        }
    }
    names.retain(|n| !n.is_empty());
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _dir: tempfile::TempDir,
        home: PathBuf,
        repo: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let repo = dir.path().join("prismatic-majordomus");
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        Fixture {
            _dir: dir,
            home,
            repo,
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A plugin installed in the cache with two agents, recorded in installed_plugins.json,
    /// and its enabledPlugins entry set to `enabled`.
    fn plugin(f: &Fixture, enabled: bool) {
        let dir = f
            .home
            .join(".claude/plugins/cache/official/feature-dev/1.0.1");
        write(
            &dir.join("agents/code-reviewer.md"),
            "---\nname: code-reviewer\ndescription: Reviews code.\n---\n",
        );
        write(
            &dir.join("agents/code-explorer.md"),
            "no front matter: named by its file\n",
        );
        write(
            &f.home.join(".claude/plugins/installed_plugins.json"),
            &format!(
                "{{\"version\":2,\"plugins\":{{\"feature-dev@official\":[{{\"installPath\":{:?},\"version\":\"1.0.1\"}}]}}}}",
                dir.display().to_string()
            ),
        );
        write(
            &f.home.join(".claude/settings.json"),
            &format!("{{\"enabledPlugins\":{{\"feature-dev@official\":{enabled}}}}}"),
        );
    }

    /// The regression of 2026-12-05: a command names feature-dev:code-reviewer while the
    /// plugin is installed and disabled. The finding names the plugin and the reason.
    #[test]
    fn a_disabled_plugins_agent_is_refused_and_named() {
        let f = fixture();
        plugin(&f, false);
        write(
            &f.home.join(".claude/commands/orchestrate.md"),
            "| Code Review | `feature-dev:code-reviewer` | bugs |\n\
             2. **Use Task tool with valid `subagent_type`** - one of: `general-purpose`, `Explore`, `Bash`\n",
        );
        let report = check(Some(&f.home), &f.repo);
        assert!(!report.passes);
        assert!(report.home_read);
        let subjects: Vec<(&str, Option<usize>)> = report
            .findings
            .iter()
            .map(|x| (x.subject.as_str(), x.line))
            .collect();
        assert_eq!(
            subjects,
            [("feature-dev:code-reviewer", Some(1)), ("Bash", Some(2))]
        );
        let first = &report.findings[0];
        assert_eq!(first.code, FindingCode::UnknownReference);
        assert_eq!(first.path, "~/.claude/commands/orchestrate.md");
        assert!(
            first.reason.contains("feature-dev@official"),
            "{}",
            first.reason
        );
        assert!(first.reason.contains("not enabled"), "{}", first.reason);
        assert!(report.findings[1].reason.contains("no built-in"));
        assert_eq!(report.disabled.len(), 1);
        assert_eq!(
            report.disabled[0].agents,
            ["feature-dev:code-explorer", "feature-dev:code-reviewer"]
        );
        assert!(!report
            .roster
            .iter()
            .any(|a| a.source == AgentSource::Plugin));
    }

    /// The same command passes once the plugin is enabled: its agents join the roster.
    #[test]
    fn an_enabled_plugins_agents_join_the_roster() {
        let f = fixture();
        plugin(&f, true);
        write(
            &f.home.join(".claude/commands/review.md"),
            "Use `feature-dev:code-reviewer`, then subagent_type=\"feature-dev:code-explorer\".\n",
        );
        let report = check(Some(&f.home), &f.repo);
        assert!(report.passes, "{:?}", report.findings);
        assert!(report.disabled.is_empty());
        let plugins: Vec<&str> = report
            .roster
            .iter()
            .filter(|a| a.source == AgentSource::Plugin)
            .map(|a| a.name.as_str())
            .collect();
        assert_eq!(
            plugins,
            ["feature-dev:code-explorer", "feature-dev:code-reviewer"]
        );
        assert_eq!(report.scanned, 1);
    }

    /// The project's local settings override the user's: a plugin the user enabled and the
    /// project disabled is absent.
    #[test]
    fn the_projects_settings_override_the_users() {
        let f = fixture();
        plugin(&f, true);
        write(
            &f.repo.join(".claude/settings.local.json"),
            "{\"enabledPlugins\":{\"feature-dev@official\":false}}",
        );
        write(&f.repo.join(".claude/settings.json"), "not json");
        let report = check(Some(&f.home), &f.repo);
        assert_eq!(report.disabled.len(), 1);
    }

    /// A preference chain is satisfied by a present member; the same names off a chain are
    /// refused.
    #[test]
    fn a_chain_with_a_present_member_passes() {
        let f = fixture();
        plugin(&f, false);
        write(
            &f.repo.join(".ai/repo/skills/review/SKILL.md"),
            "| Review | `feature-dev:code-reviewer` -> `general-purpose` |\n\
             | Tests | `pr-review-toolkit:pr-test-analyzer` → `feature-dev:code-reviewer` |\n",
        );
        let report = check(Some(&f.home), &f.repo);
        let subjects: Vec<&str> = report.findings.iter().map(|x| x.subject.as_str()).collect();
        // line 2's chain has no present member; its unknown plugin word is not a reference
        // (no such installed plugin), its disabled one is
        assert_eq!(subjects, ["feature-dev:code-reviewer"]);
        assert_eq!(report.findings[0].line, Some(2));
        assert_eq!(report.findings[0].path, ".ai/repo/skills/review/SKILL.md");
    }

    /// Fenced blocks give only explicit assignments; a mention without `:` or `=`, a
    /// placeholder and a hidden directory give nothing.
    #[test]
    fn only_assignments_count_inside_a_fence() {
        let f = fixture();
        write(
            &f.repo.join(".claude/skills/x/SKILL.md"),
            "```\nTask(subagent_type=\"general-purpose\")\nAgents: `nonexistent:agent` with real subagent_type values\nsubagent_type: \"missing-agent\"\nsubagent_type=\"<name>\"\n```\nUse subagent_type= then a name, or subagent_type: the agent you want.\n",
        );
        write(
            &f.home.join(".claude/skills/.trash/old/SKILL.md"),
            "subagent_type: \"gone-agent\"\n",
        );
        let report = check(Some(&f.home), &f.repo);
        let subjects: Vec<&str> = report.findings.iter().map(|x| x.subject.as_str()).collect();
        assert_eq!(subjects, ["missing-agent"]);
        assert_eq!(report.findings[0].line, Some(4));
        assert_eq!(report.scanned, 1);
    }

    /// An agent file without front matter is never loaded: it is a finding, it is not in
    /// the roster, and its text is not scanned.
    #[test]
    fn an_agent_without_front_matter_is_refused() {
        let f = fixture();
        write(
            &f.home.join(".claude/agents/sig-nihl.md"),
            "# Sig Nihl\nUse `subagent_type: supreme-commander`.\n",
        );
        write(
            &f.home.join(".claude/agents/helper.md"),
            "---\nname: helper\ndescription: \"Helps.\"\n---\nbody\n",
        );
        write(
            &f.repo.join(".claude/agents/local.md"),
            "---\nname: local-agent\ndescription: Local.\n---\nDelegate with subagent_type: \"helper\".\n",
        );
        let report = check(Some(&f.home), &f.repo);
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        let finding = &report.findings[0];
        assert_eq!(finding.code, FindingCode::NoFrontMatter);
        assert_eq!(finding.subject, "sig-nihl");
        assert_eq!(finding.line, None);
        let sources: Vec<(&str, AgentSource)> = report
            .roster
            .iter()
            .filter(|a| a.source != AgentSource::Builtin)
            .map(|a| (a.name.as_str(), a.source))
            .collect();
        assert_eq!(
            sources,
            [
                ("helper", AgentSource::User),
                ("local-agent", AgentSource::Project)
            ]
        );
        assert_eq!(report.roster[0].path, None);
    }

    /// An agent that names this repository and points at a path the checkout lacks is
    /// refused; one the checkout has, and an agent of another repository, are not.
    #[test]
    fn an_agent_of_this_repository_pointing_at_a_missing_path_is_refused() {
        let f = fixture();
        write(&f.repo.join("scripts/present"), "#!/bin/sh\n");
        write(
            &f.home.join(".claude/agents/mesh-monitor.md"),
            "---\nname: mesh-monitor\ndescription: Draws the mesh.\n---\n\
             Read `.ai/repo/skills/mesh-monitor/SKILL.md` in the prismatic-majordomus checkout.\n\
             Run `scripts/mesh-monitor --diff-colour`, then `scripts/present`, never `scripts/*`.\n",
        );
        write(
            &f.home.join(".claude/agents/other.md"),
            "---\nname: other\ndescription: Another repository's.\n---\nRun `scripts/elsewhere`.\n",
        );
        let report = check(Some(&f.home), &f.repo);
        let missing: Vec<(&str, Option<usize>)> = report
            .findings
            .iter()
            .map(|x| (x.subject.as_str(), x.line))
            .collect();
        assert_eq!(
            missing,
            [
                (".ai/repo/skills/mesh-monitor/SKILL.md", Some(5)),
                ("scripts/mesh-monitor", Some(6))
            ]
        );
        assert!(report
            .findings
            .iter()
            .all(|x| x.code == FindingCode::MissingPath));
    }

    /// A symbolic link to an agent file is judged by its target: a target with front matter
    /// joins the roster, one without is refused (the prismatic-platform linter's
    /// `find -type f` skipped links and missed both).
    #[cfg(unix)]
    #[test]
    fn a_linked_agent_file_is_judged_by_its_target() {
        let f = fixture();
        write(
            &f.repo.join("agents-src/good.md"),
            "---\nname: linked-good\ndescription: Linked.\n---\n",
        );
        write(&f.repo.join("agents-src/bad.md"), "# no front matter\n");
        std::fs::create_dir_all(f.home.join(".claude/agents")).unwrap();
        for name in ["good", "bad"] {
            std::os::unix::fs::symlink(
                f.repo.join(format!("agents-src/{name}.md")),
                f.home.join(format!(".claude/agents/{name}.md")),
            )
            .unwrap();
        }
        let report = check(Some(&f.home), &f.repo);
        assert!(report.roster.iter().any(|a| a.name == "linked-good"));
        let refused: Vec<(&str, FindingCode)> = report
            .findings
            .iter()
            .map(|x| (x.subject.as_str(), x.code))
            .collect();
        assert_eq!(refused, [("bad", FindingCode::NoFrontMatter)]);
    }

    /// A linked worktree knows its primary checkout's name from `.git`.
    #[test]
    fn a_worktree_is_known_by_its_primarys_name() {
        let f = fixture();
        let wt = f.repo.parent().unwrap().join("wt-branch");
        write(
            &wt.join(".git"),
            "gitdir: /x/prismatic-majordomus/.git/worktrees/wt-branch\n",
        );
        assert_eq!(repository_names(&wt), ["wt-branch", "prismatic-majordomus"]);
        assert_eq!(repository_names(&f.repo), ["prismatic-majordomus"]);
    }

    /// Without a home directory only the built-ins and the repository are judged, and a
    /// path outside both is shown whole.
    #[test]
    fn without_a_home_only_the_builtins_and_the_repository_count() {
        let f = fixture();
        write(
            &f.repo.join(".claude/commands/go.md"),
            "subagent_type: \"Explore\"\n",
        );
        let report = check(None, &f.repo);
        assert!(report.passes);
        assert!(!report.home_read);
        assert_eq!(report.roster.len(), BUILTIN_AGENTS.len());
        assert_eq!(report.schema, SCHEMA);
        let shown = Shown {
            home: None,
            repo: &f.repo,
        };
        assert_eq!(shown.path(Path::new("/elsewhere/x.md")), "/elsewhere/x.md");
    }

    /// A plugin record without an install path resolves to the cache directory of its
    /// version; malformed records and a plugin without agents add nothing.
    #[test]
    fn a_plugin_without_an_install_path_resolves_to_its_cache_directory() {
        let f = fixture();
        let dir = f
            .home
            .join(".claude/plugins/cache/official/pr-review-toolkit/1.0.1");
        write(
            &dir.join("agents/silent-failure-hunter.md"),
            "---\nname: silent-failure-hunter\ndescription: Hunts.\n---\n",
        );
        write(
            &f.home.join(".claude/plugins/installed_plugins.json"),
            "{\"pr-review-toolkit@official\":[{\"version\":\"1.0.1\"}],\"broken@official\":{},\"empty@official\":[{\"installPath\":\"/nowhere\"}]}",
        );
        write(
            &f.home.join(".claude/settings.json"),
            "{\"enabledPlugins\":{\"pr-review-toolkit@official\":true,\"empty@official\":\"yes\"}}",
        );
        let report = check(Some(&f.home), &f.repo);
        assert!(report
            .roster
            .iter()
            .any(|a| a.name == "pr-review-toolkit:silent-failure-hunter"));
        assert!(report.disabled.is_empty());
    }

    #[test]
    fn agent_shapes() {
        for good in [
            "Explore",
            "general-purpose",
            "feature-dev:code-reviewer",
            "a_b",
        ] {
            assert!(agent_shaped(good), "{good}");
        }
        for bad in ["", "1abc", "a:b:c", "a b", "-x", "x:", "<name>"] {
            assert!(!agent_shaped(bad), "{bad}");
        }
        assert_eq!(
            assigned("subagent_type: `fork`, subagent_type = 'Plan'"),
            ["fork", "Plan"]
        );
        assert_eq!(assigned("subagent_type: Explore"), ["Explore"]);
        assert!(assigned("set subagent_type: the agent").is_empty());
    }
}
