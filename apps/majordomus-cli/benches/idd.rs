//! The intent-driven loop, measured (I4889): proposing an intent, reading the intents a
//! repository holds at 10 and 100 records, and an execution started, read and replayed. The
//! capabilities that write or hold state waive the per-capability benchmark, because the
//! derived suite runs against the reader's own repository; here each runs against a synthetic
//! one of its own. Numbers are reported, not asserted.

use std::sync::atomic::{AtomicUsize, Ordering};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use majordomus_cli::capability::builtin::StartedExecution;
use majordomus_cli::intent::propose;
use majordomus_cli::synthetic::SyntheticRepository;
use serde_json::json;

const SENTENCE: &str = "Every page of the UI answers within 100 ms when warm";

fn intents(c: &mut Criterion) {
    let mut group = c.benchmark_group("idd");
    group.sample_size(10);

    let repo = SyntheticRepository::small().unwrap();
    let next = AtomicUsize::new(0);
    group.bench_function("propose an intent (written, renamed into place)", |b| {
        b.iter(|| {
            let id = format!("bench-{}", next.fetch_add(1, Ordering::Relaxed));
            propose(repo.root(), SENTENCE, None, Some(&id), "2026-12-25").unwrap()
        })
    });

    for records in [10usize, 100] {
        let repo = SyntheticRepository::small().unwrap();
        for i in 0..records {
            let id = format!("intent-{i}");
            propose(repo.root(), SENTENCE, None, Some(&id), "2026-12-25").unwrap();
        }
        let ctx = repo.context().unwrap();
        group.bench_with_input(
            BenchmarkId::new("intents.list, cold", records),
            &ctx,
            |b, ctx| {
                b.iter(|| {
                    ctx.executor.clear();
                    ctx.execute("intents.list", json!({})).unwrap()
                })
            },
        );
    }
    group.finish();
}

fn executions(c: &mut Criterion) {
    let repo = SyntheticRepository::small().unwrap();
    let ctx = repo.context().unwrap();
    let mut group = c.benchmark_group("idd execution");
    group.sample_size(10);
    let input = json!({
        "capability": "executions.demonstrate",
        "input": { "steps": 1, "delay_ms": 0 },
        "idempotency_key": "bench",
    });
    let started: StartedExecution =
        serde_json::from_value(ctx.execute("executions.start", input.clone()).unwrap()).unwrap();
    let id = started.view.execution.id.to_string();
    group.bench_function("start again under the same key (deduplicated)", |b| {
        b.iter(|| ctx.execute("executions.start", input.clone()).unwrap())
    });
    group.bench_function("get", |b| {
        b.iter(|| ctx.execute("executions.get", json!({ "id": id })).unwrap())
    });
    group.bench_function("events, from the first", |b| {
        b.iter(|| {
            ctx.execute("executions.events", json!({ "id": id }))
                .unwrap()
        })
    });
    group.finish();
}

criterion_group!(idd, intents, executions);
criterion_main!(idd);
