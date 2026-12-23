//! The benchmark projection is derived: every executable with a required policy is a
//! target directly and on every transport its exposure declares, with the cases its input
//! type provides; coverage's denominator is generated; adding or removing an exposure
//! adds or removes the requirement and the target with no other edit; the runners time
//! through the executor, a real socket and a real child; a baseline check reports every
//! line and never attaches a stale entry to a renamed target; and `majordomus bench`
//! answers all of it from the command line.

mod common;

use std::sync::Arc;

use common::{run_in, Fixture};
use majordomus_cli::bench::baseline::{Check, Policy, Threshold};
use majordomus_cli::bench::results::{BenchmarkResult, CacheMode, Provenance, ResultDocument};
use majordomus_cli::bench::{
    BenchmarkProjection, Coverage, CoverageState, Profile, Runner, Statistics, SystemTarget,
    TargetKind, Transport, RESULT_SCHEMA,
};
use majordomus_cli::capability::handler::handler;
use majordomus_cli::capability::{
    builtin, Availability, BenchmarkCases, BenchmarkPolicy, BenchmarkPrecondition, CachePolicy,
    CanonicalSchema, Capability, CapabilityError, CapabilityId, CapabilityKind, CapabilityRegistry,
    CaseContext, Context, Executable, Exposure, HttpExposure, HttpMethod, McpExposure, ModuleId,
    NamedCase, Provenance as Origin, Stability, Visibility, WaiverReason,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Serialize, Deserialize, JsonSchema)]
struct EchoIn {
    text: String,
}
impl BenchmarkCases for EchoIn {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("short", EchoIn { text: "a".into() }),
            NamedCase::new(
                "long",
                EchoIn {
                    text: "a".repeat(64),
                },
            ),
        ]
    }
}
#[derive(Serialize, Deserialize, JsonSchema)]
struct NoCaseIn {
    text: String,
}
impl BenchmarkCases for NoCaseIn {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![]
    }
}
#[derive(Serialize, JsonSchema)]
struct EchoOut {
    text: String,
}

/// A fixture executable with the given exposures and policy.
fn fixture<I: BenchmarkCases + serde::de::DeserializeOwned + JsonSchema + 'static>(
    id: &str,
    mcp: bool,
    http: bool,
    benchmark: BenchmarkPolicy,
    cache: CachePolicy,
) -> Executable {
    let kind = CapabilityKind::Query;
    let exposure = Exposure {
        mcp: mcp.then(|| McpExposure {
            tool: Some(id.replace('.', "_")),
            resource: None,
        }),
        http: http.then(|| HttpExposure {
            method: HttpMethod::Get,
            path: format!("/api/v1/{}", id.replace('.', "-")),
        }),
        cli: None,
    };
    Executable {
        capability: Capability {
            id: CapabilityId::parse(id).unwrap(),
            module: ModuleId::unchecked(""),
            kind,
            title: format!("Fixture {id}"),
            description: "A fixture.".into(),
            input: CanonicalSchema::of::<I>(),
            output: CanonicalSchema::of::<EchoOut>(),
            provenance: Origin::Builtin {
                module: "fixture".into(),
            },
            availability: Availability::classify(kind, &exposure),
            visibility: Visibility::classify(&exposure),
            exposure,
            stability: Stability::Experimental,
            tags: vec![],
            benchmark,
            cache,
            execution: majordomus_cli::capability::ExecutionPolicy::classify(kind),
            skill: None,
        },
        handler: handler::<Value, EchoOut, _>(|_, v| {
            Ok(EchoOut {
                text: v["text"].as_str().unwrap_or("").to_string(),
            })
        }),
        cases: std::sync::Arc::new(<I as BenchmarkCases>::benchmark_cases_json),
    }
}

/// A fixture executable whose handler always answers with `error`, for the runner tests
/// that care what a benchmark does when a capability declines rather than succeeds.
fn refusing(id: &str, error: fn() -> CapabilityError) -> Executable {
    let mut e = fixture::<EchoIn>(
        id,
        false,
        false,
        BenchmarkPolicy::Required,
        CachePolicy::Disabled,
    );
    e.handler = handler::<Value, EchoOut, _>(move |_, _| Err(error()));
    e
}

