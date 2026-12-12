---
id: project.a-checkout-serves-the-current-trunk
version: 1
kind: rule
title: A checkout serves the current trunk, and says how far it is from it
description: Every checkout's distance from the remote trunk — its HEAD and its local trunk branch, each counted against the remote-tracking trunk as of the last fetch — is derived from git on every reading and reported by `worktree status`, by the shared server's `server.status`, by the MCP initialize instructions and by doctor, judged against the thresholds the policy declares under `checkout.trunk_distance`; a stale checkout fails doctor and with it the commit hook, so no checkout serves a tree that is no longer the trunk in silence.
statement: Keep the checkout you work in, and the local trunk, within the policy's `checkout.trunk_distance` of the remote trunk; read the distance where it is reported rather than assuming it, bring a lagging or stale checkout current with the remedy it names after rescuing any uncommitted work, and never let a server, a plan answer or a new branch come from a tree doctor calls stale.
status: active
class: blocking
depends_on: [project.worktree-topology@1, project.derived-once@1]
tags: [git, worktree, coordination, server, freshness, agents]

x-majordomus:
  tests: [test/cases/3176_a_checkout_serves_the_current_trunk.sh, test/cases/4418_a_clean_trunk_checkout_is_fast_forwarded_by_serve_ensure.sh]
---

# Rationale

On 2026-10-16 the primary checkout of this repository was 779 commits behind
`origin/master` and held uncommitted changes nobody could attribute. Its shared server — the
one every session attached to the primary reaches over MCP — answered plan questions from
that tree, so a sweep of fourteen "open" issues was planned against a plan in which thirteen
of them were already done. The local `master`, which `worktree create` then used as the base
of every new branch, was exactly as far behind. Every surface was ready, every check was
green, and nothing anywhere said "this tree is not the trunk".

A server that serves a stale tree is not a stale server: its version is current, its lease is
valid, its peers are attached. The staleness is a fact about the checkout, and it was in no
reading at all. That is the defect this rule closes: the distance is measured, stated
wherever an answer is served, and judged against a declared number.

The cooperation model the owner set on 2026-10-16 — always current, rescue before reset,
release often — is recorded once, in ADR 0167 and the rule that carries it, and ADR 0226
(proposed) names *current* as one of the facts a session joins the cluster with.
This rule is not a second statement of either. It is the measurement both rely on, and the
gate that makes a stale checkout impossible to miss.

# Required behaviour

**The distance is derived, never kept.** `worktree::trunk::measure` counts, with
`rev-list --count`, the remote trunk's commits the checkout's `HEAD` lacks (behind) and the
`HEAD` commits the remote trunk lacks (ahead), and the same for the local trunk branch. The
remote trunk is the trunk's configured upstream, else the remote whose `HEAD` names the
trunk, else the first remote carrying a branch of that name. Nothing is fetched and nothing
is written: the answer is true as of the last fetch, and the time of that fetch
(`FETCH_HEAD`) is part of it.

**It is judged against the policy, and only the policy.** `checkout.trunk_distance` declares
`warn_behind` and `fail_behind`. At or past the first a checkout is `lagging`; at or past the
second it is `stale`. A distance with no declared threshold is `unjudged`, a trunk with no
remote-tracking branch is `unmeasured`; neither is ever reported as `current`, and no reader
supplies a number the policy did not write.

**It is reported wherever a tree is served.** `majordomus worktree trunk` (`worktree.trunk`,
`majordomus_worktree_trunk`) answers it alone and exits 10 when stale; `majordomus worktree
status` prints and returns it (`trunk_distance`); `server.status` (`serve status`, `majordomus_server`,
`/api/v1/server`) carries it as `trunk`; the MCP `initialize` instructions name a lagging,
stale or unjudged distance in the sentence every client reads on every connect; doctor
renders it under `clone/trunk`.

**Stale fails.** Doctor FAILs a stale checkout — and the commit hook, which runs doctor, with
it — and WARNs a lagging one with the commands that bring it current. A merge in progress
counts the commits it brings in, so the commit that makes a stale branch current is never
refused for the tree it is replacing. The local trunk of a linked worktree's repository is
another checkout's to move, so in a linked worktree it is reported as a WARN
(`clone/local-trunk`) and never fails that worktree's commits.

**Bring it current without losing anything.** A dirty checkout is rescued before it is
moved: `git stash create` gives a commit of the uncommitted state without touching the tree,
`git update-ref refs/rescue/<checkout>-<timestamp> <sha>` keeps it, and the untracked files
are copied beside it; only then is the trunk checkout fast-forwarded (or reset to the remote
trunk), and a feature branch merges the remote trunk rather than rewriting what was pushed.
A typed `majordomus worktree update` that does this and refuses while a process stands in
the checkout is the next slice; until it lands, the remedy each reading names is the
sequence a person runs.

**A checkout with nothing to lose is brought current by the server's own convergence.**
`serve ensure` — which every session's start event and the shell entry run — measures the
distance before it converges (I4418). A checkout is *eligible* when it holds the trunk
branch, is strictly behind the remote-tracking trunk as last fetched (behind > 0, ahead 0),
has no staged or modified tracked file, no merge, rebase, cherry-pick, revert or bisect in
progress and no `index.lock`. `checkout.fast_forward` says what is done with it: `offer`
(the default when absent) names `majordomus serve ensure --fast-forward` in the answer's
`trunk` and as the MCP instructions' remedy; `apply` runs `git merge --ff-only` against the
remote-tracking trunk before converging and answers `trunk.fast_forwarded` with the old and
new commit; `off` reports the distance and moves nothing, asked or not. Nothing is fetched.
A checkout that is not eligible is never moved: the answer names the condition that held it
(`held`) and keeps the remedy with its rescue step; a fast-forward git refuses (an untracked
file in the way) is answered in git's words (`refused`) with nothing moved and the server's
standing and exit unchanged. `majordomus init` declares `checkout:` with `fast_forward:
offer` and `trunk_distance` 20/200 (`share/skeleton/policy.yaml`), and doctor's `unjudged`
line names that block; readers still supply no number of their own.

# Proof

- `test/cases/3176_a_checkout_serves_the_current_trunk.sh`: a fixture remote moved ahead of
  its clone; `worktree status` reports the exact distances for the checkout and the local
  trunk, judged `stale` and then `current` once fast-forwarded; doctor FAILs `clone/trunk`
  while stale and passes once current; a merge in progress is counted as present; a clone
  with no remote is `unmeasured`.
- `test/cases/4418_a_clean_trunk_checkout_is_fast_forwarded_by_serve_ensure.sh`: `init`
  declares the block and doctor WARNs 25 behind; a plain ensure offers the fast-forward and
  the MCP instructions name it; `--fast-forward` and `apply` move a clean trunk checkout to
  the remote-tracking trunk as last fetched, with no fetch; `off` reports the distance alone;
  five checkouts with something to lose are held and named; a refused fast-forward moves
  nothing; an undeclared distance points at the skeleton's block.
- The unit tests of `apps/majordomus-cli/src/worktree/trunk.rs` and the doctests of `judge`,
  `TrunkThresholds`, `CheckoutPolicy` and `FastForward` hold every branch of the judgement
  and of the fast-forward.
