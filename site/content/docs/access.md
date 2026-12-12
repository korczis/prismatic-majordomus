+++
title = "Access"
description = "who may call a Majordomus server: this machine in full, a caller on another host only liveness, readiness and the signed mesh routes unless the policy declares token reads with a reason; the check repeated behind the gate on every surface, the hub behind its ingress, and the OAuth, passkey, ingress and scope slices that come next (ADR 0256)"
weight = 64
[extra]
source = "docs/ACCESS.md"
+++

{% raw %}

A Majordomus server answers this machine in full and denies every other caller by default.
This page says what a caller on another host can reach, what it cannot, how the one opt-in is
declared, and what comes next. The decision is
[ADR 0256](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/adrs/0256-remote-callers-are-denied-by-default-at-the-boundary.md); the
rule is `project.remote-callers-are-denied-by-default`.

## Who is a caller on another host

- A request whose TCP peer is not a loopback address.
- A request from loopback that carries `Forwarded`, `X-Forwarded-For` or `X-Real-IP`: a proxy
  on this machine forwarded it, and it came from somewhere else.
- Every request to a process behind an ingress: one that advertises a public endpoint
  (`--advertise`, which the hosted hub's generated start command passes) or serves a
  deployment object (`--deployment`), and any process started with
  `MAJORDOMUS_HTTP_BEHIND_PROXY=1`. Its peer address is the platform's proxy, never the caller.

No forwarded header is believed: none can make a caller this machine.

## What it can and cannot reach

One gate in the router judges such a caller before any surface answers.

<div class="overflow-x-auto" tabindex="0">

| Caller | Reaches | Never reaches |
|---|---|---|
| Anyone, with no credential | `GET /api/v1/live`; `GET /api/v1/ready` (the build and `ready`, nothing of the mesh); `/robots.txt`; the signed mesh routes `mesh.register`, `mesh.link.hello` and `mesh.link.sync` | Every other route, page, directory, `/mcp`, OpenAPI, Swagger and the home page, and any route added later. Each answers `401` with `WWW-Authenticate: Bearer` and a body that says why |
| A holder of `MAJORDOMUS_HTTP_TOKEN`, where the policy declares `remote_callers.reads: token` | The reads each capability's policy admits beyond loopback | Any write; the mesh's working state (sessions, claims, handovers, the blackboard, the Observatory's capture and events); this process's executions; the live channel |
| Another mesh node | The signed link: registration, hello and sync, each verified against `trust.allow` | Anything its signature does not cover |
| This machine | Everything, as before | Nothing is withheld |

</div>


The allowlist is derived from the registry: `health.live` and `health.ready`, plus every
capability whose input is a signed message its handler verifies. A route added tomorrow is
closed until the allowlist names it.

## Behind the gate, the check is repeated

A holder of the token is still a caller on another host. Its remoteness travels with the
call, so a capability its policy keeps on this machine is refused however it is reached:

- its own route (`403 forbidden`), its MCP tool and its MCP resource
  (`resources/read` of `majordomus://mesh` or `majordomus://executions`);
- `/api/v1/object` and `/cockpit/object` resolving its URI;
- a screen of `/ui` or a page of `/cockpit` reading it in-process;
- another capability that reads it on the caller's behalf.

An answer computed for this machine is never handed to a caller on another host from a cache.

## The one opt-in

Remote reads are opened by a tracked declaration with a reason, never by an environment
variable alone:

```yaml
# .ai/repo/policy.yaml
remote_callers:
  reads: token        # none (the default) | token
  reason: "who reads from another host, and from where"
```

- With `reads: none` or no block, a token set in the environment stops the start.
- With `reads: token`, a reason is required, and the token (at least 32 bytes, from the
  Keychain) admits its holder to the reads above.
- A process behind an ingress honours no token, whatever the declaration says. The hosted hub
  therefore declares deny: its deployment object names its provider, and the start command
  generated from it advertises the public URL.

## Secrets

- An MCP session id is the session's credential. A log line names a session only by a digest
  (`sha256:` and twelve hex digits).
- The token is never printed: a refusal names the variable, never its value.
- The node seed of a hosted hub leaves the process environment once read (I4935).

## What comes next

<div class="overflow-x-auto" tabindex="0">

| Slice | What it adds | Issue |
|---|---|---|
| Remote MCP | An OAuth 2.1 resource server per the MCP authorization specification: Protected Resource Metadata (RFC 9728), an external authorization server found by RFC 8414 or OIDC discovery, tokens bound to this resource (RFC 8707), `401` challenges and `403` for insufficient scope | I3285 |
| Browsers | Sign-in with OIDC and passkeys, an HttpOnly SameSite session cookie with CSRF protection | I1201-I1208 |
| Ingress identity | A verified proxy identity before any forwarded header is read | I3196 |
| Scopes | Per-capability scopes instead of one read grant | I4481, I1206 |
| Production probe | A walk of the hosted hub from another host before it is scaled above zero | I5160 |

</div>


Ed25519 keys in `trust.allow` stay the mesh's node-to-node authentication and are not a
credential for people.

## What proves it

- `apps/majordomus-cli/src/http/access/walk.rs` walks every route of the registry, every
  surface of the web topology, every UI screen and panel, every Cockpit page and every MCP
  method, tool and resource, as a stranger, a holder of the token and this machine. A dummy
  capability proves that a route nobody allowlisted is refused, and that one which opens
  itself fails the walk.
- `apps/majordomus-cli/tests/remote_callers.rs` holds the gate on real routers and a real
  socket, with forwarded headers and the signed mesh link.
- `test/cases/5202_a_remote_caller_without_the_token_reaches_nothing.sh` holds it on the
  executable over HTTP.
{% endraw %}
