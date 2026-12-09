# Security

## Reporting

Report vulnerabilities privately through GitHub's security advisory form for this
repository rather than in a public issue. Expect an acknowledgement within a week.

## How to read this page

This page describes what the code does today, and every statement names the code or the test
it rests on. Three words carry weight:

- **Enforced** — a test or a gate fails when the statement stops being true; the test is named.
- **Implemented** — the code named does it, and no test named here holds it; it can drift.
- **Unverified** — stated by an earlier revision or by a document, and not confirmed against
  code or a test when this page was last reconciled. Treat it as a design intent.

A documented claim is not an enforced guarantee. A rule under `.ai/repo/rules/`, a sentence in
`docs/`, an instruction in `AGENTS.md` or a row of `docs/CLAIMS.yaml` with status `advisory`
says what is meant; only the test it names says what holds. Where this page and the code
disagree, the code is the fact and this page is the defect.

Majordomus has two runtimes with different boundaries: the **shell tool** (`bin/majordomus`,
`lib/*.sh`) and the **Rust executable** (`apps/majordomus-cli`, launched as
`bin/majordomus-cli`). The shell tool sends no network request but the one named below; the
Rust executable listens, discovers, dials, fetches releases and runs `ssh`, `gh` and `git`
against remotes, each in the cases listed below. "The shell sends nothing" does not mean
"Majordomus sends nothing": many shell commands hand off to the Rust executable.

## The shell runtime

- **No network client but one** (enforced, for the files scanned).
  `test/cases/08_no_forbidden_constructs.sh` refuses `wget`, `nc`, `ssh`, `scp`, `/dev/tcp`
  and every `curl` but one in `bin/majordomus`, `lib/*.sh` and `share/providers/*`. The one
  request is declared rather than tolerated: `majordomus context` reads the peer board of the
  shared MCP server this repository itself started, from the loopback URL that server wrote
  into its own lease file, so that a worker is told who else is holding their paths. It is
  bounded (`--max-time`), it is optional — no lease, no `curl`, no answer, or a lease naming
  anything but loopback, and the section is simply not written — and it sends nothing but the
  request. A server bound to every interface publishes the unspecified address (`0.0.0.0`),
  which names no host; it is asked at `127.0.0.1` on the same port, so the request still
  cannot leave the machine (`test/cases/106_context_peers.sh`).
  The scan is narrower than the rule that cites it: `project.no-network-no-eval` names
  `bin/`, `lib/`, `share/` and `test/`, while the scan reads `bin/majordomus`, `lib/*.sh` and
  `share/providers/*` only. `bin/majordomus-cli`, `bin/majordomus-mcp`, `bin/majordomus-env`,
  the rest of `share/` (the installer under `share/install/` fetches releases) and `test/`
  are not scanned. It is a source grep and cannot prove the absence of a call.
- **No `eval`** (enforced, for the same files): the same scan refuses `eval`. That nothing a
  worker, a model, a handover body or a policy file produced reaches a shell or an executing
  template engine anywhere else is unverified.
- **No telemetry** — unverified as a property of the whole tool. Neither runtime has a
  telemetry endpoint in the code paths read for this page, and no test asserts its absence
  in the Rust executable. Every outbound path that does exist is listed below.

## Network listeners and their default bind

| listener | default bind | what moves it | code | test |
|---|---|---|---|---|
| HTTP server of `majordomus serve` and of the server `majordomus mcp` elects (MCP over HTTP at `/mcp`, REST under `/api/v1`, Swagger UI, Cockpit, the live channel `/events`) | `127.0.0.1:8741` | `--host` / `--http-host`; else `MAJORDOMUS_HTTP_HOST` (ignored in a linked worktree); else **`0.0.0.0` on an enrolled mesh node**; else loopback | `cli::resolve_node_http_host`, `cli::DEFAULT_PORT` (`apps/majordomus-cli/src/cli.rs`) | `test/cases/992_the_local_bind_is_the_machines_to_name.sh`, `test/cases/4654_an_enrolled_machine_binds_the_mesh_facing_interface.sh` |
| `majordomus serve --deployment <id>` | the deployment object's `listen` block | nothing else | `apps/majordomus-cli/src/deploy/mod.rs` | `test/cases/85_deployment_bind.sh` |
| a hub installed by `majordomus mesh hub install` | `0.0.0.0:<hub port>` (8791 here), never idle | the declared hub port | `mesh::hub_service` `hub_argv` (`apps/majordomus-cli/src/mesh/hub_service.rs`) | `apps/majordomus-cli/src/mesh/hub_service/tests.rs`, `test/cases/4783_the_hub_service_is_written_by_a_capability.sh` |
| mesh multicast discovery | UDP on every interface (`0.0.0.0`), group `239.255.77.77:7741`, TTL from the declaration (1 here) | the mesh declaration; nothing opens while the mesh is closed | `apps/majordomus-cli/src/mesh/multicast.rs` | its unit tests; `apps/majordomus-cli/tests/mesh.rs` |
| mesh broadcast discovery | UDP on every interface | the declaration; disabled here | `apps/majordomus-cli/src/mesh/broadcast.rs` | crate unit tests of `broadcast` |

