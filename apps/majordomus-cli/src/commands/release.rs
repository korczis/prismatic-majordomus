//! `majordomus release`: the changelog, the version, and the one writer that raises it.
//!
//! The read half delegates to the capabilities, so the command line renders exactly what
//! HTTP and MCP answer with. `bump` does not: it writes tracked files, which no capability
//! may do, and the exposure policy keeps it off every machine surface for that reason.

use std::io::Write;

use crate::app::App;
use crate::cli::{OutputFormat, ReleaseArgs, ReleaseCommand};
use crate::error::{Error, Result};
use crate::release::compat::{Impact, Severity, Status, VersionPlan};
use crate::release::{self, changelog, version};

/// Exit code when the version is not stated the way it must be — the projection behind or
/// apart from the manifest, a version written by hand, a bump that did not take — matching
/// `scripts/release-version --check`.
pub const EXIT_DISAGREE: u8 = 10;

/// Exit code when the declared version is smaller than the public contract requires.
///
/// The same code `scripts/ci/version-matches-surface` has always returned, kept so that the
/// gate reading it does not have to change its meaning when it becomes an adapter.
pub const EXIT_UNDER_VERSIONED: u8 = 10;

/// Exit code when the analysis could not be made at all: no release to compare with, a
/// baseline whose registry is not committed, a shallow clone. Distinct from a refusal,
/// because "I could not tell" and "the answer is no" are different facts.
pub const EXIT_UNREADABLE: u8 = 12;

/// Run `majordomus release`.
pub fn run(args: ReleaseArgs) -> Result<u8> {
    match args.command {
        None => render_changelog(&args, None),
        Some(ReleaseCommand::Changelog { ref version }) => {
            let v = version.clone();
            render_changelog(&args, v)
        }
        Some(ReleaseCommand::Version) => render_version(&args),
        Some(ReleaseCommand::Analyze {
            ref since,
            ref base,
            explain,
        }) => {
            let (since, base) = (since.clone(), base.clone());
            analyze(&args, since.as_deref(), base.as_deref(), explain)
        }
        Some(ReleaseCommand::Next { ref base, ref head }) => {
            let (base, head) = (base.clone(), head.clone());
            next(&args, base.as_deref(), &head)
        }
        Some(ReleaseCommand::Bump {
            ref level,
            ref exact,
            allocate,
            ref base,
            dry_run,
        }) => {
            let base = base.clone();
            let ask = Ask {
                level: level.as_deref(),
                exact: exact.as_deref(),
                allocate,
                base: base.as_deref(),
                dry_run,
            };
            bump(&args, ask)
        }
    }
}

/// The changelog, through the capability so that every surface renders one value.
fn render_changelog(args: &ReleaseArgs, only: Option<String>) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let mut input = serde_json::Map::new();
    if let Some(v) = only {
        input.insert("version".into(), serde_json::Value::String(v));
    }
    let value = app
        .context
        .execute("release.changelog", serde_json::Value::Object(input))
        .map_err(|e| Error::Refused {
            code: 12,
            reason: e.to_string(),
        })?;

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match args.format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        )
        .map_err(Error::Transport)?,
        OutputFormat::Text => {
            let log: release::Changelog =
                serde_json::from_value(value).map_err(|e| Error::Protocol {
                    reason: e.to_string(),
                })?;
            write!(out, "{}", changelog::render(&log)).map_err(Error::Transport)?;
        }
    }
    Ok(0)
}

/// The version report, and the verdict on where the version is stated.
///
/// Exits 10 when the projection the shell tool reads is not current, or when a version is
/// written down by hand where the tool's own files live ([`version::diagnose`], the same
/// findings `release analyze` carries). That is the gate `version-authored-once` runs, and
/// the same code `scripts/release-version --check` gives. The findings are printed after
/// the report, or to stderr under `--format json`, whose stdout is the capability's value.
fn render_version(args: &ReleaseArgs) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let value = app
        .context
        .execute("release.version", serde_json::json!({}))
        .map_err(|e| Error::Refused {
            code: 12,
            reason: e.to_string(),
        })?;
    let report: release::model::VersionReport =
        serde_json::from_value(value.clone()).map_err(|e| Error::Protocol {
            reason: e.to_string(),
        })?;
    let root = std::path::Path::new(&app.index().repository.root).to_path_buf();
    let findings = version::diagnose(&root);

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match args.format {
        OutputFormat::Json => {
            writeln!(
                out,
                "{}",
                serde_json::to_string_pretty(&value).unwrap_or_default()
            )
            .map_err(Error::Transport)?;
            let mut err = std::io::stderr().lock();
            for d in &findings {
                writeln!(err, "{} {}: {}", severity_word(d.severity), d.id, d.message)
                    .map_err(Error::Transport)?;
            }
        }
        OutputFormat::Text => {
            // Rendered whole and handed to stdout at once, so a reader that has gone away
            // is one transport failure, reported — the exit says so, not a success.
            out.write_all(version_text(&report, &findings).as_bytes())
                .map_err(Error::Transport)?;
        }
    }
    Ok(if report.agree && findings.is_empty() {
        0
    } else {
        EXIT_DISAGREE
    })
}

