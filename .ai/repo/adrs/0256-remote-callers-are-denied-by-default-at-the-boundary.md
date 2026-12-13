---
schema: adr/v1
id: adr-0256
kind: adr
title: A caller on another host is denied by default at the boundary, the capability check is defense in depth, and credentials follow the MCP authorization spec and OIDC
status: accepted
date: 2026-12-12
tags:
  - security
  - http
  - mcp
  - mesh
supersedes:
  - adr-0126
provenance:
  origin: authored
related:
  - file:.ai/repo/adrs/0126-a-caller-beyond-loopback-reads-and-changes-nothing-it-cannot-authenticate.md
  - file:.ai/repo/adrs/0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing.md
  - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
  - file:.ai/repo/adrs/0067-mesh-cooperation-is-authenticated-links-and-one-replicated-journal.md
  - rule:project.remote-callers-are-denied-by-default
  - rule:project.mesh-cooperation-is-authenticated
  - file:apps/majordomus-cli/src/http/access.rs
  - file:apps/majordomus-cli/src/http/router.rs
  - file:apps/majordomus-cli/src/capability/handler.rs
  - file:apps/majordomus-cli/src/capability/executor.rs
  - file:apps/majordomus-cli/src/mcp/surface.rs
  - file:.ai/repo/policy.yaml
  - file:SECURITY.md
  - file:apps/majordomus-cli/src/http/access/walk.rs
  - file:docs/ACCESS.md
  - test:apps/majordomus-cli/tests/remote_callers.rs
  - test:test/cases/5202_a_remote_caller_without_the_token_reaches_nothing.sh
  - file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
  - file:.ai/repo/adrs/0251-a-browser-joins-the-mesh-over-webrtc-signalled-through-a-trusted-hub.md
  - file:.ai/repo/knowledge/curated/the-owners-review-of-adr-0256.md
  - file:.ai/repo/ci/public-ingress.json
  - rule:project.public-ingress-waits-for-the-acceptance-matrix
  - test:test/cases/5336_public_ingress_waits_for_the_acceptance_matrix.sh
---

# 256. A caller on another host is denied by default at the boundary, the capability check is defense in depth, and credentials follow the MCP authorization spec and OIDC

## Context

On 2026-12-12 Gigalixir scaled the hosted hub to zero replicas: anonymous internet callers,
some hostile and some crawlers, were reading `/mcp`, `/api/v1/*`, `/ui` and `/cockpit`.
ADR 0126 had judged a caller by its TCP peer address alone and let a caller on another host
read everything a capability did not mark local-only. That rule was a deny-list, and an audit
the same day found it bypassed: pages that read capabilities in-process (`/ui/idd` reads
`executions.list`), `/api/v1/object` and `/cockpit/object` resolving `majordomus://mesh`,
MCP `resources/read`, the blackboard and the Observatory's capture and events. MCP session
ids, the only credential of a session, were logged at info level. No observation proved that
the platform's ingress reaches the dyno from an address other than loopback; had it come from
loopback, every internet caller would have been this machine, writes included.

The owner ordered, the same day: "prvne se porad s ostatnimi peers/ais/llms a implementujte
rock-solid auth, documentujte vsude ... cover with tests, 100 % so we can be sure". I5155
(PR #3621) put a default-closed gate into the router. This record decides the model the
gate belongs to and the order of what follows.

### The consultation

The coordinator's proposal was put to Codex as a design review (the question and Codex's
answer are recorded with the reasoning of task I5159). The proposal was: one authorization
predicate enforced in the capability executor only; a remote caller without a credential gets
health and the signed mesh routes; the credential for people and for remote MCP clients is an
Ed25519 request signature (RFC 9421 HTTP Message Signatures) by a key in the mesh's
`trust.allow`, exchanged for a short-lived session token; per-key roles; X-Forwarded-For
trusted from a declared proxy range; a server that refuses to start when its first request
arrives from loopback behind an ingress.

Codex's critique, most severe first:

1. The executor cannot be the only enforcement point: pages and `resources/read` take paths
   of their own, and a page or resource added tomorrow forgets the check. Deny by default at
   the HTTP boundary for every route, and pass the caller into the capability check as
   defense in depth.
