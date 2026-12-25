+++
title = "This public repository names no address of the owner's private fleet"
description = "This public repository names no address of the owner's private fleet"
weight = 137
[extra]
kind = "rule"
slug = "project-no-fleet-address-1"
identity = "project.no-fleet-address@1"
status = "active"
source = ".ai/repo/rules/project/no-fleet-address.v1.md"
+++
{% raw %}

## Rationale

This repository and the site it publishes are public, and the owner's non-disclosure rule
is that no private address is ever published, in any form — not a tailnet address, not a LAN
address, not a Tailscale MagicDNS name, not even hashed. A machine's short name is not an
address: it names the machine's page and stays (I5213, non-scope). A disclosure cannot be
taken back: an address in one commit stays in the history of every clone. The mesh declaration committed here (`.ai/repo/mesh/majordomus.yaml`)
listed every machine of the fleet by its LAN and tailnet address, and the same values spread
from it into the documentation, the knowledge base, the issues, the firewall and offload
code's examples, and — because those examples are doc comments — into the generated
registry and OpenAPI projections. The waveglass fix (the fleet's public SDR repository)
established the pattern this rule enforces for every public repository of the fleet.

Two files still name one, because a running machine reads it there and nowhere else:

- `.ai/repo/mesh/majordomus.yaml`. Discovery itself needs no address: multicast covers the
  local segment and the Tailscale provider, on by default, asks every online tailnet peer.
  But `mesh firewall` admits the hub's port, and `mesh hub install` accepts the machine, only
  when an endpoint carries one of its addresses, and I3176 forbids removing one before every
  declared hub is measured linked through discovery alone.
- `apps/majordomus-cli/assets/mesh-cache-provider/policy.json`. The provisioning writes the
  store's address into every other node's environment from this value alone (I5213).

## Required behaviour

- No tracked file contains a private fleet address, except the pending files the gate lists
  with their exact number of findings. One more is refused, and so is one fewer until the list
  follows, so the list only shrinks. A documentation or test example
  uses a placeholder: a `100.64.0.0/24` tailnet example, a `192.0.2.0/24` or `192.168.0.0/24`
  LAN example, a `.ts.example` MagicDNS suffix.
- The forbidden shapes are written down once, in the `fleet-address` class of
  `apps/majordomus-cli/src/quality/leak-patterns.tsv`. The committed patterns are generic
  and safe to name there — a Tailscale/CGNAT tailnet host (the `100.64.0.0/10` range outside
  the documentation block), a `192.168.x.y` host outside the example subnets, and a Tailscale
  MagicDNS name. A `10.x` or `172.16-31.x` address is refused only from the denylist, because
  no shape tells an example from a real one. The reader is
  `scripts/ci/no-fleet-addresses` over every tracked file, `scripts/site-check` over the
  built site, and `majordomus quality rustdoc` over the documentation tree, so no gate keeps
  a copy that can drift.
- The owner-specific values — a home LAN subnet, the real tailnet domain — are never
  committed, not even as a gate pattern (committing them would itself be the disclosure). They live in a denylist kept outside the repository, one literal per line;
  `MAJORDOMUS_NDA_DENYLIST` names its path and `scripts/ci/no-fleet-addresses` refuses those
  too, which is the half a maintainer runs before a push (korczis.github.io ADR 0006).
- The derive-offload declaration names each host as `user@<id>`; ssh resolves the id on the
  machine that offloads, from its own `~/.ssh/config` or the tailnet (`docs/OFFLOAD.md`).
- A gate's finding names the file and line, never the value it matched: a report that
  repeated the address would be the leak it exists to catch.

## Failure behaviour

`scripts/ci/no-fleet-addresses` exits 1 and prints every finding as `file:line  (<pattern>)`,
with the value withheld, under a message that says to replace the address with a placeholder
or remove it. `scripts/ci/core-check` runs it as
a blocking step, so it fails a commit, a push and CI alike. It exits 2 when it cannot read
its patterns, never reporting a tree clean it did not look at.

## Verification

`test/cases/5347_the_public_repo_names_no_fleet_address.sh` runs `scripts/ci/no-fleet-addresses`
itself rather than re-implementing its grep, and proves it over a fixture repository: a
tracked file carrying a tailnet host, a private LAN host or a MagicDNS name fails, its
placeholder form passes, a pending file passes at its listed count and fails above or below it,
and a word on an out-of-tree denylist named by `MAJORDOMUS_NDA_DENYLIST` fails while the same
tree without the denylist passes. It also asserts the gate is wired into
`scripts/ci/core-check`, and that this repository passes it.

`apps/majordomus-cli/src/quality/leaks.rs` holds the `FleetAddress` class and its unit test,
which builds every fixture address at run time (a literal fleet value in that committed,
documentation-published file would be the leak the class exists to catch) and proves the
tailnet-host pattern finds a host outside the documentation block, leaves the
`100.64.0.0/24` block and the `/10` boundary alone, finds a LAN host outside the example
subnets, and finds a MagicDNS name but not a
`.ts.example` placeholder.
{% endraw %}