**An enrolled machine listens on every interface by default.** When the trunk commits an
enabled mesh declaration whose `trust.allow` lists this machine's key, every server a session
starts on that machine — primary checkout and linked worktrees alike — binds `0.0.0.0` with
no flag and no variable (ADR 0234). This repository commits such a declaration, so on the
owner's enrolled machines every session's server is reachable from the network. The tracked
file alone cannot do it: only a machine holding a listed private key resolves to `0.0.0.0`,
so a clone elsewhere stays on loopback. `MAJORDOMUS_HTTP_HOST=127.0.0.1` or `--host 127.0.0.1`
is the opt-out. A server bound beyond loopback logs a warning naming what it exposes, every
time it starts (`apps/majordomus-cli/src/http/server.rs`).

## MCP over stdio and over HTTP

- **Stdio.** `majordomus mcp` speaks MCP on the stdin and stdout of the client that started it.
  The first such process in a checkout is also the shared HTTP server (above); every later one
  bridges its stdio to that server's `/mcp` over loopback HTTP (`docs/MCP.md`, "One server per
  checkout"; `apps/majordomus-cli/tests/mcp_stdio.rs`, `apps/majordomus-cli/tests/mcp_shared.rs`).
  Stdio therefore does not mean "no listener": only `majordomus mcp --standalone` serves one
  client with no port and no lease.
- **No authentication.** No credential, token or client certificate is asked of any HTTP or
  MCP caller, and the listener is plain HTTP (`tiny_http`; `rustls` is a client-side
  dependency only, `apps/majordomus-cli/Cargo.toml`). What a caller may do is decided by its
  source address alone (ADR 0126):
  - a **loopback caller** is a full caller: every read and every tool whose declared effect is
    `repository_mutation`. Loopback is not a user boundary: any process of any user on the
    machine that can open a TCP connection to the port is such a caller (inferred from the
    absence of any credential check in `apps/majordomus-cli/src/http/`);
  - a **caller beyond loopback** runs only capabilities that read, plus the routes whose input
    is a signed mesh message (`mesh.link.hello`, `mesh.link.sync`, `mesh.register`); every
    other route answers 403 before its handler runs (enforced:
    `apps/majordomus-cli/tests/remote_callers.rs`; `Request::is_remote` in
    `apps/majordomus-cli/src/http/router.rs`). The mesh's working state, the peer board, the
    monitor and executions are refused to it as well (`Router::LOCAL_ONLY_PAGES` and the unit
    test `a_remote_caller_reads_the_repository_and_never_the_mesh`), and it may hold at most
    64 MCP sessions (`MAX_REMOTE_SESSIONS`, `apps/majordomus-cli/src/http/mcp.rs`);
  - a **browser** may send a state-changing request only from the server's own origin
    (`Origin` handling in `apps/majordomus-cli/src/http/router.rs`).
- **What a remote reader gets.** On a server bound beyond loopback, any host that reaches the
  port reads the repository's AI layer (rules, records, plans, documents) and its diagnostics,
  in cleartext. On an enrolled machine of this repository that is the default.

## Mesh identity and trust

- **Identity.** A node's identity is an Ed25519 key in `$XDG_STATE_HOME/majordomus/node.json`,
  written owner-only (`0600`; `write_private` and its unit tests in
  `apps/majordomus-cli/src/mesh/identity.rs`). The node id is derived from the public key and
  never carried. A hosted hub takes its key from a seed in an environment variable
  (`serve --node-seed-env`), which appears in no log and no answer
  (`test/cases/3826_a_hosted_hub_is_trusted_and_closed_to_strangers.sh`).