2. "Fail if the first request arrives from loopback" lets request timing decide startup and
   trips on a health check; trusting X-Forwarded-For lets a client forge its address. Never
   make an address the credential.
3. A session token bound to a key id is still a bearer credential; revocation, replay caches
   and RFC 9421's digest rules are more than the proposal accounted for.
4. Mesh trust keys and authorization roles are different concerns: reusing `trust.allow` for
   people couples mesh membership to hub access.
5. Coverage does not prove authorization: test the invariant over a generated inventory.

On credentials (B): for browsers, an OIDC provider with passkeys (WebAuthn) and an HttpOnly,
SameSite session cookie with CSRF protection; for HTTP MCP, the MCP authorization
specification, which makes the server an OAuth 2.1 resource server: Protected Resource
Metadata (RFC 9728), the authorization server found by RFC 8414 or OIDC discovery, a bearer
token in `Authorization` on every request, tokens bound to this resource by RFC 8707
audience, 401 with a `WWW-Authenticate` challenge naming the metadata, 403 for insufficient
scope. Ed25519 stays for node-to-node mesh authentication.

### The disagreement, and what settled it

The coordinator proposed Ed25519/RFC 9421 signatures for people and MCP clients; Codex
proposed OAuth 2.1 per the MCP authorization spec. The discriminating question is whether
Claude, Codex and the other MCP clients this repository is used from can authenticate to a
remote MCP server by anything else. They cannot: the MCP specification defines the
authorization flow those clients implement, and a bespoke signature scheme would be one no
client speaks. The specification, not a count of opinions, settled it, and the coordinator's
proposal for people and MCP was dropped.

The reasoning of task I5159 records the exchange: the assessment, the plans, a second
consultation of Codex through `scripts/advisor-consult` (stance `alternative`, the same
conclusion), the disagreement, its resolution by the specification, and the conclusion.
ChatGPT and Gemini were selected first and refused (`auth_failed`), and Ollama had no model;
each degradation is recorded, and none was a reason to stop.

## Decision

1. **Deny by default at the boundary.** One gate in `Router::handle` and
   `Router::websocket` (`http/access.rs`) decides every request from a peer that is not this
   machine before any surface answers it. Without a credential such a caller reaches the
   declared allowlist and nothing else: `health.live` and `health.ready` (what a platform
   polls; `health.ready` tells it nothing of the mesh), and the capabilities whose input is a
   signed message the handler verifies (`mesh.register`, `mesh.link.hello`,
   `mesh.link.sync`), so that nodes still link with no credential at all. Everything else, a
   route added tomorrow included, answers 401 with a body that says why. The allowlist is
   derived from the registry (`signed_input`, `OPEN_CAPABILITIES`), never a route list.
2. **The capability check is defense in depth.** The caller's remoteness travels with the call
   (`Context::for_remote`): the router's routes, the UI's screens, the Cockpit's pages, MCP
   `tools/call` and `resources/read` hand it on, and the executor refuses
   (`Context::admits`) any capability whose declared policy does not admit a caller beyond
   loopback, however the call arrived, a capability reached by another capability included.
   A remote call never reads a reading or a cache entry a local call made. The mesh's working
   state read by `blackboard.snapshot`, `observatory.capture` and `observatory.events` is
   declared local-only. Writes stay as ADR 0126 had them: a caller beyond loopback changes
   nothing it cannot authenticate by a signed input.
3. **Remote reads are a declared opt-in, never an environment variable alone.** The access
   token of I5155 (`MAJORDOMUS_HTTP_TOKEN`, at least 32 bytes, from the Keychain) admits its
   holder to the reads each capability admits beyond loopback only when
   `.ai/repo/policy.yaml` declares `remote_callers.reads: token` with a written reason. A
   token set without the declaration stops the start. The interim token is a shared bearer
   secret for the owner's own devices over the tailnet (ADR 0204); it is replaced by the
   credentials of decision 5 and never offered to anyone else.