/// What `release bump` says when it is asked to derive a version and the contract could not
/// be measured: that there is nothing to derive one from, why — a line per reason, as
/// `release version` gives them — and how to name the version deliberately instead.
fn unmeasured_refusal(why: &str) -> String {
    let mut lines = vec![
        "release: the public contract cannot be measured here, so there is no bump to derive"
            .to_string(),
    ];
    lines.extend(why.lines().map(|line| format!("         {line}")));
    lines.push(
        "         name the version deliberately: `majordomus release bump --level minor` or \
         `--exact <version>`"
            .to_string(),
    );
    lines.join("\n") + "\n"
}

/// The text rendering of `release version`: the version where it is stated, the release
/// it is measured from, the `next` that was decided and who decided it — with the reason,
/// line by line, when nobody could — and what the commits imply, labelled as the evidence
/// it is. The findings follow, each after a blank line.
fn version_text(
    report: &release::model::VersionReport,
    findings: &[release::compat::Diagnostic],
) -> String {
    use release::model::DecidedBy;
    let mut lines = vec![
        format!("declared     {}", report.declared),
        format!("tool         {}", report.tool),
        format!("agree        {}", if report.agree { "yes" } else { "NO" }),
        format!(
            "last release {}",
            report.last_release.as_deref().unwrap_or("—")
        ),
        format!("commits      {} since it", report.changes.len()),
        format!(
            "next         {} ({})",
            report.next.as_deref().unwrap_or("—"),
            report.decided_by.phrase()
        ),
    ];
    if let Some(why) = report.contract_unreadable.as_deref() {
        // One line per error, as `release bump` prints them when it refuses.
        lines.extend(
            why.lines()
                .map(|line| format!("             because {line}")),
        );
        lines.push(
            "             name it deliberately: `majordomus release bump --level <level>` \
             or `--exact <version>`"
                .to_string(),
        );
    }
    lines.push(format!("bump         {}", report.bump));
    lines.push(format!(
        "             commits imply {}{} ({})",
        report.bump,
        report
            .commits_imply
            .as_deref()
            .map(|v| format!(" -> {v}"))
            .unwrap_or_default(),
        match report.decided_by {
            DecidedBy::Contract => "evidence; the contract decides",
            DecidedBy::ContractAndCommits => {
                "evidence; the contract requires no release, so a patch carries them"
            }
            DecidedBy::Undecided => "evidence only; it does not answer in the contract's place",
        }
    ));
    for d in findings {
        lines.push(String::new());
        lines.push(format!(
            "{} {}: {}",
            severity_word(d.severity),
            d.id,
            d.message
        ));
    }
    lines.join("\n") + "\n"
}

/// How a diagnostic's severity is printed, the same word in every rendering.
fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "ERROR  ",
        Severity::Warning => "WARNING",
        Severity::Note => "NOTE   ",
    }
}

/// The plan, through the capability so that the terminal renders what HTTP and MCP answer.
fn plan_of(app: &App, since: Option<&str>, base: Option<&str>) -> Result<VersionPlan> {
    let mut input = serde_json::Map::new();
    for (key, value) in [("since", since), ("base", base)] {
        if let Some(r) = value {
            input.insert(key.into(), serde_json::Value::String(r.to_string()));
        }
    }
    let value = app
        .context
        .execute("release.analysis", serde_json::Value::Object(input))
        .map_err(|e| Error::Refused {
            code: EXIT_UNREADABLE,
            reason: e.to_string(),
        })?;
    serde_json::from_value(value).map_err(|e| Error::Protocol {
        reason: e.to_string(),
    })
}

/// `majordomus release analyze`.
///
/// Exits 0 when the declared version covers what the contract did, and
/// [`EXIT_UNDER_VERSIONED`] when it does not — which is what makes this command usable as
/// the gate rather than something the gate re-implements.
fn analyze(
    args: &ReleaseArgs,
    since: Option<&str>,
    base: Option<&str>,
    explain: bool,
) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let plan = plan_of(&app, since, base)?;

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match args.format {
        OutputFormat::Json => {
            // The canonical value, not a parse of the text below: every other surface
            // answers with exactly these bytes.
            writeln!(
                out,
                "{}",
                serde_json::to_string_pretty(&plan).unwrap_or_default()
            )
            .map_err(Error::Transport)?;
        }
        OutputFormat::Text => render_plan(&mut out, &plan, explain)?,
    }
    Ok(if plan.status == Status::Blocked {
        EXIT_UNDER_VERSIONED
    } else {
        0
    })
}

/// `majordomus release next`: what a landing would allocate, through the capability so
/// every surface renders one value. Exit 0 when decided, [`EXIT_UNREADABLE`] when an input
/// could not be read.
fn next(args: &ReleaseArgs, base: Option<&str>, head: &str) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let decision = landing_decision(&app.context, base, head)?;
    let stdout = std::io::stdout();
    render_next(&mut stdout.lock(), &decision, args.format).map(|()| 0)
}

/// The landing decision the capability answers for `head` onto `base`, or onto the trunk
/// the repository names when no base is given; a refusal is the command's
/// [`EXIT_UNREADABLE`].
fn landing_decision(
    ctx: &crate::capability::Context,
    base: Option<&str>,
    head: &str,
) -> Result<release::landing::LandingDecision> {
    let mut input = serde_json::json!({ "head": head });
    if let Some(base) = base {
        input["base"] = serde_json::Value::String(base.to_string());
    }
    let value = ctx
        .execute(crate::capability::builtin::release::NEXT_ID, input)
        .map_err(unreadable)?;
    serde_json::from_value(value).map_err(protocol)
}

