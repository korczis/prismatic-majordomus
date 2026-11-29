//! `majordomus worktree`: the command line's rendering of the worktree service.
//!
//! Every subcommand calls [`crate::worktree::WorktreeService`] directly — the same service
//! the capability registry's `worktree.*` handlers call — and prints the same typed
//! answers. It does not build the repository's index: a guard that runs on every commit
//! and a status that runs on every directory change cannot afford a two-second startup,
//! and nothing about the topology is in the index anyway. The one exception is
//! `create --issue`, which reads the issue's record from the index to name the branch.
//!
//! Nothing here decides anything: no path is derived, no standing is judged, no safety
//! check is made in this file. It reads arguments, calls the service, and prints. The human
//! form and the JSON form are two renderings of one typed answer.

use std::io::Write;

use serde::Serialize;
use serde_json::Value;

use crate::cli::{OutputFormat, WorktreeArgs, WorktreeCommand};
use crate::error::{Error, Result};
use crate::worktree::liveness::DEFAULT_IDLE_SECONDS;
use crate::worktree::{
    migrate, BranchState, CreateRequest, Detail, DirtyState, HooksPath, MigrationAction,
    MigrationOptions, MigrationPlan, ReconcileEntry, ReconcileOptions, ReconcileOutcome,
    Reconciliation, RepositoryTopology, Severity, Standing, StatusReport, StepOutcome, Threshold,
    TopologyDiagnostic, TrunkStanding, UncommittedReport, WorkStanding, WorktreeService,
    WorktreeState, EXIT_MISSING, EXIT_REFUSED,
};

/// Run `majordomus worktree`.
pub fn run(args: WorktreeArgs) -> Result<u8> {
    let start = match &args.repo.repo {
        Some(p) => p.clone(),
        None => std::env::current_dir().map_err(|e| Error::io(".", e))?,
    };
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let format = args.format;
    let svc = || WorktreeService::open(&start).map_err(refuse);
    match args.command {
        None | Some(WorktreeCommand::Status) => status(&svc()?, format, &mut out),
        Some(WorktreeCommand::List) => list(&svc()?, format, &mut out),
        Some(WorktreeCommand::Topology) => topology(&svc()?, format, &mut out),
        Some(WorktreeCommand::Root) => root(&svc()?, format, &mut out),
        Some(WorktreeCommand::Path { branch }) => path(&svc()?, &branch, &mut out),
        Some(WorktreeCommand::Inspect { branch }) => inspect(&svc()?, &branch, format, &mut out),
        Some(WorktreeCommand::Create {
            branch,
            base,
            issue,
        }) => {
            let branch = match (branch, issue) {
                (Some(b), _) => b,
                (None, Some(id)) => issue_branch(&args.repo, &id)?,
                (None, None) => {
                    return Err(Error::Refused {
                        code: crate::cli::EXIT_USAGE,
                        reason: "worktree create: a branch or --issue is required".into(),
                    })
                }
            };
            create(&svc()?, &branch, base, false, format, &mut out)
        }
        Some(WorktreeCommand::Ensure { branch, base }) => {
            create(&svc()?, &branch, base, true, format, &mut out)
        }
        Some(WorktreeCommand::Migrate {
            plan,
            dry_run,
            allow_copy,
            only,
            include_ephemeral,
        }) => migrate_cmd(
            &svc()?,
            !(plan || dry_run),
            MigrationOptions {
                allow_copy,
                only,
                include_ephemeral,
            },
            format,
            &mut out,
        ),
        Some(WorktreeCommand::Validate) => doctor(&svc()?, format, true, &mut out),
        Some(WorktreeCommand::Doctor) => doctor(&svc()?, format, false, &mut out),
        Some(WorktreeCommand::Guard { quiet }) => guard(&svc()?, format, quiet, &mut out),
        Some(WorktreeCommand::Repair { dry_run }) => repair(&svc()?, dry_run, format, &mut out),
        Some(WorktreeCommand::Remove { selector, force }) => {
            remove(&svc()?, &selector, force, format, &mut out)
        }
        Some(WorktreeCommand::Cleanup { remove }) => cleanup(&svc()?, format, remove, &mut out),
        Some(WorktreeCommand::Uncommitted { older_than }) => {
            let threshold = Threshold::declared_at(&start, older_than.as_deref()).map_err(|r| {
                Error::Refused {
                    code: crate::cli::EXIT_USAGE,
                    reason: format!("worktree uncommitted: {r}"),
                }
            })?;
            uncommitted(svc()?.uncommitted(&threshold), &threshold, format, &mut out)
        }
        Some(WorktreeCommand::Trunk) => trunk(&svc()?, format, &mut out),
        // asked about paths, not about this repository: no service, and no repository needed
        Some(WorktreeCommand::Liveness { paths, idle }) => {
            liveness(&start, &paths, idle.as_deref(), format, &mut out)
        }
        Some(WorktreeCommand::Reconcile {
            selector,
            apply,
            include_scratch,
        }) => reconcile(
            &svc()?,
            selector.as_deref(),
            apply.then_some(ReconcileOptions {
                include_scratch,
                idle_seconds: None,
            }),
            format,
            &mut out,
        ),
        Some(WorktreeCommand::Branches { without_worktree }) => {
            branches(&svc()?, without_worktree, &mut out)
        }
    }
}

/// Where a rendering goes: standard output when run, any writer under test, so that a write
/// that fails is a case a test can make.
type Out<'a> = dyn Write + 'a;

fn w(out: &mut Out<'_>, s: impl AsRef<str>) -> Result<()> {
    writeln!(out, "{}", s.as_ref()).map_err(Error::Transport)
}

fn json<T: Serialize>(out: &mut Out<'_>, v: &T) -> Result<()> {
    let value = serde_json::to_value(v).unwrap_or(Value::Null);
    w(
        out,
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()),
    )
}

/// A refusal from the service becomes this executable's error with the service's own words
/// and its own exit code. Nothing is rephrased and no debug struct reaches a person.
fn refuse(e: crate::worktree::WorktreeError) -> Error {
    Error::Refused {
        code: e.exit_code(),
        reason: e.to_string(),
    }
}

fn short(head: &Option<String>) -> String {
    head.as_deref()
        .map(|h| h[..12.min(h.len())].to_string())
        .unwrap_or_else(|| "-".into())
}

fn dirty_word(d: &Option<DirtyState>) -> String {
    match d {
        None => "-".into(),
        Some(d) => d.summary(),
    }
}

// ---------------------------------------------------------------- read-only

fn root(svc: &WorktreeService, format: OutputFormat, out: &mut Out<'_>) -> Result<u8> {
    let t = svc.topology(Detail::Fast).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &t.container)?,
        // One path and nothing else: this output is consumed by `cd "$(...)"`.
        OutputFormat::Text => w(out, &t.container.path)?,
    }
    Ok(0)
}

fn path(svc: &WorktreeService, branch: &str, out: &mut Out<'_>) -> Result<u8> {
    let p = svc.expected_path_of(branch).map_err(refuse)?;
    w(out, p.display().to_string())?;
    Ok(0)
}

fn render_worktree_line(w_: &WorktreeState) -> String {
    let standing = w_.standing.as_str().to_uppercase();
    let here = if w_.current { "  (you are here)" } else { "" };
    let mut line = format!("{standing:<10} {:<44} {}{here}", w_.label, w_.path);
    if let Some(e) = &w_.expected_path {
        if w_.standing == Standing::Misplaced {
            line.push_str(&format!("\n           -> belongs at {e}"));
        }
    }
    if let Some(d) = &w_.dirty {
        if !d.clean {
            line.push_str(&format!("\n           dirty: {}", d.summary()));
        }
    }
    if let Some(u) = &w_.upstream {
        if u.gone || u.ahead.unwrap_or(0) > 0 || u.behind.unwrap_or(0) > 0 {
            line.push_str(&format!(
                "\n           upstream {}: {}",
                u.name,
                if u.gone {
                    "gone".to_string()
                } else {
                    format!(
                        "ahead {}, behind {}",
                        u.ahead.unwrap_or(0),
                        u.behind.unwrap_or(0)
                    )
                }
            ));
        }
    }
    if let Some(i) = &w_.issue {
        line.push_str(&format!("\n           issue {i}"));
    }
    line
}

fn render_diagnostic(d: &TopologyDiagnostic) -> String {
    let mut s = format!(
        "{:<8} {}  {}",
        d.severity.as_str().to_uppercase(),
        d.code.as_str(),
        d.message
    );
    if let Some(p) = &d.path {
        s.push_str(&format!("\n         at {p}"));
    }
    if let Some(e) = &d.expected {
        s.push_str(&format!("\n         expected {e}"));
    }
    s.push_str(&format!("\n         [remedy: {}]", d.remedy));
    s
}

fn header(t: &RepositoryTopology, out: &mut Out<'_>) -> Result<()> {
    w(
        out,
        format!("repository  {}", t.repository.primary_worktree),
    )?;
    w(
        out,
        format!(
            "container   {}{}",
            t.container.path,
            if t.container.exists {
                ""
            } else {
                "  (not created yet)"
            }
        ),
    )?;
    w(
        out,
        format!(
            "trunk       {}  ({})",
            t.trunk.branch.as_deref().unwrap_or("(unknown)"),
            trunk_source_word(t.trunk.source)
        ),
    )?;
    Ok(())
}

fn trunk_source_word(source: crate::worktree::TrunkSource) -> &'static str {
    use crate::worktree::TrunkSource::*;
    match source {
        RemoteHead => "the remote's HEAD",
        DefaultBranchConfig => "init.defaultBranch",
        ConventionalName => "the conventional name",
        PrimaryCheckout => "the primary checkout's branch",
        Unknown => "unknown",
    }
}

fn list(svc: &WorktreeService, format: OutputFormat, out: &mut Out<'_>) -> Result<u8> {
    let t = svc.topology(Detail::Full).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &t.worktrees)?,
        OutputFormat::Text => {
            header(&t, out)?;
            w(out, "")?;
            for w_ in &t.worktrees {
                w(out, render_worktree_line(w_))?;
            }
            w(out, "")?;
            w(out, tallies_line(&t))?;
        }
    }
    Ok(if t.valid { 0 } else { EXIT_REFUSED })
}

