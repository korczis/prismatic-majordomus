---
id: project.remote-callers-are-denied-by-default
version: 1
kind: rule
title: A caller beyond the local network is denied by default at the boundary, and every in-process read repeats the capability's check
description: The router's gate answers a request from a peer beyond this machine's local network (neither loopback nor RFC 1918, link-local or IPv6 unique local; owner decision 2026-12-19) 401 unless the route belongs to the declared allowlist — health.live, health.ready and the capabilities whose input is signed — or the caller presents the access token the policy declares with a reason; behind that gate the caller's remoteness travels with the call, so a page, an object resolve, an MCP resource read or a capability reached in-process is refused what its own route refuses. A process behind an ingress admits no token, and no forwarded header is believed.
statement: Never add a route, page, directory, MCP method or capability that a caller beyond the local network reaches without a credential unless ADR 0256's allowlist names it; never read a capability in-process for a request without handing on its caller (Context::for_remote); never open remote reads by an environment variable alone (remote_callers.reads in .ai/repo/policy.yaml, with its reason); never trust a forwarded header, or a loopback or LAN peer behind an ingress; and never log a credential, an MCP session id included.
status: active
class: blocking
depends_on: []
tags: [security, http, mcp, mesh, doctrine]

x-majordomus:
  tests: [apps/majordomus-cli/src/http/access/walk.rs, apps/majordomus-cli/tests/remote_callers.rs, apps/majordomus-cli/tests/no_answer_carries_a_credential.rs, apps/majordomus-cli/src/http/access.rs, test/cases/5202_a_remote_caller_without_the_token_reaches_nothing.sh]
---

# Rationale

On 2026-12-12 the hosted hub was scaled to zero by its provider because anonymous internet
callers read `/mcp`, `/api/v1`, `/ui` and `/cockpit`. The rule that judged them was a
deny-list: a capability marked local-only refused a remote caller on its own route, and every
path that read the same capability another way — a page, an object resolve, an MCP resource
read, the blackboard — answered anyway. A deny-list is a list of what somebody remembered;
the route added next week is open until somebody remembers it too.

ADR 0256 turns it around. The boundary denies by default and opens only what the allowlist
names, derived from the registry (`signed_input`, `OPEN_CAPABILITIES`), so a new route is
closed without anybody remembering it. Behind the gate the capability check is repeated
wherever a call lands, because a credential holder is still a caller on another host, and
the mesh's working state is this machine's to read.

The owner decided on 2026-12-19 where the boundary runs (question: the gate answered `/ui`
401 to every non-loopback caller, the LAN included, and a browser sends no token; answer,
verbatim: "LAN allowed, outside refused (Recommended)"). A peer on the local network reads
with no token and is still another host's, so every capability check behind the gate holds
for it as for a token holder; every other peer is a stranger. The peer is the socket's,
never what a request says about itself.

# Required behaviour

1. `Router::handle` and `Router::websocket` judge every request through
   `http::access::Access` before any surface answers. A caller whose peer is neither
   loopback nor on the local network (RFC 1918, `169.254.0.0/16`, `fc00::/7` less the
   tailnet's `fd7a:115c:a1e0::/48`, `fe80::/10`, `http::access::is_local_network`; the
   tailnet needs the token on both families), or whose request a proxy forwarded, or any caller of a
   process behind an ingress, that
   does not present the declared access token, is answered 401 with `WWW-Authenticate:
   Bearer` and a body that names why, unless the route is one of the allowlist:
   `health.live`, `health.ready`, and the capabilities whose input is signed
   (`mesh.register`, `mesh.link.hello`, `mesh.link.sync`).
2. The allowlist is derived from the registry, never typed as routes. A capability opens
   itself to strangers only by being named in `OPEN_CAPABILITIES` or by declaring a signed
   input its handler verifies, and either change is a change to ADR 0256's allowlist that
   the walk test refuses until the test is changed with it.
3. Every transport that runs a capability for a caller on another host runs it through
   `Context::for_remote`: the API routes, the UI's screens, the Cockpit's pages, MCP
   `tools/call` and `resources/read`. The executor refuses, through `Context::admits`, a
   capability whose policy does not admit a caller beyond loopback, however the call
   arrived; a remote call never reads a reading or a cache entry a local call made.
4. Remote reads are opened only by `remote_callers.reads: token` in `.ai/repo/policy.yaml`
   with a reason. A token set without that declaration stops the start; a process behind an
   ingress (`--advertise`, `--deployment`) admits no token whatever the declaration says.
5. No forwarded header makes a caller this machine or the LAN. A loopback or LAN request
   carrying `Forwarded`, `X-Forwarded-For` or `X-Real-IP` is a stranger's, and a header
   claiming a local address never admits a peer beyond the local network.
6. A credential is never logged: an MCP session id appears in a log line only as its digest
   (`http::mcp::session_label`).

# Proof

- `apps/majordomus-cli/src/http/access/walk.rs` (the test module of `http/access.rs`) walks the inventory derived from
  the registry's HTTP routes, the web topology's mounts, the UI's screens and panels, the
  Cockpit's navigation and every MCP method, tool and resource, as a stranger, a token
  holder, the local network and this machine, and a dummy capability proves a route nobody allowlisted is
  refused and one that opens itself is caught.
- `apps/majordomus-cli/tests/remote_callers.rs` holds the gate on real routers and a real
  socket, the forwarded-header and ingress cases, and the signed mesh link.
- `test/cases/5202_a_remote_caller_without_the_token_reaches_nothing.sh` holds it on the
  executable over HTTP.
- `apps/majordomus-cli/tests/no_answer_carries_a_credential.rs` proves that no log line names
  an MCP session id.

# Exceptions

None. A surface that must answer a stranger is added to the allowlist by amending ADR 0256,
and the walk test changes with it.