4. **Fail closed behind an ingress; trust no forwarded header.** A process that advertises a
   public endpoint or serves a deployment object (the hosted hub: its generated start command
   carries `--advertise`) is behind an ingress: every request to it is another host's, its
   peer address notwithstanding, and it admits no token whatever the policy says. A loopback
   request that carries `Forwarded`, `X-Forwarded-For` or `X-Real-IP` is another host's on any
   server. No forwarded header is believed, so none can turn a caller into this machine.
   Startup never depends on a request; local operator commands use the command line, never
   the hub's HTTP surface. The hosted hub therefore declares deny by its deployment object.
5. **Credentials follow the standards their clients speak.** Remote MCP is an OAuth 2.1
   resource server per the MCP authorization specification (RFC 9728 metadata, RFC 8414 or
   OIDC discovery of an external authorization server, RFC 8707 audience, 401 challenges, 403
   for insufficient scope). Browsers sign in with OIDC and passkeys, and hold an HttpOnly,
   SameSite session cookie with CSRF protection (the web-sign-in milestone, I1201-I1208).
   Ed25519 keys in `trust.allow` stay the mesh's node-to-node authentication and are not a
   credential for people.
6. **Secrets stay out of logs and children.** An MCP session id is logged only as a digest
   (`session_label`); the node seed leaves the process environment once read (I4935).

## The owner's review of 2026-12-13: what a public ingress needs

The owner reviewed the secure-public-ingress design on 2026-12-13, against master 3332d7b.
That design puts a public edge on the PaaS in front of a home origin over the tailnet. It is
drafted as MJ-TR-0257 and a proposed ADR 0257 on its own branch, and neither is on master.
The review is recorded verbatim in
`.ai/repo/knowledge/curated/the-owners-review-of-adr-0256.md`. Its verdict: accept the
network foundation, and return the public-entry design for rework, because several
properties were asserted as if proven. The gap it names is one binding: the caller's
identity, its permission for one capability, the right runtime, and proof of the
configuration actually deployed. Decisions 7 to 12 turn each P0 finding into a decision or
a stated limit. They bind every public entry to this server, whichever design provides it.

7. **One authorization decision per capability; v1 is owner-only (P0-1).** The origin
   decides, never the edge. An edge's bearer token has no meaning at the origin by itself.
   Decision 4 only makes every request behind an ingress remote, and it grants nothing. A
   request from any entry reaches the shared executor with a verified context: the person or
   agent, the entry service that delivered it, the resource and project, the capability and
   its effect, the data scope, and its validity and revocation. The executor makes one
   decision per capability. REST, MCP `tools/call` and `resources/read`, and
   `executions.start` all ask that same check (`Context::admits`, decision 2), so the same
   capability gets the same answer on every projection. **Stated limit:** v1 has one
   principal, the owner. It is not a general mesh permission model and is never described
   as one. Until the verified context exists, a process behind an ingress admits no token
   (decision 4). For remote MCP the origin is the OAuth resource server (decision 5): it
   checks audience and scope and never accepts a token passed through from the edge. The
   acceptance test: a limited client makes an allowed read, cannot start a mutation through
   any projection of the same capability, and cannot read another project.
8. **v1 has a single origin (P0-2).** No weighted `/api/*` routing to the fleet. Backends
   are not interchangeable: repository, checkout, runtime, session and execution matter.
   Idempotency holds only while one server keeps the execution (`docs/EXECUTIONS.md`), so a
   retry sent to another origin can run a mutation twice. A backend is chosen by identity
   (ADR 0202): service and repository identity, capability and protocol fit, the owner of
   the session or execution, where the state lives, and whether a retry is really safe.
   `/ready` answering 200 proves none of these. A retry never doubles a mutation. An
   uncertain mutation answers `unknown_outcome` or a truthful 503, as `docs/MCP.md` already
   does for an uncertain `tools/call`. It is never resent elsewhere. "One origin unhealthy
   means no 5xx" is withdrawn as a goal. Balancing comes later, and only for operations
   proven interchangeable.
