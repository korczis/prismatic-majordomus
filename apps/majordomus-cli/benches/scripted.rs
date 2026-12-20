//! Every scripted capability, timed through the executor with the cases the registry holds for
//! it: a definition and a script added tomorrow are timed tomorrow, and nothing here names one.
//! Then what a definition costs when it is loaded, since that is paid on every start.
//! Numbers are reported, not asserted.

use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use majordomus_cli::capability::{CaseContext, Provenance};
use majordomus_cli::synthetic::SyntheticRepository;

fn benches(c: &mut Criterion) {
    let repo = SyntheticRepository::small().unwrap();
    let ctx = repo.context().unwrap();
    let mut group = c.benchmark_group("scripted");
    group.sample_size(20);
    for capability in ctx.registry.iter() {
        if !matches!(capability.provenance, Provenance::Scripted { .. }) {
            continue;
        }
        let id = capability.id.as_str();
        let cases = ctx
            .registry
            .cases(id)
            .expect("a scripted capability has cases");
        for case in cases(&CaseContext { index: &ctx.index }) {
            group.bench_function(format!("{id} {}", case.name), |b| {
                b.iter_batched(
                    || case.input.clone(),
                    |input| ctx.execute(id, input).unwrap(),
                    BatchSize::SmallInput,
                )
            });
        }
    }
    group.bench_function("load and compile what is shipped", |b| {
        b.iter(|| repo.context().unwrap())
    });
    group.finish();
}

criterion_group!(scripted, benches);
criterion_main!(scripted);
