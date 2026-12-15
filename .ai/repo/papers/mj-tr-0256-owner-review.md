---
id: mj-tr-0256-owner-review
title: "The owner's review of ADR 0256: accept the network foundation, return the secure public ingress for rework"
report_id: MJ-TR-0256
status: received
date: 2026-12-13
reviewer: the owner
related:
  - adr:0257-the-gigalixir-edge-fronts-the-server-origin
  - paper:mj-tr-0257-fronting-a-home-origin
  - review:mj-tr-0257-review-1
---

# ADR 0256: the owner's review (secure public ingress to Majordomus)

Owner-provided review, pasted 2026-12-13 ~04:40Z, against snapshot 3332d7b. The owner would
accept the network foundation but return the secure-public-ingress design for rework: topology
is reasonable, but several properties are asserted as if proven. This file is the actionable
core; it is the owner's word and is to be applied as enforced doctrine on the auth milestone
(I5155/I5156, #3619/#3621, and ADR 0256 itself, which has no `edge` block at 3332d7b yet).

Central gap: bind **caller identity + capability permission + correct runtime + proof of the
actually-deployed configuration**. That binding is where the design must attach to Majordomus.

## P0 (blocking)

1. **Bearer at the edge has no defined meaning at the origin.** `BEHIND_PROXY=true` does not add
   an authorization model. A verified context must reach the shared executor: human/agent
   identity, edge-service identity, resource+project, capability+effect, data scope, validity+
   revocation. The SAME capability must get the SAME authorization decision over REST, MCP and
   `executions.start`. v1 may support only the owner, but that must be declared, not sold as a
   general mesh permission model. Accept test: a limited client can do an allowed read but
   cannot invoke a mutation through ANY projection of the same capability, nor read another
   project.
2. **Weighted `/api/* → fleet` can deliver work to the wrong machine.** Backends are not
   interchangeable: repository/checkout/runtime/session/execution matter. Idempotence is bounded
   (EXECUTIONS.md): a retry to another origin can double a job. Pick a backend by service+repo
   identity, capability/protocol fit, session/execution owner, state location, and real
   retry-safety — `/ready=200` proves none of this. v1 = single origin; balance only
   provably-interchangeable ops. Replace "one origin unhealthy → no 5xx": a true 503 /
   unknown_outcome is sometimes the correct answer.
3. **Auto-discovery must not auto-grant public exposure.** `visibility: public` (WEB.md) is a
   presentation property, not an internet-exposure classification. Discovery finds what exists;
   an explicit publication policy decides what is reachable and by whom; routes/capabilities/
   network grants/test-matrix derive from both. Missing decision = deny. Accept test: adding a
   capability or surface.json without an exposure policy does not enlarge the public surface.
   Also pin `/mcp*` and `/api/*` matcher semantics and path normalization.
4. **"Single auth point" fails if a Funnel or direct path exists.** If only the PaaS edge
   enforces auth, any alternative public entry bypasses it. Threat model must add: limited-but-
   valid token, stolen client credential, compromised edge process/node identity, untrusted
   tailnet node. Tailscale grants are additive — check effective policy + real negative probes
   from the edge. Signed mesh is a different authentication, not a public exemption (needs
   signature contract, signer authorization, replay protection; liveness may be public,
   detailed diagnostics/topology not). Require an explicit max blast radius for a compromised edge.

## P1

5. Bootstrap must survive a second start: clean start/restart after local-state loss, old/new
   replica overlap on deploy, unique per-instance identity, new-credential acquisition, real
   removal of a compromised node, `tailscaled` crash behaviour, origin recovery without a live
   edge. Revoking a join key does not remove already-joined nodes (tagged devices have node-key
   expiry off by default). Also state the acceptable home-origin outage.
6. Proxy must serve real Majordomus clients: Gigalixir terminates TLS at the platform router
   (not the slug — fix the report's wording). Separate client→ingress, ingress→slug, slug→origin.
   Cockpit `/events` is a real WebSocket that rejects foreign Origin before upgrade and is
   CSP-constrained — the proxy must preserve WS upgrade+bidirectional+origin control, SSE flush/
   idle, cancellation+result lookup, backpressure, deploy draining, correct Host/Origin/redirect/
   login context. Stripping Origin is not a fix. A curl bearer ≠ a browser login; don't put the
   token in a shared URL. MCP: list actually-supported revisions/clients — current spec
   2026-07-28 removed transport sessions and the GET stream endpoint and changed cancellation;
   do not smuggle a protocol upgrade into the edge.
7. **`gate: I5155` is not proof of deployed state.** A closed issue does not prove the running
   artifact, active config, real tailnet policy, absence of another public entry, or that the
   evidence is about THIS combination. Gate needs a lifecycle: Dark → Candidate → Verified →
   Published → Withdrawn; config change at promotion is part of verification. Each claim carries
   commit, artifact digest, effective config, policy revision, origin identity, environment,
   time, repro command, result. HTTP 401 ≠ "nothing forwarded" (need origin-side correlation).
   A stub origin ≠ integration proof. Claude/Codex/Gemini consensus is design opponency, not
   operational evidence; generated tests must not re-encode the same wrong policy.

## §9 corrections (claims to tighten)

- Five functions are not one mechanism. v1 name = **authenticated HTTP ingress over an overlay**;
  DNS / subnet / exit / masquerade are deferred and each need their own semantics + evidence.
- "UDP therefore punchable" is wrong: direct path depends on NAT; relay (DERP) is a supported mode.
- The slug is app + `tailscaled`, not one process: measure RSS/CPU/conns/buffers over the whole
  runtime. The deployment YAML's 256 MB is a hypothesis; region/machines/resources are not read
  by generated files, so the YAML does not evidence the running replica.
- Direct overlay does not remove the PaaS hop on client→edge→origin.
- One RTT (61 ms anchor) does not determine HTTP p95; simulated p95 needs stated distributions/
  sampling/assumptions or the UI must label it illustrative. Missing: cold/warm, direct/relay,
  concurrency, streams, error rate, throughput, memory.

## §10 ADR cross-refs (the new design must say what it supersedes/extends)

- ADR 0202 (route to identity, addresses as observation) — bind host/backend groups to service
  identity + runtime.
- ADR 0204 (tailnet-first; public = Cloudflare Tunnel + Access; gate I3196) — relate the new
  PaaS edge to this, and I3196 to I5155.
- ADR 0251 proposed (browser joins mesh over WebRTC via trusted hub) — does the client direct
  path reference it, and for what.

## §11 minimum acceptance set before any public launch

Anonymous req to sensitive op → refused + no matching app request at origin · valid token
without rights → refused over REST, MCP and the execution wrapper · new internal capability →
not published without exposure policy · alternative entry → same protection or path off · edge
probes other internal services → effective policy refuses · restart without local state →
controlled join or fail-closed · node revocation → access provably ends · mutation done then
response lost → no second execution · wrong repo/runtime → backend not used as a stand-in ·
Cockpit + /events over the public domain → working stream + preserved origin control · slow
client + forced relay → defined behaviour under limited resources · artifact or policy change →
evidence re-evaluated.

First milestone to formulate: *an authorized human/agent from the internet safely calls a named
capability on a named runtime; an unauthorized request does nothing; an outage does not double a
mutation; the deployed artifact and its rules have reproducible proof.* Scope v1 to one origin,
explicit permissions, real MCP/Cockpit traffic, a restartable identity, and verified deployment.
DNS, NAT, general fleet balancing and the browser direct path are separate later contracts.
