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
   `Router::websocket` (`http/access.rs`) decides every request from a peer beyond this
   machine's local network before any surface answers it; a peer on the local network
   (loopback, RFC 1918, `169.254.0.0/16`, `fc00::/7` less the tailnet's
   `fd7a:115c:a1e0::/48`, `fe80::/10`) reads with no credential
   and is held by decision 2 like any caller on another host (amendment of 2026-12-19). Without a credential such a caller reaches the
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
   peer address notwithstanding, the local network's included, and it admits no token whatever
   the policy says. A loopback or LAN request that carries `Forwarded`, `X-Forwarded-For` or
   `X-Real-IP` is a stranger's on any server. No forwarded header is believed, so none can turn
   a caller into this machine or into the LAN.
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

## Amendments

- **The boundary runs at the local network (owner decision, 2026-12-19).** Asked whether the
  gate should keep answering `/ui` 401 to every non-loopback caller, the LAN included, when a
  browser sends no token and the owner had ordered `/ui/idd` tried over the LAN, the owner
  answered, verbatim: "LAN allowed, outside refused (Recommended)". A peer on loopback or the
  local network needs no token; every other peer without the token reaches only the
  allowlist. The tailnet is not the LAN: it needs the token on IPv4 (`100.64.0.0/10`) and on
  IPv6 (`fd7a:115c:a1e0::/48`, inside `fc00::/7`) alike (coordinator ruling, 2026-12-22). The
  peer is the socket's: a forwarding header never admits anyone
  (`http::access::is_local_network`, `Access::stranger`; I5155).
- **ADR 0126 is superseded.** Its rule that a caller beyond loopback reads is replaced by
  decisions 1 to 3; its rule on writes stands as decision 2 restates it.
- **ADR 0220 decision 4 is amended.** Where it promised a remote mesh read "with a request
  signed by a key in `trust.allow`", no such signed read exists, and none is offered: the
  mesh's working state answers a caller on this machine only, and a person reads a hub's mesh
  through their own trusted node, whose journal the signed link keeps current.

## Consequences

- The hosted hub may be scaled above zero only when this decision is on master, deployed, and
  a probe from another host (I5160) has shown it answers a stranger only the allowlist.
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
