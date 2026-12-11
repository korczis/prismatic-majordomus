+++
title = "On Linux the installer runs the verified build's native executable before installing it, installs the release's musl build when the glibc build cannot start here, and installs nothing when neither starts"
description = "A glibc build needs the glibc it was linked against or newer. A machine with an older one"
weight = 266
[extra]
claim_id = "installer-installs-what-the-host-can-load"
status = "guaranteed"
source = "docs/claims/installer-installs-what-the-host-can-load.md"
+++
{% raw %}

## What it means

A glibc build needs the glibc it was linked against or newer. A machine with an older one
(Ubuntu 18.04 has 2.27; a build from a current runner asks for `GLIBC_2.32`) cannot load it,
and the loader stops it before `main`. On Linux the installer therefore asks the host rather
than guessing from which C library it found: once the archive has passed its digest, its
provenance check and its shape check and has been unpacked into a temporary tree, the native
executable `libexec/majordomus-cli --version` is run there.

A glibc build that starts is installed as before, with no word about musl. A glibc build
that does not start is replaced by the statically linked musl build of the same release,
downloaded and verified the same way, and the installer says why, naming what the loader
reported. When neither starts, nothing is installed and an existing installation is left
as it was.

## How it works

`fetch_artifact` in `share/install/install.sh.in` (projected to `site/static/install.sh`)
ends with `probe_native`, which records whether the executable started and what it said.
`main` reads that answer: on a gnu host whose build did not start, it resolves the musl
target of the same architecture from the generated platform table, fetches and verifies that
artifact, and probes again. The prefix, the lock and the launchers are touched only after a
build has started. The probe runs under the temporary directory unless executables cannot
run there (a `noexec` `/tmp`), in which case it runs beside the installed trees. `--dry-run`
on a glibc machine prints the decision as a `probe` line.

## How to see it

```bash
curl -fsSL https://majordomus.dev/install.sh | sh -s -- --dry-run
bash test/run.sh 1017_the_installer_installs_what_the_libc_can_load
```

The case makes the machine a Linux aarch64 one with glibc 2.27 (`uname` and `getconf` on the
PATH), builds a real fixture release whose gnu executable fails the way the loader fails
there, and installs from it over a real connection. It requires the musl build to be
installed with the missing `GLIBC` symbol named. It then checks the control (a gnu build that
runs is installed with no word about musl), that nothing is installed when neither build
runs, that a musl archive with a bad digest is refused, and that an archive without its
native executable is refused.

## What it does not cover

The probe answers whether the executable starts and reports its version. It does not
exercise the tool's commands. A host on which neither build starts is refused rather than
served: there is no build from source. No minimum glibc is recorded per build to decide
before downloading. A hand-written minimum would go stale with the next runner image, and
nothing would measure it. The `noexec` branch of the probe needs a `noexec` mount, so no
unprivileged case runs it.

## Why it exists

On 2026-10-09 the installer installed the aarch64 gnu build on a Jetson TX2 with glibc 2.27.
Its only check ran the shell launcher, which answers `version` without loading the
executable, so it reported success. The hub's unit then failed on its first start. On
2026-11-29 the same machine still had to be moved to 1.4.0 by hand from the musl archive.
A hub that follows the release by running the installer would install the gnu build every
hour, fail and roll back (I2106).
{% endraw %}
