+++
title = "Ephemeral auth keys"
description = "A short-lived, single-use credential a node presents once to join the overlay — so that a key read from a log, an image layer or a crash dump has already expired by the time anyone finds it, and what it granted was bounded in time from the moment it was issued."
template = "page.html"
[extra]
lang = "en"
tags = ["ephemeral-keys", "auth-key", "overlay", "least-privilege", "secrets"]
related = ["academy/glossary/acl-grants/", "academy/glossary/bearer-mtls/"]
[extra.translations]
cs = "academy/glossary/efemerni-klice/"
+++
{% raw %}
## Perex

An **ephemeral auth key** is a credential with two properties a durable secret does not have: it
**expires** on a clock, and it is **spent** the first time it is used. A node presents it exactly
once — at the moment it joins the encrypted overlay — and in exchange receives its own long-lived
identity (a key pair it generates locally and never transmits). The join key itself is then useless:
it has been consumed, and in any case it was only valid for a short window. The point is not that the
key is secret — every secret leaks eventually — but that a *leaked* ephemeral key is almost always an
*expired* one, and that whatever it could authorise was bounded in time before it ever left the
issuer. In the edge design this is how the exposed slug, the most reachable and most disposable node
in the system, joins the tailnet without carrying a standing secret that would be worth stealing.

## Why a joining secret is the dangerous one

The slug is a Platform-as-a-Service workload: its filesystem is an image someone built, its
environment is a block of configuration the platform injects, and its logs are shipped off the host.
Any secret that lives in that environment is exposed to every layer that touches it — the build
cache, the registry, the platform's secret store, the process table, a verbose startup log, a crash
dump. A *standing* overlay credential placed there would be a key that (a) is readable by many
parties and (b) grants network reach for as long as it is valid, which for a standing key is
indefinitely. That is the worst combination: wide exposure and unbounded lifetime.

An ephemeral key breaks the second half. It is still exposed — nothing changes that about a PaaS
environment — but it is valid only for a short window and only for one use, so the exposure buys an
attacker almost nothing. The durable identity the node ends up with was generated *on the node*, from
entropy that never crossed the wire, and is not present in the image, the config or the logs. The
secret that is widely exposed is short-lived; the secret that is long-lived is not widely exposed.

## The mechanism, step by step

1. **Issue.** An operator (or an automated control-plane capability) mints a key from the overlay's
   coordination server with three bindings: a **time-to-live**, a **single-use** flag, and a set of
   **tags** that will decide the new node's [ACL grants](@/academy/glossary/acl-grants.md). The key
   is a bearer string — possession is enough to redeem it — which is exactly why its power must be
   small and brief.
2. **Pre-authorise.** The tags let the key pre-authorise the node, so a human need not approve the
   join interactively. This is what makes the key usable by an unattended slug at boot; it is also
   why the tags, not the key, are where the real authority lives.
3. **Redeem.** At start-up the node generates its own key pair locally, sends the public half with
   the auth key, and the coordinator — if the key is unexpired and unspent — registers the node under
   the key's tags and marks the key **spent**. The node now holds a durable identity; the join key
   can never be redeemed again.
4. **Reap.** An *ephemeral node* registration is itself temporary: when the node stops heartbeating,
   the coordinator removes it, so a slug that the platform scales away leaves no stale identity behind
   to be impersonated.

## Single-use keys, reusable keys, and revocation

The join key in the walkthrough is **single-use**, and that is the safe default, but the
coordination server can also mint a **reusable** pre-auth key — one the same string can redeem many
times until it expires or is revoked. The two answer different needs and carry very different blast
radii:

- **Single-use.** Redeemed once, then dead. Ideal for one named node (the edge slug) brought up by
  an automated step that can mint a fresh key on each boot. A leaked single-use key that has already
  been redeemed authorises nothing; the only window of danger is the gap between mint and first
  redemption, which the TTL bounds from above.
- **Reusable.** Convenient for enrolling a *fleet* from one key — a scale-out group, a batch of
  identical workers — but a reusable key that leaks lets an attacker enrol **repeatedly** under its
  tags until someone notices and revokes it, or until it expires. The convenience is paid for in
  blast radius, so a reusable key wants an especially short TTL, tight tags, and active watching of
  what it enrols.

Two clocks bound every key regardless of type. **Expiry** is passive: the TTL is fixed at mint and
the key simply stops being redeemable once it passes, with no action required — the backstop that
makes a forgotten key eventually harmless. **Revocation** is active: an operator or an automated
policy marks a key dead *before* its TTL, which is what matters the instant a leak is suspected — but
revocation is only as good as its **propagation**, because a key the coordinator has revoked is still
dangerous on any replica that has not yet learned so. Expiry needs nobody; revocation needs the news
to arrive.

**Tags are assigned at enrolment, and they — not the key — hold the authority.** The key carries a
set of tags; at redemption the coordinator registers the node *under those tags*, and the node's
[ACL grants](@/academy/glossary/acl-grants.md) are derived from the tags, not from the key string or
the node's name. This is why the key can be small and brief while the real, durable authority lives
in the tag-to-ACL policy: rotating the key changes nothing about what `tag:edge` may reach, and
editing the policy re-governs every node that already holds the tag without re-issuing a single key.

