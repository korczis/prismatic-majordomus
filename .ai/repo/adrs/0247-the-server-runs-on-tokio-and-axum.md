---
schema: adr/v1
id: adr-0247
kind: adr
title: The server runs on tokio and axum, its routes derived from the registry and every live stream on one WebSocket hub, reached in small slices
status: proposed
date: 2026-12-05
tags:
  - http
  - server
  - websocket
  - runtime
  - performance
related:
  - file:.ai/repo/project/intents/the-server-is-an-async-web-server-with-websockets-and-routes.yaml
  - file:.ai/repo/project/milestones/the-server-runs-on-an-async-stack.yaml
  - file:.ai/repo/adrs/0002-canonical-capability-registry.md
  - file:.ai/repo/adrs/0032-an-external-workspace-is-not-a-provider-the-term-the-depende.md
  - file:.ai/repo/adrs/0033-an-execution-is-a-watched-capability-call-not-a-second-registry.md
  - file:.ai/repo/adrs/0142-no-screen-waits-for-a-source.md
  - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
  - file:.ai/repo/project/issues/I2488.yaml
  - file:.ai/repo/project/issues/I5059.yaml
  - file:apps/majordomus-cli/src/http/server.rs
  - file:apps/majordomus-cli/src/http/router.rs
  - file:apps/majordomus-cli/src/http/ws.rs
  - file:apps/majordomus-cli/src/http/events.rs
  - file:scripts/ci/crate-boundary
provenance:
  origin: authored
---

# 247. The server runs on tokio and axum, reached in small slices

## Context

The shared server (`majordomus serve`, the server `majordomus mcp` elects, every hub) is
`tiny_http` 0.12: four accept threads, a thread per request up to 64 (`http/server.rs`
`WORKERS`, `MAX_HANDLERS`), a read-deadline sweeper of its own (`http/deadline.rs`), a
WebSocket written by hand (`http/ws.rs`) that can only write, because `tiny_http`'s upgrade
hands over one `Read + Write` value that cannot be split (ADR 0033), and every live stream
(`/events`, `/events?follow=blackboard`, the Cockpit's and `/ui`'s live pages) held open on
a thread of its own. ADR 0002 and ADR 0033 rejected an async runtime when the server had six
loopback routes; ADR 0142 part 3 and I2488 asked for the stack to be chosen by measurement
once long-lived streams became the load. That load is here: every `/ui` page, the Cockpit,
the monitor, the mesh page, `mesh top` and the hubs of five machines hold streams, and
`monitor --follow` polls because nothing can be told to it.

The owner decided on 2026-12-05 (intent
`the-server-is-an-async-web-server-with-websockets-and-routes`, quoted verbatim there): mio,
tokio, advanced web servers and serde are allowed; the server is rewritten progressively onto
the best async web stack on the market, with WebSockets and routes; the surfaces are derived,
inferred, dynamic and generic; and the work is delivered in small validated slices, each
integrated, deployed and debriefed.

Two facts of the current code make a progressive move cheap, and decide its shape:

- **The router is already transport-neutral.** `http::Router::handle(&Request) -> Response`
  names no socket library; `tiny_http` is reached only in `http/server.rs`. For HTTP a second
  stack is an adapter in front of the same router, not a second router. The live channel is
  the exception: `events::Accepted` and `follow.rs` write ready-made RFC 6455 frames into a
  `Write` and learn of a hang-up from the tiny_http-only deadline sweeper, so `/events` on
  axum is its own slice (I5073): the upgraded connection is handed, through a blocking
  bridge, to the unchanged producers.
- **Every route is already derived.** `/api/v1/*` is the capability registry's
  `HttpExposure` (`capability/model.rs`), and the native routes (`/`, `/openapi.json`,
  `/swagger`, `/mcp`, `/events`, `/cockpit`, `/ui`) are declared once in
  `web::discover` and bound in `http/surfaces.rs`, whose test refuses a native surface with
  no handler. Nothing needs to be hand-written for axum either.

## Decision

