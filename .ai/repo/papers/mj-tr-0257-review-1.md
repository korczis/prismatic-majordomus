---
id: mj-tr-0257-review-1
title: "Review 1 of MJ-TR-0257: accept the network base, return the public-entry design for rework"
report_id: MJ-TR-0257
status: received
date: 2026-12-13
reviewer: ChatGPT (pasted by the owner)
related:
  - adr:0257-the-gigalixir-edge-fronts-the-proton-origin
  - milestone:the-edge-is-declared-and-generated
---

# External review of the public edge design (MJ-TR 0256/0257, ADR 0257)

Source: ChatGPT review, pasted by the owner into session d62449c3 on 2026-12-13 (~03:20Z).
Read against master 3332d7b, where the deployment object has no `edge` block yet. Verdict:
**accept the network base, return the public-entry design for rework.** The topology is sound
(small public edge, compute and data at home, ready-made overlay transport, declared
deployment with drift check, exposure kept narrow until the needed properties are proven), but
several properties are stated as if proven when they are not. The largest gap: binding the
caller's identity, its permission for one capability, the right runtime, and evidence of the
deployed configuration.

## P0-1 A bearer token on the edge has no defined meaning on the origin
Edge checks the token, strips authorization and forwarding headers, forwards; `behind_proxy`
stops a remote client passing as local. Missing: who the origin then sees and what it allows.
docs/MCP.md (3332d7b): a remote caller may read or send a separately verified signed mesh
message, every other mutation is refused, and the surface has no accounts or tokens. So either
(1) the origin still sees a remote caller and the edge token cannot enable the intended
mutations, or (2) the proxy grants local authority and reopens the bypass the project removed.
`BEHIND_PROXY=true` does not fill this.
Needed in the shared executor: verified context of the human/agent identity, the edge
service identity, the resource and project, the capability and effect, the data scope, the
validity and revocation. The same capability gets the same decision over REST, MCP and
`executions.start`. Owner-only v1 is legitimate if declared as such. For remote MCP, say
whether edge and origin are one resource server or a downstream credential is exchanged
(MCP 2026-07-28 authorization: audience/resource, scopes; no token passthrough).
Acceptance: a limited client does a permitted read, cannot start a mutation through any
projection of the same capability, cannot read another project.

## P0-2 Weighted `/api/* -> fleet` can deliver work to the wrong machine
Proton and lundra are not interchangeable: repository, checkout, runtime, session and
execution matter. docs/EXECUTIONS.md: idempotency holds only while one server retains the
execution. Scenario: proton starts an execution, the reply is lost, the edge retries the POST
on lundra, lundra does not know it, two executions run. docs/MCP.md already refuses to retry an
uncertain sent `tools/call` and returns an unknown outcome; the edge must keep that.
Backend eligibility per operation: service and repository identity, capability and protocol
compatibility, owner of the session or execution, where the state lives, whether a retry is
safe. `/ready = 200` proves none of it. **First delivery: one origin.** Balance only proven
interchangeable operations. Replace "one origin unhealthy -> no 5xx" with distinct outcomes
for new read, unsent request, executed mutation, broken stream, all backends down; a truthful
503 or `unknown_outcome` is sometimes right.

## P0-3 Discovery must not grant public permission
docs/WEB.md `visibility: public|internal` is presentation (offered to a person vs served but
not advertised), not internet exposure. Using it as publish permission turns a presentation
property into security policy; `/api/*` would publish any new route added to the registry.
Discovery finds what exists; an explicit publication policy decides what is reachable and by
whom; routes, offered capabilities, network grants and the test matrix are derived from both.
No decision means denied. Not a hand list beside the registry: a canonical exposure fact, the
rest derived. Define the `/mcp*` matcher precisely and path normalization across platform
router, edge and origin.
Acceptance: adding a capability or `surface.json` without exposure policy does not grow the
publicly reachable surface.

## P0-4 "Single authentication point" is false while Funnel or a direct path exists
The report calls the edge the only entry, yet declares Funnel on the origin as a public
fallback; that bypasses edge-only auth, and Funnel is not a transparent failover of the same
URL (own domain and transfer limits). Authorization must live on the origin for every entry
(PaaS edge, private tailnet client, any alternative public entry).
- Tailscale grants are additive: a one-port grant does not override broader rights from
  another rule. Check the effective policy and run negative attempts from the edge.
- Signed mesh is another authentication, not a public exception: needs a signature contract,
  signer permissions, replay protection. Liveness may be public; diagnostics and topology not.
- Threat model must include: a client with a valid limited token, a stolen client credential,
  a compromised edge process or its node identity, an untrusted tailnet node. State the
  maximum blast radius of an edge compromise.

## P1-5 Bootstrap that works once is not enough for a restartable service
Second start: a new slug without node state and a spent single-use join key. Revoking a join
key does not remove joined nodes; tagged devices have node key expiry off by default. Define:
clean start and restart after state loss, old and new replica overlap during deploy, unique
identity per instance, obtaining a new credential, real removal of a compromised node,
`tailscaled` crash, origin recovery without a working public edge. State the acceptable home
origin outage.

