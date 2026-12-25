//! Every component of the kit, drawn and rendered (I4537): what a screen pays for each part it
//! is composed of, over the same samples `/ui/components` shows (`web::kit::gallery`), so a
//! component is measured the day it exists. Numbers are reported, not asserted.

use criterion::{criterion_group, criterion_main, Criterion};
use majordomus_cli::web::kit::gallery;

fn benches(c: &mut Criterion) {
    let mut group = c.benchmark_group("kit");
    for sample in gallery() {
        group.bench_function(sample.name, |b| b.iter(|| (sample.draw)().render()));
    }
    group.finish();
}

criterion_group!(kit, benches);
criterion_main!(kit);
