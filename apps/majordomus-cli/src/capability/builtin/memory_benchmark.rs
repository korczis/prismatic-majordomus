//! The `memory_benchmark` module: how Majordomus scores on the public xmemory memory
//! datasets, read from the report `scripts/memory-bench.mjs` derives from its recorded runs
//! (`.ai/repo/benchmarks/memory/report.json`, docs/MEMORY-BENCHMARK.md). Nothing here
//! computes a score: every figure is the report's, so MCP, HTTP and the OpenAPI document
//! answer with the numbers the committed runs produced, and a repository that recorded none
//! is answered with `present: false` and the statement why, never with a number.

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::benchmark::{BenchmarkCases, CaseContext, NamedCase};
use crate::capability::handler::{CapabilityError, Context};
use crate::capability::model::{CachePolicy, Exposure, McpExposure, McpResource, Stability};
use crate::capability::module::ModuleDescriptor;
use crate::{capability, module};

use super::get;

/// The URI under which the memory benchmark is read as an MCP resource.
pub const MEMORY_BENCHMARK_URI: &str = "majordomus://memory-benchmark";

/// Where the derived report lives, relative to the repository root.
const REPORT: &str = ".ai/repo/benchmarks/memory/report.json";

/// Which results to answer with. Absent filters select everything; `failures` adds the
/// failed reads of the selected results, each with what a replay needs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
struct MemoryBenchmarkQuery {
    /// Only this suite (`end_to_end`, `splitwise`).
    #[serde(skip_serializing_if = "Option::is_none")]
    suite: Option<String>,
    /// Only this adapter (`majordomus-terms`, `bm25`, `full-history`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    adapter: Option<String>,
    /// Include every failed read of the selected results.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    failures: bool,
}

impl BenchmarkCases for MemoryBenchmarkQuery {
    fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
        vec![
            NamedCase::new("default", MemoryBenchmarkQuery::default()),
            // every parameter carries a value so that the OpenAPI document has an example
            // for each; the values name the shipped suite and Majordomus's own adapter
            NamedCase::new(
                "narrowed",
                MemoryBenchmarkQuery {
                    suite: Some("end_to_end".into()),
                    adapter: Some("majordomus-terms".into()),
                    failures: true,
                },
            ),
        ]
    }
}

/// One adapter on one suite, as the report states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
struct MemoryBenchmarkResult {
    /// The suite: `end_to_end` or `splitwise`.
    suite: String,
    /// The adapter's name.
    adapter: String,
    /// `majordomus` for Majordomus's own adapters, `baseline` for the others.
    kind: String,
    /// How many recorded runs the figures pool.
    runs: u64,
    /// The compatible micro F1, mean over runs.
    f1_mean: Option<f64>,
    /// Its standard deviation over runs.
    f1_stddev: Option<f64>,
    /// Reads the judge scored with precision and recall 1, mean over runs.
    accuracy_mean: Option<f64>,
    /// Normalised literal equality over every pooled read.
    strict_accuracy: Option<f64>,
    /// Reads with at least one false positive over every pooled read.
    hallucination_rate: Option<f64>,
    /// Read latency (retrieval plus synthesis), median, in milliseconds.
    read_p50_ms: Option<f64>,
    /// Read latency, 95th percentile, in milliseconds.
    read_p95_ms: Option<f64>,
    /// What the system under test spent per correct answer, in US dollars.
    cost_per_correct_usd: Option<f64>,
    /// Reads failed in at least half the runs.
    failed_reads: u64,
    /// Those failures by class.
    taxonomy: BTreeMap<String, u64>,
    /// The methodology version this result's runs followed; runs of different versions are
    /// never pooled into one result.
    methodology_version: Option<u64>,
    /// The parts of the suite the methodology reports apart (a design half and a held-out
    /// half), as the report states them; empty when the runs' version declares none.
    partitions: Vec<Value>,
}