1. **The stack is tokio (multi-threaded runtime) with axum 0.8 over hyper 1, tower and
   tower-http, and axum's WebSocket (tokio-tungstenite).** serde is already in the crate.
   The comparison, on what this server needs:

   | | axum | actix-web | poem | hyper only |
   |---|---|---|---|---|
   | maintained by | tokio project | actix org | one maintainer | tokio project |
   | handlers | `Send` futures on the shared tokio pool | `!Send`, a runtime per worker thread | `Send`, tokio | hand-written |
   | middleware | tower `Layer` (shared with hyper, tonic, reqwest) | own `Transform` | own `Middleware` | tower |
   | WebSocket | built in, split sink/stream | actix-ws, actor-flavoured | built in | hand-written |
   | routing from data | `Router::route(path, MethodRouter)` built in a loop | `web::resource` in a loop | `Route::at` in a loop | hand-written |
   | OpenAPI | from our registry (we have it) | same | `poem-openapi` macros (a second source of truth) | same |

   actix-web is as fast in published benchmarks, but its per-thread `!Send` model fights the
   shared `Arc<Context>` and the blocking bridge below, and its middleware is not tower.
   poem's OpenAPI macros would be a second definition of every route, which ADR 0004
   forbids. hyper alone would re-create routing, extraction and WebSocket by hand, which is
   what this decision removes. axum is the smallest dependency set that gives routing, a
   splittable WebSocket and tower middleware, and is the one the rest of the ecosystem
   composes with. The numbers are owed, not assumed: I5069 measures tiny_http against axum
   on the same routes and 64/256/1024 idle subscribers (I2488's measurement), and the default
   flips (I5070) only on a recorded result that does not regress the p95 of any route.

2. **Routes are projected from the registry, generically.** The axum `Router` is built in
   one loop over the registry: for every capability with an `HttpExposure`, one
   `MethodRouter` for its method at its path, all calling one generic handler that binds the
   input exactly as `Request::bind` does today (query for GET, JSON body for POST) and runs
   `Context::execute`. The native surfaces are bound from the same `http/surfaces.rs` table.
   The OpenAPI document and Swagger are derived from that one route table, and a test
   asserts that the set of paths the axum router answers equals the OpenAPI path set and the
   registry's exposures. No route, path or method is written by hand anywhere (ADR 0004).

3. **One WebSocket hub carries every live stream.** `/events` stays the endpoint and its
   URL protocol stays valid (a reconnect is still a URL with a cursor). What changes: the
   server now reads frames, so a client may also `subscribe`, `unsubscribe` and `resume`
   topics on one socket; the topics are derived from the capability registry (a capability
   that declares a stream is a topic, the same declaration the CLI's `--follow` and the TUI
   read), and the first topics are the existing ones (executions, blackboard, monitor
   signals) plus `dashboard.overview` and `mesh.overview` fed by the one journaled telemetry
   read of I5057. The protocol `follow.rs` already speaks is the baseline and is kept
   byte-for-byte: epoch and cursor resume, `stream.resync`, reads shared per generation,
   slow-client isolation, and `stream.lagged` with its present meaning (skip to the newest
   snapshot, keep the connection). The new client frames are additive; a change to an
   existing frame's meaning bumps `PROTOCOL_VERSION`. Fan-out is a `tokio::sync::broadcast`
   per topic with a bounded queue per connection; the live-channel cap (`MAX_CONNECTIONS`,
   64 today, `http/events.rs`) becomes a policy key whose axum value is decided by I5069's
   measurement. This is the one channel the intent `every-surface-follows-what-changed`
   requires ("no second socket server, event store or bus"), and its clients use that
   intent's liveness words (I3221, ADR 0158). The UI, the Cockpit, the TUI (`mesh top`,
   `majordomus tui`) and `monitor --follow` are clients of this one hub.

4. **The synchronous code stays synchronous while it migrates.** Capability handlers,
   `Context`, the execution store, git reads and Rhai stay blocking. Every handler runs on
   `tokio::task::spawn_blocking` behind a semaphore of the same bound the server has today
   (64), so admission (I2156: past the bound a request is answered 503, except the probe),
   the remote-caller rules (ADR 0126, I2151) and idle accounting (I2131) keep their meaning.
   Producers that already publish on `std::sync::mpsc` (`ExecutionStore::subscribe`, the
   monitor) are bridged into the broadcast channels by one blocking forwarder each. Nothing
   below the HTTP layer gains an `async fn` in this milestone; a module that would gain from
   becoming async is its own later decision. The wire contract `http/server.rs` gives every
   client is part of the stack, not of the router, and is carried over in the first slice:
   HEAD answered as GET without a body, 413 past `MAX_BODY_BYTES`, `Cache-Control: no-store`
   by default, `Content-Length` on every non-streamed response (the stdio bridge,
   `mcp/bridge.rs`, treats a reply without one as truncated), and idle accounting
   (`note_request`, `OPEN_CHANNELS`, the probe header) that the idle timer reads.

5. **One stack in the default build at every release; the second behind a cargo feature.**
   Until I5070, axum is compiled only with the non-default cargo feature `axum-server`, and
   `majordomus serve --http-stack axum` (and `MAJORDOMUS_HTTP_STACK`) is refused by a build
   without it. CI builds and tests both feature sets, and every HTTP test runs on both
   stacks in the featured build. I5070 makes axum the default and moves tiny_http behind a
   non-default `tiny-http` feature for one release as the way back; I5072 removes it. So the
   default build carries one HTTP stack at every release (ADR 0142, I2488), and the switch
   is never offered to the shared server `majordomus mcp` elects before I5061 has carried
   every guard over.

