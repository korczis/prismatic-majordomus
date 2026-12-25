+++
title = "one-stack-no-python — The repository runs on Rust, Rhai and WASM alone: Python leaves, and the coverage gate refuses"
description = "Every check, probe, builder and parser the repository runs is Rust, Rhai or WASM: the CI checks written as Python heredocs are typed capabilities with tests and benches, the handbook is built by the executable, the probes serve and read through the executable and jq, and lib/doctor.sh parses JSON without an interpreter. A gate refuses a tracked .py file or a python3 call outside the one declared fixture, and the count only shrinks. The coverage gate refuses rather than reports, on every change, and every capability has a bench."
weight = 126
template = "milestone.html"
[extra]
plan_id = "one-stack-no-python"
source = ".ai/repo/project/milestones/one-stack-no-python.yaml"
+++