/// The memory benchmark, as its derived report states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
struct MemoryBenchmarkReport {
    /// Whether a report is recorded here.
    present: bool,
    /// What the answer rests on, or why there is none.
    statement: String,
    /// The report read, relative to the repository root.
    path: String,
    /// The dataset commit the runs replayed.
    dataset_commit: Option<String>,
    /// The commits the runner ran at.
    source_commits: Vec<String>,
    /// The current methodology version, which a new run follows; recorded runs may have
    /// followed earlier ones (`run_methodology_versions`).
    methodology_version: Option<u64>,
    /// The methodology versions the recorded runs followed, ascending; `null` for a run that
    /// stated none.
    run_methodology_versions: Vec<Option<u64>>,
    /// Every selected result.
    results: Vec<MemoryBenchmarkResult>,
    /// The results xmemory published, carried with their source and never as measured here.
    published: Vec<Value>,
    /// The failed reads of the selected results, when asked for; each names its suite and
    /// adapter.
    failures: Vec<Value>,
}

fn absent(statement: String) -> MemoryBenchmarkReport {
    MemoryBenchmarkReport {
        present: false,
        statement,
        path: REPORT.into(),
        dataset_commit: None,
        source_commits: Vec::new(),
        methodology_version: None,
        run_methodology_versions: Vec::new(),
        results: Vec::new(),
        published: Vec::new(),
        failures: Vec::new(),
    }
}

fn num(v: &Value, pointer: &str) -> Option<f64> {
    v.pointer(pointer).and_then(Value::as_f64)
}