- **Signed.** Every advertisement, hello, sync and event is Ed25519-signed over canonical bytes
  under per-message domains; a relay that alters an event fails the origin's signature
  (`docs/MESH.md`, "Security model"; `apps/majordomus-cli/tests/mesh_cooperation.rs`,
  `scripts/ci/mesh-check`, `test/mesh-lab/run`).
- **Trust.** `deny_unknown` is the default policy: a valid unknown key is observed and trusted
  for nothing. Under `deny_unknown` and `allowlist`, a machine whose own key is not listed keeps
  its mesh closed: no multicast socket, no hub registration, no dial, no link. A working tree
  may narrow the trunk's committed trust and never widen it, and `tofu` is honoured only from
  a committed trunk copy, which `scripts/ci/mesh-check` refuses (enforced:
  `apps/majordomus-cli/tests/mesh_trust_root.rs`, `apps/majordomus-cli/tests/mesh_trust_reload.rs`,
  `test/cases/491_the_mesh_is_on_here.sh`). This repository's declaration lists the owner's
  machines and the hosted hub (`docs/MESH.md`, "This repository's mesh").
- **What a peer can do.** Nothing a peer sends executes anything; the only file a peer's event
  can cause to be written is a handover, into this checkout's handovers directory, by an
  explicit `mesh handover consume` (`docs/MESH.md`, "Security model"). A holder of a trusted
  key *is* that node: it can publish claims, sessions and handovers that are believed until
  they expire.
- **What travels.** Signed advertisements (key, runtime, endpoints, version, repository
  identity digest) on the local segment and to every hub; to linked runtimes, session metadata
  (client, intent, issue, branch, head), claim scopes, review subjects and the handover bodies a
  person published.

## Authenticated is not encrypted

Signatures prove who sent a message; they hide nothing. Discovery (UDP), links to advertised
addresses and `http://` hubs and seeds are cleartext. Only an `https://` hub or seed is reached
over TLS, with the certificate verified against compiled-in Mozilla roots; the client refuses
cleartext to an address that is not loopback, private, link-local, `100.64.0.0/10` or IPv6
unique-local (ADR 0220; `docs/MESH.md`, "Transport"; `test/cases/491_the_mesh_is_on_here.sh`
refuses a declared public hub that is not `https://`). The server side never terminates TLS.
An observer on the network sees session intents, branches, claim scopes, review subjects and
published handover bodies. Run a mesh on a private network or an overlay (a tailnet,
WireGuard); confidentiality on the wire is not guaranteed (`docs/MESH.md`, "Guarantees").

## Enrolment and interface binding

- `majordomus init` seeds an enabled `deny_unknown` declaration with an empty trust list, so a
  new repository's mesh stays closed (ADR 0137; `test/cases/01_init.sh`).
- `majordomus mesh enrol` adds this machine's public key to `trust.allow` in the tracked
  declaration (`apps/majordomus-cli/src/mesh/enrol.rs`). It takes effect only once committed on
  the trunk. From then on that machine's mesh opens and its servers bind `0.0.0.0` (above):
  **enrolling a machine is consenting to expose its sessions' servers on every interface**,
  and to the self-update follower below.
- The tailnet provider asks every online peer `tailscale status --json` lists, on the hub port
  and on 8741, and proposes what answers; trust still decides what links
  (`apps/majordomus-cli/src/mesh/tailscale.rs`).
- `sudo majordomus mesh firewall apply` changes the host firewall to admit the installed
  releases (`apps/majordomus-cli/src/mesh/firewall.rs`); it runs only when a person runs it.

## Automatic updates and consent

- The shell tool checks for nothing. Nothing is fetched on entering a repository.
- The Rust executable's server on an **enrolled** node (key admitted, mesh open) starts a
  follower thread (`start_follower`, `apps/majordomus-cli/src/capability/builtin/self_update.rs`)
  that reads `releases/latest.json` from the release site every 300 s, jittered, and applies a
  newer stable release by re-running the published `install.sh` with provenance required
  (enforced: `test/cases/2721_a_node_follows_the_stable_release.sh`,
  `apps/majordomus-cli/tests/self_update_follower.rs`).
- Consent, in order (`gate` in `apps/majordomus-cli/src/release/follow.rs`): the trunk's
  declaration `self_update.follow` (`stable` by default; this repository leaves the section
  out, so its nodes follow `stable`); the machine's `MAJORDOMUS_SELF_UPDATE` (`off`, `check`,
  `follow`, `follow-dirty`), which can only narrow except that `follow-dirty` consents to a
  dirty checkout; only an installation `install.sh` laid out is upgraded, never a build in a
  checkout; a checkout with uncommitted changes defers by default; forward only, stable only.
  Enrolment is the consent; no prompt is shown at the moment of upgrade.