9. **Exposure is explicit; a missing decision means deny (P0-3).** In the web topology
   (`docs/WEB.md`), `visibility: public` controls presentation only: offered to a person, or
   served but not advertised. It is not a classification for internet exposure. Discovery
   finds what exists. An explicit exposure policy decides what the internet may reach and
   who may reach it. Routes, offered capabilities, network grants and the test matrix are
   derived from both. Discovery never grants exposure: adding a capability or a
   `surface.json` without an exposure decision does not enlarge the public surface. Before
   anything is published, the policy pins the matching of `/mcp*` and `/api/*` and how paths
   are normalized at the platform router, the edge and the origin. Today the only exposure
   is decision 1's allowlist, and it was decided for callers on a network this machine
   joins, not for the internet (decision 10).
10. **The threat model includes a compromised edge (P0-4).** "A single authentication
    point" holds only while no Funnel, no direct path and no other public entry exists.
    So authorization lives at the origin for every entry (decision 7), and any other entry
    is either guarded by the same origin check or off. The threat model covers a valid but
    limited token, a stolen client credential, a compromised edge process or edge node
    identity, and an untrusted tailnet node. Tailscale grants are additive, so the effective
    policy is read as a whole and proven by real negative probes from the edge. **Stated
    maximum blast radius of a compromised edge in v1:** it is a remote caller with no
    credential of its own. It reaches what decision 1 opens to a stranger. It can use a
    credential it sees in transit until that credential expires or is revoked, which is why
    the credential is short-lived and bound to this resource's audience (decision 5). It
    reaches no other tailnet service its grant does not name. It reads none of the mesh's
    working state (decision 2), and it writes nothing without a signed input. A design whose
    edge can do more must state its own bound before any row of decision 12 is verified.
    **Signed mesh routes are a different authentication, not a public exemption.** Through a
    public ingress they stay unexposed until their signature contract, signer authorization
    and replay protection are proven. Liveness may be public. Readiness detail, diagnostics
    and topology may not, and that includes what `mesh.register` tells an untrusted
    registrant (I5156).
11. **Evidence has a lifecycle (P1-7).** Exposure moves dark, then candidate, verified,
    published and withdrawn:
    - dark: the artifact and its local proof, with nothing public;
    - candidate: the same artifact on a run that is not public (a staging app or a
      tailnet-only process), with verification traffic only;
    - verified: positive and negative evidence for the exact combination that would be
      published;
    - published: the allowed scope served;
    - withdrawn: pulled because an assumption broke.
    Each claim carries the commit, artifact digest, effective configuration, policy
    revision, origin identity, environment, time, reproduction command and result. A
    configuration change at promotion is part of what is verified, and any change to the
    artifact or the policy reopens every claim. None of these is evidence: a 401 with no
    correlated origin log showing nothing was forwarded, a stub origin, a closed issue
    (`gate: I5155` proves no deployed state), or agreement between Claude, Codex and Gemini.
    The consultation above was design review, not operational evidence. A generated test
    must not re-encode the policy it is testing.
12. **No public ingress until the acceptance matrix holds.** The hosted hub stays at zero
    replicas, and no public entry is declared, until every one of the twelve requirements
    of the review's section 11 (`.ai/repo/ci/public-ingress.json`) is verified with one
    combination's evidence. The rule is
    `project.public-ingress-waits-for-the-acceptance-matrix`, and case 5336 proves it. v1 is
    named **authenticated HTTP ingress over an overlay**. Its milestone, in the owner's
    words: an authorized human or agent from the internet safely calls a named capability
    on a named runtime; an unauthorized request does nothing; an outage does not double a
    mutation; the deployed artifact and its rules have reproducible proof. DNS, subnet
    routing, exit nodes, NAT, fleet balancing and the browser direct path are later
    contracts, each with its own semantics and evidence.

### Stated limits the review corrected

- TLS ends at the platform's router, not in the slug. Three hops are judged separately:
  client to ingress, ingress to slug, and slug to origin.
- The slug is the application plus `tailscaled`, and its memory, CPU, connections and
  buffers are measured over both. The deployment object's 256 MB is a hypothesis.
  `machines`, `region` and `resources` are read by no generated file, so the object is not
  evidence of the running replica, and neither is the matrix: I5160 reads what production
  serves.
- A direct path depends on NAT, and a relayed path (DERP) is a supported mode, not a
  failure. The overlay does not remove the platform hop. One measured round trip says
  nothing about HTTP p95, so a simulated figure states its distributions or is labelled
  illustrative.