/// A refusal of the capability, as the command's exit says it.
fn unreadable(e: impl std::fmt::Display) -> Error {
    Error::Refused {
        code: EXIT_UNREADABLE,
        reason: e.to_string(),
    }
}

/// An answer that is not the decision the capability declares.
fn protocol(e: impl std::fmt::Display) -> Error {
    Error::Protocol {
        reason: e.to_string(),
    }
}

/// A decision as JSON, or as its explanation and the number it allocates.
fn render_next(
    out: &mut impl Write,
    decision: &release::landing::LandingDecision,
    format: OutputFormat,
) -> Result<()> {
    match format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(decision).unwrap_or_default()
        )
        .map_err(Error::Transport)?,
        OutputFormat::Text => {
            for line in &decision.explanation {
                writeln!(out, "  {line}").map_err(Error::Transport)?;
            }
            writeln!(out, "next  {}", decision.next_version).map_err(Error::Transport)?;
        }
    }
    Ok(())
}

/// The human rendering of a plan. One function, so `analyze` and `bump` cannot describe the
/// same verdict differently.
fn render_plan(out: &mut impl Write, plan: &VersionPlan, explain: bool) -> Result<()> {
    let (added, changed, removed) = plan.counts();
    writeln!(out, "Majordomus release analysis").map_err(Error::Transport)?;
    writeln!(out).map_err(Error::Transport)?;
    writeln!(out, "Baseline").map_err(Error::Transport)?;
    writeln!(out, "  release       {}", plan.baseline.reference).map_err(Error::Transport)?;
    writeln!(
        out,
        "  commit        {}",
        &plan.baseline.commit[..plan.baseline.commit.len().min(12)]
    )
    .map_err(Error::Transport)?;
    writeln!(out, "  surface       {} public atoms", plan.baseline.atoms)
        .map_err(Error::Transport)?;
    if !plan.baseline.recorded {
        writeln!(out, "  recorded      no — taken from git's tags alone")
            .map_err(Error::Transport)?;
    }
    writeln!(out).map_err(Error::Transport)?;
    writeln!(out, "Current").map_err(Error::Transport)?;
    writeln!(out, "  version       {}", plan.declared_version).map_err(Error::Transport)?;
    if !plan.writers_agree {
        writeln!(
            out,
            "  tool          {} — {} IS NOT CURRENT; scripts/derive projects it",
            if plan.tool_version.is_empty() {
                "nothing"
            } else {
                plan.tool_version.as_str()
            },
            version::PROJECTION
        )
        .map_err(Error::Transport)?;
    }
    writeln!(out, "  surface       {} public atoms", plan.atoms).map_err(Error::Transport)?;
    writeln!(out).map_err(Error::Transport)?;
    writeln!(out, "Compatibility").map_err(Error::Transport)?;
    writeln!(out, "  implied       {}", plan.implied.as_str()).map_err(Error::Transport)?;
    writeln!(out, "  required      {}", plan.required.as_str()).map_err(Error::Transport)?;
    writeln!(out, "  declared      {}", plan.declared.as_str()).map_err(Error::Transport)?;
    writeln!(out, "  next minimum  {}", plan.required_version).map_err(Error::Transport)?;
    writeln!(out, "  policy        {}", plan.policy.statement()).map_err(Error::Transport)?;
    if let Some(gate) = &plan.landing {
        writeln!(out).map_err(Error::Transport)?;
        writeln!(out, "Landing").map_err(Error::Transport)?;
        writeln!(
            out,
            "  onto          {} at {}{}",
            gate.base,
            gate.allocated.trunk_version,
            if gate.on_trunk {
                ", which is this tree"
            } else {
                ""
            }
        )
        .map_err(Error::Transport)?;
        writeln!(out, "  forked at     {}", gate.fork_version).map_err(Error::Transport)?;
        writeln!(
            out,
            "  allocates     {} ({} from {})",
            gate.allocated.next_version,
            gate.allocated.selected.as_str(),
            gate.allocated.trunk_version
        )
        .map_err(Error::Transport)?;
    }

    if !plan.changes.is_empty() {
        writeln!(out).map_err(Error::Transport)?;
        writeln!(
            out,
            "Changes       {added} added, {changed} changed, {removed} removed"
        )
        .map_err(Error::Transport)?;
        // Without --explain the list is capped: a plan with two hundred entries is not a
        // report a person reads, and the cap says how much it withheld rather than
        // truncating silently.
        let shown = if explain {
            plan.changes.len()
        } else {
            plan.changes.len().min(12)
        };
        for c in plan.changes.iter().take(shown) {
            writeln!(out, "  {c}").map_err(Error::Transport)?;
            if explain {
                writeln!(out, "      {} · {}", c.impact.as_str(), c.detail)
                    .map_err(Error::Transport)?;
            }
        }
        if shown < plan.changes.len() {
            writeln!(
                out,
                "  … {} more; run with --explain for every one and why it counts",
                plan.changes.len() - shown
            )
            .map_err(Error::Transport)?;
        }
    }

    if plan.breaking {
        writeln!(out).map_err(Error::Transport)?;
        writeln!(out, "BREAKING").map_err(Error::Transport)?;
        for c in plan.breaking_changes() {
            writeln!(out, "  {c}").map_err(Error::Transport)?;
        }
        writeln!(
            out,
            "  Each belongs in the release record and in the changelog as a breaking change."
        )
        .map_err(Error::Transport)?;
    }

    // The line this subsystem exists for: the label a person chose, measured.
    if plan.understated {
        writeln!(out).map_err(Error::Transport)?;
        writeln!(
            out,
            "WARNING the commits since {} classify themselves as {} and the contract moved by {}.",
            plan.baseline.reference,
            plan.commits.implied.as_str(),
            plan.implied.as_str()
        )
        .map_err(Error::Transport)?;
        writeln!(
            out,
            "        The contract decides; the commit subjects understate what happened."
        )
        .map_err(Error::Transport)?;
    }

    for d in &plan.diagnostics {
        writeln!(out).map_err(Error::Transport)?;
        writeln!(out, "{} {}", severity_word(d.severity), d.message).map_err(Error::Transport)?;
    }

    writeln!(out).map_err(Error::Transport)?;
    match plan.status {
        Status::Ok => {
            writeln!(out, "Status").map_err(Error::Transport)?;
            if let Some(gate) = plan
                .landing
                .as_ref()
                .filter(|_| plan.declared < plan.required)
            {
                writeln!(
                    out,
                    "  OK    the version is allocated at landing: this change lands as {}",
                    gate.allocated.next_version
                )
                .map_err(Error::Transport)?;
            } else if plan.required == Impact::None {
                writeln!(
                    out,
                    "  OK    the surface is unchanged since {}; no bump is owed",
                    plan.baseline.reference
                )
                .map_err(Error::Transport)?;
            } else {
                writeln!(
                    out,
                    "  OK    {} declared covers the {} the contract requires",
                    plan.declared.as_str(),
                    plan.required.as_str()
                )
                .map_err(Error::Transport)?;
            }
        }
        Status::Blocked => {
            writeln!(out, "Status").map_err(Error::Transport)?;
            writeln!(out, "  BLOCKED").map_err(Error::Transport)?;
            if plan.declared < plan.required {
                writeln!(
                    out,
                    "  the contract requires a {} release and the version declares {}",
                    plan.required.as_str(),
                    plan.declared.as_str()
                )
                .map_err(Error::Transport)?;
            }
            writeln!(out).map_err(Error::Transport)?;
            writeln!(out, "Fix").map_err(Error::Transport)?;
            writeln!(out, "  {}", fix_of(plan)).map_err(Error::Transport)?;
        }
    }
    Ok(())
}