- What is trusted: the release metadata on the site and archives whose SHA-256 and size match
  it, plus a GitHub artifact attestation when provenance is required. No signature covers the
  metadata itself (`docs/DISTRIBUTION.md`, "What is protected, and what is trusted").
- `majordomus self update --check` / `--apply` is the person's command, command line only
  (`test/cases/2720_self_update_wraps_the_installer.sh`).

## Remote execution

- **The mesh executes nothing** a peer sends (above).
- **`majordomus offload`** runs the repository's derive on a host declared in
  `.ai/repo/offload/derive.yaml`, over `ssh -o BatchMode=yes -o ConnectTimeout=8`
  (`Remote::ssh`, `apps/majordomus-cli/src/offload/remote.rs`). It uses the person's own ssh
  keys, agent and `known_hosts`; host-key policy is whatever the person's ssh configuration
  says. It ships a git bundle of the worktree, uncommitted tracked changes included, over ssh's
  stdin, and the host builds and runs that tree's code with the remote user's privileges: a
  branch offloaded is code executed on the declared host. Derived files come back staged, and
  a derive that deletes a tracked file is refused (`docs/OFFLOAD.md`;
  `apps/majordomus-cli/tests/offload.rs`,
  `test/cases/3846_an_offload_derive_observes_its_base_commit.sh`).
- The remote-build guard refuses a bare `ssh <host> '… cargo …'` from a provider hook
  (`apps/majordomus-cli/src/guard/remote_build.rs`). It is a discipline for workers that call
  the hook, not a security control.
- `majordomus prs …` runs `gh` and `git` against `origin` with the person's credentials
  (below).

## Prompt archival and retention

- **What is written.** When a provider's prompt hook is installed (`majordomus capture
  install`), `majordomus capture prompt` writes every prompt the person submits to
  `.ai/local/prompts/<timestamp>-<slug>.{json,md,yaml}`: the person's text, never the model's
  reply (`lib/capture.sh`; `test/cases/29_prompt_capture.sh`). `.ai/local/` is ignored by git
  (`.gitignore`) and is never committed.
- **Permissions.** The directory is `0700` and every file `0600` (enforced:
  `test/cases/140_prompt_continuity.sh`).
- **Redaction.** Before anything is persisted, a fixed table of credential shapes (Anthropic,
  OpenAI, GitHub, AWS access key id, Google API key, Slack, Stripe, PEM private-key header,
  bearer token, and long values assigned to a key, token or password) is replaced by
  `[redacted:<kind>]` (`MJ_CAPTURE_SECRETS` in `lib/capture.sh`; test 140). Anything else a
  person types — a password in prose, a customer's name, an unlisted token shape — is stored.
- **Retention.** The policy bounds prompt bodies (`prompts.retention_max_days: 90`,
  `prompts.retention_max_bytes: 8 MiB` in `.ai/repo/policy.yaml`), but nothing prunes on its
  own: `majordomus capture prune` applies them when a person runs it, replacing a body with a
  tombstone and keeping the record; `majordomus doctor` reports an archive over either bound.
  Until then, prompts are kept indefinitely.
- **Exposure.** No capability of the Rust executable reads `.ai/local/prompts/` (a search of
  `apps/majordomus-cli/src`, not a test), so the archive is not served over MCP or HTTP and
  does not travel on the mesh. It is plain files on disk, readable by the person's account and
  by every process running as it, AI workers included.

## Sensitive data

- **Held on this machine.** The node key (`node.json`, `0600`), the prompt archive (`0600`),
  handovers (`0600`, written through `lib/common.sh`'s record writer; `lib/handover.sh`), and
  the rest of `.ai/local/` (sessions, claims, the integration observations).
- **Leaves this machine**, in the cases above: mesh metadata and published handover bodies to
  linked peers, in cleartext unless the endpoint is `https://`; the AI layer and diagnostics to
  any host that reaches a server bound beyond loopback; a worktree snapshot, uncommitted
  tracked changes included, to an offload host; requests to the release site and GitHub from
  the self-update follower; `gh` and `git` traffic to `origin` from `majordomus prs`.