/// A context over the fixture repository's index and the given executables.
fn context(f: &Fixture, execs: Vec<Executable>) -> Arc<Context> {
    let app = common::load_app(f);
    let registry = CapabilityRegistry::builder()
        .with_builtin(execs)
        .with_index(&app.context.index)
        .build()
        .unwrap();
    Arc::new(Context::new(app.context.index.clone(), Arc::new(registry)))
}

#[test]
fn the_shipped_registry_is_fully_covered_and_every_target_traces_to_a_capability_or_a_system_operation(
) {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let ctx = app.context.clone();
    let projection = BenchmarkProjection::from_context(&ctx);
    let coverage = Coverage::compute(&ctx, &projection);
    // the rule is "missing 0"; a waiver is typed, reported and never counted, which is
    // what `has_no_missing` decides and `is_complete` (nothing waived either) does not
    assert!(coverage.has_no_missing(), "{}", coverage.render());
    let waived: Vec<&str> = coverage
        .lines
        .iter()
        .filter(|l| l.state == majordomus_cli::bench::CoverageState::Waived)
        .map(|l| l.subject.as_str())
        .collect();
    for subject in &waived {
        let reason = ctx
            .registry
            .get(subject)
            .map(|c| c.benchmark)
            .expect("a waived line names a capability");
        assert!(
            matches!(reason, BenchmarkPolicy::Waived { .. }),
            "{subject} is reported as waived and its descriptor does not say so"
        );
    }
    assert_eq!(
        waived.len(),
        ctx.registry
            .iter()
            .filter(
                |c| matches!(c.benchmark, BenchmarkPolicy::Waived { .. }) && c.kind.is_executable()
            )
            .map(|c| 1
                + usize::from(c.exposure.mcp.as_ref().is_some_and(|m| m.tool.is_some()))
                + usize::from(c.exposure.http.is_some()))
            .sum::<usize>(),
        "every waived line traces to a descriptor that waived itself"
    );
    let total = &coverage.tallies["total"];
    // the denominator is generated: every executable × its exposures, plus the system targets
    let expected: usize = ctx
        .registry
        .iter()
        .filter(|c| c.kind.is_executable())
        .map(|c| {
            1 + usize::from(c.exposure.mcp.as_ref().is_some_and(|m| m.tool.is_some()))
                + usize::from(c.exposure.http.is_some())
        })
        .sum::<usize>()
        + SystemTarget::ALL.len();
    assert_eq!(
        total.required, expected,
        "the denominator is every exposure of every executable"
    );
    assert_eq!(
        total.covered + total.waived,
        expected,
        "and every requirement is either covered or waived, never neither"
    );
    assert_eq!(total.missing, 0);
    for t in &projection.targets {
        match &t.kind {
            TargetKind::Capability {
                id,
                transport,
                tool,
                route,
                ..
            } => {
                let c = ctx.registry.get(id).expect("a target names a capability");
                assert!(
                    c.benchmark.is_target(),
                    "{id} is a target and its descriptor waived it: {:?}",
                    c.benchmark
                );
                match transport {
                    Transport::Mcp => assert_eq!(
                        tool.as_deref(),
                        c.exposure.mcp.as_ref().and_then(|m| m.tool.as_deref())
                    ),
                    Transport::Http => assert_eq!(
                        route.as_ref().map(|(_, p)| p.as_str()),
                        c.exposure.http.as_ref().map(|h| h.path.as_str())
                    ),
                    Transport::Direct => assert!(tool.is_none() && route.is_none()),
                }
            }
            TargetKind::System { target } => assert!(SystemTarget::ALL.contains(target)),
            // a page is the UI's, from its own route list; the projection's unit tests hold
            // it to that list
            TargetKind::Page { route, .. } => assert!(route.starts_with("/ui"), "{route}"),
        }
    }
    // every MCP tool and every HTTP route of a *required* executable is a target; a waived
    // one is reported by the coverage projection and never timed, which is what the policy
    // on its descriptor asked for
    for c in ctx
        .registry
        .iter()
        .filter(|c| c.kind.is_executable() && c.benchmark.is_target())
    {
        if c.exposure.mcp.as_ref().is_some_and(|m| m.tool.is_some()) {
            assert!(
                projection.covers(c.id.as_str(), Transport::Mcp),
                "{} over MCP",
                c.id
            );
        }
        if c.exposure.http.is_some() {
            assert!(
                projection.covers(c.id.as_str(), Transport::Http),
                "{} over HTTP",
                c.id
            );
        }
        assert!(
            projection.covers(c.id.as_str(), Transport::Direct),
            "{} directly",
            c.id
        );
    }
}