fn tallies_line(t: &RepositoryTopology) -> String {
    let ta = &t.tallies;
    format!(
        "{} worktree(s): {} canonical, {} misplaced, {} detached, {} missing; {} branch(es), {} without a worktree, {} cleanup-eligible; {} error(s), {} warning(s)",
        ta.worktrees, ta.canonical, ta.misplaced, ta.detached, ta.missing, ta.branches,
        ta.branches_without_worktree, ta.cleanup_eligible, ta.errors, ta.warnings
    )
}

fn topology(svc: &WorktreeService, format: OutputFormat, out: &mut Out<'_>) -> Result<u8> {
    let t = svc.topology(Detail::Full).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &t)?,
        OutputFormat::Text => {
            header(&t, out)?;
            w(out, "")?;
            w(out, "worktrees")?;
            for w_ in &t.worktrees {
                w(
                    out,
                    format!("  {}", render_worktree_line(w_).replace('\n', "\n  ")),
                )?;
            }
            let without: Vec<&BranchState> =
                t.branches.iter().filter(|b| b.worktree.is_none()).collect();
            if !without.is_empty() {
                w(out, "")?;
                w(out, "branches without a worktree")?;
                for b in without {
                    w(
                        out,
                        format!(
                            "  {:<44} {}{}",
                            b.name,
                            short(&Some(b.head.clone())),
                            if b.cleanup_eligible {
                                "  merged, cleanup-eligible"
                            } else if b.merged_into_trunk == Some(true) {
                                "  merged"
                            } else {
                                ""
                            }
                        ),
                    )?;
                }
            }
            if !t.diagnostics.is_empty() {
                w(out, "")?;
                w(out, "diagnostics")?;
                for d in &t.diagnostics {
                    w(
                        out,
                        format!("  {}", render_diagnostic(d).replace('\n', "\n  ")),
                    )?;
                }
            }
            w(out, "")?;
            w(out, tallies_line(&t))?;
        }
    }
    Ok(if t.valid { 0 } else { EXIT_REFUSED })
}

fn status(svc: &WorktreeService, format: OutputFormat, out: &mut Out<'_>) -> Result<u8> {
    let s: StatusReport = svc.status().map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &s)?,
        OutputFormat::Text => {
            let wt = &s.worktree;
            w(out, format!("branch      {}", wt.label))?;
            w(
                out,
                format!(
                    "worktree    {} {}",
                    if s.canonical { "ok " } else { "!! " },
                    wt.standing.as_str()
                ),
            )?;
            w(out, format!("path        {}", wt.path))?;
            if let Some(e) = &wt.expected_path {
                if !s.canonical {
                    w(out, format!("expected    {e}"))?;
                }
            }
            w(out, format!("head        {}", short(&wt.head)))?;
            w(out, format!("dirty       {}", dirty_word(&wt.dirty)))?;
            if let Some(u) = &wt.upstream {
                w(
                    out,
                    format!(
                        "upstream    {} ({})",
                        u.name,
                        if u.gone {
                            "gone".into()
                        } else {
                            format!(
                                "ahead {}, behind {}",
                                u.ahead.unwrap_or(0),
                                u.behind.unwrap_or(0)
                            )
                        }
                    ),
                )?;
            }
            if let Some(i) = &wt.issue {
                w(out, format!("issue       {i}"))?;
            }
            w(out, format!("container   {}", s.container.path))?;
            w(
                out,
                format!(
                    "trunk       {} ({})",
                    s.trunk.branch.as_deref().unwrap_or("(unknown)"),
                    trunk_source_word(s.trunk.source)
                ),
            )?;
            let td = &s.trunk_distance;
            w(
                out,
                format!(
                    "currency    {} {}: {}",
                    match td.standing {
                        TrunkStanding::Lagging | TrunkStanding::Stale => "!! ",
                        _ => "ok ",
                    },
                    td.standing.as_str(),
                    td.message
                ),
            )?;
            if let Some(r) = &td.remedy {
                w(out, format!("            {r}"))?;
            }
            for d in wt
                .diagnostics
                .iter()
                .filter(|d| d.severity != Severity::Info)
            {
                w(out, render_diagnostic(d))?;
            }
            if s.repository_errors > 0 {
                w(
                    out,
                    format!(
                        "repository  {} topology error(s) (majordomus worktree doctor)",
                        s.repository_errors
                    ),
                )?;
            }
        }
    }
    Ok(if s.canonical { 0 } else { EXIT_REFUSED })
}

fn trunk(svc: &WorktreeService, format: OutputFormat, out: &mut Out<'_>) -> Result<u8> {
    let d = svc.trunk_distance();
    match format {
        OutputFormat::Json => json(out, &d)?,
        OutputFormat::Text => {
            w(out, format!("{}: {}", d.standing.as_str(), d.message))?;
            if let Some(r) = &d.remedy {
                w(out, format!("remedy: {r}"))?;
            }
        }
    }
    Ok(if d.standing == TrunkStanding::Stale {
        EXIT_REFUSED
    } else {
        0
    })
}

fn inspect(
    svc: &WorktreeService,
    branch: &str,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let r = svc.inspect(branch).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &r)?,
        OutputFormat::Text => {
            w(
                out,
                format!(
                    "branch      {}{}",
                    r.branch,
                    if r.branch_exists {
                        ""
                    } else {
                        "  (does not exist yet)"
                    }
                ),
            )?;
            w(out, format!("expected    {}", r.expected_path))?;
            match &r.worktree {
                Some(wt) => {
                    w(
                        out,
                        format!("worktree    {} ({})", wt.path, wt.standing.as_str()),
                    )?;
                    w(out, format!("head        {}", short(&wt.head)))?;
                    w(out, format!("dirty       {}", dirty_word(&wt.dirty)))?;
                }
                None => w(
                    out,
                    format!(
                        "worktree    none{}",
                        if r.destination_exists {
                            "  (something occupies the canonical path)"
                        } else {
                            ""
                        }
                    ),
                )?,
            }
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity != Severity::Info)
            {
                w(out, render_diagnostic(d))?;
            }
            if r.worktree.is_none() && !r.destination_exists {
                w(
                    out,
                    format!("create      majordomus worktree create {}", r.branch),
                )?;
            }
        }
    }
    Ok(0)
}

fn doctor(
    svc: &WorktreeService,
    format: OutputFormat,
    quiet: bool,
    out: &mut Out<'_>,
) -> Result<u8> {
    let t = svc.topology(Detail::Fast).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &t.diagnostics)?,
        OutputFormat::Text => {
            if !quiet {
                header(&t, out)?;
                w(out, "")?;
            }
            for d in t
                .diagnostics
                .iter()
                .filter(|d| !quiet || d.severity == Severity::Error)
            {
                w(out, render_diagnostic(d))?;
            }
            w(
                out,
                format!(
                    "worktree topology: {} — {} error(s), {} warning(s)",
                    if t.valid { "valid" } else { "INVALID" },
                    t.tallies.errors,
                    t.tallies.warnings
                ),
            )?;
        }
    }
    Ok(if t.valid { 0 } else { EXIT_REFUSED })
}

fn guard(
    svc: &WorktreeService,
    format: OutputFormat,
    quiet: bool,
    out: &mut Out<'_>,
) -> Result<u8> {
    let v = svc.guard().map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &v)?,
        OutputFormat::Text => {
            if v.ok {
                if !quiet {
                    w(
                        out,
                        format!(
                            "worktree guard: ok — {} at {}{}",
                            v.branch.as_deref().unwrap_or("(detached)"),
                            v.path,
                            if v.exempt { " (exempt)" } else { "" }
                        ),
                    )?;
                }
            } else {
                w(out, "worktree guard: REFUSED")?;
                if let Some(r) = &v.reason {
                    w(out, render_diagnostic(r))?;
                }
            }
        }
    }
    Ok(if v.ok { 0 } else { EXIT_REFUSED })
}

fn cleanup(
    svc: &WorktreeService,
    format: OutputFormat,
    remove: bool,
    out: &mut Out<'_>,
) -> Result<u8> {
    let t = svc.topology(Detail::Full).map_err(refuse)?;
    let eligible: Vec<&BranchState> = t.branches.iter().filter(|b| b.cleanup_eligible).collect();

    if remove {
        return reclaim(svc, &eligible, format, out);
    }
    match format {
        OutputFormat::Json => json(out, &eligible)?,
        OutputFormat::Text => {
            if eligible.is_empty() {
                w(out, "nothing is cleanup-eligible: no branch has both landed in the trunk and a clean, trunk-held or absent worktree")?;
            } else {
                w(out, "landed in the trunk (merged, or its content is there), and clean, trunk-held or not checked out — nothing is deleted here:")?;
                for b in &eligible {
                    let by_content = b.landed_by_content == Some(true);
                    let held = b.uncommitted_in_trunk == Some(true);
                    w(
                        out,
                        format!(
                            "  {:<44} {}",
                            b.name,
                            match &b.worktree {
                                // `git branch -d` refuses a branch landed only by content, and a
                                // plain remove refuses uncommitted files: the reclaim reads both
                                Some(p) if by_content || held => format!(
                                    "majordomus worktree cleanup --remove   ({p}; {})",
                                    match (by_content, held) {
                                        (true, true) => "landed by content, its uncommitted changes are in the trunk",
                                        (true, false) => "landed by content; the branch is kept",
                                        _ => "its uncommitted changes are already in the trunk",
                                    }
                                ),
                                Some(p) => format!(
                                    "majordomus worktree remove {}; then git branch -d {}   ({p})",
                                    b.name, b.name
                                ),
                                None => format!("git branch -d {}", b.name),
                            }
                        ),
                    )?;
                }
            }
        }
    }
    Ok(0)
}

/// `worktree uncommitted`: the service's reading, one block per worktree, abandoned first.
/// Exit 0 whatever it finds: it is a reading, and `doctor` is what warns.
fn uncommitted(
    reading: crate::worktree::Result<UncommittedReport>,
    threshold: &Threshold,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let r = reading.map_err(refuse)?;
    if format == OutputFormat::Json {
        json(out, &r)?;
        return Ok(0);
    }
    let against = match (&threshold.declared, threshold.seconds) {
        (Some(d), Some(_)) => format!("{d} ({})", threshold.source),
        _ => "no threshold".into(),
    };
    w(
        out,
        format!("uncommitted work in linked worktrees, judged against {against}:"),
    )?;
    for e in &r.worktrees {
        w(
            out,
            format!(
                "  {:<9} {}  {}  {} path(s) ({}), oldest changed {} ago",
                e.standing.as_str(),
                e.label,
                e.path,
                e.paths,
                e.work.summary(),
                e.age.as_deref().unwrap_or("an unknown time")
            ),
        )?;
        if e.held_by.is_empty() {
            w(
                out,
                "            held by nothing: no active task, open episode or process",
            )?;
        } else {
            w(out, format!("            held by {}", e.held_by.join(", ")))?;
        }
        if e.standing == WorkStanding::Abandoned {
            w(out, format!("            preserve: {}", e.remedy))?;
        }
    }
    for f in &r.findings {
        w(out, format!("  note: {f}"))?;
    }
    let t = &r.tallies;
    w(
        out,
        format!(
            "worktree uncommitted: {} linked worktree(s) read, {} with uncommitted work — {} abandoned, {} recent, {} held; nothing was changed",
            t.measured, t.uncommitted, t.abandoned, t.recent, t.held
        ),
    )?;
    Ok(0)
}