/// What fixes a blocked plan: under a trunk that allocates at landing, a pull request that
/// raised its own version puts it back where it forked, because its landing raises it;
/// every other refusal is the one writer's to answer.
fn fix_of(plan: &VersionPlan) -> String {
    match &plan.landing {
        Some(gate)
            if plan
                .diagnostics
                .iter()
                .any(|d| d.id == "version-raised-by-hand") =>
        {
            format!(
                "set {}'s version back to {}; the landing raises it to {}",
                version::MANIFEST,
                gate.fork_version,
                gate.allocated.next_version
            )
        }
        _ => "majordomus release bump".to_string(),
    }
}

/// Raise the version in the one place it is authored, to at least what the public contract
/// requires, and keep the lock's record of it in step; `scripts/derive` derives the rest.
///
/// # The authority this no longer has
///
/// This used to compute the bump itself, from the conventional-commit types of the commits
/// since the last release: `feat:` was a minor, anything else a patch, and a capability
/// deleted under a `refactor:` heading was a patch. It does not compute anything now. It
/// asks [`crate::release::compat::analyze`] — the same value `release analyze`, the HTTP
/// route, the MCP tool and the CI gate get — and its whole job is to apply it:
///
/// ```text
///   plan ─ validate ─ apply(plan)
/// ```
///
/// `--level` and `--exact` name a *higher* version than the measured minimum, never a lower
/// one. An override that could go under the requirement would not be an override; it would
/// be the hole that makes the whole measurement decorative.
///
/// # When the contract cannot be measured
///
/// A repository that has published nothing, or whose last release predates the committed
/// registry, has no baseline — so there is no floor, and the honest thing is to say so
/// rather than to invent one. A version named explicitly is still written: refusing would
/// make the command unusable in exactly the repositories that most need to cut a first
/// release. A *derived* bump is refused, because there is nothing to derive it from — and
/// so is one whose baseline or declared version is not three numbers: the analysis could
/// only guess, and ADR 0051 refuses an unmeasurable baseline rather than guessing it.
///
/// # One selection
///
/// With no target named, the version written is [`version::default_target`] of
/// [`version::select`] — the selection `release version` reports — so the report's `next`
/// and what this writes are one answer, made once.
/// What `release bump` was asked for, as the command line said it.
struct Ask<'a> {
    level: Option<&'a str>,
    exact: Option<&'a str>,
    allocate: bool,
    base: Option<&'a str>,
    dry_run: bool,
}

