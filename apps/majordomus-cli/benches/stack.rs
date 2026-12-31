//! The one-stack gate's hot path: enumerating a repository's Python units and judging them
//! against the baseline, at three tree sizes, so the shape of the dependence on the tree
//! is visible rather than asserted. Every governed file is read for an invocation, so the
//! cost is one `git ls-files` and one read per governed file, linear in the tree.
//!
//! Numbers are reported, not asserted; no budget is promised until one is measured on CI.

use std::path::{Path, PathBuf};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use majordomus_cli::stack::{baseline_text, check, enumerate, invokes_python};

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// A repository with `n` governed scripts, every tenth invoking Python, a handful of `.py`
/// files and a baseline that records exactly today's set, so the check passes.
fn repository(n: usize) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    git(&root, &["init", "-q"]);
    let write = |rel: &str, content: &str| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    };
    for i in 0..n {
        let body = if i % 10 == 0 {
            format!("#!/usr/bin/env bash\nset -euo pipefail\npython3 - <<'PY'\nprint({i})\nPY\n")
        } else {
            format!("#!/usr/bin/env bash\nset -euo pipefail\njq -c '.[{i}]' x.json\n")
        };
        write(&format!("scripts/ci/check-{i:04}"), &body);
    }
    for i in 0..(n / 20).max(1) {
        write(&format!("handbook/build-{i}.py"), "print(1)\n");
    }
    write("test/fixtures/economics/subject/cli.py", "print(2)\n");
    git(&root, &["add", "-A"]);
    let (units, _) = enumerate(&root).unwrap();
    write(majordomus_cli::stack::BASELINE, &baseline_text(&units));
    (dir, root)
}

fn bench_check(c: &mut Criterion) {
    let mut group = c.benchmark_group("stack_check");
    group.sample_size(20);
    for n in [50usize, 500, 2000] {
        let (_dir, root) = repository(n);
        group.bench_with_input(BenchmarkId::new("enumerate", n), &root, |b, root| {
            b.iter(|| enumerate(root).unwrap())
        });
        group.bench_with_input(BenchmarkId::new("check", n), &root, |b, root| {
            b.iter(|| {
                let report = check(root);
                assert!(report.passes);
                report
            })
        });
    }
    group.finish();
}

fn bench_invokes(c: &mut Criterion) {
    let mut group = c.benchmark_group("stack_invokes_python");
    let clean: Vec<u8> = (0..2000)
        .map(|i| format!("jq -c '.[{i}]' file.json | awk '{{print $1}}'\n"))
        .collect::<String>()
        .into_bytes();
    let mut late = clean.clone();
    late.extend_from_slice(b"exec python3 - <<'PY'\n");
    group.bench_function("2000_clean_lines", |b| b.iter(|| invokes_python(&clean)));
    group.bench_function("2000_lines_then_python", |b| {
        b.iter(|| invokes_python(&late))
    });
    group.finish();
}

criterion_group!(benches, bench_check, bench_invokes);
criterion_main!(benches);