#[test]
fn exposure_and_policy_decide_the_targets_and_the_requirements_with_no_other_edit() {
    let f = Fixture::new();
    // mcp + http, two cases: 2 cases × 3 transports
    let ctx = context(
        &f,
        vec![fixture::<EchoIn>(
            "fixture.echo",
            true,
            true,
            BenchmarkPolicy::Required,
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    assert_eq!(p.of_capability("fixture.echo").count(), 6);
    let cov = Coverage::compute(&ctx, &p);
    let echo_lines: Vec<_> = cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.echo")
        .collect();
    assert_eq!(echo_lines.len(), 3);
    assert!(echo_lines
        .iter()
        .all(|l| l.state == CoverageState::Covered && l.cases == 2));

    // remove the HTTP exposure: the HTTP targets and the HTTP requirement disappear
    let ctx = context(
        &f,
        vec![fixture::<EchoIn>(
            "fixture.echo",
            true,
            false,
            BenchmarkPolicy::Required,
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    assert_eq!(p.of_capability("fixture.echo").count(), 4);
    assert!(!p.covers("fixture.echo", Transport::Http));
    let cov = Coverage::compute(&ctx, &p);
    assert!(cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.echo")
        .all(|l| l.transport != Transport::Http));
    assert!(cov.is_complete());

    // no case: required, exposed, and missing on every transport
    let ctx = context(
        &f,
        vec![fixture::<NoCaseIn>(
            "fixture.blank",
            true,
            true,
            BenchmarkPolicy::Required,
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    assert_eq!(p.of_capability("fixture.blank").count(), 0);
    let cov = Coverage::compute(&ctx, &p);
    let blank: Vec<_> = cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.blank")
        .collect();
    assert_eq!(blank.len(), 3);
    assert!(blank.iter().all(|l| l.state == CoverageState::Missing));
    assert!(!cov.is_complete() && !cov.has_no_missing());
    assert_eq!(cov.tallies["total"].missing, 3);
    assert!(cov.render().contains("MISSING  fixture.blank on direct"));

    // waived: reported, never covered, never a target
    let ctx = context(
        &f,
        vec![fixture::<EchoIn>(
            "fixture.waived",
            true,
            false,
            BenchmarkPolicy::Waived {
                reason: WaiverReason::Destructive,
            },
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    assert_eq!(p.of_capability("fixture.waived").count(), 0);
    let cov = Coverage::compute(&ctx, &p);
    let waived: Vec<_> = cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.waived")
        .collect();
    assert_eq!(waived.len(), 2);
    assert!(waived
        .iter()
        .all(|l| l.state == CoverageState::Waived && l.reason.as_deref() == Some("destructive")));
    assert!(!cov.is_complete() && cov.has_no_missing());
    assert_eq!(cov.tallies["total"].waived, 2);
}

/// `plan.transition` in a repository whose plan holds nothing — the repository
/// `majordomus init` writes.
///
/// `Fixture::new` writes `I0001`, so the case provider always found an issue here and the
/// empty plan was never exercised: the provider produced no case, and coverage reported
/// `missing 3` (direct, MCP, HTTP) in every fresh repository.
///
/// The requirement is conditional, and declared so on the descriptor
/// (`BenchmarkPolicy::RequiredWhen { precondition: PlanHoldsAnIssue }`): every case of a
/// command that writes is a refusal chosen from an issue's own status, and a plan with no
/// issue has no such refusal to time. So the lines are `inapplicable`, with the
/// precondition as their reason — never `covered`, which would claim a measurement nobody
/// took, and never `waived`, which would say it is never timed.
#[test]
fn coverage_is_complete_in_a_repository_whose_plan_holds_nothing() {
    let f = Fixture::new();

    // the contrast first: with an issue in the plan, the requirement is an ordinary one
    let with_issue = {
        let app = common::load_app(&f);
        let ctx = app.context.clone();
        let p = BenchmarkProjection::from_context(&ctx);
        Coverage::compute(&ctx, &p)
    };
    let lines: Vec<_> = with_issue
        .lines
        .iter()
        .filter(|l| l.subject == "plan.transition")
        .collect();
    assert_eq!(
        lines.len(),
        3,
        "plan.transition is required on all three transports"
    );
    assert!(
        lines
            .iter()
            .all(|l| l.state == CoverageState::Covered && l.cases == 1),
        "with an issue in the plan every transport has its refusal case\n{}",
        with_issue.render()
    );

    f.remove(".ai/repo/project/issues/I0001.yaml");
    f.commit("the plan holds nothing");
    let app = common::load_app(&f);
    let ctx = app.context.clone();
    let p = BenchmarkProjection::from_context(&ctx);
    let coverage = Coverage::compute(&ctx, &p);
    let lines: Vec<_> = coverage
        .lines
        .iter()
        .filter(|l| l.subject == "plan.transition")
        .collect();
    assert_eq!(
        lines.len(),
        3,
        "an empty plan does not remove the requirement from the denominator"
    );
    assert!(
        lines.iter().all(|l| l.state == CoverageState::Inapplicable
            && l.cases == 0
            && l.reason.as_deref() == Some("plan_holds_an_issue")),
        "an empty plan makes plan.transition inapplicable, naming the precondition\n{}",
        coverage.render()
    );
    assert!(coverage.has_no_missing(), "{}", coverage.render());
    assert_eq!(coverage.tallies["total"].missing, 0);
    assert_eq!(coverage.tallies["total"].inapplicable, 3);
    assert!(coverage
        .render()
        .contains("INAPPLICABLE plan.transition on direct (plan_holds_an_issue)"));
}

/// The precondition is not a waiver: when it holds and the input produces no case, the
/// requirement is missing, exactly as an unconditional one would be.
#[test]
fn a_conditional_requirement_whose_precondition_holds_is_missing_without_a_case() {
    let f = Fixture::new(); // holds I0001
    let ctx = context(
        &f,
        vec![fixture::<NoCaseIn>(
            "fixture.conditional",
            true,
            true,
            BenchmarkPolicy::RequiredWhen {
                precondition: BenchmarkPrecondition::PlanHoldsAnIssue,
            },
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    let cov = Coverage::compute(&ctx, &p);
    let lines: Vec<_> = cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.conditional")
        .collect();
    assert_eq!(lines.len(), 3);
    assert!(
        lines.iter().all(|l| l.state == CoverageState::Missing),
        "{}",
        cov.render()
    );
    assert!(!cov.has_no_missing());

    // and with cases it is timed like any other requirement
    let ctx = context(
        &f,
        vec![fixture::<EchoIn>(
            "fixture.conditional",
            true,
            true,
            BenchmarkPolicy::RequiredWhen {
                precondition: BenchmarkPrecondition::PlanHoldsAnIssue,
            },
            CachePolicy::Disabled,
        )],
    );
    let p = BenchmarkProjection::from_context(&ctx);
    assert_eq!(p.of_capability("fixture.conditional").count(), 6);
    let cov = Coverage::compute(&ctx, &p);
    assert!(cov
        .lines
        .iter()
        .filter(|l| l.subject == "fixture.conditional")
        .all(|l| l.state == CoverageState::Covered && l.cases == 2));
}

#[test]
fn the_runners_time_a_target_through_the_executor_a_socket_and_a_child_process() {
    let f = Fixture::new();
    let app = common::load_app(&f);
    let ctx = app.context.clone();
    let projection = BenchmarkProjection::from_context(&ctx);
    let tiny = Profile {
        name: "test",
        warmup: 1,
        samples: 3,
        cold_spawns: 1,
        deferred: true,
    };
    let mut runner = Runner::new(ctx.clone(), tiny, &f.root())
        .with_executable(common::BIN.into())
        .with_share(common::dist_share());
    // one cached capability on every transport: cold and warm are both measured
    let search: Vec<_> = projection
        .of_capability("objects.search")
        .filter(|t| t.key.ends_with("|common-word"))
        .collect();
    assert_eq!(search.len(), 3);
    for t in search {
        let results = runner.run(t).unwrap();
        assert_eq!(results.len(), 2, "{}: cold and warm", t.key);
        assert_eq!(results[0].cache_mode, CacheMode::Cold);
        assert_eq!(results[1].cache_mode, CacheMode::Warm);
        for r in &results {
            assert_eq!(r.stats.samples, 3);
            assert!(
                r.stats.p50_us > 0.0 && r.stats.max_us >= r.stats.p50_us,
                "{}: {:?}",
                t.key,
                r.stats
            );
        }
        if t.transport() == Transport::Direct {
            assert_eq!(
                results[0].handler_invocations,
                Some(3),
                "cold: the handler ran every sample"
            );
            assert_eq!(results[1].handler_invocations, Some(0), "warm: never");
        }
    }
    // an uncached one, and the command (its direct run attaches the runner as a peer)
    let get = projection
        .of_capability("objects.get")
        .find(|t| t.transport() == Transport::Direct)
        .unwrap();
    let r = runner.run(get).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].cache_mode, CacheMode::Uncached);
    let announce = projection
        .of_capability("peers.announce")
        .find(|t| t.transport() == Transport::Direct)
        .unwrap();
    assert_eq!(
        runner.run(announce).unwrap()[0].handler_invocations,
        Some(3)
    );
    // every system target measures
    for s in SystemTarget::ALL {
        let t = projection
            .targets
            .iter()
            .find(|t| t.key == s.key())
            .unwrap();
        let r = runner.run(t).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].cache_mode, CacheMode::NotApplicable);
        assert!(r[0].stats.samples >= 1, "{}", s.key());
    }
    // the UI's pages: a screen over the pinned context and over the live view, and a
    // deferred panel, each cold and warm; the panel takes the expensive targets' budget and
    // only a profile that admits deferred panels measures it
    for (key, samples) in [
        ("system.http.ui.index", 3),
        ("system.http.live.ui.index", 3),
        ("system.http.ui.panels.pull_requests", 1),
    ] {
        let t = projection
            .targets
            .iter()
            .find(|t| t.key == key)
            .unwrap_or_else(|| panic!("{key} is a target"));
        assert_eq!(t.is_deferred(), samples == 1, "{key}");
        assert_eq!(Profile::QUICK.admits(t), !t.is_deferred(), "{key}");
        assert!(Profile::FULL.admits(t), "{key}");
        let r = runner.run(t).unwrap();
        assert_eq!(
            r.iter().map(|r| r.cache_mode).collect::<Vec<_>>(),
            [CacheMode::Cold, CacheMode::Warm],
            "{key}"
        );
        for r in &r {
            assert_eq!(r.stats.samples, samples, "{key}");
            assert!(r.stats.p50_us > 0.0, "{key}: {:?}", r.stats);
        }
    }
    runner.finish();
}

fn doc(results: Vec<(&str, CacheMode, f64)>, fingerprint: &str) -> ResultDocument {
    ResultDocument {
        schema: RESULT_SCHEMA.into(),
        finished_at: "2026-01-01T00:00:00Z".into(),
        profile: "test".into(),
        provenance: Provenance {
            commit: Some("abc".into()),
            dirty: false,
            build_profile: "debug".into(),
            os: "testos".into(),
            arch: "testarch".into(),
            version: "0".into(),
            registry_fingerprint: fingerprint.into(),
            host: "testhost/1".into(),
            load: "0.50".into(),
        },
        results: results
            .into_iter()
            .map(|(key, mode, us)| BenchmarkResult {
                key: key.into(),
                kind: TargetKind::System {
                    target: SystemTarget::McpPing,
                },
                cache_mode: mode,
                stats: Statistics::of(&[Duration::from_nanos((us * 1000.0) as u64); 5]),
                handler_invocations: None,
            })
            .collect(),
    }
}

/// I2068: on 2026-10-08 one cold sample read 9 -> 23 ms on a saturated runner and failed a
/// change that ran none of the measured code. One sample over a threshold is a `WARN` that
/// names its sample count and does not fail; two agreeing samples are a `FAIL`, as before;
/// and the report names the runner and the load average every verdict was measured under.
#[test]
fn a_single_cold_sample_is_a_warning_and_two_are_a_verdict() {
    let policy = Policy::default();
    let base = doc(vec![("v|cold", CacheMode::Cold, 9000.0)], "fp1");
    let with_samples = |ms: &[u64]| {
        let mut run = doc(vec![("v|cold", CacheMode::Cold, 0.0)], "fp1");
        run.results[0].stats = Statistics::of(
            &ms.iter()
                .map(|m| Duration::from_millis(*m))
                .collect::<Vec<_>>(),
        );
        run
    };
    let p50 = |check: &Check| {
        check
            .lines
            .iter()
            .find(|l| l.metric == "p50")
            .cloned()
            .unwrap()
    };

    // one cold sample, +155% over a 25% allowance: reported, not a regression
    let check = Check::compare(&with_samples(&[23]), Some(&base), &policy);
    let line = p50(&check);
    assert_eq!(line.verdict, "WARN", "{line:?}");
    assert_eq!((line.agreeing, line.samples), (1, 1), "{line:?}");
    assert!(!check.failed(), "one sample must not fail the run");
    let text = check.render();
    assert!(text.contains("  WARN") && text.contains("1/1"), "{text}");
    assert!(
        text.contains("not a regression until they agree"),
        "the warning says what to do: {text}"
    );
    assert!(
        text.contains("within policy (runner testhost/1, load 0.50; baseline recorded on testhost/1, load 0.50)"),
        "the verdict names the runner and its load: {text}"
    );

    // two samples, both over: the regression stands, as it did before
    let check = Check::compare(&with_samples(&[23, 22]), Some(&base), &policy);
    let line = p50(&check);
    assert_eq!(line.verdict, "FAIL", "{line:?}");
    assert_eq!((line.agreeing, line.samples), (2, 2), "{line:?}");
    assert!(check.failed());
    assert!(check
        .render()
        .contains("regression(s) found (runner testhost/1, load 0.50;"));

    // five samples, one slow: the median is not moved, and the one slow sample cannot fail
    // the p99 it alone decides even where a policy gates p99 on five samples
    let mut strict = policy.clone();
    strict.regression.insert(
        "p99".into(),
        Threshold {
            relative: 0.5,
            minimum_samples: 0,
        },
    );
    let check = Check::compare(&with_samples(&[9, 9, 9, 9, 23]), Some(&base), &strict);
    let median = p50(&check);
    assert!(
        matches!(median.verdict.as_str(), "PASS" | "NOISE"),
        "{median:?}"
    );
    let p99 = check.lines.iter().find(|l| l.metric == "p99").unwrap();
    assert_eq!(p99.verdict, "WARN", "{p99:?}");
    assert!(!check.failed());
}

#[test]
fn a_check_reports_every_line_and_never_attaches_a_stale_baseline_to_a_renamed_target() {
    let policy = Policy::default();
    let base = doc(
        vec![
            ("a|direct|x", CacheMode::Uncached, 10000.0),
            ("old|direct|x", CacheMode::Uncached, 500.0),
            ("tiny", CacheMode::Uncached, 10.0),
        ],
        "fp1",
    );
    let run = doc(
        vec![
            ("a|direct|x", CacheMode::Uncached, 14000.0),
            ("new|direct|x", CacheMode::Uncached, 5.0),
            ("tiny", CacheMode::Uncached, 100.0),
        ],
        "fp2",
    );
    let check = Check::compare(&run, Some(&base), &policy);
    assert!(check.baseline_found);
    assert!(check.registry_changed);
    assert_eq!(check.new_targets, vec!["new|direct|x"]);
    assert_eq!(check.stale_baseline_targets, vec!["old|direct|x"]);
    let a_p50 = check
        .lines
        .iter()
        .find(|l| l.key == "a|direct|x" && l.metric == "p50")
        .unwrap();
    assert_eq!(
        a_p50.verdict, "FAIL",
        "+40% over a 25% allowance: {a_p50:?}"
    );
    assert!((a_p50.delta - 0.4).abs() < 1e-9);
    let tiny = check
        .lines
        .iter()
        .find(|l| l.key == "tiny" && l.metric == "p50")
        .unwrap();
    assert_eq!(
        tiny.verdict, "NOISE",
        "+900% but 90 µs: under the absolute floor"
    );
    // five samples per target in this helper: p95 (50) and p99 (200) do not gate
    let a_p99 = check
        .lines
        .iter()
        .find(|l| l.key == "a|direct|x" && l.metric == "p99")
        .unwrap();
    assert_eq!(a_p99.verdict, "SHORT", "{a_p99:?}");
    assert!(check.failed());
    let text = check.render();
    assert!(
        text.contains("STALE  old|direct|x")
            && text.contains("NEW    new|direct|x")
            && text.contains("regression(s) found"),
        "{text}"
    );
    // within policy
    let run = doc(vec![("a|direct|x", CacheMode::Uncached, 11000.0)], "fp1");
    let check = Check::compare(&run, Some(&base), &policy);
    assert!(!check.failed() && !check.registry_changed);
    assert!(check.render().contains("within policy"));
    // a per-target allowance: the same +40% passes where the policy gives that key 50%
    let mut lenient = policy.clone();
    lenient.targets.insert(
        "a|direct|x".into(),
        [(
            "p50".to_string(),
            Threshold {
                relative: 0.5,
                minimum_samples: 0,
            },
        )]
        .into_iter()
        .collect(),
    );
    let run40 = doc(vec![("a|direct|x", CacheMode::Uncached, 14000.0)], "fp1");
    let check = Check::compare(&run40, Some(&base), &lenient);
    let line = check
        .lines
        .iter()
        .find(|l| l.key == "a|direct|x" && l.metric == "p50")
        .unwrap();
    assert_eq!(line.verdict, "PASS", "{line:?}");
    assert!((line.allowed - 0.5).abs() < 1e-9);
    assert!(!check.failed());
    // a baseline from another host: every line reported, nothing fails, exit stays 0
    let mut elsewhere = base.clone();
    elsewhere.provenance.host = "otherhost/64".into();
    let slow = doc(vec![("a|direct|x", CacheMode::Uncached, 90000.0)], "fp1");
    let check = Check::compare(&slow, Some(&elsewhere), &policy);
    assert!(check.baseline_found && !check.comparable);
    assert!(
        check.lines.iter().any(|l| l.verdict == "FAIL"),
        "the line is still reported: {check:?}"
    );
    assert!(!check.failed(), "another host's numbers never fail a run");
    let text = check.render();
    assert!(
        text.contains("baseline recorded on otherhost/64; this host is testhost/1")
            && text.contains("reporting only"),
        "{text}"
    );
    // an unidentified host (an older baseline without the field) is not comparable either
    elsewhere.provenance.host = String::new();
    let check = Check::compare(&slow, Some(&elsewhere), &policy);
    assert!(!check.comparable && !check.failed());
    assert!(
        check.render().contains("an unidentified host"),
        "{}",
        check.render()
    );
    // no baseline: nothing compared, nothing failed
    let check = Check::compare(&run, None, &policy);
    assert!(!check.baseline_found && !check.failed());
    assert!(check
        .render()
        .contains("no baseline for testos-testarch-debug"));
}

#[test]
fn the_command_line_answers_coverage_runs_benchmarks_records_and_checks_a_baseline() {
    let f = Fixture::new();
    let (code, out, err) = run_in(&f.root(), &["bench", "coverage"], "");
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("Benchmark coverage") && out.contains("missing        0"),
        "{out}"
    );
    let (code, out, _) = run_in(
        &f.root(),
        &["bench", "coverage", "--format", "json", "--check"],
        "",
    );
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["schema"], "majordomus/benchmark-coverage/v1");
    assert_eq!(v["tallies"]["total"]["missing"], 0);

    // no baseline yet: a check compares nothing and passes
    let (code, out, err) = run_in(
        &f.root(),
        &[
            "bench",
            "objects.get",
            "--profile",
            "quick",
            "--transport",
            "direct",
            "--check",
            "--format",
            "json",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}");
    let mut docs = out.split("}\n{");
    let run: Value = serde_json::from_str(&format!("{}}}", docs.next().unwrap())).unwrap();
    assert_eq!(run["schema"], RESULT_SCHEMA);
    assert_eq!(run["profile"], "quick");
    // one result per case the input type declares, in the cases' order; the count is the
    // input type's to decide (objects.get gained a second case with the URI resolution)
    let results = run["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0]["key"], "objects.get|direct|first-object");
    assert!(
        results.iter().all(|r| r["key"]
            .as_str()
            .unwrap()
            .starts_with("objects.get|direct|")),
        "{results:?}"
    );
    assert!(
        f.path(".ai/local/benchmarks").read_dir().unwrap().count() >= 1,
        "the run was written under the local half"
    );
    let check: Value = serde_json::from_str(&format!("{{{}", docs.next().unwrap())).unwrap();
    assert_eq!(check["baseline_found"], false);

    // a baseline from a dirty tree is refused, then recorded with --allow-dirty
    f.write("scratch.txt", "dirty\n");
    let (code, _, err) = run_in(
        &f.root(),
        &["bench", "baseline", "update", "--profile", "quick"],
        "",
    );
    assert_eq!(code, 13, "{err}");
    assert!(err.contains("dirty"), "{err}");
    let (code, out, err) = run_in(
        &f.root(),
        &[
            "bench",
            "baseline",
            "update",
            "--profile",
            "quick",
            "--allow-dirty",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(".ai/repo/benchmarks/rust/baseline."), "{out}");
    let baseline = f
        .path(".ai/repo/benchmarks/rust")
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .find(|n| n.starts_with("baseline."))
        .expect("a baseline file");
    assert!(baseline.ends_with("-debug.json") || baseline.ends_with("-release.json"));
    // the same run again is within policy
    let (code, out, err) = run_in(
        &f.root(),
        &[
            "bench",
            "objects.get",
            "--transport",
            "direct",
            "--profile",
            "quick",
            "--check",
            "--no-write",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}\n{out}");
    assert!(out.contains("within policy"), "{out}");
    assert!(
        out.contains("STALE  system.mcp.ping"),
        "targets the baseline has and this filtered run did not measure are named: {out}"
    );
    // the UI's deferred panels are selected and not measured by a quick run, which says so
    let (code, out, err) = run_in(
        &f.root(),
        &[
            "bench",
            "system.http.ui.panels",
            "--profile",
            "quick",
            "--no-write",
        ],
        "",
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("not measured by profile quick")
            && out.contains("system.http.ui.panels.pull_requests")
            && out.contains("system.http.ui.panels.drain"),
        "{out}"
    );
    // an unknown filter is not found; a bad flag is a usage error
    let (code, _, err) = run_in(&f.root(), &["bench", "nope.none", "--no-write"], "");
    assert_eq!(code, 12, "{err}");
    let (code, _, _) = run_in(&f.root(), &["bench", "--profile", "huge"], "");
    assert_eq!(code, 2);
    // the flat view still composes everything the modules do
    assert_eq!(
        builtin::all().len(),
        builtin::modules()
            .iter()
            .map(|m| m.capabilities.len())
            .sum::<usize>()
    );
}

#[test]
fn a_refusal_is_timed_and_only_an_internal_failure_stops_the_run() {
    // A refusal is an answer: `deploy.get` on a repository with no deployment does the
    // lookup and declines, and a case declared to time that path — `deploy.get|absent` —
    // is timing real work. Treating it as a failure aborted `bench baseline update` with
    // exit 13 on any repository that had nothing for the case to name.
    //
    // The other two transports already drew this line. HTTP fails on `status >= 500`,
    // which after the router's mapping is exactly `Internal` (404 not_found, 422 refused);
    // MCP fails on a JSON-RPC `error`, and the surface answers a refusal as a result
    // carrying `isError`. Only the direct path disagreed, so one capability timed three
    // ways gave three verdicts on one event.
    let f = Fixture::new();
    let tiny = Profile {
        name: "test",
        warmup: 1,
        samples: 3,
        cold_spawns: 1,
        deferred: true,
    };

    for (id, error) in [
        (
            "fixture.not_found",
            (|| CapabilityError::NotFound("nothing here".into())) as fn() -> CapabilityError,
        ),
        ("fixture.refused", || {
            CapabilityError::Refused("declined".into())
        }),
        ("fixture.invalid", || {
            CapabilityError::InvalidInput("not for me".into())
        }),
    ] {
        let ctx = context(&f, vec![refusing(id, error)]);
        let projection = BenchmarkProjection::from_context(&ctx);
        let target = projection
            .of_capability(id)
            .next()
            .unwrap_or_else(|| panic!("{id} is a target"));
        let mut runner = Runner::new(ctx, tiny, &f.root());
        let results = runner
            .run(target)
            .unwrap_or_else(|e| panic!("{id}: a refusal stopped the run: {e}"));
        // the refusal was measured rather than reported: real samples, real time
        for r in &results {
            assert_eq!(r.stats.samples, 3, "{id}");
            assert!(r.stats.p50_us > 0.0, "{id}: {:?}", r.stats);
        }
    }

    // and the capability that actually broke still stops it, because that sample is
    // meaningless rather than merely negative
    let ctx = context(
        &f,
        vec![refusing("fixture.internal", || {
            CapabilityError::Internal("the handler fell over".into())
        })],
    );
    let projection = BenchmarkProjection::from_context(&ctx);
    let target = projection.of_capability("fixture.internal").next().unwrap();
    let mut runner = Runner::new(ctx, tiny, &f.root());
    let err = runner
        .run(target)
        .expect_err("an internal failure is fatal")
        .to_string();
    assert!(err.contains("fixture.internal"), "{err}");
    assert!(err.contains("the handler fell over"), "{err}");
}