fn bump(args: &ReleaseArgs, ask: Ask<'_>) -> Result<u8> {
    let Ask {
        level,
        exact,
        allocate,
        base,
        dry_run,
    } = ask;
    // Arguments are validated before anything is read, so a typo is an exit 2 whatever the
    // state of the repository around it.
    let wanted_exact = match exact {
        Some(v) => Some(version::Version::parse(v).ok_or_else(|| Error::Refused {
            code: 2,
            reason: format!(
                "'{v}' is not a version; it must be a semantic version, `1.2.3` or `1.0.0-alpha.1`"
            ),
        })?),
        None => None,
    };
    let wanted_level = match level {
        Some(word) => Some(Impact::parse(word).ok_or_else(|| Error::Refused {
            code: 2,
            reason: format!("'{word}' is not a level; it is one of major, minor, patch, none"),
        })?),
        None => None,
    };

    let app = App::load(&args.repo)?;
    let root = std::path::Path::new(&app.index().repository.root).to_path_buf();

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    // Where the trunk allocates the version at landing (ADR 0134), a pull request does not
    // raise it: the only number written is the one the landing allocates, and only when it
    // is asked for. The trunk itself is held to the contract as the gate holds it.
    let trunk = base
        .map(str::to_string)
        .or_else(|| crate::delivery::revision::trunk_ref(&root).ok());
    let gate = match trunk.as_deref() {
        Some(b) => release::landing::landing_gate(&root, b, "HEAD").map_err(unreadable)?,
        None => None,
    };
    if allocate {
        return write_allocation(&mut out, &root, trunk.as_deref(), gate.as_ref(), dry_run);
    }
    if let Some(gate) = gate.as_ref().filter(|g| !g.on_trunk) {
        out.write_all(raised_by_hand(gate).as_bytes())
            .map_err(Error::Transport)?;
        return Ok(EXIT_UNDER_VERSIONED);
    }

    // The one release selection, the same `release version` reports: the analysis and the
    // version decided from it. A plan that cannot be made is not an error here — it is the
    // absence of a floor, which the branches below handle explicitly and report.
    let selection = version::select(&root, &app.context.registry, &app.index().objects);
    let plan = selection.plan.as_ref().ok();

    // A plan that could not be trusted cannot authorise a write. The diagnostics say which
    // fact was unreadable, and they are printed rather than summarised away.
    if let Some(p) = plan {
        if p.has_errors() {
            writeln!(
                out,
                "release: the version cannot be raised from a plan that is not sound"
            )
            .map_err(Error::Transport)?;
            for d in p
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                writeln!(out, "         {}", d.message).map_err(Error::Transport)?;
            }
            return Ok(EXIT_UNREADABLE);
        }
    }

    let current = version::declared(&root)
        .and_then(|v| version::Version::parse(&v))
        .ok_or_else(|| Error::Refused {
            code: EXIT_UNREADABLE,
            reason: format!(
                "{} declares no version that is three numbers, so nothing can be raised",
                version::MANIFEST
            ),
        })?;

    // The floor: the baseline raised by what the contract requires. `None` when no baseline
    // could be read — which is a different thing from a floor of zero, and is said so.
    let floor = plan.and_then(|p| {
        version::Version::parse(&p.baseline.version).map(|base| base.raised_to(p.required))
    });

    let explicit = wanted_exact.is_some() || wanted_level.is_some();
    let (to, source) = match (wanted_exact, wanted_level) {
        (Some(v), _) => (v, "explicit --exact"),
        (None, Some(impact)) => (current.clone().raised_to(impact), "explicit --level"),
        // The selected version, which is the whole point: with no argument at all, the
        // contract decides — through the one selection `release version` reports, so the
        // writer raises to exactly the `next` the report states. With no measurable contract
        // no one decided, and there is nothing to raise to.
        (None, None) => match version::default_target(&selection.report, &current) {
            Ok(to) => (
                to,
                match selection.report.decided_by {
                    release::model::DecidedBy::ContractAndCommits => {
                        "the public contract and the commits"
                    }
                    _ => "the public contract",
                },
            ),
            Err(why) => {
                out.write_all(unmeasured_refusal(&why).as_bytes())
                    .map_err(Error::Transport)?;
                return Ok(EXIT_UNREADABLE);
            }
        },
    };

    // An override may go above the floor and never below it. A pre-release of the floor is
    // the floor on its way (`Version::reaches`): `1.0.0-alpha.2` meets a floor of `1.0.0`.
    if let (Some(f), Some(p)) = (&floor, plan) {
        if !to.reaches(f) {
            writeln!(
                out,
                "release: REFUSED {to} is below {f}, which is the smallest version this tree may declare"
            )
            .map_err(Error::Transport)?;
            writeln!(
                out,
                "         the contract requires a {} release since {} and {to} was asked for",
                p.required.as_str(),
                p.baseline.reference
            )
            .map_err(Error::Transport)?;
            for c in p.changes.iter().take(8) {
                writeln!(out, "         {c}").map_err(Error::Transport)?;
            }
            writeln!(
                out,
                "         nothing was written; see `majordomus release analyze --explain`"
            )
            .map_err(Error::Transport)?;
            return Ok(EXIT_UNDER_VERSIONED);
        }
    }
    if to < current {
        writeln!(
            out,
            "release: REFUSED {to} is below the {current} this tree already declares; a version does not go down"
        )
        .map_err(Error::Transport)?;
        return Ok(EXIT_UNDER_VERSIONED);
    }

    let to = to.to_string();
    let declared = current.to_string();
    if to == declared {
        match plan {
            Some(p) => writeln!(
                out,
                "release: the version is already {to}, which covers the {} the contract requires since {}; nothing written",
                p.required.as_str(),
                p.baseline.reference
            ),
            None => writeln!(out, "release: the version is already {to}; nothing written"),
        }
        .map_err(Error::Transport)?;
        return Ok(0);
    }

    match plan {
        Some(p) => writeln!(
            out,
            "release: {declared} -> {to} ({} required since {}, from {source})",
            p.required.as_str(),
            p.baseline.reference
        ),
        None => writeln!(
            out,
            "release: would raise {declared} -> {to} (from {source}; the contract is not measurable here)"
        ),
    }
    .map_err(Error::Transport)?;
    if explicit {
        if let Some(f) = &floor {
            // Provenance: a version larger than the measurement is allowed and never silent.
            writeln!(
                out,
                "         required {f}, selected {to}; source: explicit override"
            )
            .map_err(Error::Transport)?;
        }
    }
    if let Some(p) = plan.filter(|p| p.understated) {
        writeln!(
            out,
            "         note: the commit subjects classify this window as {} and the contract moved by {}",
            p.commits.implied.as_str(),
            p.implied.as_str()
        )
        .map_err(Error::Transport)?;
    }

    if dry_run {
        writeln!(out, "         {} (unwritten)", version::MANIFEST).map_err(Error::Transport)?;
        writeln!(out, "         {} (unwritten)", version::LOCK).map_err(Error::Transport)?;
        writeln!(out, "         {}", derived_after(&to)).map_err(Error::Transport)?;
        return Ok(0);
    }

    write_and_prove(&mut out, &root, &to)
}

