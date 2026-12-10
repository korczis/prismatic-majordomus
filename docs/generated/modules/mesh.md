<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `mesh` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `mesh` — Mesh

The mesh of this process: discovery — authenticated observations of other running Majordomus instances in one registry — and cooperation — authenticated links to trusted runtimes of the same repository, replicating sessions, claims, handovers and reviews through one journal every runtime folds into the same state. Discovery grants nothing; a link is admitted per peer, and nothing a peer sends executes anything here.

Stability: experimental. Capabilities: 40.

## `mesh.beat` — Say a session is making progress

Record that a session of this runtime is making progress, with the phase it is in (`waiting on CI run 123`) and optionally the running process it speaks for. A session that has beaten lives by its beats: its exclusive claims are suspended — they refuse nobody — once no beat arrives within `cooperation.session_ttl_seconds`, and hold again at the next. A worker's MCP requests other than `ping` beat for it; this is the way for a long-running process that sends none. A beat within a quarter of the ttl with an unchanged phase writes nothing and answers the last one. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_beat` |
| HTTP | `POST /api/v1/mesh/beats` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The session making progress; the calling MCP session's own when omitted. It must be
a session this runtime opened (a claim opens one). |
| `phase` | string or null | no | What the session is doing, one line: `waiting on CI run 123`, `holding the build
lock`. Redacted before it is signed, and shown beside the session everywhere. A phase
opening with `blocked:` says the session waits on a person (`blocked: permission
dialog`): it is written at once, is not progress, and the next beat that is clears it. |
| `pid` | integer or null | no | The process the beat speaks for; refused unless it is running on this machine. |

Output: `Written`.

## `mesh.build_cache.ensure` — Restore an install before its command, and save it after

For one lockfile the repository tracks (npm node_modules, mix deps, or the cargo build directory), skip an install whose key is already in place; otherwise restore it from this machine's local archive level (~/.cache/majordomus/build-cache) and then from the store this node declares when its own probe finds it healthy and a credential file is present, each only after the archive's SHA-256 matches the digest recorded when it was saved and every entry is judged safe (no absolute name, no `..`, no link leaving the target). On a miss the command runs, and when it succeeds what it left is archived to the local level and the store. A failure of any level is a miss: the command runs exactly as without the cache. npm's command is not run on a hit; mix's is; a cargo build directory is restored only when cold, under cargo's own lock, without incremental state, and never saved above one PUT. A restore and a save respect the build's free-space floor (MAJORDOMUS_MIN_FREE_MB); the local level is held under the policy's build_cache.local_max_gib, oldest first. MAJORDOMUS_BUILD_CACHE=off bypasses every level. Offered on the command line only: it runs a command (ADR 0157, I3952).

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh build-cache ensure` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, build, cache |

| input | type | required | description |
|---|---|---|---|
| `kind` | Kind | yes | What is cached: `npm-modules`, `mix-deps` or `cargo-build-dir`. |
| `dir` | string or null | no | The directory holding the lockfile, relative to the repository; absent names the only
one the repository tracks, or the one the command was started in. |
| `command` | array | no | The install or build command, run in that directory on a miss; required for npm and
mix, optional for a cargo build directory. |

Output: `BuildCacheEnsureReport`.

## `mesh.build_cache.env` — The sccache client configuration for the store this node selected

What the process that starts the sccache server should have in its environment on this machine, derived and never typed: the local disk as the first level and the selected store as the second (SCCACHE_MULTILEVEL_CHAIN=disk,s3, the bucket, the endpoint, the region, whether TLS is used, a key prefix of rustc's host triple, the credential FILE path and its profile) only when sccache has the multi-level chain (measured on a throwaway server, not assumed), a credential file of mode 0600 holding the profile exists, and the store answered its readiness route now; otherwise no variable at all, with the one condition that did not hold. sccache fixes its chain at server start and fails the compile when a level is down then, so a store is added only to a server that is starting. No key is ever in the answer, only the credential file's path (ADR 0157, I2673).

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_build_cache_env` |
| HTTP | `GET /api/v1/mesh/build-cache/env` |
| CLI | `majordomus mesh build-cache env` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, build, cache |

| input | type | required | description |
|---|---|---|---|
| `sccache` | string or null | no | The sccache executable to ask; `sccache` when absent. |
| `node_file` | string or null | no | The node file naming the store this node offers or knows. |
| `credentials` | string or null | no | The AWS-format credential file, mode 0600. |

Output: `BuildCacheEnvReport`.

## `mesh.build_cache.key` — What every dependency install and build directory is cached under

