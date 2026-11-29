<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `worktree` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.4.0 -->
# Module `worktree` — Worktree topology

Where every linked git worktree of this repository belongs and where each one is. The container is the primary checkout's sibling named with `-wt`, the path under it is the branch name with its hierarchy kept, and both are derived from git's own identity — the common directory, the registered worktrees, the branches — never from a registry, a configuration or the current directory. A worktree somewhere else is a typed diagnostic with a remedy; the migration that repairs it is a command-line operation of the same service.

Stability: behaviorally_verified. Capabilities: 9.

## `worktree.create` — The canonical worktree of a branch, made or found

Make the worktree of a branch at its canonical path — the container beside the primary checkout, then the branch name with its hierarchy kept, derived and never given — or find it there. Idempotent: the canonical worktree already holding the branch is the answer (`existed: true`), with nothing created. Refused with the service's reason and nothing changed: the branch checked out somewhere else (`BranchAlreadyCheckedOut`, with the path it belongs at), the canonical path occupied by something else (`DestinationConflict`), a name git or the topology does not accept. A branch that does not exist here starts at `base` when given, else where the remote has it, else at the remote's trunk fetched now within a deadline, else the local trunk with how far behind it is (`start`). `git worktree add` runs under the worktree lock and a deadline, and is killed and refused when it passes it. The answer is the branch, the path, the `head` read back from the worktree, and whether it was created or existed; direnv's approval and the per-worktree hooks are carried to it as `worktree ensure` does, because this is that command.

| | |
|---|---|
| kind | command |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_create` |
| HTTP | `POST /api/v1/worktrees/create` |
| CLI | `majordomus worktree ensure` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology, isolation |

| input | type | required | description |
|---|---|---|---|
| `branch` | string | yes | The branch, full name (`feature/improve-cli`). Checked out when it exists here,
taken up from the remote when the remote has it, otherwise created at `base`. |
| `base` | string or null | no | The commit or ref a new branch starts from, as given and never fetched. Default: the
remote's trunk, fetched now within a deadline, then the local trunk, said in `start`.
Ignored when the branch exists. |

Output: `CreateReport`.

## `worktree.inspect` — One branch: where its worktree belongs and what is there

The canonical path of a branch, derived from its name alone, whether the branch exists, whether something occupies that path, the worktree holding the branch when one does, and what stands in the way of creating or migrating it. The answer for a branch that does not exist yet is the path `worktree create` would use.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_inspect` |
| HTTP | `GET /api/v1/worktrees/inspect` |
| CLI | `majordomus worktree inspect` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology |

| input | type | required | description |
|---|---|---|---|
| `branch` | string | yes | The branch, full name (`feature/improve-cli`). It need not exist: the canonical path
derives from the name alone. |

Output: `InspectReport`.

## `worktree.liveness` — Whether anybody uses a tree or build directory: keep or reclaim

The one liveness predicate every deleting sweep asks (I4346): `worktree cleanup --remove` in process, `scripts/reap-orphans --targets` and the build host's `disk-guard` through `majordomus worktree liveness <path>...`. Each path is judged with the work tree holding it, and is `keep` when an open task is recorded in the tree, a live mesh claim or active session names its issue, branch or path, a peer is attached to or announced on the tree's own server, the derive lock's live owner names its branch, an offload run record or offload lock pid file names a process working in it, a CI runner job runs under the home holding it, another process's `CARGO_*_DIR` or `MAJORDOMUS_BIN` points into it, another process works inside it or names it on its command line, or the tree's index, `HEAD` or `HEAD` reflog changed within the idle window (thirty minutes unless `idle` says otherwise). Every reason is reported. A reading that could not be taken keeps the path (`unreadable`); a source that could not be read at all — the process table, the working directories, this user's process environments, the claims of a repository that declares a mesh, the offload run records — is named in `blind`, and the answer is then `complete: false`, on which the command line exits 10 and a sweep removes nothing. Writes nothing and refreshes no index.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_liveness` |
| HTTP | `POST /api/v1/worktrees/liveness` |
| CLI | `majordomus worktree liveness` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, liveness, reclamation, introspection |

| input | type | required | description |
|---|---|---|---|
| `paths` | array | yes | The trees or build directories, absolute or relative to the primary checkout. |
| `idle` | string or null | no | The idle window git activity is judged against, as a person writes it (`20m`, `2h`).
Default: thirty minutes. |

Output: `LivenessReport`.

## `worktree.migration_plan` — What it would take to bring every worktree home

One step per misplaced worktree with a branch: where it is, where it belongs, how it would move, the uncommitted work that moves with it, and what blocks it; plus the exceptions the migration cannot address by design — detached worktrees, stale registrations, the primary checkout off the trunk — each with what a person does about it. Planning changes nothing; `majordomus worktree migrate` applies it with a fingerprint taken before and after every move.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_migration_plan` |
| HTTP | `GET /api/v1/worktrees/migration` |
| CLI | `majordomus worktree migrate` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology, migration |