/// `worktree liveness`: the one liveness predicate's answer for each path, one line each.
/// Exit 10 when a source could not be read, which a sweep reads as "remove nothing".
fn liveness(
    start: &std::path::Path,
    paths: &[String],
    idle: Option<&str>,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let idle = crate::worktree::liveness::idle_seconds(idle).map_err(|reason| Error::Refused {
        code: crate::cli::EXIT_USAGE,
        reason: format!("worktree liveness: {reason}"),
    })?;
    let paths = crate::worktree::liveness::absolute(paths, start);
    let r = crate::worktree::liveness::answer(&paths, idle);
    render_liveness(&r, format, out)
}

fn render_liveness(
    r: &crate::worktree::liveness::LivenessReport,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let code = if r.complete { 0 } else { EXIT_REFUSED };
    if format == OutputFormat::Json {
        json(out, r)?;
        return Ok(code);
    }
    // one field per tab, so that a shell sweep reads it with `cut` or `read`
    let flat = |s: &str| s.replace(['\t', '\n'], " ");
    for p in &r.paths {
        let why = if p.reasons.is_empty() {
            "-".to_string()
        } else {
            p.reasons
                .iter()
                .map(|x| format!("{}: {}", x.signal.as_str(), flat(&x.detail)))
                .collect::<Vec<_>>()
                .join("; ")
        };
        w(out, format!("{}\t{}\t{why}", p.verdict.as_str(), p.path))?;
    }
    for b in &r.blind {
        w(out, format!("blind\t{}", flat(b)))?;
    }
    let keep = r
        .paths
        .iter()
        .filter(|p| p.verdict == crate::worktree::liveness::LivenessVerdict::Keep)
        .count();
    w(
        out,
        format!(
            "liveness: {} path(s), {keep} keep, {} reclaim, idle window {}s; {}",
            r.paths.len(),
            r.paths.len() - keep,
            r.idle_seconds,
            if r.complete {
                "every source was read"
            } else {
                "INCOMPLETE: a source could not be read, so nothing may be removed"
            }
        ),
    )?;
    Ok(code)
}

/// Remove the worktrees the listing offers, each re-measured immediately before it goes.
///
/// The listing and the removal are two moments, and everything that makes a worktree safe to
/// remove can change between them. So the listing only nominates: the branch's standing against
/// its remote, whether anything is running inside and the working tree's cleanliness are all
/// read again by [`refusal`], one worktree at a time, and a candidate that fails any of them is
/// named and skipped rather than removed.
///
/// Whether anybody uses it is the one liveness predicate's answer (I4346), with its default
/// idle window: a worktree whose git state moved in the last thirty minutes is somebody's.
///
/// Branches are never deleted. `git branch -d` refuses an unmerged branch on its own, but a
/// branch is the only durable name a piece of work has, and the disk is what was scarce.
fn reclaim(
    svc: &WorktreeService,
    eligible: &[&BranchState],
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let mut removed: Vec<String> = Vec::new();
    let mut refused: Vec<(String, String)> = Vec::new();

    for b in eligible {
        let Some(path) = b.worktree.clone() else {
            continue; // no worktree to reclaim; the branch alone costs nothing
        };
        let force = match refusal(svc, &b.name, &path, DEFAULT_IDLE_SECONDS) {
            Ok(force) => force,
            Err(why) => {
                refused.push((b.name.clone(), why));
                continue;
            }
        };
        // `force` only when every uncommitted change was just read as already in the trunk;
        // a lock was refused above, so it is never what `force` passes over
        match svc.remove(&b.name, force) {
            Ok(_) => removed.push(b.name.clone()),
            Err(e) => refused.push((b.name.clone(), format!("{e}"))),
        }
    }

    match format {
        OutputFormat::Json => json(
            out,
            &serde_json::json!({
                "removed": removed,
                "refused": refused
                    .iter()
                    .map(|(n, r)| serde_json::json!({ "branch": n, "reason": r }))
                    .collect::<Vec<_>>(),
            }),
        )?,
        OutputFormat::Text => {
            for n in &removed {
                w(out, format!("removed   {n}"))?;
            }
            for (n, r) in &refused {
                w(out, format!("refused   {n:<44} {r}"))?;
            }
            w(
                out,
                format!(
                    "worktree cleanup: {} removed, {} refused; no branch was deleted",
                    removed.len(),
                    refused.len()
                ),
            )?;
        }
    }
    Ok(0)
}

/// Why this worktree must not be removed now (`Err`), or whether it is spare (`Ok`): `Ok(false)`
/// for a clean work tree, `Ok(true)` when its every uncommitted change already holds what the
/// trunk's remote-tracking branch holds, so the removal may pass `--force` over files the
/// trunk already has.
///
/// Each reading is taken here, at the moment of removal, and none comes from the listing that
/// nominated the branch: a commit made, a push deleted or a file written after the listing is
/// seen.
fn refusal(
    svc: &WorktreeService,
    branch: &str,
    path: &str,
    idle: u64,
) -> std::result::Result<bool, String> {
    let primary = &svc.identity().primary_worktree().path;
    let worktree = std::path::Path::new(path);
    let trunk_ref = svc
        .identity()
        .trunk()
        .branch
        .as_deref()
        .map(|t| crate::worktree::landed::trunk_reference(primary, t));
    // Commits that exist on one disk. `merged into the trunk` is about the branch's remote
    // history and says nothing about a local head that ran ahead of it.
    let now = match crate::worktree::state::branch(primary, branch) {
        Ok(Some(now)) => now,
        Ok(None) => return Err("the branch no longer exists".into()),
        Err(e) => return Err(format!("could not read the branch: {e}")),
    };
    match &now.upstream {
        None => return Err("no upstream: its commits are on this disk only".into()),
        // A branch merged on the forge and deleted there: every commit it holds is on the
        // remote when the trunk's remote-tracking branch contains its head, or holds all of
        // its content (a squash merge). The branch itself is kept either way.
        Some(u) if u.gone => {
            let held = trunk_ref.as_deref().is_some_and(|tr| {
                ancestor(primary, &now.head, tr)
                    || crate::worktree::landed::content_in(worktree, "HEAD", tr) == Some(true)
            });
            if !held {
                return Err(format!(
                    "its upstream {} is gone, and the trunk's remote does not hold its head",
                    u.name
                ));
            }
        }
        // `ahead` is unknown rather than zero when git could not compare the two, and an
        // unknown count is not a reason to remove anything: it is refused with the others.
        Some(u) if u.ahead.unwrap_or(1) > 0 => {
            return Err(match u.ahead {
                Some(n) => format!("{n} commit(s) ahead of {}: they reach no remote", u.name),
                None => format!("cannot tell how far it is ahead of {}", u.name),
            })
        }
        Some(_) => {}
    }
    // The one liveness predicate (I4346), asked now: a process inside, a claim, a task, git
    // written within the window, or a reading that could not be taken.
    let live = crate::worktree::liveness::answer(&[path.to_string()], idle);
    if let Some(p) = live.paths.first().filter(|p| !p.reasons.is_empty()) {
        let why: Vec<String> = p.reasons.iter().map(|r| r.detail.clone()).collect();
        return Err(format!("in use: {}", why.join("; ")));
    }
    if let Some(r) = svc
        .identity()
        .registered_worktrees()
        .iter()
        .find(|r| r.path == worktree)
    {
        if let Some(reason) = &r.locked {
            return Err(format!("it is locked ({reason})"));
        }
    }
    match crate::worktree::state::dirty_state(worktree) {
        Ok(d) if d.clean => Ok(false),
        Ok(d) => {
            let in_trunk = d.in_progress.is_none()
                && trunk_ref
                    .as_deref()
                    .and_then(|tr| crate::worktree::landed::uncommitted_in(worktree, tr))
                    == Some(true);
            if in_trunk {
                Ok(true)
            } else {
                Err(format!("uncommitted work: {}", d.summary()))
            }
        }
        Err(e) => Err(format!("could not read its working tree: {e}")),
    }
}

/// Is `commit` an ancestor of `of`? A git that cannot say is a "no".
fn ancestor(cwd: &std::path::Path, commit: &str, of: &str) -> bool {
    crate::worktree::git::try_run(cwd, &["merge-base", "--is-ancestor", commit, of])
        .is_ok_and(|o| o.status == Some(0))
}

/// `worktree reconcile`: the reading, one subject of it, or with `--apply` the act.
///
/// Generic over the sink so that what a person reads is asserted against a buffer. The exit
/// code is 0 for a reading and for an act, whatever they found; a selector that names no
/// subject is the missing-artifact code.
fn reconcile<W: Write>(
    svc: &WorktreeService,
    selector: Option<&str>,
    apply: Option<ReconcileOptions>,
    format: OutputFormat,
    out: &mut W,
) -> Result<u8> {
    if let Some(options) = apply {
        let outcome = svc.reconcile(&options).map_err(refuse)?;
        return render_outcome(&outcome, format, out).map(|()| 0);
    }
    let plan = svc.reconciliation().map_err(refuse)?;
    match selector {
        None => render_reconciliation(&plan, format, out).map(|()| 0),
        Some(selector) => {
            let Some(entry) = plan.entries.iter().find(|e| e.subject() == selector) else {
                return Err(Error::Refused {
                    code: EXIT_MISSING,
                    reason: format!(
                        "worktree reconcile: '{selector}' is neither a non-trunk branch nor the path of a detached worktree of this repository"
                    ),
                });
            };
            render_entry(entry, format, out).map(|()| 0)
        }
    }
}

fn line<W: Write>(out: &mut W, s: impl AsRef<str>) -> Result<()> {
    writeln!(out, "{}", s.as_ref()).map_err(Error::Transport)
}