fn text(v: &Value, pointer: &str) -> String {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn result(r: &Value) -> MemoryBenchmarkResult {
    let taxonomy = r
        .get("taxonomy")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();
    MemoryBenchmarkResult {
        suite: text(r, "/suite"),
        adapter: text(r, "/adapter/name"),
        kind: text(r, "/adapter/kind"),
        runs: r.get("run_count").and_then(Value::as_u64).unwrap_or(0),
        f1_mean: num(r, "/f1/mean"),
        f1_stddev: num(r, "/f1/stddev"),
        accuracy_mean: num(r, "/accuracy/mean"),
        strict_accuracy: num(r, "/pooled/strict_accuracy"),
        hallucination_rate: num(r, "/pooled/hallucination_rate"),
        read_p50_ms: num(r, "/latency/read_end_to_end/p50_ms"),
        read_p95_ms: num(r, "/latency/read_end_to_end/p95_ms"),
        cost_per_correct_usd: num(r, "/cost/per_correct_answer_usd"),
        failed_reads: r
            .get("failures")
            .and_then(Value::as_array)
            .map_or(0, |f| f.len() as u64),
        taxonomy,
        methodology_version: r.get("methodology_version").and_then(Value::as_u64),
        partitions: r
            .get("partitions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    }
}

/// The report under `root`, narrowed by `q`. A missing or unreadable report is an answer
/// (`present: false` with the reason), not an error.
fn summarise(root: &Path, q: &MemoryBenchmarkQuery) -> MemoryBenchmarkReport {
    let file = root.join(REPORT);
    let body = match std::fs::read_to_string(&file) {
        Ok(body) => body,
        Err(e) => {
            return absent(format!(
                "no memory benchmark is recorded here: {REPORT} cannot be read ({e}); \
                 run scripts/memory-bench.mjs run and report"
            ))
        }
    };
    let report: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return absent(format!(
                "{REPORT} is not JSON ({e}); run scripts/memory-bench.mjs report"
            ))
        }
    };
    let wanted = |r: &&Value| {
        q.suite.as_deref().is_none_or(|s| text(r, "/suite") == s)
            && q.adapter
                .as_deref()
                .is_none_or(|a| text(r, "/adapter/name") == a)
    };
    let selected: Vec<&Value> = report
        .get("results")
        .and_then(Value::as_array)
        .map(|rs| rs.iter().filter(wanted).collect())
        .unwrap_or_default();
    let failures = if q.failures {
        selected
            .iter()
            .flat_map(|r| {
                let (suite, adapter) = (text(r, "/suite"), text(r, "/adapter/name"));
                r.get("failures")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(move |f| {
                        let mut f = f.clone();
                        if let Some(o) = f.as_object_mut() {
                            o.insert("suite".into(), Value::String(suite.clone()));
                            o.insert("adapter".into(), Value::String(adapter.clone()));
                        }
                        f
                    })
            })
            .collect()
    } else {
        Vec::new()
    };
    let strings = |key: &str| -> Vec<String> {
        report
            .get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    MemoryBenchmarkReport {
        present: true,
        statement: format!(
            "{} result(s) derived from recorded runs by scripts/memory-bench.mjs; published \
             results are xmemory's own and not reproduced here",
            selected.len()
        ),
        path: REPORT.into(),
        dataset_commit: report
            .pointer("/dataset/commit")
            .and_then(Value::as_str)
            .map(String::from),
        source_commits: strings("source_commits"),
        methodology_version: report.get("methodology_version").and_then(Value::as_u64),
        run_methodology_versions: report
            .get("run_methodology_versions")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(Value::as_u64).collect())
            .unwrap_or_default(),
        results: selected.into_iter().map(result).collect(),
        published: report
            .get("published")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        failures,
    }
}

fn report(
    ctx: &Context,
    q: MemoryBenchmarkQuery,
) -> Result<MemoryBenchmarkReport, CapabilityError> {
    Ok(summarise(Path::new(&ctx.index.repository.root), &q))
}

/// The `memory_benchmark` module: one read-only capability over the derived report.
pub fn module() -> ModuleDescriptor {
    module! {
        id: "memory_benchmark",
        title: "Memory benchmark",
        description: "How Majordomus scores on the public xmemory memory datasets (end-to-end memory, Splitwise ledger), beside independent baselines and the results xmemory published: every figure read from the report scripts/memory-bench.mjs derives from its recorded runs, none computed here, and published results carried as published, never as measured.",
        stability: Stability::BehaviorallyVerified,
        capabilities: [
            capability! {
                id: "memory_benchmark.report",
                title: "The memory benchmark",
                description: "Every measured adapter on every suite with its compatible micro F1 (mean and deviation over runs), accuracy, strict accuracy, hallucination rate, read latency p50 and p95, cost per correct answer and failure classes; the dataset and runner commits; the results xmemory published, labelled as such; and, when asked, every failed read with its question, label, answer and the writes retrieval handed over. A repository with no recorded report is answered with `present: false` and the reason.",
                input: MemoryBenchmarkQuery,
                output: MemoryBenchmarkReport,
                stability: Stability::BehaviorallyVerified,
                exposure: Exposure {
                    mcp: Some(McpExposure {
                        tool: Some("majordomus_memory_benchmark".into()),
                        resource: Some(McpResource { uri: MEMORY_BENCHMARK_URI.into(), name: "memory-benchmark".into() }),
                    }),
                    http: get("/api/v1/memory-benchmark"),
                    cli: None,
                },
                tags: ["benchmark", "evidence", "memory"],
                cache: CachePolicy::Process { max_entries: 8, ttl_seconds: Some(5) },
                handler: report,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, body: &str) {
        let file = root.join(REPORT);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, body).unwrap();
    }

    const FIXTURE: &str = r#"{
      "methodology_version": 3,
      "run_methodology_versions": [1, 2],
      "dataset": { "commit": "372866e" },
      "source_commits": ["2e99e67"],
      "published": [{ "benchmark": "B", "rows": [{ "system": "xmemory", "f1": 97.1 }] }],
      "results": [
        { "suite": "end_to_end", "adapter": { "name": "majordomus-terms", "kind": "majordomus" },
          "run_count": 3, "methodology_version": 1,
          "f1": { "mean": 0.7998, "stddev": 0.0156 },
          "accuracy": { "mean": 0.7492 },
          "pooled": { "strict_accuracy": 0.6483, "hallucination_rate": 0.1315 },
          "latency": { "read_end_to_end": { "p50_ms": 6519.0, "p95_ms": 10445.0 } },
          "cost": { "per_correct_answer_usd": 0.0039 },
          "taxonomy": { "retrieval_incomplete": 16, "retrieval_empty": 4 },
          "failures": [{ "read": "corporate#5", "class": "retrieval_empty" }] },
        { "suite": "splitwise", "adapter": { "name": "bm25", "kind": "baseline" },
          "run_count": 1, "methodology_version": 2, "f1": { "mean": 0.5 }, "failures": [],
          "partitions": [{ "name": "design", "first": "splitwise_001", "last": "splitwise_025" },
                         { "name": "held_out", "first": "splitwise_026", "last": "splitwise_050" }] }
      ]
    }"#;

    #[test]
    fn a_recorded_report_is_answered_with_its_own_figures() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), FIXTURE);
        let all = summarise(dir.path(), &MemoryBenchmarkQuery::default());
        assert!(all.present);
        assert_eq!(all.results.len(), 2);
        assert_eq!(all.dataset_commit.as_deref(), Some("372866e"));
        assert_eq!(all.source_commits, ["2e99e67"]);
        assert_eq!(all.methodology_version, Some(3), "the current methodology");
        assert_eq!(
            all.run_methodology_versions,
            [Some(1), Some(2)],
            "the versions the recorded runs followed, which are not the current one"
        );
        assert_eq!(all.published.len(), 1);
        assert!(all.failures.is_empty(), "failures only when asked for");
        let terms = &all.results[0];
        assert_eq!(
            (terms.adapter.as_str(), terms.kind.as_str()),
            ("majordomus-terms", "majordomus")
        );
        assert_eq!(terms.runs, 3);
        assert_eq!(terms.f1_mean, Some(0.7998));
        assert_eq!(terms.read_p95_ms, Some(10445.0));
        assert_eq!(terms.cost_per_correct_usd, Some(0.0039));
        assert_eq!(terms.failed_reads, 1);
        assert_eq!(terms.taxonomy["retrieval_incomplete"], 16);
        assert_eq!(terms.methodology_version, Some(1));
        assert!(terms.partitions.is_empty(), "no partition for its version");
        assert_eq!(all.results[1].methodology_version, Some(2));
        assert_eq!(all.results[1].partitions.len(), 2);
        assert_eq!(all.results[1].partitions[1]["name"], "held_out");
        assert_eq!(
            all.results[1].accuracy_mean, None,
            "a figure the report lacks stays absent"
        );

        let narrowed = summarise(
            dir.path(),
            &MemoryBenchmarkQuery {
                suite: Some("end_to_end".into()),
                adapter: Some("majordomus-terms".into()),
                failures: true,
            },
        );
        assert_eq!(narrowed.results.len(), 1);
        assert_eq!(narrowed.failures.len(), 1);
        assert_eq!(narrowed.failures[0]["adapter"], "majordomus-terms");
        assert_eq!(narrowed.failures[0]["suite"], "end_to_end");
        assert_eq!(narrowed.failures[0]["read"], "corporate#5");
        let none = summarise(
            dir.path(),
            &MemoryBenchmarkQuery {
                adapter: Some("nope".into()),
                ..Default::default()
            },
        );
        assert!(none.present && none.results.is_empty());
    }

    #[test]
    fn a_failure_that_is_not_an_object_is_carried_as_recorded() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            r#"{ "results": [{ "suite": "splitwise", "adapter": { "name": "bm25" },
                 "failures": ["ledger#2"] }] }"#,
        );
        let q = MemoryBenchmarkQuery {
            failures: true,
            ..Default::default()
        };
        let answer = summarise(dir.path(), &q);
        assert_eq!(answer.failures, [Value::String("ledger#2".into())]);
        assert_eq!(answer.results[0].failed_reads, 1);
    }

    #[test]
    fn no_report_is_an_answer_and_never_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let missing = summarise(dir.path(), &MemoryBenchmarkQuery::default());
        assert!(!missing.present);
        assert!(missing.results.is_empty());
        assert!(missing
            .statement
            .contains("no memory benchmark is recorded here"));
        write(dir.path(), "not json");
        let broken = summarise(dir.path(), &MemoryBenchmarkQuery::default());
        assert!(!broken.present);
        assert!(broken.statement.contains("is not JSON"));
    }

    #[test]
    fn the_declaration_yields_the_projections_it_claims() {
        let m = module();
        let ids: Vec<&str> = m
            .capabilities
            .iter()
            .map(|e| e.capability.id.as_str())
            .collect();
        assert_eq!(ids, ["memory_benchmark.report"]);
        let c = &m.capabilities[0].capability;
        assert!(c.kind.is_read_only() && c.kind.is_executable());
        assert_eq!(
            c.exposure.http.as_ref().unwrap().path,
            "/api/v1/memory-benchmark"
        );
        assert!(c.exposure.cli.is_none());
        let repo = crate::synthetic::SyntheticRepository::small().expect("a repository");
        let index = repo.index().expect("an index");
        let cases = MemoryBenchmarkQuery::benchmark_cases(&CaseContext { index: &index });
        assert_eq!(cases.len(), 2);
        assert!(cases[1].input.failures && cases[1].input.suite.is_some());
    }
}
