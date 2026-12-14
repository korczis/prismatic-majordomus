---
schema: knowledge/v1
id: a-node-missed-the-mesh-cache-through-a-plain-sccache
kind: knowledge
class: lesson
title: Both MacBooks missed the mesh build cache for weeks, and every one of their builds succeeded
description: The finding of 2026-12-14 - why nodes with a credential never used the store, why the NAS store could not have been selected, and what now says so.
status: verified
epistemics: observed
date: 2026-12-14
tags:
  - post-mortem
  - build
  - cache
  - mesh
provenance:
  origin: authored
  derived_from:
    - file:apps/majordomus-cli/src/mesh/build_cache/env.rs
    - file:apps/majordomus-cli/src/mesh/build_cache.rs
    - file:apps/majordomus-cli/src/mesh/build_cache/s3.rs
relations:
  - type: documents
    target: file:.ai/repo/project/issues/I5198.yaml
  - type: documents
    target: file:.ai/repo/adrs/0157-the-mesh-offers-a-shared-build-cache.md
---

# Both MacBooks missed the mesh build cache for weeks, and every one of their builds succeeded

## What was observed

On 2026-12-14 the owner ordered the fleet's build cache onto the NAS-backed store on proton
(homenet ADR 0005). Surveying the nodes first:

- Both MacBooks had a credential file and a node file knowing the Jetson's store, and still never
  used it: cargo ran rustc through a plain `sccache` (`RUSTC_WRAPPER`, or `rustc-wrapper` in
  `~/.cargo/config.toml`), which never asks `majordomus mesh build-cache env` for a second level.
  Every build was correct and local-only, and nothing said so.
- No node could have selected the NAS store: the store is `https://<core>:9450` behind a TLS proxy,
  and both the health probe and the S3 client spoke cleartext to IP literals only, so an https
  endpoint was `Unknown` and passed over, every time, in silence.
- The canonical provisioning policy named lundra, its tailnet address and its MinIO alias as the
  store, against ADR 0157's first rule, and would have pointed lundra's env file back at its own
  MinIO on the next apply.

## The cause

A cache is invisible by design (it must never fail a build), so every way of not using it looks
the same as using it: a build that succeeds. The checks that existed judged the store, never the
path a compiler takes to reach it.

## What changed (I5198)

- `mesh doctor` has a `build_cache_wrapper` check: plain sccache as cargo's wrapper is a warning
  naming the fix.
- `mesh build-cache env` prints which store it chose and why on its first lines, and on a
  local-only answer a `# next:` line.
- The store the node's credential was provisioned for ranks first; https is spoken with the
  certificate verified; `ensure` uses the same store.
- The declared provisioning names no store, and a unit test and case 3956 fail if it does again.

## What would have caught it earlier

A check that reads the compiler's actual route (the wrapper) and not only the store's health, run
on every node by `mesh doctor`, which is what now exists.