6. **The crate boundary moves by an exact, measured set of names.** `scripts/ci/crate-boundary`
   refuses by glob today (`tokio|tokio-*|mio`, `hyper|hyper-*`, `tungstenite`). I5059
   replaces the globs for this category with an allow-list by exact name of the server set
   that `cargo tree -e normal --features axum-server` resolves (run on an offload host and
   committed with the change): tokio and its own crates (tokio-macros, tokio-util), mio,
   hyper, hyper-util, http, http-body, http-body-util, tower, tower-layer, tower-service,
   tower-http and what its compression pulls (async-compression), axum and axum-core,
   tokio-tungstenite and tungstenite. The terminal and CLI followers use the sync
   `tungstenite` client, so the terminal loop keeps ADR 0245's single std-thread model.
   Still refused by name: an HTTP **client** library (`reqwest`, `ureq`, `isahc`,
   `hyper-tls`, `hyper-rustls`), `tokio-rustls`, `native-tls`, `openssl`, `aws-lc` (TLS of
   a hosted server stays the platform's, ADR 0220), and a CDP client. Case 360 is updated
   with the gate. PR #3427 (ADR 0245) amends the same gate for the terminal; the slice that
   lands second merges the two allow-lists rather than reverting either.

7. **Shutdown and signals stay the lease's.** tokio's `signal` feature is not enabled: the
   lease's `libc` handlers for SIGTERM, SIGINT and SIGHUP (`process.rs`, `lease.rs`
   `end_by_signal`) stay the only ones. Shutdown is driven by `lease::stop_requested`, the
   runtime is stopped with `Runtime::shutdown_timeout` at the 30 s bound `Running::stop` has
   today, open hub connections are sent a close frame, and the listener refuses new
   connections before `stop` returns, which `shared.rs` relies on.

## Alternatives rejected

- **Keep tiny_http and grow the hand-written WebSocket.** Reading frames needs a split
  socket `tiny_http` cannot give; holding 1024 streams costs 1024 threads; and every new
  middleware (compression, timeouts, limits) is written by hand. That is the cost ADR 0033
  accepted for six loopback routes, not for the mesh.
- **A big-bang rewrite.** The owner ordered small slices, and the server is what every
  session, hub and page depends on; a broken day costs the whole mesh.
- **async-std, smol or glommio.** Not where the ecosystem (hyper, tower, tungstenite)
  lives; glommio is Linux-only.
- **Server-Sent Events instead of WebSockets.** One-way again, and the reason for the move is
  that a client must be able to subscribe and resume on one connection. SSE stays only
  where a protocol requires it (MCP's Streamable HTTP GET stream, I5064).
- **Making the handlers async now.** Doubles the slice size and touches every capability;
  `spawn_blocking` bounded by a semaphore gives the same admission semantics at no cost to
  the handlers.

## Consequences

- The milestone `the-server-runs-on-an-async-stack` carries the slices I5059–I5073; each is
  one PR that keeps every route, test and client working, is landed by the landing seat,
  released, deployed (hubs and majordomus.dev) and debriefed before the next one starts.
- ADR 0002's and ADR 0033's rejection of an async runtime is superseded for the HTTP layer
  only; ADR 0142 part 3's measurement is I5069; I2488 is realised by I5069 and I5070.
- The binary grows (tokio, hyper, axum); I5069 records size and build time beside latency,
  and the musl and cross builds of every release target are part of I5059's acceptance.
- Every document that describes the server (docs/SURFACES.md, docs/MCP.md,
  docs/EXECUTIONS.md, docs/PERFORMANCE.md, docs/COCKPIT.md, docs/MAJORDOMUS_UI.md, README and
  the site's main page) is changed in the slice that changes what it describes; I5071 is the
  narrative and the derived figures.

## Risks

- **Blocking pool exhaustion.** A slow capability holds a blocking thread; the semaphore keeps
  the bound at today's 64 and the probe exempt, and I5061 proves it with the existing
  `http_busy_probe` and `http_slow_client` tests on axum.
- **Two concurrency models in one process.** Bounded by decision 4: tokio owns sockets and
  fan-out only. A blocking call on a runtime thread is refused by review and by a clippy
  `disallowed-methods` list on the axum module.
- **Lease, idle and shutdown semantics.** The lease probe (I2700), idle stop (I2131) and the
  signal handler that unlinks the lease must hold on axum (decision 7); the container runs the
  executable as PID 1 with no init. I5061 runs `serve_lifecycle`, `serve_in_use` and
  `mesh_lease_retirement` on both stacks and proves that SIGTERM removes the lease file and
  ends the process with the signal's status within the stop bound.
- **A route table frozen at construction.** The router re-resolves the surface topology per
  repository generation (a generated directory appears without a restart); the axum router is
  rebuilt or swapped per generation (I5060), and its 404 and 405 answers keep today's bodies.
- **Proof that does not prove.** The Pages snapshots of /ui and /cockpit render in process
  through no HTTP stack, and the image smoke reads only `/api/v1/ready` and `/api/v1/live`;
  production is proven by observing the served deployments and an extended image smoke
  (I5070), never by the snapshot.
- **Build cost below the disk floor.** tokio and axum add compile time on a machine that is
  often under 45 GiB; slices build through `majordomus offload` or CI, never by hand.
- **The crate boundary is touched by two branches at once** (#3427 and I5059): resolved by
  merging the allow-lists in whichever lands second.
