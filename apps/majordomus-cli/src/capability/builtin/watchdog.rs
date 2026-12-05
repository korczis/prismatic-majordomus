//! The `watchdog` module: which waiting work is stalled, and the bounded response to it
//! (I3182, I4009; `docs/WATCHDOG.md`).
//!
//! Three capabilities. `watchdog.status` reads: every queued or running run on master,
//! every carrier record of this machine, every exclusive mesh claim and the release
//! currency, each judged against its own deadline. `watchdog.act` does what the reading
//! calls for: one rerun of the failed jobs of a trunk check run that was never retried and
//! publishes nothing, and an escalation, once per state, on the `watchdog` issue and into
//! the mesh. `watchdog.carrier` records the state a release or landing carrier is in, so
//! that the first two can see it.
//!
//! ```
//! use majordomus_cli::capability::builtin::modules;
//! let m = modules().into_iter().find(|m| m.id.as_str() == "watchdog").unwrap();
//! let ids: Vec<&str> = m.capabilities.iter().map(|c| c.capability.id.as_str()).collect();
//! assert_eq!(ids, ["watchdog.status", "watchdog.act", "watchdog.carrier"]);
//! ```

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{
    BenchmarkPolicy, CapabilityKind, CliExposure, Exposure, Stability, WaiverReason,
};
use crate::capability::module::ModuleDescriptor;
use crate::capability::CachePolicy;
use crate::watchdog::act::{act, owner, GithubChannel, Ledger};
use crate::watchdog::carrier::{record, CarrierInput, Recorded};
use crate::watchdog::{fixture_sources, report, snapshot, sources, Report};
use crate::{capability, module};

use super::{get, mcp, post};

fn cli(words: &[&str]) -> Option<CliExposure> {
    Some(CliExposure {
        path: words.iter().map(|w| w.to_string()).collect(),
    })
}

#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// The input of `watchdog.status`.
pub struct StatusInput {
    /// Judge this snapshot (a file inside the repository) instead of reading the sources:
    /// what a fixture replays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// The input of `watchdog.act`.
pub struct ActInput {
    /// Say what would be done and do nothing.
    #[serde(default)]
    pub dry_run: bool,
    /// The GitHub login an escalation names, so that its owner is notified (default: the
    /// repository's owner).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention: Option<String>,
    /// Act on this snapshot instead of the sources; only with `dry_run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<String>,
}

impl BenchmarkCases for StatusInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new("default", StatusInput::default())]
    }
}

impl BenchmarkCases for ActInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new(
            "dry-run",
            ActInput {
                dry_run: true,
                ..ActInput::default()
            },
        )]
    }
}

impl BenchmarkCases for CarrierInput {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![NamedCase::new(
            "a-state",
            CarrierInput {
                name: "bench".into(),
                state: Some("waiting".into()),
                ..CarrierInput::default()
            },
        )]
    }
}

fn root(ctx: &Context) -> &Path {
    Path::new(&ctx.index.repository.root)
}

fn judged(ctx: &Context, observed: Option<&str>) -> Result<Report, CapabilityError> {
    match observed {
        Some(path) => {
            let o = snapshot(root(ctx), path).map_err(CapabilityError::InvalidInput)?;
            Ok(report(&o, fixture_sources()))
        }
        None => {
            let (o, states) = sources::gather(ctx, sources::GH, sources::carrier_dir());
            Ok(report(&o, states))
        }
    }
}

fn status(ctx: &Context, input: StatusInput) -> Result<Report, CapabilityError> {
    judged(ctx, input.observed.as_deref())
}

fn act_now(ctx: &Context, input: ActInput) -> Result<Report, CapabilityError> {
    if input.observed.is_some() && !input.dry_run {
        return Err(CapabilityError::InvalidInput(
            "a snapshot is replayed only with dry_run: the watchdog acts on what it read itself"
                .into(),
        ));
    }
    let mut report = judged(ctx, input.observed.as_deref())?;
    let mut channel = GithubChannel {
        program: sources::GH.into(),
        root: root(ctx),
        cooperation: ctx.mesh.cooperation(),
    };
    let mut ledger = if input.dry_run {
        Ledger::default()
    } else {
        Ledger::load()
    };
    let now = sources::now();
    // an escalation nobody is notified of is the silence it exists to end: without a name,
    // the repository's owner is named
    let mention = match (&input.mention, input.dry_run) {
        (Some(m), _) => Some(m.clone()),
        (None, true) => None,
        (None, false) => owner(sources::GH, root(ctx)),
    };
    report.acts = act(
        &report.findings,
        &mut channel,
        &mut ledger,
        now,
        input.dry_run,
        mention.as_deref(),
    );
    Ok(report)
}