/// Write `to` in the one place the version is authored and the lock's record of it, then
/// read both back: exit 0 when they state it, [`EXIT_DISAGREE`] when the write did not take.
fn write_and_prove(out: &mut impl Write, root: &std::path::Path, to: &str) -> Result<u8> {
    let written = version::write(root, to).map_err(|e| Error::io(root.to_path_buf(), e))?;
    for f in &written {
        writeln!(out, "         {f} written").map_err(Error::Transport)?;
    }
    // Read both back. A half-applied bump is exactly the failure the one-writer rule exists
    // to prevent, so the writer proves its own work rather than leaving it to the build or
    // the release that finds out at its first step. The projection is not read: it is stale
    // now by design, and deriving it is the next step, not this one.
    let after_manifest = version::declared(root).unwrap_or_default();
    let after_lock = version::locked(root);
    let lock_disagrees = after_lock.as_deref().is_some_and(|v| v != to);
    if after_manifest != to || lock_disagrees {
        writeln!(
            out,
            "release: the bump did not take ({} states '{after_manifest}', {} states '{}')",
            version::MANIFEST,
            version::LOCK,
            after_lock.as_deref().unwrap_or("nothing")
        )
        .map_err(Error::Transport)?;
        return Ok(EXIT_DISAGREE);
    }
    writeln!(out, "         {} now declares {to}", version::MANIFEST).map_err(Error::Transport)?;
    writeln!(out, "         {}", derived_after(to)).map_err(Error::Transport)?;
    Ok(0)
}

/// The refusal of a bump on a pull request whose trunk allocates at landing: nothing is
/// written, and the one number that may be written is named with the flag that writes it.
fn raised_by_hand(gate: &release::landing::LandingGate) -> String {
    format!(
        "release: REFUSED under release.allocation: landing a pull request does not raise the \
         version: {} allocates it when this lands, as {}\n\
         \x20        a top that lands without the executor writes that allocation with \
         `majordomus release bump --allocate`; nothing was written\n",
        gate.base, gate.allocated.next_version
    )
}

/// `release bump --allocate`: write the version a landing of HEAD onto `trunk` allocates,
/// and print the `Version-Allocated` trailer the commit that carries it takes, so the
/// version-surface gate and the freshness gate accept the head that lands. Refused, with
/// nothing written, where the trunk does not allocate at landing.
fn write_allocation(
    out: &mut impl Write,
    root: &std::path::Path,
    trunk: Option<&str>,
    gate: Option<&release::landing::LandingGate>,
    dry_run: bool,
) -> Result<u8> {
    let Some(gate) = gate else {
        writeln!(
            out,
            "release: REFUSED --allocate writes what a landing allocates, and {} does not \
             allocate the version at landing; nothing was written",
            trunk.unwrap_or("no trunk this repository names")
        )
        .map_err(Error::Transport)?;
        return Ok(EXIT_UNDER_VERSIONED);
    };
    let decision = &gate.allocated;
    let to = decision.next_version.as_str();
    let declared = version::declared(root).unwrap_or_default();
    let trailer = crate::integration::allocate::trailer(decision);
    let code = if declared == to {
        writeln!(
            out,
            "release: the version is already {to}, the allocation of a landing onto {}; \
             nothing written",
            gate.base
        )
        .map_err(Error::Transport)?;
        0
    } else {
        writeln!(
            out,
            "release: {declared} -> {to} (allocated at landing onto {}: {} from {})",
            gate.base,
            decision.selected.as_str(),
            decision.trunk_version
        )
        .map_err(Error::Transport)?;
        if dry_run {
            writeln!(out, "         {} (unwritten)", version::MANIFEST)
                .map_err(Error::Transport)?;
            0
        } else {
            write_and_prove(out, root, to)?
        }
    };
    writeln!(
        out,
        "         the commit that carries it takes the trailer:"
    )
    .map_err(Error::Transport)?;
    writeln!(out, "{trailer}").map_err(Error::Transport)?;
    Ok(code)
}