- **Redaction on the way out.** Answers, log lines and mesh frames pass one shape-based rule set
  (`redaction::redact_secrets`, `apps/majordomus-cli/src/redaction.rs`; enforced:
  `apps/majordomus-cli/tests/no_answer_carries_a_credential.rs`). A handover carrying a secret
  environment value, a token of a known shape, a private-key header or a home-directory path is
  refused (`test/cases/826_a_handover_carrying_a_secret_is_not_published.sh`), and a remote URL
  is published without its credential
  (`test/cases/941_a_remote_url_is_published_without_its_credential.sh`). Shape-based
  redaction catches the shapes in its table and nothing else.
- **Credentials it touches.** Majordomus does not ask for or store third-party secrets of its
  own, but it is not credential-free: it creates and holds its node's private key, reads a hub
  seed from an environment variable when told to, and drives `gh`, `git` and `ssh` with the
  person's own credentials (the earlier "never reads, stores, or asks for secrets" is
  withdrawn).

## Forge access

- **Pull-request integration reaches the forge only when asked to** (ADR 0101):
  `majordomus prs refresh`, `prs drain`, `prs cleanup` and `prs repair --apply` run the GitHub
  CLI (`gh`), `git fetch` and `git ls-remote` against this repository's own `origin`, with the
  person's own `gh` credentials. No other pull-request command does; every other path that
  reaches a remote is listed on this page.
  `prs status`, `plan`, `explain`, `events`, `repair` without `--apply`, the HTTP routes
  under `/api/v1/pull-requests`, the MCP tools and the Cockpit render the observation last
  recorded under `.ai/local/state/integration/`, with its moment, and never reach the
  network. The executor never passes `--admin` and never rewrites a branch: the one push it
  makes, bringing master into a pull request's branch, is a plain (never forced) push of a
  fast-forward of the head it observed, made only while origin still serves that head
  (`test/cases/912_repair_acts_under_the_lease_and_the_trail.sh`).
  It never closes a pull request without `--apply` and proof that its work is on master, or
  that a declared successor landed (`test/cases/720_integration_follows_the_current_master.sh`).
  A declaration counts only from an owner, member or collaborator in a pull request of this
  repository, and nobody else's holds or closes anything
  (`test/cases/937_an_unauthorised_declaration_neither_holds_nor_closes.sh`). Two residuals
  are known and accepted (ADR 0101 §6): anyone who can mention a pull request more often
  than its cross-references are read holds it, and never closes it
  (`test/cases/938_a_truncated_cross_reference_read_holds.sh`); and the forge's `MEMBER`
  covers every member of an organisation, whatever their access to this repository.
  Nothing outside it merges: `scripts/ci/backlog-check` refuses a `gh pr merge`, a REST or
  GraphQL merge, an auto-merge action and the retired `scripts/unblock` anywhere in the
  scripts, recipes, workflows, libraries and shared assets
  (`test/cases/910_nothing_merges_around_the_integrator.sh`).

## Other commitments

- **Handovers are `0600`** (`lib/handover.sh`; the record writer in `lib/common.sh`).
- **No silent overwrite** — unverified as a whole: overwriting is meant to require an explicit
  flag, and the default to be a refusal naming the existing file.
- **Authorisation is derived, not ambient** — unverified as a whole: any input that could relax
  a rule is meant to be computed from git or corroborated against a real git object, an
  environment variable is meant never to lift a rule, and the one bootstrap hatch is honoured
  only while the ledger does not exist and records itself. Environment variables do change
  exposure and update behaviour (`MAJORDOMUS_HTTP_HOST`, `MAJORDOMUS_SELF_UPDATE`), each named
  on this page.
- **Fail closed** — a design rule: if it is unclear whether a check passed, it failed. Not
  verified for every check.

## Writes outside the repository

Writes inside the repository go under `.ai/` or to a projection target the policy names; that
path arguments are canonicalised and refused outside the repository root is unverified in this
revision. These writes are outside it, each only from the command named:

- `$XDG_STATE_HOME/majordomus/` — the node key and the cache of checkout roots (any server
  with the mesh active; `apps/majordomus-cli/src/mesh/identity.rs`);
- the installation prefix and launcher directory — `majordomus self update --apply` and the
  follower, through `install.sh` (`apps/majordomus-cli/src/release/self_update.rs`);
- launch agents or systemd user units — `majordomus mesh hub install`
  (`apps/majordomus-cli/src/mesh/hub_service.rs`);
- the host firewall — `sudo majordomus mesh firewall apply`;
- the offload host's checkout, worktrees, build directory and spool — `majordomus offload`;
- `<repository>-wt/<branch>` — `majordomus worktree create` and `worktree migrate`.

