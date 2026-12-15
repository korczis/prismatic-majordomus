---
id: project.no-fleet-address
version: 1
kind: rule
title: This public repository names no address or host of the owner's private fleet
description: No committed file records a private fleet address or host name — a tailnet or LAN address, a Tailscale MagicDNS name, the real tailnet domain, a home LAN subnet, or a machine's host name — whether a person wrote it or the generator did; the mesh finds its peers by multicast and the Tailscale provider, and a node's own rendezvous address stays in that node's config, outside this repository.
statement: A committed file names no address or host of the owner's private fleet; a rendezvous endpoint lives in a node's own config kept outside this repository, discovery is multicast plus the Tailscale provider, and the one definition of the forbidden shapes is the fleet-address class of apps/majordomus-cli/src/quality/leak-patterns.tsv, read by scripts/ci/no-fleet-addresses over every tracked file, by scripts/site-check over the built site and by majordomus quality rustdoc over the documentation tree.
status: active
class: blocking
depends_on: [project.no-machine-paths@1]
tags: [legal, privacy, mesh, content, enforcement]

x-majordomus:
  reviewed_because: the decision is the repository's own gate scripts/ci/no-fleet-addresses (every tracked file), which scripts/ci/core-check runs as a blocking step so it fails a commit, a push and CI alike; the generic shapes are compiled into the executable through src/quality/leaks.rs and the owner-specific values are refused from a denylist kept outside the repository; no validator of the Majordomus doctrine dispatches it
  tests: [test/cases/5347_the_public_repo_names_no_fleet_address.sh, scripts/ci/no-fleet-addresses, apps/majordomus-cli/src/quality/leaks.rs]
---

# Rationale

This repository and the site it publishes are public, and the owner's non-disclosure rule
is that no private address or host name is ever published, in any form — not a tailnet
address, not a LAN address, not a Tailscale MagicDNS name, not a bare machine name, not even
hashed. A disclosure cannot be taken back: an address in one commit stays in the history of
every clone. The mesh declaration committed here (`.ai/repo/mesh/majordomus.yaml`) once
listed every machine of the fleet by its LAN and tailnet address, and the same values spread
from it into the documentation, the knowledge base, the issues, the firewall and offload
code's examples, and — because those examples are doc comments — into the generated
registry and OpenAPI projections. The waveglass fix (the fleet's public SDR repository)
established the pattern this rule enforces for every public repository of the fleet.

A public repository names a machine only by the opaque node id in its key's comment. The
mesh still works: discovery is multicast on the local segment (TTL 1) and the Tailscale
provider, which is on by default and asks every online tailnet peer with no address written
down. A node whose own rendezvous hubs matter keeps that list in its own configuration,
outside this repository.

# Required behaviour

- No tracked file contains a private fleet address or host name. A mesh declaration sets
  `rendezvous.endpoints: []` and labels each trusted key only by its opaque node id (`# node
  <8-hex>`), with no address or host name in the comment. A documentation or test example
  uses a placeholder: a `100.64.0.0/24` tailnet example, a `192.0.2.0/24` or `192.168.0.0/24`
  LAN example, a `.ts.example` MagicDNS suffix.
- The forbidden shapes are written down once, in the `fleet-address` class of
  `apps/majordomus-cli/src/quality/leak-patterns.tsv`. The committed patterns are generic
  and safe to name there — a Tailscale/CGNAT tailnet host (the `100.64.0.0/10` range outside
  the documentation block) and a Tailscale MagicDNS name. The reader is
  `scripts/ci/no-fleet-addresses` over every tracked file, `scripts/site-check` over the
  built site, and `majordomus quality rustdoc` over the documentation tree, so no gate keeps
  a copy that can drift.
- The owner-specific values — a home LAN subnet, the real tailnet domain, the machine names
  — are never committed, not even as a gate pattern (committing them would itself be the
  disclosure). They live in a denylist kept outside the repository, one literal per line;
  `MAJORDOMUS_NDA_DENYLIST` names its path and `scripts/ci/no-fleet-addresses` refuses those
  too, which is the half a maintainer runs before a push (korczis.github.io ADR 0006).
- A live operational file that must reach a real host — the derive-offload declaration — carries
  a placeholder address in the tracked tree; the real address is supplied out of tree
  (`majordomus offload derive --declaration <path>`), never committed.
- A gate's finding names the file and line, never the value it matched: a report that
  repeated the address would be the leak it exists to catch.

# Failure behaviour

`scripts/ci/no-fleet-addresses` exits 1 and prints every finding as `file:line  (<pattern>)`,
with the value withheld, under a message that says to replace the address with a placeholder
or move a real rendezvous address to a node's own config. `scripts/ci/core-check` runs it as
a blocking step, so it fails a commit, a push and CI alike. It exits 2 when it cannot read
its patterns, never reporting a tree clean it did not look at.

# Verification

`test/cases/5347_the_public_repo_names_no_fleet_address.sh` runs `scripts/ci/no-fleet-addresses`
itself rather than re-implementing its grep, and proves it over a fixture repository: a
tracked file carrying a tailnet host or a MagicDNS name fails, its placeholder form passes,
and a word on an out-of-tree denylist named by `MAJORDOMUS_NDA_DENYLIST` fails while the same
tree without the denylist passes. It also asserts the gate is wired into
`scripts/ci/core-check`, and that this repository passes it.

`apps/majordomus-cli/src/quality/leaks.rs` holds the `FleetAddress` class and its unit test,
which builds every fixture address at run time (a literal fleet value in that committed,
documentation-published file would be the leak the class exists to catch) and proves the
tailnet-host pattern finds a host outside the documentation block, leaves the
`100.64.0.0/24` block and the `/10` boundary alone, and finds a MagicDNS name but not a
`.ts.example` placeholder.