Every lockfile the repository tracks — Cargo.lock, mix.lock, package-lock.json — as the thing it makes cacheable (a cargo build directory, mix dependencies, npm node_modules), each with its key: a schema version, the platform (the toolchain's own host triple, or `any` for platform-independent source), the toolchain as its executables state it, and the digest of every input and environment variable that changes what the install leaves. Where the entry is restored to is a separate field, so two checkouts with one lockfile share one entry. A kind whose toolchain is absent says why and has no key (ADR 0157, I3950).

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_build_cache_key` |
| HTTP | `GET /api/v1/mesh/build-cache/key` |
| CLI | `majordomus mesh build-cache key` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, build, cache |

| input | type | required | description |
|---|---|---|---|
| `kind` | object | no | Only this kind; every kind the repository has when absent. |

Output: `BuildCacheKeyReport`.

## `mesh.build_cache.provision` — Provision this node as a mesh build cache provider

The host layer of a cache provider as one declared policy: a disk guard on a timer, services that restart always and are last for the OOM killer, a bounded journal and container log, a private bucket with expiry and a hard quota beside the CI cache's own bound, one least-privilege identity per node whose credential is generated on the host into a mode 0600 file outside any repository, and the rustc wrapper that makes the node's own builds use the cache. Without `apply` it plans only: every file, edit and command still owed, from what the host holds, with no secret named. With `apply` it writes what is missing or drifted and runs the commands, as root, refusing without it before touching anything; a second apply changes nothing. A `root` other than `/` is a staging directory: files only, no privilege, no command. Offered on the command line only: it installs services and writes credentials, which nothing reachable over HTTP or MCP may do.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh build-cache provision` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, build-cache, provisioning |

| input | type | required | description |
|---|---|---|---|
| `apply` | boolean | no | Carry the plan out. Absent, the capability only plans and changes nothing. Under the
default root `/` it needs root and refuses without it. |
| `root` | string or null | no | The directory the host's paths are read from and written under; default `/`. Any other
root is a staging directory: files only, no privilege, no command. |

Output: `ProvisionReport`.

## `mesh.claim` — Claim a scope across the mesh

Claim repository paths for a session. An exclusive claim that meets a live exclusive claim of another session — on this runtime or any runtime this one has heard — is refused as `claim_conflict` with the claims it meets; an advisory claim is recorded and its overlaps reported. A claim lives while its session is open and its runtime beats: a crashed holder's claim expires everywhere on its own; and an exclusive claim of a session that beats is suspended — refusing nobody — while its holder makes no progress within its ttl. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_claim` |
| HTTP | `POST /api/v1/mesh/claims` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The claiming session; the calling MCP session's own when omitted. Opened when new. |
| `client` | string or null | no | The client, for a session this opens; `cli` when omitted. |
| `scope` | array | yes | Repository-relative paths. |
| `intent` | string or null | no | What the claim is for. |
| `mode` | object | no | `exclusive` (the default) or `advisory`. |
| `issue` | string or null | no | The issue the claim is for. |
| `task` | string or null | no | The task, for a session this opens. |

Output: `Written`.

## `mesh.cooperation` — Cooperation, at a glance

Whether this runtime cooperates and why not when it does not: its runtime and stream, the repository identity links are matched on, the link protocol and features, the heartbeat and expiry, every linked peer with its link state, last exchange, round trip and failures, every refused candidate with the rule that refused it, and the counters of handshakes, syncs, reconnects, expiries, replicated and refused events.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_cooperation` |
| HTTP | `GET /api/v1/mesh/cooperation` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

Input: none.

Output: `CooperationStatus`.

## `mesh.doctor` — The mesh self-check

Every prerequisite proved on this machine alone — the declaration parses, the identity loads and, under an allowlist, is on it, the repository has a mesh identity, a UDP socket binds, the multicast group joins, broadcast enables, and the discovery and link protocols sign and verify end to end in memory — and then the server's own verdict: in a shared server, whether an enabled declaration actually activated the mesh and, when it did not, the server's reason, which fails the report. Each failed check names its impact and its remedy. Deterministic, no second node required. `build_host` adds whether this build host's own guard is observed live: disk-guard.timer and build-host-observe.timer active, the ballast present, its state fresh, every declared critical-service drop-in present and every declared tenant at or under its bound (I4343).

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_doctor` |
| HTTP | `GET /api/v1/mesh/doctor` |
| CLI | `majordomus mesh doctor` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, diagnostics |

| input | type | required | description |
|---|---|---|---|
| `build_host` | boolean | no | Also observe this build host's own guard (I4343): disk-guard.timer and
build-host-observe.timer active, the ballast present, its state fresh, every
declared critical-service drop-in present and every declared tenant at or under its
bound. Observed against `/`, never a fixture: a test calls
`crate::mesh::cache_provision::observe_build_host` directly. |

Output: `MeshDoctorReport`.

## `mesh.enrol` — Enrol this machine in the mesh

Add this machine's public key to trust.allow of the repository's mesh declaration, under a comment naming the machine, creating the node identity first when there is none. Idempotent: a listed key changes nothing. The comments and every other line of the declaration stay as they were, and an edit that would not parse back as a declaration is refused before anything is written. Under deny_unknown a machine opens its mesh only once its key is listed, so this is the one step that joins a machine; commit the file and restart the server.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_enrol` |
| HTTP | `POST /api/v1/mesh/enrol` |
| CLI | `majordomus mesh enrol` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, identity, trust |

Input: none.

Output: `MeshEnrolment`.

## `mesh.events` — The cooperation journal

The journal's events a page at a time, in Lamport order: each with its stream, sequence, stamp, repository, signing key, kind and body. The answer's cursor is the next page's `cursor`, and a walk resumed from each one returns every event exactly once, a partitioned runtime's late event included; `after` still walks by Lamport stamp.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_events` |
| HTTP | `GET /api/v1/mesh/events` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `after` | integer or null | no | Only events whose Lamport stamp is above this: a walk by stamp, which never returns
an event a partitioned runtime stamped at or below it and delivered later. Prefer
`cursor`, which returns those too. |
| `cursor` | string or null | no | The `cursor` the previous page answered: the next page is what this run of the
runtime applied after it, every event exactly once across the whole walk, a late one
from a healed partition included (I2733). A cursor another run issued is refused as
`stale_cursor`. Without `cursor` and `after` the walk starts at the beginning. |
| `limit` | integer or null | no | At most this many (default 100, at most 1000). |
| `newest` | boolean or null | no | The newest `limit` events above `after` instead of the first ones: what a reader who
wants the journal as it stands now asks for. Still in Lamport order, and `lamport` is
then the newest stamp the journal holds, so resuming after it reads only what comes
next. Without it the journal is read forward from `after`, a page at a time. |
| `beats` | boolean or null | no | Include the `session_beat` events, which are left out by default: a working session's
runtime writes one every few minutes to keep its claims alive (I3990), and a reader
of the journal wants what sessions did rather than that they are still doing it.
A walk by `after` cuts its page before the beats leave it, so its `lamport` resumes
after them; a walk by `cursor` passes them over without counting them toward `limit`.
Paging misses nothing either way. |

Output: `EventList`.

## `mesh.firewall` — The host firewall, as the mesh needs it

What inbound traffic the declaration implies this machine must admit — the multicast group's port, the broadcast port when it is a permitted fallback, every declared hub port whose address is this machine's, and the server's own port when it listens beyond loopback — from the private networks the declaration names; which firewall front this host runs (ufw, nftables, the macOS application firewall); the commands that admit the plan there; what the firewall itself says about the plan now (present, missing, inactive, or unobservable without root); and what the kernel logged it dropping toward those ports in the last five minutes. Fails when a rule is observed missing or a drop was logged. Reads the host; changes nothing.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_firewall` |
| HTTP | `GET /api/v1/mesh/firewall` |
| CLI | `majordomus mesh firewall` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, diagnostics, firewall |

| input | type | required | description |
|---|---|---|---|
| `port` | integer or null | no | The port this checkout's server listens on beyond loopback, when it does: a peer
dials it there on the link protocol, so it needs admitting too. Omitted, the plan
holds the discovery ports and the hub ports the declaration gives this machine. |

Output: `FirewallReport`.

## `mesh.firewall.apply` — Admit the mesh through the host firewall

Run the commands mesh.firewall renders, on this host, as root: one allow per rule and source network on ufw or nftables, the executable admitted on the macOS application firewall; nothing else is touched, and every rule written carries the comment `majordomus mesh` so it can be told from an operator's own. Refuses, running nothing, without root or without a backend; records every command with its exit and output; and asks the firewall again afterwards, so the verdict is the firewall's. Offered on the command line only: it runs a privileged host tool, which nothing reachable over HTTP or MCP may do.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh firewall apply` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, firewall |

| input | type | required | description |
|---|---|---|---|
| `port` | integer or null | no | The port this checkout's server listens on beyond loopback, when it does: a peer
dials it there on the link protocol, so it needs admitting too. Omitted, the plan
holds the discovery ports and the hub ports the declaration gives this machine. |

Output: `FirewallApplyReport`.

## `mesh.handover.consume` — Consume a handover from the mesh

Take a handover another runtime published: record the consumption on the mesh, and write it into this checkout's handovers directory as a record `majordomus handover --resolve` finds on the same branch — once, however often it is consumed.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_handover_consume` |
| HTTP | `POST /api/v1/mesh/handovers/consume` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, continuity, cooperation |

| input | type | required | description |
|---|---|---|---|
| `handover` | string | yes | The handover's id (its content digest). |
| `session` | string or null | no | The consuming session; the calling MCP session's own when omitted. |
| `materialize` | boolean or null | no | Whether to write it as a local handover record `majordomus handover --resolve`
finds (default true). |

Output: `ConsumeAnswer`.

## `mesh.handover.publish` — Publish a handover to the mesh

Publish a handover record of this checkout — the newest, or the one named under .ai/local/state/handovers/ — to every linked runtime: its task, branch, head and time from its front matter, the issue and milestone given, and its Markdown body, bounded and identified by the body's digest. No path of this machine travels, and no file outside the handovers directory is ever read.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_handover_publish` |
| HTTP | `POST /api/v1/mesh/handovers` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, continuity, cooperation |

| input | type | required | description |
|---|---|---|---|
| `path` | string or null | no | The record, relative to the repository root and inside
`.ai/local/state/handovers/`; the newest record when omitted. Nothing outside that
directory is ever read by this command. |
| `issue` | string or null | no | The issue the handover belongs to. |
| `milestone` | string or null | no | The milestone it belongs to. |

Output: `Written`.

## `mesh.hub` — The hub as a service of this host

Whether this machine's hub runs as its host's service and follows the release (I4816): each unit file — the launchd agent and its update agent on macOS, the systemd user unit, the update service and its hourly timer on Linux — as missing, drifted or as rendered, and whether the manager has it loaded and running; whether the hub answers on its port, with the version it serves, the sessions attached to it and the runtimes it is linked with; the published, installed and served versions; the update's last run; and every linked runtime behind the published release. Fails when a unit is missing, drifted or not loaded, the hub does not answer, it is linked with nobody, the update has not run within two hours, or it serves an older release than is published with no update on it. Reads the host; changes nothing.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_hub` |
| HTTP | `GET /api/v1/mesh/hub` |
| CLI | `majordomus mesh hub` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, diagnostics, hub, service |

| input | type | required | description |
|---|---|---|---|
| `port` | integer or null | no | The hub port; default the port the declaration gives this machine's address, else 8791. |
| `root` | string or null | no | A staging directory that stands for the home: no service manager or hub is asked. |

Output: `HubStatusReport`.

## `mesh.hub.install` — Install the hub as a service of this host

Render the hub's service from the mesh declaration and this checkout — on macOS the launch agent dev.majordomus.hub (RunAtLoad, KeepAlive) and the update agent dev.majordomus.hub-update (at load and every hour), on Linux the systemd user units majordomus-hub.service (Restart=always, no start limit) and majordomus-hub-update.service with its hourly timer — each running the installer's launcher, whose path does not move with the version, on this checkout with --host 0.0.0.0, the declared hub port and --idle 0. Refuses on a machine the declaration does not name as a hub and for a checkout on a branch, because a hub serves a dedicated checkout detached at a release tag. Without `apply` it plans: every file missing or drifted and every manager command owed. With `apply` it writes them and loads them; a second install finds everything current and does nothing. A `root` is a staging home: files only, no command. Offered on the command line only: it installs a service, which nothing reachable over HTTP or MCP may do.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh hub install` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, hub, service |

| input | type | required | description |
|---|---|---|---|
| `apply` | boolean | no | Carry the plan out. Absent, install, uninstall and update only plan and change nothing. |
| `root` | string or null | no | A staging directory that stands for the home: the units are written under it, no
service manager is asked and no hub is reached. |
| `port` | integer or null | no | The hub port; default the port the declaration gives this machine's address, else 8791. |
| `executable` | string or null | no | The executable the units run; default the installer's launcher, else this executable. |
| `release_base` | string or null | no | Where the published release and the installer are read; default
`MAJORDOMUS_RELEASE_BASE_URL`, else `https://majordomus.dev`. |
| `retry` | boolean | no | Update: try again the versions that failed on this node. |

Output: `HubServiceReport`.

## `mesh.hub.uninstall` — Remove the hub's service from this host

Stop the hub and its update through the service manager (launchctl bootout, systemctl --user disable --now) and remove every unit file mesh hub install writes. Without `apply` it plans; a host without the units owes nothing. Offered on the command line only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh hub uninstall` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, hub, service |

| input | type | required | description |
|---|---|---|---|
| `apply` | boolean | no | Carry the plan out. Absent, install, uninstall and update only plan and change nothing. |
| `root` | string or null | no | A staging directory that stands for the home: the units are written under it, no
service manager is asked and no hub is reached. |
| `port` | integer or null | no | The hub port; default the port the declaration gives this machine's address, else 8791. |
| `executable` | string or null | no | The executable the units run; default the installer's launcher, else this executable. |
| `release_base` | string or null | no | Where the published release and the installer are read; default
`MAJORDOMUS_RELEASE_BASE_URL`, else `https://majordomus.dev`. |
| `retry` | boolean | no | Update: try again the versions that failed on this node. |

Output: `HubServiceReport`.

## `mesh.hub.update` — Bring the hub to the published release

What the hub's update agent runs every hour. It asks the release origin for the latest release, the executable for its version and the hub for the version it serves and the sessions attached to it, and decides: current, install the newer release, restart the hub onto the installed one, defer while sessions are attached, or skip a version that failed here before until a newer one is published. With `apply` it carries the decision out: the verified installer (digest and attestation), the hub checkout detached at the release's tag (refused when the checkout has uncommitted changes), a restart through the service manager, and the hub's own answer within 90 seconds; a hub that does not answer with the new version gets the previous release and checkout back and the version is recorded as failed on this node. Every run is recorded under ~/.local/state/majordomus/hub-update.json, which mesh hub reads. Offered on the command line only: it installs a release and restarts a service.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh hub update` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, hub, release |

| input | type | required | description |
|---|---|---|---|
| `apply` | boolean | no | Carry the plan out. Absent, install, uninstall and update only plan and change nothing. |
| `root` | string or null | no | A staging directory that stands for the home: the units are written under it, no
service manager is asked and no hub is reached. |
| `port` | integer or null | no | The hub port; default the port the declaration gives this machine's address, else 8791. |
| `executable` | string or null | no | The executable the units run; default the installer's launcher, else this executable. |
| `release_base` | string or null | no | Where the published release and the installer are read; default
`MAJORDOMUS_RELEASE_BASE_URL`, else `https://majordomus.dev`. |
| `retry` | boolean | no | Update: try again the versions that failed on this node. |

Output: `HubUpdateReport`.

## `mesh.identity` — This machine's node identity

The node identity kept under the user's state directory, public half only: node id, public key, display name. The signing key appears in no projection. Absent is an answer, not an error — the identity is created when a mesh first activates.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_identity` |
| HTTP | `GET /api/v1/mesh/identity` |
| CLI | `majordomus mesh identity` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, identity |

Input: none.

Output: `MeshIdentityReport`.

## `mesh.link.hello` — Open a link (the handshake)

The link handshake another runtime posts: a signed hello carrying its runtime card, a fresh nonce and its protocol range. Refused, typed, when malformed, oversized, mis-signed, stale, replayed, of an unsupported protocol, of another repository, untrusted, or this runtime itself; otherwise answered with a signed welcome: this runtime's card, a link id, its marks and the echoed nonce. Changes this process's link table only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| HTTP | `POST /api/v1/mesh/link/hello` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, cooperation, link |

| input | type | required | description |
|---|---|---|---|
| `body` | object | yes | The message. |
| `sig` | string | yes | Hex Ed25519 over the domain and the canonical JSON of `body`. |

Output: `LinkReply`.

## `mesh.link.sync` — One sync round of a link

The replication round a linked runtime posts every heartbeat, signed under its link id with a rising counter: its marks and the events this runtime lacks. Ingested — verified end to end, deduplicated, applied in stream order — and answered, signed, with this runtime's marks and the events the peer lacks. An unknown link or a restarted peer is told to say hello again.

| | |
|---|---|
| kind | command |
| stability | experimental |
| HTTP | `POST /api/v1/mesh/link/sync` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, cooperation, link |

| input | type | required | description |
|---|---|---|---|
| `body` | object | yes | The message. |
| `sig` | string | yes | Hex Ed25519 over the domain and the canonical JSON of `body`. |

Output: `LinkReply`.

## `mesh.nodes` — The discovered nodes

Every runtime this process has observed, one record per node and runtime slot, deduplicated across every discovery source, in node-id order: identity, trust, presence, endpoints, capabilities, repositories, provenance and versions. In memory, gone with the process.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_nodes` |
| HTTP | `GET /api/v1/mesh/nodes` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, discovery |

Input: none.

Output: `NodeList`.

## `mesh.peer` — One runtime

One runtime by its key (`<node>-<runtime>`, or a node id for its first runtime): the machine it runs on, its liveness, its link from here, its sessions and claims, and any refusal recorded against it. Not found is an answer with the reason.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_peer` |
| HTTP | `GET /api/v1/mesh/peer` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `runtime` | string | yes | The runtime, `<node>-<runtime>` (a node id alone matches its first runtime). |

Output: `PeerDetail`.

## `mesh.peers` — Who cooperates, machine by machine

Machine → runtime → session → claim: every runtime this one is linked to or has heard through the journal, grouped by machine, local first; each runtime with its liveness, the milliseconds since its beat rose, its link and its newest live claim. The default `summary` view lists only the active sessions, each with its live claims counted and its intent cut; `view=full` lists every session with every claim. `session` and `runtime` narrow either. Remote and local runtimes share one shape, and the whole fold's digest closes the answer: equal digests, equal state.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_peers` |
| HTTP | `GET /api/v1/mesh/peers` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `view` | object | no | `summary` (the default) or `full`. |
| `claims` | object | no | `all` (the default) or `live`: whether ended claims are kept. |
| `after` | integer or null | no | Only sessions, claims and handovers whose latest Lamport stamp is above this. Reviews
and overlaps carry no stamp of their own and are kept or dropped with their sessions. |
| `session` | string or null | no | Only what belongs to this session: its key (`<stream>/<session>`) or its bare id. |
| `runtime` | string or null | no | Only what belongs to this runtime: `<node>-<runtime>`, or a node id for every runtime
of that machine. |
| `kind` | object | no | Only this collection; the others are answered empty. |
| `limit` | integer or null | no | At most this many of each collection: the newest by Lamport stamp where it has one,
kept in the fold's own order. |
| `open` | boolean or null | no | Only what is still open: active sessions, live claims, review requests nobody has
answered and handovers nobody has taken. |
| `matching` | string or null | no | Only what mentions this text, ignoring case: a path, a branch, an issue, a pull
request, a word of an intent or a subject. |

Output: `PeerTree`.

## `mesh.record.write` — Write a typed coordination record to the mesh

Write an observation, hypothesis, plan, decision, blocker, handoff or outcome about a task and a scope into this runtime's journal, replicated to every linked runtime; or revise a record of the writing session's own by naming it and the revision read. The author is the journal's `<stream>/<session>`, never a name in the input; over MCP a session writes only as itself. Refused, and nothing written: a malformed record or a handoff without objective, current_state, evidence, blockers and next_action (`invalid_input`); a path outside the session's live claims (`out_of_scope`); a revision of another session's record (`not_own` — write a new record with `supersedes` instead); a revision read that is no longer current (`stale_revision`, naming the current one); a retry key reused for other content (`idempotency_conflict`). The same retry key with the same content answers the first write. Contending live plans or decisions of other authors are written and reported.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_record_write` |
| HTTP | `POST /api/v1/mesh/records` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The writing session; the calling MCP session's own when omitted. Over MCP a session
writes for itself alone; over the command line and HTTP it must be named. |
| `record` | string or null | no | To revise: the record's key, `<stream>/<id>`, as the first write answered it.
Absent: a new record. |
| `revision` | integer or null | no | To revise: the revision the writer read. A revision that is no longer current is
refused as `stale_revision` with the current one. |
| `kind` | object | no | `observation`, `hypothesis`, `plan`, `decision`, `blocker`, `handoff` or `outcome`. |
| `task` | string | no | The task, intent or issue it is about. |
| `scope` | array | no | Repository-relative paths, each inside a live claim of the writing session. |
| `status` | object | no | `open` (the default), `resolved` or `withdrawn`. |
| `title` | string | no | One line. |
| `body` | string or null | no | The text. |
| `sources` | array | no | What it cites: `{"type":"file","path","commit","lines"}`,
`{"type":"tool","command","result","observed_at"}` or `{"type":"record","record","revision"}`. |
| `handoff` | object | no | A handoff's parts: objective, current_state, evidence, blockers, next_action. |
| `supersedes` | string or null | no | A new record superseding another, `<stream>/<id>`: the old one is kept and linked. |
| `expires_at` | string or null | no | When it stops holding, RFC 3339 UTC. |
| `idempotency` | string or null | no | A retry key: the same key with the same content answers the first write. |

Output: `MeshRecordWriteAnswer`.

## `mesh.records` — The typed coordination records of the mesh

Every typed coordination record the journal holds, folded: its author (`<stream>/<session>`), kind, task, scope, status, sources, derived evidence state (asserted unless a source is a file at a commit or a tool's observed result), current revision and every earlier one, the record it supersedes and the ones superseding it, its author's standing and why it is stale (an expired lease, a closed or silent author) — stale records are flagged, never removed. Also the conflicts between live plans or decisions of different authors for one task or over meeting scopes, and the writes the fold ignored (a revision not by the author, out of order, or after its author's session closed). `record`, `task`, `kind`, `author`, `path` and `live` narrow it; the digest is the whole fold's. Where this process runs no mesh it answers `active: false` with the reason.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_records` |
| HTTP | `GET /api/v1/mesh/records` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `record` | string or null | no | One record by its key, `<stream>/<id>`. |
| `task` | string or null | no | Only records about this task, intent or issue. |
| `kind` | object | no | Only records of this kind. |
| `author` | string or null | no | Only records of this author, `<stream>/<session>`, or of a session of that name on
any runtime. |
| `path` | string or null | no | Only records whose scope meets this path. |
| `live` | boolean or null | no | Only live records: open, not superseded, not stale. |

Output: `MeshRecordList`.

## `mesh.register` — Register with this node's mesh

Present one signed envelope; it is verified exactly as a datagram — bounds, staleness, signature, trust policy — and recorded as a rendezvous observation when it holds. The answer carries this node's own envelope and the candidates its registry holds, each verifiable end to end on its own signature. Registration grants nothing: the caller becomes a record, never an authorization. Changes this process's memory only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_register` |
| HTTP | `POST /api/v1/mesh/register` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, discovery |

| input | type | required | description |
|---|---|---|---|
| `envelope` | object | yes | The envelope. Verified here exactly as a datagram would be — bounds, staleness,
signature — before anything is recorded. |

Output: `RegisterAnswer`.

## `mesh.release` — Release a claim

Release a claim this runtime's current run holds, by its key. A claim written elsewhere is refused as `not_own`: only its holder releases it, and a dead holder's claim expires instead. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_release` |
| HTTP | `POST /api/v1/mesh/claims/release` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `claim` | string | yes | The claim's key, `<stream>/<claim>`, as `mesh.claim` answered it. |

Output: `Written`.

## `mesh.review.answer` — Answer a review request

Answer a review request from any runtime with approved, changes_requested or commented, and a note. Replicated to every linked runtime. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_review_answer` |
| HTTP | `POST /api/v1/mesh/reviews/answer` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `request` | string | yes | The request's key, `<stream>/<review>`. |
| `session` | string or null | no | The answering session; the calling MCP session's own when omitted. |
| `verdict` | string | yes | `approved`, `changes_requested` or `commented`. |
| `note` | string or null | no | The note. |

Output: `Written`.

## `mesh.review.request` — Ask the mesh for a review

Ask for a review of a branch, commit or pull request, optionally of one named runtime — which must be linked and carry the `reviews` feature, or the request is refused as `feature_unsupported`. Replicated to every linked runtime. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_review_request` |
| HTTP | `POST /api/v1/mesh/reviews` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The requesting session; the calling MCP session's own when omitted. |
| `subject` | string | yes | What to review: a branch, a commit, a pull request. |
| `scope` | array | no | The paths it covers. |
| `issue` | string or null | no | The issue. |
| `reviewer` | string or null | no | The runtime asked (`<node>-<runtime>`); anyone when omitted. |
| `body` | string or null | no | What the reviewer needs beyond the subject: evidence, commands, the question. Up to
8 KiB, several lines. |

Output: `Written`.

## `mesh.review.withdraw` — Withdraw a review request

End a review request this runtime asked for — done, void or superseded — with an optional result note the request then carries. Any session of the asking runtime may (a reconnected asker is another session of it); no other runtime may, and it is never counted as an answer. An unanswered request also reads expired while its runtime has stopped beating. Replicated to every linked runtime. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_review_withdraw` |
| HTTP | `POST /api/v1/mesh/reviews/withdraw` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `request` | string | yes | The request's key, `<stream>/<review>`. |
| `session` | string or null | no | The withdrawing session of the asking runtime; the calling MCP session's own when
omitted. |
| `note` | string or null | no | The requester's result or reason, up to 8 KiB: what came of it, or why it is void. |

Output: `Written`.

## `mesh.session.close` — Close a session on the mesh

End a session of this runtime; every claim it holds ends with it, on every linked runtime. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_session_close` |
| HTTP | `POST /api/v1/mesh/sessions/close` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The session; the calling MCP session's own when omitted. |

Output: `Written`.

## `mesh.session.open` — Open or update a session on the mesh

Say what a session of this runtime is: its client, worker, intent, task, issue, milestone, branch, head, dirtiness and context revision. Replicated to every linked runtime; a later word replaces an earlier one. Writes this runtime's journal only.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_session_open` |
| HTTP | `POST /api/v1/mesh/sessions` |
| cache | — |
| benchmark | waived (transient_state) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `session` | string or null | no | The session id within this runtime; the calling MCP session's own when omitted. |
| `client` | string or null | no | The client (`claude-code`, `codex`, `cli`); `cli` when omitted. |
| `worker` | string or null | no | The worker's name for itself. |
| `intent` | string or null | no | What it is doing. |
| `task` | string or null | no | The task id. |
| `issue` | string or null | no | The issue. |
| `milestone` | string or null | no | The milestone. |
| `branch` | string or null | no | The branch. |
| `head` | string or null | no | The head. |
| `dirty` | boolean or null | no | Whether the working tree is dirty. |
| `context` | string or null | no | The context revision it works from. |
| `client_pid` | integer or null | no | The client process the session belongs to, on this machine: the runtime closes the
session once that process has ended (I3810). |
| `client_started` | string or null | no | When that process started, as this machine's process table reports it. |

Output: `Written`.

## `mesh.ssh` — SSH between the mesh's machines, from the repository

The keys that may log in to every node (`.ai/repo/mesh/ssh/keys/*.pub`) and the nodes with their names, addresses, logins and host keys (`.ai/repo/mesh/ssh/hosts/*.yaml`, mesh-ssh-host/v1), read from the trunk and never from the working tree (I5130); each declared file checked, a refused one named with why; what they imply for this machine's ~/.ssh — a managed block in authorized_keys and in known_hosts, a generated config.d/majordomus-mesh and the Include that reads it — and whether each file is current, drifted or missing; this machine's private keys whose public half is declared; the working tree's files that differ from the trunk, as pending; and the next step. Fails on a refused file or a file not current. With `fetch`, updates the trunk's remote-tracking branch first; otherwise changes nothing.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_ssh` |
| HTTP | `GET /api/v1/mesh/ssh` |
| CLI | `majordomus mesh ssh` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, ssh, diagnostics |

| input | type | required | description |
|---|---|---|---|
| `fetch` | boolean | no | Fetch the trunk from origin first, updating its remote-tracking branch, so what is
read is what the forge holds. |
| `root` | string or null | no | A directory that stands for the home whose `.ssh` is compared; omitted, `$HOME`. |

Output: `SshReport`.

## `mesh.ssh.apply` — Put the repository's SSH access in force on this machine

Write what mesh.ssh plans into this machine's ~/.ssh: the managed blocks of authorized_keys and known_hosts replaced (or added), config.d/majordomus-mesh rewritten, and one Include line at the top of config; every line outside the managed blocks stays as it was, a file keeps its mode (a new one is 0600), and a block opened and never closed is refused rather than guessed at. The hub's hourly update runs it with `fetch` after its own step, so a key merged to the trunk reaches every node within the hour. Offered on the command line alone: it writes the files that decide who logs in here.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh ssh apply` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, ssh |

| input | type | required | description |
|---|---|---|---|
| `fetch` | boolean | no | Fetch the trunk from origin first, updating its remote-tracking branch, so what is
read is what the forge holds. |
| `root` | string or null | no | A directory that stands for the home whose `.ssh` is compared; omitted, `$HOME`. |

Output: `SshReport`.

## `mesh.ssh.enrol` — Declare this machine's SSH access in the repository

Write this machine's host file — the name it is dialled by (its tailnet name unless given), its tailnet address, its other private addresses, its login, its mesh node id and its host public keys from /etc/ssh — and its operator public key (given, or the first default key under ~/.ssh) under .ai/repo/mesh/ssh, each checked as the trunk would read it before it is written; a key already declared under another label is not declared twice. Nothing is granted until the files are committed and merged. Offered on the command line alone: it reads this machine's host keys and writes the working tree.

| | |
|---|---|
| kind | command |
| stability | experimental |
| CLI | `majordomus mesh ssh enrol` |
| cache | — |
| benchmark | waived (destructive) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, ssh, trust |

| input | type | required | description |
|---|---|---|---|
| `name` | string or null | no | The name this machine is dialled by; omitted, its tailnet name, else its host name. |
| `key` | string or null | no | The public key file to grant; omitted, the first default key under `~/.ssh`. |

Output: `SshEnrolment`.

## `mesh.state` — The state every linked runtime converges on

The journal folded. The default `summary` view is bounded whatever the history: sessions and claims counted by standing, each runtime with its liveness, its counts and its newest live claim, the open review requests and the handovers nobody has taken, and the digest two runtimes compare. `view=full` is every session, every claim with its standing (held, released, expired, conflicted with its winner), the advisory overlaps, every handover with who consumed it, every review request with its answers, and every stream's liveness on this runtime's clock. `claims=live`, `after` (a Lamport stamp), `session` and `runtime` narrow either view; the digest is always the whole fold's.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_state` |
| HTTP | `GET /api/v1/mesh/state` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, cooperation |

| input | type | required | description |
|---|---|---|---|
| `view` | object | no | `summary` (the default) or `full`. |
| `claims` | object | no | `all` (the default) or `live`: whether ended claims are kept. |
| `after` | integer or null | no | Only sessions, claims and handovers whose latest Lamport stamp is above this. Reviews
and overlaps carry no stamp of their own and are kept or dropped with their sessions. |
| `session` | string or null | no | Only what belongs to this session: its key (`<stream>/<session>`) or its bare id. |
| `runtime` | string or null | no | Only what belongs to this runtime: `<node>-<runtime>`, or a node id for every runtime
of that machine. |
| `kind` | object | no | Only this collection; the others are answered empty. |
| `limit` | integer or null | no | At most this many of each collection: the newest by Lamport stamp where it has one,
kept in the fold's own order. |
| `open` | boolean or null | no | Only what is still open: active sessions, live claims, review requests nobody has
answered and handovers nobody has taken. |
| `matching` | string or null | no | Only what mentions this text, ignoring case: a path, a branch, an issue, a pull
request, a word of an intent or a subject. |

Output: `MeshStateAnswer`.

## `mesh.status` — The mesh, at a glance

Whether the mesh runs in this process and why not when it does not; this node's public identity; every discovery provider with its state and counters; the registry's tallies; and the refused datagrams by reason. The one status every surface shows.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh` |
| MCP resource | `majordomus://mesh` |
| HTTP | `GET /api/v1/mesh` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, discovery |

Input: none.

Output: `MeshStatus`.

## `mesh.verify` — Prove cooperation now

Run a live verification: cooperation is active, the repository identity resolves, the endpoints are reachable beyond loopback, the heartbeat beats, the journal holds no stuck gap; then one sync round with every peer this runtime dials, timed, and whether both sides now hold the same high-water marks. Each failed check names its impact and remedy. Changes nothing but the journal's replication.

| | |
|---|---|
| kind | command |
| stability | experimental |
| MCP tool | `majordomus_mesh_verify` |
| HTTP | `POST /api/v1/mesh/verify` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, diagnostics, cooperation |

Input: none.

Output: `MeshVerifyReport`.

## `mesh.who` — Who runs this

The session behind a process, a path, an issue or an offloaded run (I3956): a pid (or `host:pid` on a declared offload host, read through its ssh path only) is read where it runs — its parent chain up to the provider's process and its messaging socket, its group, start, command and working directory, and the owner variables of its environment — and joined with that host's run records, the repository's board (whose rows carry each worker's address) and the mesh claims; a run tag is the record its host keeps; an issue or a path is every live mesh claim, announcement and run record naming or covering it. Each owner comes with its board peer, issue, address and the facts that named it. A process whose parent is init and whose directory is gone is marked a leftover and named with its owner when its environment or a run record knows it. Nothing is guessed from a name: an answer that cannot name an owner says unknown and lists the evidence it lacked. Reads processes and records; signals nothing.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_mesh_who` |
| HTTP | `GET /api/v1/mesh/who` |
| CLI | `majordomus mesh who` |
| cache | — |
| benchmark | waived (external_dependency) |
| provenance | builtin majordomus_cli::capability::builtin::mesh |
| tags | mesh, coordination, diagnostics |

| input | type | required | description |
|---|---|---|---|
| `subject` | string | yes | A pid, `host:pid`, a run tag, `host:tag`, an issue (`I<digits>`) or a path. |

Output: `WhoReport`.