/// What a bump leaves for the derivation: the one sentence both the dry run and the write
/// end with, so the two cannot describe the next step differently.
fn derived_after(to: &str) -> String {
    format!(
        "{} and every generator stamp state {to} once scripts/derive has run: it builds, then \
         `majordomus generate` projects them. Never edit {} or bin/majordomus",
        version::PROJECTION,
        version::PROJECTION
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::compat::Diagnostic;
    use crate::release::model::{DecidedBy, VersionReport};

    /// A decision renders as its explanation and the number, or as the whole decision in
    /// JSON; a refusal and a malformed answer are each their own error.
    #[test]
    fn a_landing_decision_renders_as_text_or_json_and_its_failures_are_named() {
        let policy = release::landing::ReleasePolicy {
            allocation: release::landing::Allocation::Landing,
            floor: Impact::Minor,
            exempt: Vec::new(),
        };
        let d = release::landing::decide(
            version::Version::parse("0.21.0").unwrap(),
            Impact::None,
            &policy,
            &["apps/majordomus-cli/src/lib.rs".to_string()],
        );
        let mut text = Vec::new();
        render_next(&mut text, &d, OutputFormat::Text).unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(
            text.ends_with("next  0.22.0\n") && text.starts_with("  "),
            "{text}"
        );
        let mut json = Vec::new();
        render_next(&mut json, &d, OutputFormat::Json).unwrap();
        let back: release::landing::LandingDecision = serde_json::from_slice(&json).unwrap();
        assert_eq!(back.next_version, "0.22.0");
        assert!(matches!(
            unreadable("no"),
            Error::Refused {
                code: EXIT_UNREADABLE,
                ..
            }
        ));
        assert!(matches!(protocol("no"), Error::Protocol { .. }));

        // a writer that refuses is the command's transport error, on every line it writes
        assert!(render_next(&mut RefuseAfter(0), &d, OutputFormat::Json).is_err());
        for lines in [0, d.explanation.len()] {
            assert!(
                render_next(&mut RefuseAfter(lines), &d, OutputFormat::Text).is_err(),
                "{lines}"
            );
        }
    }

    /// A writer that accepts `.0` lines and refuses every write after them.
    struct RefuseAfter(usize);

    impl Write for RefuseAfter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(std::io::Error::other("refused"));
            }
            self.0 -= buf.iter().filter(|b| **b == b'\n').count().min(self.0);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Through the capability, in a repository with a history: the head landed onto itself
    /// is decided, and a ref git cannot resolve is refused with the command's exit.
    #[test]
    fn the_command_asks_the_capability_and_a_bad_ref_is_unreadable() {
        let repo = crate::synthetic::SyntheticRepository::small().expect("a synthetic repository");
        let root = repo.root();
        let git = |args: &[&str]| {
            assert!(std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .status()
                .expect("git")
                .success());
        };
        let write = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        git(&["init", "-q"]);
        write(
            version::MANIFEST,
            "[package]\nname = \"x\"\nversion = \"0.3.0\"\n",
        );
        let registry = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(release::surface::REGISTRY),
        )
        .unwrap();
        write(release::surface::REGISTRY, &registry);
        git(&["add", "-A"]);
        git(&["commit", "-qm", "base"]);
        let ctx = repo.context().expect("a context");
        let d = landing_decision(&ctx, Some("HEAD"), "HEAD").expect("decided");
        assert_eq!(d.trunk_version, "0.3.0");
        assert!(matches!(
            landing_decision(&ctx, Some("no-such-ref-of-ours"), "HEAD"),
            Err(Error::Refused {
                code: EXIT_UNREADABLE,
                ..
            })
        ));

        // the command itself: decided exits 0, a bad ref and a directory that is no
        // repository are each refused
        let args = |at: &std::path::Path| ReleaseArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(at.to_path_buf()),
                share: Some(crate::synthetic::crate_share()),
                ..Default::default()
            },
            command: None,
            format: OutputFormat::Json,
        };
        assert_eq!(next(&args(root), Some("HEAD"), "HEAD").expect("decided"), 0);
        assert!(next(&args(root), Some("no-such-ref-of-ours"), "HEAD").is_err());
        let empty = tempfile::tempdir().unwrap();
        assert!(next(&args(empty.path()), Some("HEAD"), "HEAD").is_err());
    }

    fn report(decided_by: DecidedBy) -> VersionReport {
        VersionReport {
            declared: "0.4.0".into(),
            tool: "0.4.0".into(),
            agree: true,
            last_release: Some("0.4.0".into()),
            bump: "patch".into(),
            commits_imply: Some("0.4.1".into()),
            next: Some("0.5.0".into()),
            decided_by,
            contract_unreadable: None,
            changes: Vec::new(),
        }
    }

    /// The report a person reads: the stated version, the release it is measured from, the
    /// `next` with who decided it, and the commits as evidence — in that order, one write.
    /// Each severity prints as its own word, padded to one width so the messages after it
    /// line up; a note is not printed as a warning nor a warning as an error.
    #[test]
    fn every_severity_prints_as_its_own_word_at_one_width() {
        assert_eq!(severity_word(Severity::Error), "ERROR  ");
        assert_eq!(severity_word(Severity::Warning), "WARNING");
        assert_eq!(severity_word(Severity::Note), "NOTE   ");
    }

    #[test]
    fn the_version_report_names_who_decided_next_and_labels_the_commits_as_evidence() {
        assert_eq!(
            version_text(&report(DecidedBy::Contract), &[]),
            "declared     0.4.0\n\
             tool         0.4.0\n\
             agree        yes\n\
             last release 0.4.0\n\
             commits      0 since it\n\
             next         0.5.0 (decided by the contract)\n\
             bump         patch\n\
             \x20            commits imply patch -> 0.4.1 (evidence; the contract decides)\n"
        );

        let mut both = report(DecidedBy::ContractAndCommits);
        both.next = Some("0.4.1".into());
        let text = version_text(&both, &[]);
        assert!(
            text.contains("next         0.4.1 (decided by the contract and the commits)\n"),
            "{text}"
        );
        assert!(
            text.contains("(evidence; the contract requires no release, so a patch carries them)"),
            "{text}"
        );
        assert!(!text.contains("because"), "{text}");
    }

    /// Nobody decided: `next` is a dash, every reason is its own line, the way out is named,
    /// and the commits are evidence only — never an answer in the contract's place. A
    /// disagreement and the findings are not hidden behind a decision either.
    #[test]
    fn an_undecided_report_says_why_line_by_line_and_the_findings_follow() {
        let mut undecided = report(DecidedBy::Undecided);
        undecided.next = None;
        undecided.commits_imply = None;
        undecided.agree = false;
        undecided.last_release = None;
        undecided.contract_unreadable =
            Some("the tag v0.4.0 moved\nthe record names another commit".into());
        let findings = [Diagnostic {
            id: "projection-stale".into(),
            severity: Severity::Error,
            message: "bin/majordomus states 0.3.0".into(),
        }];
        let text = version_text(&undecided, &findings);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[2], "agree        NO");
        assert_eq!(lines[3], "last release —");
        assert_eq!(
            lines[5],
            "next         — (undecided: the contract could not be measured)"
        );
        assert_eq!(lines[6], "             because the tag v0.4.0 moved");
        assert_eq!(
            lines[7],
            "             because the record names another commit"
        );
        assert!(lines[8].contains("name it deliberately"), "{text}");
        assert_eq!(
            lines[10],
            "             commits imply patch (evidence only; it does not answer in the \
             contract's place)"
        );
        // each finding after a blank line, with the same severity word every rendering uses
        assert_eq!(lines[11], "");
        assert_eq!(
            lines[12],
            format!(
                "{} projection-stale: bin/majordomus states 0.3.0",
                severity_word(Severity::Error)
            )
        );
        assert_eq!(lines.len(), 13, "{text}");
        assert!(text.ends_with('\n'));
    }

    /// The writer's refusal to guess names every reason it was given, a line each, between
    /// what it refuses and how to name a version instead.
    #[test]
    fn the_refusal_to_derive_names_every_reason_and_the_way_out() {
        assert_eq!(
            unmeasured_refusal("nothing is published\nno tag names a release"),
            "release: the public contract cannot be measured here, so there is no bump to \
             derive\n         nothing is published\n         no tag names a release\n         \
             name the version deliberately: `majordomus release bump --level minor` or \
             `--exact <version>`\n"
        );
    }

    /// `release bump --exact` takes a semantic version, a pre-release among them, and
    /// refuses anything else with exit 2 before the repository is read: junk is refused
    /// even in a directory that is no repository, while `1.0.0-alpha.1` gets past the
    /// argument and fails only on what it then reads. A level that is not one is refused
    /// the same way.
    /// A dry run asking for `level` or `exact` and nothing else.
    fn asked<'a>(level: Option<&'a str>, exact: Option<&'a str>) -> Ask<'a> {
        Ask {
            level,
            exact,
            allocate: false,
            base: None,
            dry_run: true,
        }
    }

    #[test]
    fn bump_refuses_an_exact_that_is_no_version_before_reading_the_repository() {
        let empty = tempfile::tempdir().expect("a temporary directory");
        let args = ReleaseArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(empty.path().to_path_buf()),
                share: Some(crate::synthetic::crate_share()),
                ..Default::default()
            },
            command: None,
            format: OutputFormat::Text,
        };
        for junk in ["banana", "1.2", "1.0.0-alpha.01", "v1.2.3"] {
            match bump(&args, asked(None, Some(junk))) {
                Err(Error::Refused { code: 2, reason }) => {
                    assert!(
                        reason.contains(&format!("'{junk}' is not a version"))
                            && reason.contains("1.0.0-alpha.1"),
                        "{reason}"
                    );
                }
                other => panic!("--exact {junk}: expected a refusal with exit 2, got {other:?}"),
            }
        }
        match bump(&args, asked(Some("huge"), None)) {
            Err(Error::Refused { code: 2, reason }) => {
                assert!(reason.contains("'huge' is not a level"), "{reason}")
            }
            other => panic!("--level huge: expected a refusal with exit 2, got {other:?}"),
        }
        // a pre-release is a version: the argument is accepted, and what fails is the
        // directory, which holds no repository
        let alpha = bump(&args, asked(None, Some("1.0.0-alpha.1")));
        assert!(
            !matches!(alpha, Err(Error::Refused { code: 2, .. }) | Ok(_)),
            "{alpha:?}"
        );
    }
}