- The edge carries real clients unchanged. Cockpit `/events` keeps its WebSocket upgrade
  and Origin check. SSE keeps its flushing, and cancellation, backpressure and draining are
  kept. A curl bearer is not a browser login, and a token never goes in a shared URL. The
  edge passes on the MCP revisions the origin supports and smuggles in no protocol upgrade.

### Relation to ADR 0202, 0204 and 0251

- **ADR 0202** (work goes to an identity, never an address). Decision 8 applies it to the
  ingress: a backend group is bound to a service identity and a runtime. An address and a
  `/ready` answer are observations, not proof that a backend is eligible.
- **ADR 0204** (the tailnet first; a public ingress is a deployment target). This record
  extends it and replaces none of it. Its phase 2 (a Cloudflare Tunnel with Access) and a
  PaaS edge are both public entries bound by decisions 7 to 12. Its own sentence, "network
  privacy is not authorisation", is decision 7: an edge identity such as Access adds to the
  origin's decision and never replaces it. I3196 (an ingress caller is remote, and a
  verified ingress identity comes before any forwarded header is believed) is the ingress
  half of what I5155 began. I5155 closed the boundary, and I3196 lets the origin know which
  entry delivered a request, which decision 7's verified context needs. Both come before
  any row is verified.
- **ADR 0251** (proposed: a browser joins the mesh over WebRTC, signalled through a trusted
  hub). v1 does not use it. The browser direct path is a later contract. When it comes, the
  node judges the browser as a caller beyond loopback under decision 7. A hub that relays
  signalling gains no authority, and the path is a public entry under decision 12.

## Amendments

- **ADR 0126 is superseded.** Its rule that a caller beyond loopback reads is replaced by
  decisions 1 to 3; its rule on writes stands as decision 2 restates it.
- **ADR 0220 decision 4 is amended.** Where it promised a remote mesh read "with a request
  signed by a key in `trust.allow`", no such signed read exists, and none is offered: the
  mesh's working state answers a caller on this machine only, and a person reads a hub's mesh
  through their own trusted node, whose journal the signed link keeps current.

## Consequences

- The hosted hub may be scaled above zero only when this decision is on master and
  deployed, a probe from another host (I5160) has shown that it answers a stranger only the
  allowlist, and every row of the acceptance matrix is verified for the deployed combination
  (decision 12). A closed I5155, I5156 or I5160 is not that evidence.
- The owner's review is applied as doctrine, not as advice.
  `.ai/repo/ci/public-ingress.json` names, for each of its twelve rows, the review findings
  it answers and the issues that carry the code. I5156 carries the matrix and the v1
  milestone as its acceptance criteria.
- A test walks the whole inventory a remote caller could name (every capability route, every
  surface of the web topology, every UI screen and panel, every MCP method, tool and resource)
  and refuses any route a stranger reaches that the allowlist does not name; a dummy route
  proves that a new one is refused. The rule `project.remote-callers-are-denied-by-default`
  names that walk as its proof.
- Later slices, each an issue with acceptance criteria: the OAuth 2.1 resource server for
  `/mcp` (I3285), OIDC with passkeys for the browser (I1201-I1208), a verified ingress
  identity before any forwarded header is read (I3196), per-capability scopes (I4481,
  I1206), the production probe from another host (I5160), and the residuals of I5156
  (git and gh from queries, a per-address rate limit, what `mesh.register` tells an
  untrusted registrant).

## Alternatives rejected

- **Enforcement in the executor alone** (the coordinator's proposal 1): a path that does not
  reach the executor, or a page that reads process state directly, is open. Codex A.1.
- **Ed25519/RFC 9421 for people and MCP clients**: no MCP client speaks it; the MCP
  authorization specification decides interoperability.
- **Refusing to start when the first request comes from loopback**: timing decides startup,
  and a health check trips it. Codex A.2.
- **Trusting X-Forwarded-For from a declared proxy range now**: without a verified ingress
  identity a forged header is a caller choosing its own address. Deferred to I3196.
- **An environment variable that opens remote reads**: an export on a platform would open the
  hub; the opening is a tracked declaration with its reason.
