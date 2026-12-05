//! The `agents` module: the Claude Code agent roster this machine offers, derived, and every
//! reference to an agent type judged against it (I5087).
//!
//! One capability, `agents.check`, and it is a gate: a command, skill or agent that names an
//! agent type the roster does not hold is a finding, as is an agent file the client never
//! loads and an agent of this repository that points at a path the checkout lacks. The
//! judgement lives in [`crate::agents`]; this module declares it once.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "agents").unwrap();
//! let c = &m.capabilities[0].capability;
//! assert_eq!(c.id.as_str(), "agents.check");
//! assert_eq!(c.exposure.cli.as_ref().unwrap().path, ["agents", "check"]);
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::agents::{self, AgentReport};
use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CachePolicy, CliExposure, Exposure, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::{capability, module};

use super::mcp;

/// The input of `agents.check`: whose home directory the roster is read from.
///
/// ```
/// use majordomus_cli::capability::builtin::agents::AgentsCheckInput;
/// let input: AgentsCheckInput = serde_json::from_str("{}").unwrap();
/// assert_eq!(input.home, None, "absent reads $HOME");
/// assert!(serde_json::from_str::<AgentsCheckInput>("{\"user\":\"x\"}").is_err());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentsCheckInput {
    /// The home directory whose `.claude/` is read. Absent reads `$HOME`; with neither,
    /// only the built-ins and the repository's own files are judged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

impl BenchmarkCases for AgentsCheckInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new("home", AgentsCheckInput { home: None })]
    }
}

fn check(ctx: &Context, input: AgentsCheckInput) -> Result<AgentReport, CapabilityError> {
    let root = std::path::PathBuf::from(&ctx.index.repository.root);
    let home = input
        .home
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
    Ok(agents::check(home.as_deref(), &root))
}

/// The `agents` module, composed into the registry by `builtin::modules`.
///
/// ```
/// use majordomus_cli::capability::builtin::agents;
/// use majordomus_cli::capability::Effect;
/// let m = agents::module();
/// let check = &m.capabilities[0].capability;
/// assert_eq!(check.execution.effect, Effect::Read);
/// assert!(check.exposure.http.is_none(), "it reads the caller's home directory");
/// let tool = check.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref());
/// assert_eq!(tool, Some("majordomus_agents_check"));
/// ```
pub fn module() -> ModuleDescriptor {
    module! {
        id: "agents",
        title: "Agent roster",
        description: "The Claude Code agent types this machine offers — the client's built-ins, every agent file with front matter under ~/.claude/agents/ and the repository's .claude/agents/, and the agents of every plugin enabled in enabledPlugins — and every reference to an agent type judged against them (I5087).",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "agents.check",
                title: "Refuse a reference to an agent type the roster does not hold",
                description: "Derives the roster Claude Code would offer: its built-in agent types (one declared list that tracks the client), every `~/.claude/agents/*.md` and `<repository>/.claude/agents/*.md` whose front matter carries `name` and `description`, and the agents of every plugin `enabledPlugins` enables across the user's, the project's and the local settings (a later file overriding an earlier one), read from the install path `installed_plugins.json` records and named `<plugin>:<agent>`; plugins installed but not enabled are listed with the agents they would add. Then scans every Markdown file under ~/.claude/commands, ~/.claude/skills, the repository's .claude/commands, .claude/skills and .ai/repo/skills, and every loaded agent file (hidden directories skipped), and refuses: `agents.unknown_reference` — a name given to `subagent_type`, a backticked agent-shaped word on a line that mentions `subagent_type`, or a backticked `<plugin>:<agent>` of an installed plugin, that the roster does not hold, unless the line is a preference chain (`a` -> `b`) with a member the roster holds; `agents.no_front_matter` — an agent file Claude Code never loads; `agents.missing_path` — an agent that names this repository (or lives in it) pointing at a backticked path under a judged directory that the checkout does not have. Each finding names the file, the line, the subject, the reason and the remedy. Reads files only; no build, no network. No HTTP route: it reads the caller's home directory, a local caller's act.",
                input: AgentsCheckInput,
                output: AgentReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: mcp("majordomus_agents_check"),
                    // the roster is read from the caller's home directory: a local
                    // caller's question, never a query parameter
                    http: None,
                    cli: Some(CliExposure { path: vec!["agents".into(), "check".into()] }),
                },
                tags: ["agents", "claude-code", "governance"],
                // the roster lives outside the checkout, where no fingerprint sees a change
                cache: CachePolicy::Disabled,
                handler: check,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticRepository;

    /// The declaration is the only place these names exist.
    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        assert_eq!(m.id.as_str(), "agents");
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(ids, ["agents.check"]);
        let exposure = &m.capabilities[0].capability.exposure;
        assert!(exposure.http.is_none());
        assert_eq!(exposure.cli.as_ref().unwrap().path, ["agents", "check"]);
    }

    /// The handler reads the home directory the input names, and the repository the
    /// context was built from.
    #[test]
    fn the_check_reads_the_named_home_and_the_repository() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let home = tempfile::tempdir().unwrap();
        let commands = home.path().join(".claude/commands");
        std::fs::create_dir_all(&commands).unwrap();
        std::fs::write(commands.join("go.md"), "subagent_type: \"Bash\"\n").unwrap();
        let input = AgentsCheckInput {
            home: Some(home.path().display().to_string()),
        };
        let report = check(&ctx, input).unwrap();
        assert!(report.home_read);
        assert!(!report.passes);
        assert_eq!(report.findings[0].subject, "Bash");
        assert_eq!(report.findings[0].path, "~/.claude/commands/go.md");
    }

    /// With no home named, `$HOME` is read; the answer is a report either way.
    #[test]
    fn without_a_named_home_the_environments_is_read() {
        let repo = SyntheticRepository::small().unwrap();
        let ctx = repo.context().unwrap();
        let report = check(&ctx, AgentsCheckInput::default()).unwrap();
        assert_eq!(report.home_read, std::env::var_os("HOME").is_some());
        assert_eq!(report.schema, crate::agents::SCHEMA);
    }
}