## P1-6 The proxy must serve Majordomus' real clients
- TLS: Gigalixir terminates TLS on its platform router (docs.gigalixir.com/concepts); "the slug
  terminates public TLS" is wrong. Separate client->ingress, ingress->slug, slug->origin. Client
  mTLS needs a named verifier and identity propagation; edge<->origin mTLS is only the service
  relationship.
- Cockpit `/events` is a WebSocket that refuses a foreign Origin before upgrade, under CSP.
  Preserve upgrade both ways and the origin check; SSE flush and idle; cancellation and
  disconnect of long operations; bounded buffers and backpressure; draining on deploy; correct
  Host, Origin, redirects and login context. Stripping `Origin` is not a fix. A curl bearer
  does not prove browser login; no token in a shared URL.
- MCP: docs describe `initialize`, `Mcp-Session-Id`, `DELETE /mcp`; MCP 2026-07-28 removed
  transport sessions and the GET stream and changed cancellation. List supported revisions and
  clients; keep session ownership for the old model; do not slip a protocol upgrade into the
  edge.

## P1-7 `gate: I5155` is not evidence of the deployed state
A closed issue does not prove the right artifact, active config, real tailnet policy, absence
of other public entries. `generate --check` proves generated files match their source, not
that the declaration or deployment is right. "Zero replicas until externally verified" is
circular. Lifecycle: Dark -> Candidate (same artifact on the real ingress, limited verification
traffic) -> Verified (positive and negative evidence for the target config) -> Published ->
Withdrawn. A config change at promotion is part of verification. Each claim carries commit,
artifact digest, effective config, policy revision, origin identity, environment, time,
reproduction command, result. HTTP 401 does not prove "nothing forwarded": need correlation
and origin-side proof. A stub origin does not prove Majordomus integration. Claude/Codex/Gemini
agreement is design review, not operational evidence.

## 9 Claims to tighten
- "Five functions, 5->1": a reverse proxy routes HTTP and may balance; it is not authoritative
  DNS or a NAT gateway, and the report defers DNS/NAT. v1 name: authenticated HTTP ingress over
  an overlay.
- "UDP and therefore punchable" is wrong: direct depends on network and NAT; relay (DERP) is
  normal. Verify both modes from the real slug.
- The slug is app + `tailscaled`: measure RSS, CPU, connections, buffers of the whole runtime.
  256 MB is a hypothesis in the deployment object; `region`, `machines`, `resources` are not
  read by generated files.
- Direct overlay does not remove the PaaS hop: bytes still pass the edge. Cost model must match
  the Gigalixir tier (memory, replicas, time, bandwidth limits).
- One 61 ms RTT does not give HTTP p95; label simulated latency as illustrative or model it.

## 10 Relation to existing ADRs (must be explicit)
- ADR 0202: route to an identity, never an address -> bind backend hosts/groups to service and
  runtime identity.
- ADR 0204: tailnet first, public via Cloudflare Tunnel + Access, gate I3196 -> state how the
  PaaS edge relates to that choice and I3196 to I5155 (supersede or amend).
- ADR 0251 (proposed): browser mesh over WebRTC -> whether the client direct path refers to it.
- Ownership: Majordomus publishes an explicit capability selection and keeps executor policy,
  runtime identity, evidence; AlgoGlyph is static + local WASM and must not depend on the home
  origin; Prismatic/DD/source index enforce project and data permissions (a read can be
  sensitive); own mesh nodes keep the private path independent of the edge.

## 11 Acceptance set before public launch
| Scenario | Required result |
|---|---|
| Anonymous request to a sensitive operation | Refused, no matching app request reaches origin |
| Valid token without the right | Refused over REST, MCP and the execution wrapper |
| New internal capability | Not published without explicit exposure policy |
| Alternative entry | Same protection, or the path is off |
| Edge probes other internal services | Effective policy refuses |
| Restart without local state | Controlled rejoin or fail-closed |
| Node revocation | Access provably ends |
| Mutation ran, reply lost | No second execution |
| Wrong repository/runtime | Backend not used as a substitute |
| Cockpit and `/events` via the public domain | Working stream, origin check kept |
| Slow client and forced relay | Defined behaviour within bounded resources |
| Artifact or policy change | Matching evidence re-evaluated |

Narrow now to: one origin, explicit permissions, real MCP/Cockpit traffic, restartable
identity, verified deployment. DNS, NAT, fleet balancing and the browser direct path are
separate contracts.

Proposed first milestone: "An authorized person or agent on the internet safely calls a named
capability on a named runtime; an unauthorized request executes nothing; an outage never
doubles a mutation; the deployed artifact and its rules have reproducible evidence."

## Disposition

Accepted in full on 2026-12-13. Each finding is carried by an issue of the milestone
`the-edge-is-declared-and-generated`: P0-1 by I5177, P0-2 by I5174, P0-3 by I5178, P0-4 by I5175,
P1-5 by I5179, P1-6 by I5180, P1-7 by I5181, and the measurement and cost findings by I5182.
ADR 0257 records what changed; the paper carries a chapter "Review and response".
