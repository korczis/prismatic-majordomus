---
schema: skill/v1
id: meta-proceed
version: 1
title: Bring a fleet machine to a proven, maintained state
description: Take one machine of the fleet from whatever state it is in to free disk, current sources and packages and a Majordomus hub that starts at boot before anyone logs in, proven by a reboot, without asking and without touching a peer's build, and stop only at every acceptance check passing or a named blocker with the command that clears it.
status: active
tags: [fleet, mesh, maintenance, disk, service, autonomy]
related: [assess-before-deleting, report-verification-state]
inputs:
  - the machine, as the fleet names it (the default is lundra), and an ssh target that reaches it
  - the mesh, readable, so that a `host:<machine>` claim can be taken and the peers' claims read
  - the latest release recorded under `.ai/repo/releases/`
outputs:
  - free disk before and after, and every directory reclaimed with its size and why it was safe
  - every checkout of the repository on the machine with its commit before and after, or why it was left
  - the packages upgraded and whether the machine was rebooted
  - the installed version against the latest release, and the hub unit's state
  - the post-reboot proof that the hub served before any login, or the blocker that stopped it
  - the `host:<machine>` claim taken and released
---

# Purpose

`proceed` moves the work. This skill moves the machine the work runs on: the layer below
the plan. A fleet machine drifts on its own: build output fills the disk until a commit
hook refuses for space, checkouts fall a hundred commits behind, packages wait for an
upgrade, and a hub started by hand in an interactive login stops serving when that login
ends. Each of these gets noticed only when it breaks somebody else's work.

The procedure states its end as checks a reader can repeat. It is finished when each check
passes, or when one cannot pass yet and the report names the blocker and the one command
that clears it. "Probably fine" and "the unit file says enabled" are not an end. A hub
proven to start before login is a hub that answered after a reboot nobody logged in to.

It is not a deploy of the product (`deploy-site`, the release lane) and not a fleet-wide
version rollout: it maintains one machine, and it changes no tracked file of the repository.

# When to use

- A commit or build on a machine fails for disk space.
- A machine's checkouts or installed release are behind, or `mesh verify` shows its hub
  absent after the machine restarted.
- The owner asks for a machine to be cleaned, updated and made to serve at boot.

# Procedure

1. **Claim the machine.** Read the mesh (`majordomus mesh peers`, `majordomus mesh who`) for
   claims on `host:<machine>`. Take an exclusive claim on `host:<machine>` with the intent in
   one line. A refusal names the holder: wait for that claim to expire or be released, and do
   not work around it. Keep the claim key; step 7 releases it.

2. **Learn what is running.** Over ssh, list the running `cargo` and `rustc` processes (with
   `pgrep -x`, never `pgrep -f`, which matches its own command line) and, for each `cargo`,
   its `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` from `/proc/<pid>/environ`. Those
   directories belong to a peer. Never kill a peer's process, and never delete or trim what
   it is using. A step that would disturb a running build waits for it in a bounded loop (60
   minutes at most) and then continues or reports the build as the blocker.

3. **Reclaim disk, rebuildable output only** (`assess-before-deleting` decides what counts as
   safe). The target is at least 200 GB free, or as much as can be reclaimed safely; a
   shortfall is reported with what holds the rest, and it is not a blocker.
   - Build directories under `~/.cache` and every worktree's `target/` that no process has
     open and nothing has written in the last three hours.
   - `/tmp` leftovers of this user older than two days.
   - Docker volumes and images that `docker volume inspect` and `docker ps -a` show belong to
     nothing present. Keep a CI runner's cache volumes while its service is active.
   - The journal to 200 MB, and `apt-get clean`.
   - sccache only when it exceeds the ceiling its own configuration declares
     (`~/.config/sccache/config`, `SCCACHE_CACHE_SIZE`), and only while no build uses it.
     That ceiling is somebody's decision, and this procedure does not override it.

   Never delete source, git objects, records under `.ai/`, another application's data, or
   uncommitted work. A worktree with changes or unpushed commits is preserved, never
   removed.

4. **Bring the sources current.**
   - `git fetch` every checkout of the repository on the machine, then fast-forward each one
     whose tree is clean. A diverged or dirty checkout is left and listed.
   - Detach the hub checkout (`~/dev/prismatic-majordomus-hub`) at origin's default branch.
   - A linked worktree whose branch is gone from origin, with nothing unpushed and nothing
     uncommitted, is removed with `git worktree remove`, followed by `git worktree prune`.
   - When no build is running, run `apt-get update`, `apt-get full-upgrade -y` and
     `apt-get autoremove -y` (or the machine's own package manager).

5. **Make the hub serve at boot.**
   - The installed executable is the latest release in `.ai/repo/releases/`. A lower one is
     upgraded through the published install path (`docs/INSTALL.md`), not by copying files
     by hand.
   - Linux: the user unit `majordomus-hub.service` is enabled with `WantedBy=default.target`,
     and linger is on (`loginctl enable-linger`). Linger starts the user's manager at boot,
     so the unit serves before any login.
   - macOS: the launchd job `dev.majordomus.hub` is loaded.
   - Either way, the unit serves the hub checkout on the address the mesh declaration names.
     Add no second unit on the same port: when a system unit is truly needed, it replaces
     the user unit, and the report says why.

6. **Prove it with a reboot.** Reboot only while the claim is this session's and no peer build
   runs. Otherwise wait as in step 2, and report the blocker if the wait runs out. After the
   reboot, log in through no session except the probing ssh, and show all of the following:
   - the unit is active, read through `systemctl --user -M <user>@` or `launchctl print`;
   - `GET /api/v1/ready` on the hub's address, from another machine, answers `ready: true`,
     the latest version and `mesh.ok: true`;
   - the boot's journal (`journalctl -b --user-unit majordomus-hub`) shows the hub starting
     before the first login of the boot;
   - every other `majordomus-*` unit that was active before the reboot is active again.

7. **Release and report.** Release the `host:<machine>` claim. Record in the machine's memory
   only what stays true beyond this run, such as an address or how its hub starts.

# Output

Report one line per acceptance check, each marked VERIFIED, PARTIAL or BLOCKED as
`report-verification-state` defines them, with the output that proves it:

- free disk before and after, and each directory reclaimed with its size;
- each checkout, from its commit before to its commit after, or why it was left;
- the packages upgraded, and whether the machine was rebooted;
- the installed version beside the latest release;
- the post-reboot proof from step 6;
- the claim, released.

A BLOCKED line names what blocks it and the one command that clears it. The work is
finished only when no line is BLOCKED.
