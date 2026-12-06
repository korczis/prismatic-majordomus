---
schema: adr/v1
id: adr-0250
kind: adr
title: "The bootstrap manifest is signed by a key the mesh declaration names, held as a CI secret of the Pages workflow, and sequenced by master's first-parent count"
status: proposed
date: 2026-12-05
tags:
  - mesh-runtime
related:
  - file:.ai/repo/adrs/0203-github-pages-is-a-signed-bootstrap-anchor-for-the-mesh-never-its.md
  - file:.ai/repo/adrs/0202-the-mesh-routes-work-to-an-identity-never-an-address-and-selects.md
  - file:.ai/repo/adrs/0220-a-hosted-server-is-a-rendezvous-only-over-tls-with-its-key-held-as-a-secret.md
  - file:.ai/repo/project/issues/I3188.yaml
  - file:.ai/repo/project/issues/I3176.yaml
  - file:.github/workflows/pages.yml
  - file:scripts/pages
provenance:
  origin: authored
---

# 249. The bootstrap manifest is signed by a key the mesh declaration names, held as a CI secret of the Pages workflow, and sequenced by master's first-parent count

## Context

ADR 0203 (accepted by the owner on 2026-12-05) decides that GitHub Pages carries a signed
manifest of hub identities and public reachability hints, with the trust root delivered
independently, canonical serialisation, a monotonic sequence and an expiry. It leaves open the
three things I3188 says must be decided before any code: which key signs, who holds it, and how
the sequence stays monotonic when every Pages build starts from an empty runner.

## Decision

1. **The key.** A dedicated Ed25519 key signs the manifest, never a node key. Its public half
   is named in the committed mesh declaration as `bootstrap.manifest_keys` (a list, so a
   rotation publishes under the new key while nodes still accept the old one for one expiry).
   The declaration on the trunk is the trust root, delivered with the repository and the
   release, independently of Pages; a working-tree declaration may narrow the list and never
   widen it, as for `trust.allow` (case 1023).
2. **Custody.** The private seed is a GitHub Actions secret of the repository,
   `MAJORDOMUS_BOOTSTRAP_SIGNING_SEED`, read only by the `pages` workflow's deploy job on
   `master`, and a copy is kept in the owner's macOS Keychain
   (`korczis.prismatic-majordomus.bootstrap-signing-seed`) for rotation and for signing by hand.
   Exposure, stated: whoever can change `.github/workflows/pages.yml` on `master` can make the
   workflow print or use the secret; on this repository that is the owner and the landing path,
   which lands only heads whose `ci` passed and which contain master. A pull request's workflow
   from a fork receives no secret. The alternative — an offline-signed manifest committed to
   the repository — removes that exposure at the cost of an owner action on every hub change and
   a manifest that expires when nobody signs; it is rejected while hubs change weekly, and is the
   fallback if the secret is ever suspected.
3. **The sequence.** The manifest's `sequence` is `git rev-list --count --first-parent HEAD` of
   the master commit it is built from. Master only fast-forwards (no force-push), so the count
   only rises, and every stateless rebuild of one commit produces the same number. A node keeps
   the highest sequence it accepted in its local mesh state and refuses a lower one after a
   restart.
4. **Expiry and cadence.** `expires_at` is seven days after `issued_at` (the commit time of the
   master commit). Pages rebuilds every thirty minutes, so a live pipeline never lets it lapse,
   and a node keeps using its last valid copy within that expiry when Pages is unavailable.
5. **Content.** Hub node ids and public `https://` hints only (the hosted hub); tailnet and LAN
   hubs appear by node id with no address, resolved through discovery (I3176). Canonical JSON
   (the journal's `canonical_json`) under the domain separator `majordomus.bootstrap-manifest.v1`.

## Alternatives rejected

- Signing with a node key: a node key rotates with the machine and would make one machine the
  publisher of the whole mesh's bootstrap.
- A sequence kept in a state branch or a release asset: a second writer to keep monotonic, and a
  rebuild that cannot read it would publish a rolled-back number.
- An offline-signed committed manifest as the default (kept as the fallback, above).

## Consequences

I3188 implements it once I3176 (hubs named by node id) is on master. The owner decides this
amendment; until then it carries no authority.