## Deletion

- **No recursive deletion but the four named here, and every deletion is accounted for.**
  Retention rotates to archived files rather than removing them. A directory tree is removed
  whole in four places only:
  - the tool's own temporary directories;
  - `majordomus web compose` empties its destination before it copies — `target/site`, or
    the path `--destination` names — whatever that path already holds, and before it checks
    that any producer ran, so `--destination` must name only a directory meant to be regenerated;
  - `majordomus rules vendor update` replaces the vendored package under
    `.ai/repo/rules/vendor/` whole, and refuses without `--force` when it was hand-edited;
  - `majordomus worktree migrate` removes the original of a worktree only once its copy was
    fingerprinted identical and git no longer registers it.

  The list of four is incomplete: `lib/rust_bin.sh` also sweeps what cargo's build
  directories accumulate (idle incremental sessions, idle private build directories), each held
  to a fail-closed shape (`project.destructive-sweeps-fail-closed`;
  `test/cases/08_no_forbidden_constructs.sh`,
  `test/cases/3080_idle_incremental_sessions_are_pruned.sh`).

  `majordomus migrate` removes the legacy `.majordomus/` files it replaces: derived files and
  templates byte-identical to the tool's own outright, provider templates only after a backup
  verified byte for byte, and then the directories left empty. Otherwise it removes files it
  writes and owns (its own locks, leases and caches), and `majordomus recover` removes records,
  and only what it has accounted for:
  - a duplicate closed record of one episode, once its `changed_files` and `commits` are
    folded into the oldest record, which says so in a `## Recovery` section;
  - the open-session file of an episode stranded past the `session.stranded_after`
    threshold (or an explicit `--older-than`), once its closed record is published;
  - through the `recover.orphans` capability, a regular file of the two temporary shapes
    this tool writes (`.tmp.*` in a record store, `<target>.mj-tmp`), older than that same
    threshold, that is empty, whose episode is already published, or whose target already
    exists. A temp holding the only copy of a record is published first and removed only
    once its record exists; content it cannot classify, a file whose age it cannot read, and
    every directory are reported and left where they are.

  A fold, a recovered episode and a published temp are written to the ledger as
  `session.recovered`, and `--check` prints the plan with its evidence and writes nothing.

## What is not a security boundary

Majordomus coordinates workers; it does not confine them. Every worker — a person, an AI
provider, a hook — runs with the full privileges of the account that started it.

- **Task scope is not a sandbox.** `majordomus start --scope` records the paths a task may
  touch, and `check` and `finish` refuse to record or close work outside them (`lib/check.sh`,
  `lib/finish.sh`). Nothing stops a process from writing any file the account can write; scope
  is judged after the fact, from git.
- **The repository scope is not access control.** `.ai/repo/scope.yaml` governs what the
  executable indexes and serves; it does not stop a person or a provider from opening a file
  (`docs/SCOPE.md`, "What it is not").
- **The edit guard is advisory.** `majordomus guard hook` answers a provider's pre-tool hook
  (`apps/majordomus-cli/tests/guard_hook.rs`). A provider without the hook, or a process that
  does not ask, is not stopped.
- **Git worktrees are not isolation.** Worktrees of one repository share one object store,
  refs and hooks, run as the same user, and can read and write each other's files; a linked
  worktree's `.envrc.local` is a link to the primary checkout's. `majordomus worktree guard`
  refuses a commit from the wrong worktree only through the pre-commit hook
  (`docs/WORKTREES.md`, "Enforcement").
- **Git hooks are bypassable.** Calling `git` with hooks disabled, `--no-verify`, editing
  `.git/hooks` or `core.hooksPath`, or pushing from a machine without Majordomus installed all
  bypass every local gate. CI holds the verdict for what it re-checks; what it does not
  re-check is unenforced.
- **A documented claim is not an enforced guarantee.** A rule whose failure behaviour says a
  reviewer decides, an instruction in a bootstrap file, a `docs/CLAIMS.yaml` row with status
  `advisory` or `planned`, and every statement on this page marked unverified describe intent.
  Only the test or gate named beside a statement enforces it.

## What Majordomus does not promise

A local tool cannot stop a determined person with write access to the repository. It can
stop accidental and casual bypasses and make deliberate ones loud and recorded. It does not
defend against a compromised account on the machine, a compromised trusted mesh key, a network
observer of a cleartext mesh, or a host that reaches a server bound beyond loopback and reads
what that server serves. These are stated limits, not silent failure modes.