fn carrier(_: &Context, input: CarrierInput) -> Result<Recorded, CapabilityError> {
    record(&input).map_err(CapabilityError::InvalidInput)
}

/// The `watchdog` module.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "watchdog",
        title: "The watchdog",
        description: "Which waiting work is stalled, on what evidence, and the bounded response to it: a deadline for each kind of wait (a queued or running run on master, a release or landing carrier in a named state, an exclusive mesh claim, landed work waiting for a release), progress rather than a heartbeat as the proof of life, one rerun of a failed trunk check that publishes nothing, and an escalation once per state on a GitHub issue and into the mesh, off the host the work runs on (I3182, I4009).",
        stability: Stability::Experimental,
        capabilities: [
            capability! {
                id: "watchdog.status",
                title: "Which waiting work is stalled",
                description: "Every queued or running workflow run on master, every failed one whose workflow has not since passed, every carrier record of this machine, every exclusive mesh claim and the release currency, each judged against the deadline of its own kind and state: waiting, failed, orphaned (its process is gone and it never recorded its end) or overdue, with its age, deadline, evidence, the command that shows it again and what `watchdog.act` would do. A source that cannot be read is listed with its reason, never answered as quiet. Reads only; `observed` replays a snapshot.",
                input: StatusInput,
                output: Report,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_watchdog_status"),
                    http: get("/api/v1/watchdog"),
                    cli: cli(&["watchdog", "status"]),
                },
                tags: ["watchdog", "monitor", "liveness", "observability"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::ExternalDependency },
                handler: status,
            }
            .reads_only_locally(),
            capability! {
                id: "watchdog.act",
                kind: CapabilityKind::Command,
                title: "Recover what is safe to repeat, escalate the rest",
                description: "Reads as watchdog.status does, then acts: reruns the failed jobs of a trunk check run whose first attempt failed, once (GitHub's attempt counter and this machine's ledger both bound it; a release or deploy run is never rerun), and escalates every overdue, orphaned or failed finding not escalated before in the same state — one comment on the open issue labelled `watchdog` (opened when there is none) with a marker per finding, the `stalled` label on that issue while anything is stalled and off it once nothing is, and a review request into the mesh when this process holds it. `dry_run` says what it would do and does nothing.",
                input: ActInput,
                output: Report,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_watchdog_act"),
                    http: post("/api/v1/watchdog/act"),
                    cli: cli(&["watchdog", "act"]),
                },
                tags: ["watchdog", "liveness", "recovery"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::Destructive },
                handler: act_now,
            },
            capability! {
                id: "watchdog.carrier",
                kind: CapabilityKind::Command,
                title: "Record the state a carrier is in",
                description: "Records a release or landing carrier's state, the deadline it declares for that state, its process and its mesh session in this user's state directory, where watchdog.status reads it. Recording the state it is already in keeps the moment it entered it: a beat is not progress, so a carrier that repeats one state past its deadline reads overdue. `done` records its end.",
                input: CarrierInput,
                output: Recorded,
                stability: Stability::Experimental,
                exposure: Exposure {
                    mcp: mcp("majordomus_watchdog_carrier"),
                    http: post("/api/v1/watchdog/carrier"),
                    cli: cli(&["watchdog", "carrier"]),
                },
                tags: ["watchdog", "liveness", "release"],
                cache: CachePolicy::Disabled,
                benchmark: BenchmarkPolicy::Waived { reason: WaiverReason::Destructive },
                handler: carrier,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three stalls of 2026-12-03 and 2026-12-04, replayed through the capability from
    /// the fixture the test case uses: each is found, overdue, and escalated.
    #[test]
    fn the_stalls_of_december_are_found_through_the_capability() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = crate::monitor::testing::context(&repo);
        let fixture = include_str!("../../../../../test/fixtures/watchdog/stalls-20261203.json");
        let at = Path::new(&ctx.index.repository.root).join("stalls.json");
        std::fs::write(&at, fixture).unwrap();
        let r = status(
            &ctx,
            StatusInput {
                observed: Some("stalls.json".into()),
            },
        )
        .unwrap();
        let keys: Vec<&str> = r
            .findings
            .iter()
            .filter(|f| f.standing != crate::watchdog::Standing::Waiting)
            .map(|f| f.key.as_str())
            .collect();
        assert_eq!(r.stalled, 4, "{keys:?}");
        assert!(
            keys.iter()
                .any(|k| k.starts_with("trunk_run:47100000001:queued")),
            "{keys:?}"
        );
        assert!(
            keys.iter()
                .any(|k| k.starts_with("carrier:release-v1.5.0:waiting-for-master-ci")),
            "{keys:?}"
        );
        assert!(keys.contains(&"release:overdue"), "{keys:?}");
        assert!(
            keys.iter()
                .any(|k| k.starts_with("trunk_run:47113579011:failed:1")),
            "{keys:?}"
        );

        let dry = act_now(
            &ctx,
            ActInput {
                dry_run: true,
                mention: None,
                observed: Some("stalls.json".into()),
            },
        )
        .unwrap();
        assert!(
            dry.acts.iter().all(|a| a.did == "planned"),
            "{:?}",
            dry.acts
        );
        assert!(
            dry.acts.iter().any(|a| a
                .detail
                .contains("rerun the failed jobs of run 47113579011")),
            "{:?}",
            dry.acts
        );
        assert!(matches!(
            act_now(
                &ctx,
                ActInput {
                    dry_run: false,
                    mention: None,
                    observed: Some("stalls.json".into())
                }
            ),
            Err(CapabilityError::InvalidInput(_))
        ));
        assert!(matches!(
            status(
                &ctx,
                StatusInput {
                    observed: Some("../etc/passwd".into())
                }
            ),
            Err(CapabilityError::InvalidInput(_))
        ));
    }

    /// Acting for real reads the live sources, keeps the ledger and asks the owner's name;
    /// with no `gh` every escalation is reported failed rather than silently dropped. A
    /// snapshot that is no snapshot is refused even in a dry run.
    #[test]
    fn acting_for_real_without_gh_reports_what_it_could_not_deliver() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let ctx = crate::monitor::testing::context(&repo);
        let r = act_now(&ctx, ActInput::default()).unwrap();
        assert!(r.sources.iter().any(|s| s.source == "github" && !s.read));
        assert!(r.acts.iter().all(|a| a.did == "failed"), "{:?}", r.acts);
        let named = act_now(
            &ctx,
            ActInput {
                mention: Some("o".into()),
                ..ActInput::default()
            },
        );
        assert!(named.is_ok());
        let live = status(&ctx, StatusInput::default()).unwrap();
        assert!(!live.sources.is_empty());
        std::fs::write(Path::new(&ctx.index.repository.root).join("bad.json"), "x").unwrap();
        assert!(matches!(
            act_now(
                &ctx,
                ActInput {
                    dry_run: true,
                    observed: Some("bad.json".into()),
                    ..ActInput::default()
                }
            ),
            Err(CapabilityError::InvalidInput(_))
        ));
        assert!(matches!(
            act_now(
                &ctx,
                ActInput {
                    dry_run: true,
                    observed: Some("absent.json".into()),
                    ..ActInput::default()
                }
            ),
            Err(CapabilityError::InvalidInput(_))
        ));
        let bad = CarrierInput {
            name: "../x".into(),
            state: Some("s".into()),
            ..CarrierInput::default()
        };
        assert!(matches!(
            carrier(&ctx, bad),
            Err(CapabilityError::InvalidInput(_))
        ));
        let good = CarrierInput {
            name: "capability-test".into(),
            state: Some("s".into()),
            ..CarrierInput::default()
        };
        assert!(carrier(&ctx, good).unwrap().progressed);
    }

    #[test]
    fn every_benchmark_case_is_one_that_runs_here() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let index = repo.index().unwrap();
        let ctx = CaseContext { index: &index };
        assert_eq!(StatusInput::benchmark_cases(&ctx).len(), 1);
        assert!(ActInput::benchmark_cases(&ctx)[0].input.dry_run);
        assert_eq!(CarrierInput::benchmark_cases(&ctx)[0].input.name, "bench");
    }

    /// The three places the watchdog runs durably all run `watchdog act`: GitHub's schedule,
    /// and a hub's systemd or launchd service off GitHub, which watches the queue GitHub's
    /// own schedule waits in.
    #[test]
    fn every_durable_runner_runs_the_act() {
        let workflow = include_str!("../../../../../.github/workflows/watchdog.yml");
        let service = include_str!("../../../assets/watchdog/majordomus-watchdog.service");
        let timer = include_str!("../../../assets/watchdog/majordomus-watchdog.timer");
        let plist = include_str!("../../../assets/watchdog/cz.majordomus.watchdog.plist");
        assert!(workflow.contains("watchdog act") && workflow.contains("schedule:"));
        assert!(workflow.contains("issues: write") && workflow.contains("actions: write"));
        assert!(service.contains("ExecStart=/usr/bin/env majordomus watchdog act"));
        assert!(timer.contains("OnUnitInactiveSec=15min"));
        assert!(
            plist.contains("<string>watchdog</string>") && plist.contains("<string>act</string>")
        );
    }
}