fn document<W: Write, T: Serialize>(out: &mut W, v: &T) -> Result<()> {
    let value = serde_json::to_value(v).unwrap_or(Value::Null);
    line(out, format!("{value:#}"))
}

/// The reading: one line per subject, what is removable on proof first, then the tallies
/// and the verdict.
fn render_reconciliation<W: Write>(
    plan: &Reconciliation,
    format: OutputFormat,
    out: &mut W,
) -> Result<()> {
    if format == OutputFormat::Json {
        return document(out, plan);
    }
    for e in &plan.entries {
        line(
            out,
            format!(
                "{:<6} {:<11} {:<34} {}",
                if e.automatic { "PROVEN" } else { "" },
                e.state.as_str(),
                e.step.as_str(),
                e.subject()
            ),
        )?;
    }
    for (state, count) in &plan.tallies {
        line(out, format!("{count:>5}  {state}"))?;
    }
    line(out, plan.summary())
}

/// One subject: what it is, what it permits, and every reading that decided it.
fn render_entry<W: Write>(entry: &ReconcileEntry, format: OutputFormat, out: &mut W) -> Result<()> {
    if format == OutputFormat::Json {
        return document(out, entry);
    }
    line(out, format!("subject   {}", entry.subject()))?;
    if let Some(path) = &entry.worktree {
        line(out, format!("worktree  {path}"))?;
    }
    line(out, format!("head      {}", entry.head))?;
    line(out, format!("state     {}", entry.state.as_str()))?;
    line(
        out,
        format!(
            "step      {}{}",
            entry.step.as_str(),
            if entry.automatic {
                "   (removable on proof)"
            } else {
                ""
            }
        ),
    )?;
    if let Some(behind) = entry.behind {
        line(out, format!("behind    {behind} trunk commit(s)"))?;
    }
    for reason in &entry.reasons {
        line(out, format!("because   {reason}"))?;
    }
    if !entry.command.is_empty() {
        line(out, format!("command   {}", entry.command))?;
    }
    Ok(())
}

/// The act: what went, how to bring a deleted branch back, and what was left with why.
fn render_outcome<W: Write>(
    outcome: &ReconcileOutcome,
    format: OutputFormat,
    out: &mut W,
) -> Result<()> {
    if format == OutputFormat::Json {
        return document(out, outcome);
    }
    for path in &outcome.removed {
        line(out, format!("removed   {path}"))?;
    }
    for branch in &outcome.deleted {
        line(
            out,
            format!(
                "deleted   {:<44} restore: {}",
                branch.branch,
                branch.restore()
            ),
        )?;
    }
    for refusal in &outcome.refused {
        line(
            out,
            format!("refused   {:<44} {}", refusal.subject, refusal.reason),
        )?;
    }
    line(out, outcome.summary())
}

fn branches(svc: &WorktreeService, without_worktree: bool, out: &mut Out<'_>) -> Result<u8> {
    let t = svc.topology(Detail::Fast).map_err(refuse)?;
    for b in t
        .branches
        .iter()
        .filter(|b| !without_worktree || b.worktree.is_none())
    {
        w(out, &b.name)?;
    }
    Ok(0)
}

// ---------------------------------------------------------------- mutating

fn create(
    svc: &WorktreeService,
    branch: &str,
    base: Option<String>,
    ensure: bool,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let request = CreateRequest {
        branch: branch.to_string(),
        base,
    };
    let report = if ensure {
        svc.ensure(&request)
    } else {
        svc.create(&request)
    }
    .map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &report)?,
        OutputFormat::Text => {
            if report.container_created {
                w(out, format!("created the container {}", report.container))?;
            }
            if report.existed {
                w(out, format!("exists  {}", report.path))?;
            } else {
                w(out, format!("created {}", report.path))?;
            }
            w(out, branch_line(&report))?;
            if let Some(warning) = report.start.as_ref().and_then(|s| s.fallback()) {
                w(out, format!("warning {warning}"))?;
            }
            w(out, report.envrc.describe())?;
            w(out, report.envrc_local.describe())?;
            w(out, report.hooks.describe())?;
            w(
                out,
                format!("cd \"$(majordomus worktree path {})\"", report.branch),
            )?;
        }
    }
    Ok(0)
}

/// The line naming the branch, and for a branch this command created, the ref it started
/// from and the exact commit that ref named.
fn branch_line(report: &crate::worktree::CreateReport) -> String {
    let at = report
        .start_commit
        .as_deref()
        .map(|c| format!(" at {c}"))
        .unwrap_or_default();
    match (&report.start, &report.base, report.branch_created) {
        (Some(crate::worktree::StartPoint::RemoteBranch { .. }), Some(b), true) => {
            format!("branch  {} (from {b}{at}, tracking it)", report.branch)
        }
        (_, Some(b), true) => format!("branch  {} (new, from {b}{at})", report.branch),
        _ => format!("branch  {}", report.branch),
    }
}

/// The branch an issue's work happens on: `feature/<id>-<slug>`, from the issue record
/// this repository keeps. The id is the provable link the topology reads back.
fn issue_branch(repo: &crate::cli::RepoArgs, id: &str) -> Result<String> {
    let app = crate::app::App::load(repo)?;
    branch_of_issue(app.index(), id)
}

/// The same branch, read from an index already loaded.
pub(crate) fn branch_of_issue(index: &crate::index::Index, id: &str) -> Result<String> {
    let object = index
        .objects
        .iter()
        .find(|o| o.kind == "issue" && o.identity == id)
        .ok_or_else(|| Error::Refused {
            code: crate::worktree::EXIT_MISSING,
            reason: format!(
                "no issue '{id}' in this repository's project model; nothing was created and no issue number was invented"
            ),
        })?;
    let slug = object
        .metadata
        .get("slug")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| id.to_lowercase());
    Ok(format!("feature/{id}-{slug}"))
}

fn migrate_cmd(
    svc: &WorktreeService,
    apply: bool,
    options: MigrationOptions,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let plan = if apply {
        migrate::apply(svc, &options).map_err(refuse)?
    } else {
        migrate::plan_with(svc, options.include_ephemeral).map_err(refuse)?
    };
    match format {
        OutputFormat::Json => json(out, &plan)?,
        OutputFormat::Text => render_plan(&plan, out)?,
    }
    // A plan never fails for having found something to do. An apply that left a step
    // blocked or failed says so through its exit code.
    Ok(if apply && (plan.blocked > 0 || plan.failed > 0) {
        EXIT_REFUSED
    } else {
        0
    })
}

fn render_plan(plan: &MigrationPlan, out: &mut Out<'_>) -> Result<()> {
    let verb = if plan.applied {
        "migrated"
    } else {
        "to migrate"
    };
    if plan.steps.is_empty() {
        w(
            out,
            format!(
                "nothing {verb}: every worktree with a branch is at its canonical path under {}",
                plan.container
            ),
        )?;
    }
    for step in &plan.steps {
        w(out, "")?;
        w(out, step.branch.as_str())?;
        w(out, format!("  from    {}", step.from))?;
        w(out, format!("  to      {}", step.to))?;
        w(out, format!("  head    {}", short(&step.head)))?;
        w(out, format!("  state   {}", step.dirty.summary()))?;
        let action = match step.action {
            MigrationAction::Move => "move",
            MigrationAction::MoveViaStaging => "move out of the container path, then into it",
            MigrationAction::CopyAndRepair => {
                "copy across filesystems, repair, verify, remove the original"
            }
            MigrationAction::None => "none",
        };
        match step.outcome {
            StepOutcome::Planned => w(out, format!("  action  {action}"))?,
            StepOutcome::Moved => {
                w(
                    out,
                    format!(
                        "  outcome moved and verified ({action}){}",
                        step.message
                            .as_deref()
                            .map(|m| format!(": {m}"))
                            .unwrap_or_default()
                    ),
                )?;
                if let Some(envrc) = &step.envrc {
                    w(out, format!("  {}", envrc.describe()))?;
                }
                if let Some(hooks) = &step.hooks {
                    w(out, format!("  {}", hooks.describe()))?;
                }
            }
            StepOutcome::Blocked => {
                w(out, "  outcome BLOCKED")?;
                for b in &step.blockers {
                    w(
                        out,
                        format!("    {}", render_diagnostic(b).replace('\n', "\n    ")),
                    )?;
                }
                if let Some(m) = &step.message {
                    w(out, format!("    {m}"))?;
                }
            }
            StepOutcome::Failed => {
                w(
                    out,
                    format!(
                        "  outcome FAILED: {}",
                        step.message.as_deref().unwrap_or("-")
                    ),
                )?;
                for d in &step.differences {
                    w(out, format!("    {d}"))?;
                }
            }
        }
    }
    if !plan.exceptions.is_empty() {
        w(out, "")?;
        w(out, "not migrated by design")?;
        for d in &plan.exceptions {
            w(
                out,
                format!("  {}", render_diagnostic(d).replace('\n', "\n  ")),
            )?;
        }
    }
    w(out, "")?;
    if plan.applied {
        w(
            out,
            format!(
                "{} step(s): {} moved and verified, {} blocked, {} failed",
                plan.steps.len(),
                plan.moved,
                plan.blocked,
                plan.failed
            ),
        )?;
        if let Some(p) = &plan.moved_current {
            w(out, format!("the worktree you were in moved: cd \"{p}\""))?;
        }
    } else {
        w(
            out,
            format!(
                "{} step(s): {} movable, {} blocked; nothing was changed. `majordomus worktree migrate` applies the movable ones",
                plan.steps.len(),
                plan.movable,
                plan.blocked
            ),
        )?;
    }
    Ok(())
}

fn repair(
    svc: &WorktreeService,
    dry_run: bool,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    let report = svc.repair(dry_run).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &report)?,
        OutputFormat::Text => {
            if report.pruned.is_empty() {
                w(
                    out,
                    "nothing to prune: every registered worktree still exists",
                )?;
            } else {
                for line in &report.pruned {
                    w(out, line)?;
                }
                w(
                    out,
                    format!(
                        "{} registration(s) {}",
                        report.pruned.len(),
                        if report.applied {
                            "dropped"
                        } else {
                            "would be dropped; nothing was changed"
                        }
                    ),
                )?;
            }
            for line in &report.repaired {
                w(out, line)?;
            }
            // Only what changed or still runs somebody else's hooks; a worktree already on
            // its own is the quiet case.
            for (path, hooks) in &report.hooks {
                if !matches!(hooks, HooksPath::Own { .. } | HooksPath::NotConfigured) {
                    w(out, format!("{path}\n  {}", hooks.describe()))?;
                }
            }
            if report.applied {
                w(
                    out,
                    "administrative links repaired where git found them stale",
                )?;
            }
        }
    }
    Ok(0)
}