Input: none.

Output: `MigrationPlan`.

## `worktree.reconciliation` — What becomes of every branch and every worktree

Every non-trunk branch and every detached worktree with the one state git and the kernel support for it — active (a process works inside), dirty (files no commit carries), unreadable (a reading failed, so nothing is decided), unpublished (a commit no remote holds), orphaned (a detached worktree is its commit's only name), unstarted, merged (the trunk reaches it), equivalent (merging it changes nothing), conflicted, stale, ready — the readings that decided it, the one step it permits, the command a person runs to take that step, and whether it is removable on proof alone. Decided against the remote-tracking branch the trunk follows, never from an age or a name. A read: it removes nothing, and a removal it names is git's own guarded form (`git worktree remove` without `--force`, `git update-ref -d` on the judged commit). Taking the proven steps is the command line's `majordomus worktree reconcile --apply`, which measures each subject again first.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_reconciliation` |
| HTTP | `GET /api/v1/worktrees/reconciliation` |
| CLI | `majordomus worktree reconcile` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology, reconciliation |

Input: none.

Output: `Reconciliation`.

## `worktree.status` — Where this is, and whether that is where it belongs

One worktree — the repository's own, or the one holding the directory the caller names — with its standing, its branch, its canonical path, its uncommitted work counted, whether it is where it belongs, and how many errors the whole topology carries. What an agent reads before it starts, and what the guard decides on.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_status` |
| HTTP | `GET /api/v1/worktrees/status` |
| CLI | `majordomus worktree status` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology |

| input | type | required | description |
|---|---|---|---|
| `path` | string or null | no | A directory inside one of this repository's worktrees; the answer is about that
worktree. Relative to the primary checkout when relative (`.` is the primary
checkout itself). Default: the repository the server was started for. A path in
another repository is refused: the topology answers only about its own. |

Output: `StatusReport`.

## `worktree.topology` — The whole topology

The repository, the container, the trunk and how it was decided, every registered worktree with its standing (primary, canonical, misplaced, detached, missing), its uncommitted work, its upstream distance and the issue its branch provably names, every local branch with or without a worktree and whether it is eligible for cleanup, every diagnostic with its code and remedy, and the tallies. Read from git on every call: the topology changes outside this process.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktrees` |
| MCP resource | `majordomus://worktrees` |
| HTTP | `GET /api/v1/worktrees` |
| CLI | `majordomus worktree topology` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, topology, introspection |

Input: none.

Output: `RepositoryTopology`.

## `worktree.trunk` — How far a checkout is from the remote trunk

The checkout's `HEAD` and the local trunk branch, each counted against the remote-tracking trunk — commits behind and ahead, a merge in progress counting what it brings in — as of the last fetch, whose time is part of the answer; judged against the policy's `checkout.trunk_distance` as `current`, `lagging`, `stale`, `unjudged` (no threshold declared) or `unmeasured` (no remote trunk), with the commands that bring it current. What doctor renders and what `server.status` and the MCP instructions say about the tree a server serves (`project.a-checkout-serves-the-current-trunk`). Fetches nothing and writes nothing.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_trunk` |
| HTTP | `GET /api/v1/worktrees/trunk` |
| CLI | `majordomus worktree trunk` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, freshness, introspection |

| input | type | required | description |
|---|---|---|---|
| `path` | string or null | no | A directory inside one of this repository's worktrees; the answer is about that
worktree. Relative to the primary checkout when relative (`.` is the primary
checkout itself). Default: the repository the server was started for. A path in
another repository is refused: the topology answers only about its own. |

Output: `TrunkDistance`.

## `worktree.uncommitted` — Uncommitted work in the linked worktrees, and what holds it

Every linked worktree whose index or working tree holds changes no commit carries: how many paths (staged, unstaged, untracked, conflicted), when the oldest change was made (the earliest modification time among the changed paths, the index file's standing in for a deleted one), and what holds the work — an active task record, an open episode that is not stranded, or a process whose working directory is inside. Work nothing holds and older than the threshold is `abandoned`, with the command that would put it on a remote `rescue/` ref; it is suggested, never run. The threshold is the policy's `session.stranded_after` unless `older_than` names another. Reads every worktree and writes none: every status runs without optional locks, so no index is refreshed.

| | |
|---|---|
| kind | query |
| stability | behaviorally_verified |
| MCP tool | `majordomus_worktree_uncommitted` |
| HTTP | `GET /api/v1/worktrees/uncommitted` |
| CLI | `majordomus worktree uncommitted` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::worktree |
| tags | worktree, git, continuity, introspection |

| input | type | required | description |
|---|---|---|---|
| `older_than` | string or null | no | The age past which work nothing holds is abandoned, as a person writes it (`90s`,
`30m`, `12h`, `1d`). Default: the policy's `session.stranded_after`, which is also
how long an open episode may be silent and still hold the work. |

Output: `UncommittedReport`.