The conclusion the edge design draws is narrow and firm: **the most exposed node should hold the
least durable credential.** A standing key on the slug would place a long-lived secret in the
system's least trustworthy box; a single-use, short-TTL, tightly tagged key is the opposite — a
credential whose leak is almost always a non-event, because it is already spent, already expired, and
never granted more than its tags allowed.

## A worked example

*Illustrative; the key string and the timings are invented to show the lifecycle, not measured.*

An operator mints a key for the edge slug:

> `tskey-auth-k7Q…`  · ttl = 90m · single-use = true · tags = `tag:edge` · ephemeral = true

The slug boots, generates a local key pair, and redeems the key 40 seconds later. The coordinator
registers the node as `edge-slug` under `tag:edge`, binds the ACL that lets `tag:edge` reach
`tag:origin` on port 443 only, and marks the key spent. Ninety minutes after issue the key would have
expired regardless; it was in fact dead within the minute, the moment it was used. A copy of that key
later found in a build log authorises nothing: it is both spent and, by any realistic timeline,
expired. When the platform scales the slug to zero, its ephemeral registration is reaped, so the next
cold start redeems a *fresh* key rather than reusing an identity that outlived its workload.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph CP["Overlay coordination"]
    ISS["Issue key&lt;br/&gt;ttl · single-use · tags"]
    REG["Register node&lt;br/&gt;under the key's tags"]
    ISS --&gt;|"pre-authorised"| REG
  end
  subgraph SLUG["Edge slug (boot)"]
    GEN["Generate local&lt;br/&gt;key pair"]
    RED["Redeem auth key&lt;br/&gt;+ public key"]
    GEN --&gt; RED
  end
  ISS --&gt;|"1 · auth key (bearer)"| RED
  RED --&gt;|"2 · public key + key"| REG
  REG --&gt;|"3 · durable identity + ACL tags"| SLUG
</pre>


## How it is recognised and analysed

An ephemeral key leaves a clear audit trail, and reading it is the analysis. The coordination server
records when each key was **issued**, with what TTL and tags, when it was **redeemed** and by which
node, and every **reuse attempt** — a second redemption of a single-use key, which should always be
refused and is a strong signal that the key leaked. For a supervised system the useful checks are:
every node on the overlay traces back to a key whose tags match the node's actual grants; no key
outlives its stated TTL in the active set; and a deliberate **negative probe** — redeeming an
already-spent key — is recorded as refused. This is verification of the issuance lifecycle, not an
attack: it proves the property the design relies on (that a found key is a dead key) rather than
assuming it. The same reasoning appears in [ACL grants](@/academy/glossary/acl-grants.md), where
reachability is confirmed by probe rather than assumed from membership.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md) the slug is the node
most exposed to the internet and the one most often restarted, rebuilt and relocated by the platform.
Giving it a standing overlay credential would put the overlay's most durable secret in its least
trustworthy place. Ephemeral keys invert that: the slug carries only a brief, single-use token at
boot and earns a durable identity it generates itself, on the [tailnet](@/academy/glossary/overlay-tailnet.md)
whose membership the [ACL grants](@/academy/glossary/acl-grants.md) then constrain. The credential
that is widely exposed is the one that expires; the credential that endures never leaves the node.

## Use it live

The edge and its overlay are coordinated by the Majordomus control plane, whose capabilities are
reachable as tools and as HTTP. The MCP tools are documented at [the MCP surface](@/docs/mcp.md) and
the registry at [the capability registry](@/docs/api-capabilities.md); the machine-readable contract
is the [OpenAPI document](/openapi.json); and the running delivery for a person is at [`/ui/`](@/docs/ui.md).

## How it is measured — tests and benchmarks

The property under test is *a found key is a dead key*, and it is checked by assertion rather than
assumed. A test mints a single-use key, redeems it once and asserts success, then redeems the same
key again and asserts the second attempt is **refused and recorded** — the reuse signal the audit
trail depends on. A second test mints a key with a short TTL, waits past it, and asserts redemption
is refused for expiry. A reachability assertion then confirms each enrolled node's tags match its
actual ACL grants, so an over-tagged key is caught. The cost that matters operationally is
redemption latency, a line item of the [scale-to-zero](@/academy/glossary/scale-to-zero.md) cold
start and measured there rather than here; **revocation propagation time across replicas is not yet
measured and is *deferred*.**

## Related work and references

- Tailscale — *auth keys* and *ephemeral nodes* (the pre-authorised, reaped-on-disconnect model this
  page describes).
- WireGuard — the durable node identity is a Curve25519 key pair generated locally; see
  [WireGuard](@/academy/glossary/wireguard.md).
- The general principle is least privilege bounded in time: a credential should grant as little as
  possible, for as short as possible.

See also [ACL grants](@/academy/glossary/acl-grants.md), which decide what the newly joined node may
reach; [bearer tokens and mTLS](@/academy/glossary/bearer-mtls.md), the other place possession and
identity are weighed; and the [overlay / tailnet](@/academy/glossary/overlay-tailnet.md) the key
admits a node to.
{% endraw %}