fn remove(
    svc: &WorktreeService,
    selector: &str,
    force: bool,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<u8> {
    // Say what is about to go, and what it holds, before it goes: a removal that prints its
    // subject only afterwards has taught its lesson too late. The service refuses dirty
    // work without `force` regardless; this line is for the person who typed `--force`.
    if format == OutputFormat::Text {
        let record = svc.resolve(selector).map_err(refuse)?;
        let held = record
            .branch
            .clone()
            .unwrap_or_else(|| "a detached HEAD".into());
        let dirty = if record.path.is_dir() {
            crate::worktree::state::dirty_state(&record.path)
                .map(|d| d.summary())
                .unwrap_or_else(|_| "unknown".into())
        } else {
            "directory missing".into()
        };
        w(
            out,
            format!(
                "removing {} (holding {held}; {dirty}){}",
                record.path.display(),
                if force { "; forced" } else { "" }
            ),
        )?;
    }
    let report = svc.remove(selector, force).map_err(refuse)?;
    match format {
        OutputFormat::Json => json(out, &report)?,
        OutputFormat::Text => {
            w(out, format!("removed {}", report.path))?;
            if let Some(b) = &report.branch {
                w(
                    out,
                    format!("branch  {b} still exists (git branch -d {b} removes it)"),
                )?;
            }
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::UncommittedWorktree;
    use std::path::Path;

    fn git(cwd: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args([
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "init.defaultBranch=master",
            ])
            .args(args)
            .current_dir(cwd)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A repository with its own remote and one worktree on `spare`: merged into the trunk,
    /// pushed, clean, and therefore nominated by the listing.
    fn nominated() -> (tempfile::TempDir, WorktreeService, BranchState) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().canonicalize().expect("canonical tempdir");
        git(&root, &["init", "-q", "--bare", "origin.git"]);
        git(&root, &["init", "-q", "repo"]);
        let repo = root.join("repo");
        // absolute, so a push from inside the worktree reaches the same remote
        let origin = root.join("origin.git").to_string_lossy().to_string();
        git(&repo, &["remote", "add", "origin", origin.as_str()]);
        std::fs::write(repo.join("one.txt"), "one\n").expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "trunk"]);
        git(&repo, &["push", "-q", "-u", "origin", "master"]);
        git(&repo, &["switch", "-q", "-c", "spare"]);
        std::fs::write(repo.join("spare.txt"), "spare\n").expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "spare"]);
        git(&repo, &["push", "-q", "-u", "origin", "spare"]);
        git(&repo, &["switch", "-q", "master"]);
        git(
            &repo,
            &["merge", "-q", "--no-ff", "-m", "merge spare", "spare"],
        );
        git(&repo, &["push", "-q", "origin", "master"]);
        let svc = WorktreeService::open(&repo).expect("open the service");
        let at = svc.expected_path_of("spare").expect("the path of spare");
        let at = at.to_string_lossy().to_string();
        git(&repo, &["worktree", "add", "-q", at.as_str(), "spare"]);
        age_git(Path::new(&at));
        let t = svc.topology(Detail::Full).expect("topology");
        let b = t
            .branches
            .into_iter()
            .find(|b| b.name == "spare" && b.cleanup_eligible)
            .expect("the listing nominates spare");
        (tmp, svc, b)
    }

    /// Age a worktree's index, `HEAD` and `HEAD` reflog past any idle window: a fixture made
    /// a second ago is, to the liveness predicate, somebody's work in progress.
    fn age_git(worktree: &Path) {
        let gitdir = crate::worktree::state::git_dir_of(worktree).expect("a git directory");
        let then =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_800);
        for f in ["HEAD", "index", "logs/HEAD"] {
            if let Ok(file) = std::fs::File::options().write(true).open(gitdir.join(f)) {
                file.set_modified(then).expect("set the time");
            }
        }
    }

    /// The reclaim asks the liveness predicate: a worktree whose `HEAD` moved within the
    /// window is somebody's, and is refused with the predicate's reason.
    #[test]
    fn a_worktree_written_within_the_idle_window_is_refused_as_in_use() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        let gitdir = crate::worktree::state::git_dir_of(Path::new(&path)).unwrap();
        std::fs::File::options()
            .write(true)
            .open(gitdir.join("HEAD"))
            .unwrap()
            .set_modified(std::time::SystemTime::now())
            .unwrap();
        let why = refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.starts_with("in use:") && why.contains("HEAD"), "{why}");
        // and the list it comes from refuses it by name, removing nothing
        let mut buf = Vec::new();
        let code = reclaim(&svc, &[&b], OutputFormat::Json, &mut buf).unwrap();
        assert_eq!(code, 0);
        let v: Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(v["removed"], serde_json::json!([]));
        assert_eq!(v["refused"][0]["branch"], "spare");
        assert!(Path::new(&path).is_dir());
    }

    #[test]
    fn a_liveness_answer_renders_one_line_per_path_and_exits_ten_when_blind() {
        use crate::worktree::liveness::{
            LivenessReason, LivenessReport, LivenessSignal, LivenessVerdict, PathLiveness, SCHEMA,
        };
        let mut r = LivenessReport {
            schema: SCHEMA.into(),
            idle_seconds: 1200,
            complete: true,
            blind: Vec::new(),
            paths: vec![
                PathLiveness {
                    path: "/a".into(),
                    verdict: LivenessVerdict::Keep,
                    tree: None,
                    reasons: vec![LivenessReason {
                        signal: LivenessSignal::ProcessDirectory,
                        detail: "pid 1 (zsh)\thas its working directory inside it".into(),
                    }],
                },
                PathLiveness {
                    path: "/b".into(),
                    verdict: LivenessVerdict::Reclaim,
                    tree: None,
                    reasons: Vec::new(),
                },
            ],
        };
        let (code, text) = at_every_write(|out| render_liveness(&r, OutputFormat::Text, out));
        assert_eq!(code, 0);
        assert!(
            text.contains("keep\t/a\tprocess_directory: pid 1 (zsh) has its"),
            "{text}"
        );
        assert!(text.contains("reclaim\t/b\t-\n"), "{text}");
        assert!(text.contains("1 keep, 1 reclaim, idle window 1200s; every source was read"));
        r.complete = false;
        r.blind = vec!["the process table: ps listed no process".into()];
        let (code, text) = at_every_write(|out| render_liveness(&r, OutputFormat::Text, out));
        assert_eq!(code, EXIT_REFUSED);
        assert!(
            text.contains("blind\tthe process table: ps listed no process"),
            "{text}"
        );
        assert!(text.contains("INCOMPLETE"), "{text}");
        let (code, text) = at_every_write(|out| render_liveness(&r, OutputFormat::Json, out));
        assert_eq!(code, EXIT_REFUSED);
        assert!(text.contains("\"complete\": false"), "{text}");
        // the command: a relative path against the start, a bad window refused as usage
        let mut buf = Vec::new();
        let code = liveness(
            Path::new("/"),
            &["no/such".into()],
            Some("1m"),
            OutputFormat::Text,
            &mut buf,
        )
        .unwrap();
        assert_eq!(code, 0);
        assert!(String::from_utf8_lossy(&buf).starts_with("keep\t/no/such\t"));
        assert!(liveness(
            Path::new("/"),
            &["x".into()],
            Some("soon"),
            OutputFormat::Text,
            &mut buf
        )
        .is_err());
    }

    #[test]
    fn a_commit_made_after_the_listing_is_seen_by_the_reclaim() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        git(
            Path::new(&path),
            &["commit", "-q", "--allow-empty", "-m", "on one disk only"],
        );
        // the listing still says zero ahead; the reading taken now does not
        assert_eq!(b.upstream.as_ref().and_then(|u| u.ahead), Some(0));
        let why = refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("1 commit(s) ahead"), "{why}");
    }

    #[test]
    fn an_upstream_deleted_after_the_listing_is_seen_by_the_reclaim() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        // a commit the trunk lacks, pushed before the upstream is deleted: nothing but this
        // disk holds it once the remote branch is gone. It carries content, because an empty
        // commit holds nothing the trunk lacks and is rightly read as landed by content.
        std::fs::write(Path::new(&path).join("never-merged.txt"), "never merged\n").expect("write");
        git(Path::new(&path), &["add", "-A"]);
        git(Path::new(&path), &["commit", "-q", "-m", "never merged"]);
        git(Path::new(&path), &["push", "-q", "origin", "spare"]);
        git(
            Path::new(&path),
            &["push", "-q", "origin", "--delete", "spare"],
        );
        git(Path::new(&path), &["fetch", "-q", "--prune", "origin"]);
        let why = refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("is gone"), "{why}");
    }

    #[test]
    fn a_gone_upstream_whose_head_the_trunk_holds_is_not_refused() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        if !crate::worktree::liveness::answer(std::slice::from_ref(&path), DEFAULT_IDLE_SECONDS)
            .complete
        {
            eprintln!("this machine cannot be read: the liveness reading refuses first, which is its own test");
            return;
        }
        // merged on the forge, then deleted there: every commit is on the remote's trunk
        git(
            Path::new(&path),
            &["push", "-q", "origin", "--delete", "spare"],
        );
        git(Path::new(&path), &["fetch", "-q", "--prune", "origin"]);
        assert_eq!(
            refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS),
            Ok(false)
        );
    }

    #[test]
    fn uncommitted_changes_the_trunk_already_holds_are_removed_with_force() {
        let (tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        if !crate::worktree::liveness::answer(std::slice::from_ref(&path), DEFAULT_IDLE_SECONDS)
            .complete
        {
            eprintln!("this machine cannot be read: the liveness reading refuses first, which is its own test");
            return;
        }
        let repo = tmp.path().canonicalize().expect("canonical").join("repo");
        // the same record lands on the trunk through another branch
        std::fs::write(repo.join("late.txt"), "late\n").expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "late"]);
        git(&repo, &["push", "-q", "origin", "master"]);
        std::fs::write(Path::new(&path).join("late.txt"), "late\n").expect("write");
        assert_eq!(
            refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS),
            Ok(true),
            "everything uncommitted is already on the trunk"
        );
        std::fs::write(Path::new(&path).join("late.txt"), "late, and edited\n").expect("write");
        let why = refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("uncommitted work"), "{why}");
    }

    #[test]
    fn work_written_after_the_listing_is_seen_by_the_reclaim() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        if !crate::worktree::liveness::answer(std::slice::from_ref(&path), DEFAULT_IDLE_SECONDS)
            .complete
        {
            eprintln!("this machine cannot be read: the liveness reading refuses first, which is its own test");
            return;
        }
        assert_eq!(
            refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS),
            Ok(false),
            "nothing refuses a spare worktree"
        );
        std::fs::write(
            Path::new(&path).join("spare.txt"),
            "written after the listing\n",
        )
        .expect("write");
        let why = refusal(&svc, &b.name, &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("uncommitted work"), "{why}");
    }

    /// Commit `path` with `text` on the trunk of `repo` and push it.
    fn land_on_trunk(repo: &Path, path: &str, text: &str) {
        std::fs::write(repo.join(path), text).expect("write");
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", path]);
        git(repo, &["push", "-q", "origin", "master"]);
    }

    /// A branch with one file, pushed, squash-merged into the trunk and checked out in its
    /// own worktree: landed by content, never by ancestry.
    fn squashed(repo: &Path, svc: &WorktreeService, name: &str) -> String {
        git(repo, &["switch", "-q", "-c", name, "master"]);
        std::fs::write(repo.join(format!("{name}.txt")), "squashed\n").expect("write");
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", name]);
        git(repo, &["push", "-q", "-u", "origin", name]);
        git(repo, &["switch", "-q", "master"]);
        git(repo, &["merge", "-q", "--squash", name]);
        git(repo, &["commit", "-qm", "squash"]);
        git(repo, &["push", "-q", "origin", "master"]);
        let at = svc.expected_path_of(name).expect("a path");
        let at = at.to_string_lossy().to_string();
        git(repo, &["worktree", "add", "-q", at.as_str(), name]);
        age_git(Path::new(&at));
        at
    }

    #[test]
    fn the_listing_says_how_each_finished_worktree_goes_and_the_reclaim_takes_them() {
        let (tmp, svc, b) = nominated();
        let repo = tmp.path().canonicalize().expect("canonical").join("repo");
        let spare = b.worktree.clone().expect("a worktree");
        let landed = squashed(&repo, &svc, "landed");
        let both = squashed(&repo, &svc, "both");
        // a record that reached the trunk through another branch, uncommitted in two of them
        land_on_trunk(&repo, "late.txt", "late\n");
        for at in [&spare, &both] {
            std::fs::write(Path::new(at).join("late.txt"), "late\n").expect("write");
        }
        // the service reads the registered worktrees when it opens, as each command run does
        let svc = WorktreeService::open(&repo).expect("open the service");

        let text = at_every_line(|out| cleanup(&svc, OutputFormat::Text, false, out));
        assert!(
            text.starts_with("landed in the trunk (merged, or its content is there)"),
            "{text}"
        );
        for (branch, how) in [
            ("spare", "its uncommitted changes are already in the trunk)"),
            ("landed", "landed by content; the branch is kept)"),
            (
                "both",
                "landed by content, its uncommitted changes are in the trunk)",
            ),
        ] {
            assert!(
                text.lines().any(|l| l.trim_start().starts_with(branch)
                    && l.contains("majordomus worktree cleanup --remove")
                    && l.ends_with(how)),
                "{branch}: {text}"
            );
        }
        if !crate::worktree::liveness::answer(std::slice::from_ref(&spare), DEFAULT_IDLE_SECONDS)
            .complete
        {
            eprintln!("this machine cannot be read: the liveness reading refuses first, which is its own test");
            return;
        }
        git(
            &repo,
            &[
                "worktree",
                "lock",
                "--reason",
                "held by a test",
                both.as_str(),
            ],
        );
        // the listing above read each tree; what is asked here is the lock, not the window
        for at in [&spare, &landed, &both] {
            age_git(Path::new(at));
        }
        let svc = WorktreeService::open(&repo).expect("open the service");
        let why =
            refusal(&svc, "both", &both, DEFAULT_IDLE_SECONDS).expect_err("a lock is refused");
        assert!(why.contains("it is locked (held by a test)"), "{why}");

        // removing is done once: a writer refused midway would leave nothing to remove after
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(
            cleanup(&svc, OutputFormat::Text, true, &mut out).expect("reclaimed"),
            0
        );
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.contains("removed   spare\n"), "{text}");
        assert!(text.contains("removed   landed\n"), "{text}");
        assert!(text.contains("refused   both"), "{text}");
        assert!(text.contains("1 refused; no branch was deleted"), "{text}");
        assert!(!Path::new(&spare).exists() && !Path::new(&landed).exists());
        assert!(Path::new(&both).exists(), "the locked worktree stays");
    }

    #[test]
    fn nothing_finished_is_said_so() {
        let (tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("a worktree");
        let repo = tmp.path().canonicalize().expect("canonical").join("repo");
        git(&repo, &["worktree", "remove", path.as_str()]);
        git(&repo, &["branch", "-q", "-D", "spare"]);
        let text = at_every_line(|out| cleanup(&svc, OutputFormat::Text, false, out));
        assert!(text.starts_with("nothing is cleanup-eligible"), "{text}");
    }

    #[test]
    fn the_reclaim_refuses_what_it_cannot_read() {
        let (tmp, svc, b) = nominated();
        let root = tmp.path().canonicalize().expect("canonical");
        let repo = root.join("repo");
        let path = b.worktree.clone().expect("a worktree");

        let why = refusal(&svc, "nosuch", &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("the branch no longer exists"), "{why}");
        git(&repo, &["branch", "-q", "local"]);
        let why = refusal(&svc, "local", &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("no upstream"), "{why}");
        let gone = root.join("gone").to_string_lossy().to_string();
        let why = refusal(&svc, "spare", &gone, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(
            why.starts_with("in use:") && why.contains("it does not exist, or cannot be stat'ed"),
            "{why}"
        );

        if crate::worktree::liveness::answer(std::slice::from_ref(&path), DEFAULT_IDLE_SECONDS)
            .complete
        {
            let plain = root.join("plain");
            std::fs::create_dir(&plain).expect("mkdir");
            let why = refusal(
                &svc,
                "spare",
                &plain.to_string_lossy(),
                DEFAULT_IDLE_SECONDS,
            )
            .expect_err("refused");
            assert!(why.contains("could not read its working tree"), "{why}");

            let mut inside = std::process::Command::new("sleep")
                .arg("60")
                .current_dir(&path)
                .spawn()
                .expect("a process inside");
            let why = refusal(&svc, "spare", &path, DEFAULT_IDLE_SECONDS);
            inside.kill().expect("kill");
            inside.wait().expect("wait");
            let why = why.expect_err("refused");
            assert!(
                why.starts_with("in use:") && why.contains("has its working directory inside it"),
                "{why}"
            );
        }

        // the repository moved away after the listing: the branch cannot be read
        std::fs::rename(&repo, root.join("moved")).expect("move");
        let why = refusal(&svc, "spare", &path, DEFAULT_IDLE_SECONDS).expect_err("refused");
        assert!(why.contains("could not read the branch"), "{why}");
    }

    /// A writer that takes `lines` whole lines and refuses every write after them: a closed
    /// pipe, at a chosen line.
    struct Refusing {
        lines: usize,
        seen: usize,
        text: String,
    }

    impl Write for Refusing {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.seen >= self.lines {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the reader went away",
                ));
            }
            self.seen += buf.iter().filter(|b| **b == b'\n').count();
            self.text.push_str(&String::from_utf8_lossy(buf));
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Render once with the writer refusing at each line in turn — every write's failure is
    /// a transport error, never a panic or a silent success — and answer the whole text of
    /// the run that was let finish.
    fn at_every_line(render: impl FnMut(&mut Out<'_>) -> Result<u8>) -> String {
        let (code, text) = at_every_write(render);
        assert_eq!(code, 0);
        text
    }

    /// [`at_every_line`], answering the exit code of the run that was let finish with its
    /// text: for a rendering whose answer is a refusal.
    fn at_every_write(mut render: impl FnMut(&mut Out<'_>) -> Result<u8>) -> (u8, String) {
        for lines in 0..10_000 {
            let mut out = Refusing {
                lines,
                seen: 0,
                text: String::new(),
            };
            match render(&mut out) {
                Ok(code) => return (code, out.text),
                Err(Error::Transport(_)) => {}
                Err(e) => panic!("a refused write became {e:?}"),
            }
        }
        panic!("the rendering never finished");
    }

    #[test]
    fn an_issues_branch_is_its_id_and_slug_and_an_unknown_issue_is_refused() {
        let repo = crate::synthetic::SyntheticRepository::planned();
        let args = crate::cli::RepoArgs {
            repo: Some(repo.root().to_path_buf()),
            discovery: crate::cli::DiscoveryMode::Filesystem,
            share: Some(crate::synthetic::crate_share()),
            ..Default::default()
        };
        assert_eq!(
            issue_branch(&args, "I0001").unwrap(),
            "feature/I0001-work-I0001"
        );
        match issue_branch(&args, "I9999") {
            Err(Error::Refused { code, reason }) => {
                assert_eq!(code, crate::worktree::EXIT_MISSING);
                assert!(reason.contains("no issue 'I9999'"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
    }

    fn repo_args(at: &Path) -> crate::cli::RepoArgs {
        crate::cli::RepoArgs {
            repo: Some(at.to_path_buf()),
            discovery: crate::cli::DiscoveryMode::Vcs,
            strict: false,
            share: None,
        }
    }

    /// A repository whose tracked `.githooks/` the shared configuration names by its absolute
    /// path in the primary checkout: the value that sent every worktree to the primary's
    /// hooks (I2718).
    fn hooked() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().canonicalize().expect("canonical tempdir");
        git(&root, &["init", "-q", "repo"]);
        let repo = root.join("repo");
        std::fs::create_dir_all(repo.join(".githooks")).expect("mkdir");
        std::fs::write(repo.join(".githooks/pre-commit"), "#!/bin/sh\n").expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "hooks"]);
        let hooks = repo.join(".githooks").to_string_lossy().to_string();
        git(&repo, &["config", "core.hooksPath", hooks.as_str()]);
        (tmp, repo)
    }

    fn worktree_entry(label: &str, standing: WorkStanding) -> UncommittedWorktree {
        UncommittedWorktree {
            path: format!("/r-wt/{label}"),
            branch: Some(label.into()),
            label: label.into(),
            work: DirtyState {
                untracked: 1,
                ..DirtyState::default()
            },
            paths: 1,
            oldest_change: None,
            age_seconds: None,
            age: None,
            task: None,
            episodes: Vec::new(),
            process_inside: None,
            held_by: Vec::new(),
            standing,
            remedy: format!("git -C /r-wt/{label} stash push --include-untracked"),
        }
    }

    #[test]
    fn the_uncommitted_reading_renders_every_standing_and_refuses_with_the_services_words() {
        let declared = Threshold::resolve(Some("12h"), None).expect("a threshold");
        let mut held = worktree_entry("held", WorkStanding::Held);
        held.held_by = vec!["task t-1".into()];
        held.age = Some("3 hours".into());
        let report = UncommittedReport {
            schema: "test".into(),
            observed_at: "2026-10-15T00:00:00Z".into(),
            threshold: declared.clone(),
            worktrees: vec![worktree_entry("gone", WorkStanding::Abandoned), held],
            tallies: crate::worktree::UncommittedTallies {
                measured: 2,
                uncommitted: 2,
                held: 1,
                recent: 0,
                abandoned: 1,
            },
            findings: vec!["one work tree would not answer".into()],
        };
        let text = at_every_line(|out| {
            uncommitted(Ok(report.clone()), &declared, OutputFormat::Text, out)
        });
        assert!(
            text.contains("judged against 12h (session.stranded_after)"),
            "{text}"
        );
        assert!(
            text.contains("oldest changed an unknown time ago"),
            "{text}"
        );
        assert!(text.contains("held by nothing"), "{text}");
        assert!(text.contains("held by task t-1"), "{text}");
        assert!(text.contains("preserve: git -C /r-wt/gone"), "{text}");
        assert!(
            text.contains("note: one work tree would not answer"),
            "{text}"
        );
        assert!(text.contains("1 abandoned, 0 recent, 1 held"), "{text}");

        let absent = Threshold::resolve(None, None).expect("no threshold");
        let text =
            at_every_line(|out| uncommitted(Ok(report.clone()), &absent, OutputFormat::Text, out));
        assert!(text.contains("judged against no threshold"), "{text}");
        let json =
            at_every_line(|out| uncommitted(Ok(report.clone()), &absent, OutputFormat::Json, out));
        assert!(json.contains("\"worktrees\""), "{json}");

        let refused = crate::worktree::WorktreeError::GitUnavailable {
            reason: "no git".into(),
        };
        let mut out = Vec::new();
        match uncommitted(Err(refused), &absent, OutputFormat::Text, &mut out) {
            Err(Error::Refused { reason, .. }) => assert!(reason.contains("no git"), "{reason}"),
            other => panic!("expected the service's refusal, got {other:?}"),
        }
        assert!(out.is_empty(), "nothing is printed for a refused reading");
    }

    #[test]
    fn worktree_uncommitted_refuses_a_threshold_that_is_not_a_duration_and_reads_a_repository() {
        let run_with = |at: &Path, older_than: &str| {
            run(WorktreeArgs {
                repo: repo_args(at),
                command: Some(WorktreeCommand::Uncommitted {
                    older_than: Some(older_than.into()),
                }),
                format: OutputFormat::Json,
            })
        };
        let (_tmp, repo) = hooked();
        match run_with(&repo, "soon") {
            Err(Error::Refused { code, reason }) => {
                assert_eq!(code, crate::cli::EXIT_USAGE);
                assert!(reason.starts_with("worktree uncommitted: "), "{reason}");
            }
            other => panic!("expected a usage refusal, got {other:?}"),
        }
        assert_eq!(run_with(&repo, "1h").expect("a reading"), 0);
        // a directory that is no repository: the threshold is read, the service refuses
        let plain = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            run_with(plain.path(), "1h"),
            Err(Error::Refused { .. })
        ));
    }

    /// A create that could not reach the trunk's remote warns, and a reader gone at that
    /// line is a transport error like any other; each attempt is a new branch, because a
    /// rerun of the same one would find it made and have nothing to warn about.
    #[test]
    fn a_create_that_could_not_fetch_warns_and_a_refused_warning_is_a_transport_error() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().canonicalize().expect("canonical tempdir");
        git(&root, &["init", "-q", "repo"]);
        let repo = root.join("repo");
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "root"]);
        let gone = root.join("gone.git").to_string_lossy().to_string();
        git(&repo, &["remote", "add", "origin", gone.as_str()]);
        git(&repo, &["config", "branch.master.remote", "origin"]);
        let svc = WorktreeService::open(&repo).expect("open the service");
        for lines in 0..20 {
            let mut out = Refusing {
                lines,
                seen: 0,
                text: String::new(),
            };
            let branch = format!("topic-{lines}");
            match create(&svc, &branch, None, false, OutputFormat::Text, &mut out) {
                Ok(code) => {
                    assert_eq!(code, 0);
                    assert!(
                        out.text
                            .contains("warning could not fetch master from origin"),
                        "{}",
                        out.text
                    );
                    return;
                }
                Err(Error::Transport(_)) => {}
                Err(e) => panic!("a refused write became {e:?}"),
            }
        }
        panic!("the rendering never finished");
    }

    #[test]
    fn create_migrate_and_repair_say_which_hooks_a_worktree_runs() {
        let (tmp, repo) = hooked();
        let svc = WorktreeService::open(&repo).expect("open the service");

        // ensure, so that every rerun of the rendering finds the worktree it made
        let text = at_every_line(|out| create(&svc, "topic", None, true, OutputFormat::Text, out));
        assert!(text.contains(".githooks, its own"), "{text}");

        // a worktree made by hand outside the container is moved home and bound again
        let root = tmp.path().canonicalize().expect("canonical tempdir");
        let away = root.join("away").to_string_lossy().to_string();
        git(
            &repo,
            &["worktree", "add", "-q", "-b", "moved", away.as_str()],
        );
        // the service reads the registrations when it is opened
        let svc = WorktreeService::open(&repo).expect("open the service again");
        let plan = migrate::apply(
            &svc,
            &MigrationOptions {
                allow_copy: false,
                only: Vec::new(),
                include_ephemeral: true,
            },
        )
        .expect("the migration");
        let step = plan
            .steps
            .iter()
            .find(|s| s.branch == "moved")
            .unwrap_or_else(|| panic!("the moved step: {plan:?}"));
        assert_eq!(step.outcome, StepOutcome::Moved, "{step:?}");
        assert!(
            matches!(step.hooks, Some(HooksPath::Set { .. })),
            "{:?}",
            step.hooks
        );
        let text = at_every_line(|out| render_plan(&plan, out).map(|()| 0));
        assert!(text.contains("  hooks   "), "{text}");
        // a plan recorded before moves carried hooks has none to say
        let mut older = plan.clone();
        for s in older.steps.iter_mut() {
            s.hooks = None;
        }
        let text = at_every_line(|out| render_plan(&older, out).map(|()| 0));
        assert!(
            text.contains("outcome moved") && !text.contains("  hooks   "),
            "{text}"
        );

        // a worktree whose tree lost the directory keeps the primary's, and repair says so
        // on every run; one already on its own is the quiet case
        let bare = root.join("bare").to_string_lossy().to_string();
        git(
            &repo,
            &["worktree", "add", "-q", "-b", "bare", bare.as_str()],
        );
        std::fs::remove_dir_all(Path::new(&bare).join(".githooks")).expect("rm");
        let svc = WorktreeService::open(&repo).expect("open the service again");
        let text = at_every_line(|out| repair(&svc, false, OutputFormat::Text, out));
        assert!(text.contains("the primary checkout's"), "{text}");
        assert!(!text.contains("its own"), "{text}");
    }

    /// `worktree status` and `worktree trunk` render one reading of the distance from the
    /// remote trunk: a stale checkout is flagged and given its remedy, and `trunk` refuses
    /// while it stays stale; brought current, both say ok and suggest nothing.
    #[test]
    fn status_and_trunk_flag_a_stale_checkout_and_trunk_refuses_it() {
        use crate::worktree::trunk::fixture;
        let (repo, _origin) = fixture::layered(6, Some((2, 5)));
        let svc = WorktreeService::open(repo.root()).expect("open the service");
        let render = |f: &dyn Fn(&mut Out<'_>) -> Result<u8>| at_every_write(f);

        let (_, text) = render(&|out| status(&svc, OutputFormat::Text, out));
        assert!(
            text.contains("\ncurrency    !!  stale: this checkout is 6 commit(s) behind"),
            "{text}"
        );
        assert!(
            text.contains("\n            git fetch; commit or rescue uncommitted work, then: "),
            "{text}"
        );
        let (code, text) = render(&|out| trunk(&svc, OutputFormat::Text, out));
        assert_eq!(code, EXIT_REFUSED);
        assert!(
            text.starts_with("stale: this checkout is 6 commit(s) behind")
                && text.contains("\nremedy: git fetch;"),
            "{text}"
        );
        let (code, text) = render(&|out| trunk(&svc, OutputFormat::Json, out));
        assert_eq!(code, EXIT_REFUSED);
        let v: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(
            (v["standing"].as_str(), v["checkout"]["behind"].as_u64()),
            (Some("stale"), Some(6))
        );
        // the command line reaches the same reading, and the same exit
        let args = WorktreeArgs {
            repo: repo_args(repo.root()),
            command: Some(WorktreeCommand::Trunk),
            format: OutputFormat::Json,
        };
        assert_eq!(run(args).expect("a reading"), EXIT_REFUSED);
        // and refuses a directory no repository holds before it measures anything
        let plain = tempfile::tempdir().expect("tempdir");
        let args = WorktreeArgs {
            repo: repo_args(plain.path()),
            command: Some(WorktreeCommand::Trunk),
            format: OutputFormat::Json,
        };
        assert!(matches!(run(args), Err(Error::Refused { .. })));

        fixture::git(repo.root(), &["merge", "-q", "--ff-only", "origin/master"]);
        let (code, text) = render(&|out| trunk(&svc, OutputFormat::Text, out));
        assert_eq!(code, 0);
        assert!(
            text.starts_with("current: ") && !text.contains("remedy:"),
            "{text}"
        );
        let (_, text) = render(&|out| status(&svc, OutputFormat::Text, out));
        assert!(text.contains("\ncurrency    ok  current: "), "{text}");
    }

    /// What a reconcile wrote to a buffer, with its exit code.
    fn reconciled(
        svc: &WorktreeService,
        selector: Option<&str>,
        format: OutputFormat,
    ) -> (u8, String) {
        let mut out: Vec<u8> = Vec::new();
        let code = reconcile(svc, selector, None, format, &mut out).expect("reconcile");
        (code, String::from_utf8(out).expect("utf-8"))
    }

    /// The reading a person reads: what is removable on proof is marked, every state is
    /// tallied, the last line is the verdict, and nothing was removed.
    #[test]
    fn the_reconciliation_marks_what_is_removable_on_proof() {
        let (_tmp, svc, b) = nominated();
        let (code, text) = reconciled(&svc, None, OutputFormat::Text);
        assert_eq!(code, 0);
        let first = text.lines().next().expect("a line");
        assert!(first.starts_with("PROVEN merged"), "{text}");
        assert!(first.contains("remove_worktree_and_delete_branch") && first.ends_with("spare"));
        assert!(text.contains("    1  merged"), "{text}");
        assert!(
            text.trim_end().ends_with(
                "1 of 1 subject(s) removable on proof: majordomus worktree reconcile --apply"
            ),
            "{text}"
        );
        let path = b.worktree.clone().expect("spare is checked out");
        assert!(
            std::path::Path::new(&path).exists(),
            "a reading removes nothing"
        );

        let (_, document) = reconciled(&svc, None, OutputFormat::Json);
        let plan: Reconciliation = serde_json::from_str(&document).expect("the plan as JSON");
        assert_eq!(plan.entries[0].branch.as_deref(), Some("spare"));
        assert_eq!(plan.entries[0].head, b.head);
        assert!(plan.entries[0].automatic && !plan.settled);
    }

    /// The act removes what is proven, says how to bring a deleted branch back, and a
    /// second act finds nothing; the same outcome is a document in JSON.
    #[test]
    fn the_act_takes_what_is_proven_and_then_nothing() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("spare is checked out");
        let options = Some(ReconcileOptions::default());
        let mut out: Vec<u8> = Vec::new();
        let code = reconcile(&svc, None, options, OutputFormat::Text, &mut out).expect("apply");
        let text = String::from_utf8(out).expect("utf-8");
        assert_eq!(code, 0);
        assert!(text.contains(&format!("removed   {path}")), "{text}");
        assert!(
            text.contains(&format!("restore: git branch spare {}", b.head)),
            "{text}"
        );
        assert!(
            text.trim_end().ends_with(
                "worktree reconcile: 1 worktree(s) removed, 1 branch(es) deleted, 0 refused"
            ),
            "{text}"
        );
        assert!(!std::path::Path::new(&path).exists());

        let mut out: Vec<u8> = Vec::new();
        reconcile(&svc, None, options, OutputFormat::Json, &mut out).expect("apply again");
        let again: ReconcileOutcome = serde_json::from_slice(&out).expect("the outcome as JSON");
        assert_eq!(again, ReconcileOutcome::default());

        // a refusal is a line of its own, naming the subject and why
        let refused = ReconcileOutcome {
            refused: vec![crate::worktree::ReconcileRefusal {
                subject: "feature/x".into(),
                reason: "it no longer exists".into(),
            }],
            ..ReconcileOutcome::default()
        };
        let mut out: Vec<u8> = Vec::new();
        render_outcome(&refused, OutputFormat::Text, &mut out).expect("render");
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.starts_with("refused   feature/x"), "{text}");
        assert!(text.contains("it no longer exists") && text.contains("1 refused"));
    }

    /// One subject says why it stands where it does and which guarded command takes its
    /// step; a name that is no subject is the missing-artifact code, not an empty answer.
    #[test]
    fn one_subject_says_why_it_stands_where_it_does() {
        let (_tmp, svc, b) = nominated();
        let path = b.worktree.clone().expect("spare is checked out");
        let (code, text) = reconciled(&svc, Some("spare"), OutputFormat::Text);
        assert_eq!(code, 0);
        for wanted in [
            "subject   spare",
            "worktree  ",
            "state     merged",
            "step      remove_worktree_and_delete_branch   (removable on proof)",
            "because   the trunk reaches the branch, and it was published",
        ] {
            assert!(text.contains(wanted), "no '{wanted}' in:\n{text}");
        }
        assert!(text.contains(&format!("head      {}", b.head)));
        assert!(
            text.contains(&format!(
                "command   git worktree remove {path} && git update-ref -d refs/heads/spare {}",
                b.head
            )),
            "{text}"
        );

        let (_, document) = reconciled(&svc, Some("spare"), OutputFormat::Json);
        let entry: ReconcileEntry = serde_json::from_str(&document).expect("the entry as JSON");
        assert_eq!(entry.subject(), "spare");

        let mut out: Vec<u8> = Vec::new();
        match reconcile(
            &svc,
            Some("no-such-branch"),
            None,
            OutputFormat::Text,
            &mut out,
        ) {
            Err(Error::Refused { code, reason }) => {
                assert_eq!(code, EXIT_MISSING);
                assert!(reason.contains("'no-such-branch'"), "{reason}");
            }
            other => panic!("an unknown subject was answered: {other:?}"),
        }
        assert!(out.is_empty());

        // a subject that is kept prints no marker and no command, and one that merges
        // cleanly says how far behind it is
        let held = ReconcileEntry {
            branch: Some("feature/later".into()),
            worktree: None,
            head: "0123abc".into(),
            state: crate::worktree::WorkState::Stale,
            step: crate::worktree::ReconcileStep::Keep,
            automatic: false,
            scratch: false,
            here: false,
            relation: Some(crate::worktree::TrunkRelation::Mergeable),
            behind: Some(2),
            reasons: vec!["the trunk has moved since it left".into()],
            command: String::new(),
        };
        let mut out: Vec<u8> = Vec::new();
        render_entry(&held, OutputFormat::Text, &mut out).expect("render");
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.contains("step      keep\n"), "{text}");
        assert!(text.contains("behind    2 trunk commit(s)"));
        assert!(!text.contains("command") && !text.contains("worktree  "));
    }

    /// Every line of the reading, of one subject and of the act is a write a reader that
    /// went away refuses, and each refusal is a transport error; let finish, each rendering
    /// says everything it holds.
    #[test]
    fn every_reconcile_rendering_survives_a_reader_that_goes_away() {
        let (_tmp, svc, b) = nominated();
        let plan = svc.reconciliation().expect("the reading");
        let text = at_every_line(|mut out| {
            render_reconciliation(&plan, OutputFormat::Text, &mut out).map(|()| 0)
        });
        assert!(text.starts_with("PROVEN merged"), "{text}");
        assert!(text.contains("    1  merged\n"), "{text}");
        assert!(text.trim_end().ends_with(&plan.summary()), "{text}");
        // a subject that is not proven carries no marker
        let mut unproven = plan.clone();
        for e in unproven.entries.iter_mut() {
            e.automatic = false;
        }
        let text = at_every_line(|mut out| {
            render_reconciliation(&unproven, OutputFormat::Text, &mut out).map(|()| 0)
        });
        assert!(text.starts_with("       merged"), "{text}");

        // one subject with every optional line: its worktree, how far behind, why, and how
        let mut entry = plan.entries[0].clone();
        entry.behind = Some(3);
        let text =
            at_every_line(|mut out| render_entry(&entry, OutputFormat::Text, &mut out).map(|()| 0));
        let path = b.worktree.clone().expect("spare is checked out");
        for wanted in [
            "subject   spare\n".to_string(),
            format!("worktree  {path}\n"),
            format!("head      {}\n", b.head),
            "state     merged\n".to_string(),
            "step      remove_worktree_and_delete_branch   (removable on proof)\n".to_string(),
            "behind    3 trunk commit(s)\n".to_string(),
            "because   ".to_string(),
            "command   git worktree remove ".to_string(),
        ] {
            assert!(text.contains(&wanted), "no '{wanted}' in:\n{text}");
        }

        // the act: what went, how to bring a branch back, and what was left with why
        let outcome = ReconcileOutcome {
            removed: vec!["/r-wt/feature/x".into()],
            deleted: vec![crate::worktree::DeletedBranch {
                branch: "feature/x".into(),
                head: "0123abc".into(),
            }],
            refused: vec![crate::worktree::ReconcileRefusal {
                subject: "feature/y".into(),
                reason: "changed since it was listed".into(),
            }],
        };
        let text = at_every_line(|mut out| {
            render_outcome(&outcome, OutputFormat::Text, &mut out).map(|()| 0)
        });
        assert!(text.starts_with("removed   /r-wt/feature/x\n"), "{text}");
        assert!(
            text.contains("deleted   feature/x")
                && text.contains("restore: git branch feature/x 0123abc"),
            "{text}"
        );
        assert!(
            text.contains("refused   feature/y") && text.contains("changed since it was listed"),
            "{text}"
        );
        assert!(
            text.trim_end()
                .ends_with("1 worktree(s) removed, 1 branch(es) deleted, 1 refused"),
            "{text}"
        );
    }

    /// A repository git can no longer read is refused by the reading and by the act with
    /// the service's words and nothing printed; a directory no repository holds is refused
    /// before anything is read; and the command line reaches one subject of a repository.
    #[test]
    fn worktree_reconcile_refuses_what_git_cannot_read() {
        let (tmp, svc, _b) = nominated();
        let repo = tmp
            .path()
            .canonicalize()
            .expect("canonical tempdir")
            .join("repo");
        let args = |at: &Path, selector: Option<&str>| WorktreeArgs {
            repo: repo_args(at),
            command: Some(WorktreeCommand::Reconcile {
                selector: selector.map(str::to_string),
                apply: false,
                include_scratch: false,
            }),
            format: OutputFormat::Json,
        };
        assert_eq!(run(args(&repo, Some("spare"))).expect("one subject"), 0);
        let plain = tempfile::tempdir().expect("tempdir");
        assert!(matches!(
            run(args(plain.path(), None)),
            Err(Error::Refused { .. })
        ));

        // a remote-tracking ref naming no object: no reading of what is published is possible
        std::fs::write(
            repo.join(".git/refs/remotes/origin/broken"),
            "1111111111111111111111111111111111111111\n",
        )
        .expect("write");
        for apply in [None, Some(ReconcileOptions::default())] {
            let mut out: Vec<u8> = Vec::new();
            match reconcile(&svc, None, apply, OutputFormat::Text, &mut out) {
                Err(Error::Refused { reason, .. }) => assert!(!reason.is_empty()),
                other => panic!("an unreadable repository was answered: {other:?}"),
            }
            assert!(out.is_empty(), "nothing is printed for a refused reading");
        }
    }
}
