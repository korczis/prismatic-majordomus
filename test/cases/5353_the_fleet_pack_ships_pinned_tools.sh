# majordomus-covers: rules doctor
# majordomus-negative: rules doctor
# The owner's fleet pack ships a runnable tool, pinned by version and sha256, so that the gate
# a fleet rule asks for (the site audit, the Markdown gate) runs the same bytes in every
# adopter (I5243). Before it the pack carried rules, skills and kits only, and every adopter
# vendored the audit by hand at whatever version it found.
#
#   a `kind: bin` entry with version and sha256 is installed executable under
#   rules/vendor/fleet/bin/, its stamp row carries the version, and doctor names it;
#   a tool whose bytes are not the pinned sha256 refuses the whole install, and the installed
#   copy stays as it was; a new version with its new checksum replaces it;
#   a tool edited or made non-executable after install is a counted doctor FAIL;
#   a tool without a version or sha256, a pin on another kind, and a tool outside bin/ make
#   the pack malformed.
. "$ROOT/test/lib.sh"

export XDG_CONFIG_HOME="$T/xdg"
unset MAJORDOMUS_FLEET_PACK MAJORDOMUS_VISIBILITY 2>/dev/null || true
P="$XDG_CONFIG_HOME/majordomus/fleet"
mkdir -p "$P/rules" "$P/bin"
git remote add origin https://forge.example.test/owner/app.git
cat > "$P/rules/sites-are-audited.v1.md" <<'R'
---
id: fleet.sites-are-audited
version: 1
kind: rule
title: Every published site is audited
description: A repository that publishes a site runs the fleet's site audit before it deploys.
statement: Run the fleet's site audit on the build a deploy publishes.
status: active
class: advisory
depends_on: []
tags: [site]
---

# Every published site is audited

The audit is the tool the fleet pack ships, at the version it pins.
R
printf '#!/bin/sh\necho "site-audit 1.4.0: 39 checks passed"\n' > "$P/bin/site-audit"
sum() { sha256_of_file "$1"; }
pack() { # version, then entry lines
  local v="$1"; shift
  { printf 'schema: ai-fleet-pack/v1\nversion: %s\n' "$v"
    printf 'applies_to:\n  remotes: ["*forge.example.test/owner/*"]\n  paths: []\n'
    printf 'excludes: []\nentries:\n'
    printf '  - { path: rules/sites-are-audited.v1.md, kind: rule }\n'
    for l in "$@"; do printf '%s\n' "$l"; done
  } > "$P/manifest.yaml"
}
F=.ai/repo/rules/vendor/fleet
TOOL="$F/bin/site-audit"
doctor() { DOC_RC=0; "$MJ" doctor > doctor.out 2>&1 || DOC_RC=$?
  DOC_SAID="$(sed -n 's/^doctor: \([0-9][0-9]*\) failure(s)$/\1/p' doctor.out)"
  DOC_SEEN="$(grep -c '^FAIL' doctor.out || true)"
  [ "$DOC_SAID" = "$DOC_SEEN" ] \
    || { echo "    doctor printed $DOC_SEEN FAIL line(s) and counted ${DOC_SAID:-none}"; return 1; }
}

# ---------------------------------------------------------------- 1. installed, pinned, runnable
pack 1 "  - { path: bin/site-audit, kind: bin, version: 1.4.0, sha256: $(sum "$P/bin/site-audit") }"
expect_exit 0 "$MJ" init || exit 1
expect_grep 'fleet: installed pack v1 into \.ai/repo/rules/vendor/fleet \(2 file\(s\)' || exit 1
[ -x "$TOOL" ] || { echo "    the tool was not installed executable"; exit 1; }
[ "$("$TOOL")" = "site-audit 1.4.0: 39 checks passed" ] || { echo "    the installed tool does not run"; exit 1; }
expect_grep "^$(sum "$TOOL")	\\.ai/repo/rules/vendor/fleet/bin/site-audit	bin	bin/site-audit	1\\.4\\.0$" "$F/MANIFEST" || exit 1
doctor || exit 1
expect_grep 'OK +rules +\.ai/repo/rules/vendor/fleet — every file matches its stamp \(fleet pack v1\); tools: site-audit 1\.4\.0' doctor.out || exit 1
before="$(sum "$TOOL")"

# ---------------------------------------------------------------- 2. bytes that are not the pin
printf '#!/bin/sh\necho "site-audit 1.5.0: 41 checks passed"\n' > "$P/bin/site-audit"
pack 2 "  - { path: bin/site-audit, kind: bin, version: 1.5.0, sha256: $before }"
expect_exit 15 "$MJ" rules vendor update || exit 1
expect_grep "refused bin/site-audit: its sha256 is $(sum "$P/bin/site-audit"), not the $before version 1\\.5\\.0 pins" || exit 1
[ "$(sum "$TOOL")" = "$before" ] && expect_grep '^# version: 1$' "$F/MANIFEST" \
  || { echo "    a refused tool was written over the installed one"; exit 1; }

# ---------------------------------------------------------------- 3. a new version, pinned
pack 3 "  - { path: bin/site-audit, kind: bin, version: 1.5.0, sha256: $(sum "$P/bin/site-audit") }"
expect_exit 0 "$MJ" rules vendor update || exit 1
[ "$("$TOOL")" = "site-audit 1.5.0: 41 checks passed" ] || { echo "    the new version was not installed"; exit 1; }
expect_grep '	bin/site-audit	1\.5\.0$' "$F/MANIFEST" || exit 1

# ---------------------------------------------------------------- 4. a changed copy fails doctor
printf 'echo tampered\n' >> "$TOOL"
doctor || exit 1
[ "$DOC_RC" != 0 ] || { echo "    doctor exited $DOC_RC over an edited tool"; exit 1; }
expect_grep 'FAIL rules +\.ai/repo/rules/vendor/fleet — \.ai/repo/rules/vendor/fleet/bin/site-audit differs from its stamp' doctor.out || exit 1
expect_exit 0 "$MJ" rules vendor update --force || exit 1
chmod 0644 "$TOOL"
doctor || exit 1
[ "$DOC_RC" != 0 ] || { echo "    doctor exited $DOC_RC over a tool that cannot be executed"; exit 1; }
expect_grep 'FAIL rules +\.ai/repo/rules/vendor/fleet — \.ai/repo/rules/vendor/fleet/bin/site-audit is a tool and is not executable' doctor.out || exit 1
expect_exit 0 "$MJ" rules vendor update --force || exit 1
[ -x "$TOOL" ] || { echo "    the forced refresh left the tool non-executable"; exit 1; }

# ---------------------------------------------------------------- 5. a pin is a tool's, and complete
s="$(sum "$P/bin/site-audit")"
pack 4 "  - { path: bin/site-audit, kind: bin, sha256: $s }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "tool 'bin/site-audit' pins no version" || exit 1
pack 4 "  - { path: bin/site-audit, kind: bin, version: 1.5.0 }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "tool 'bin/site-audit' pins no sha256" || exit 1
pack 4 "  - { path: bin/site-audit, kind: rule, version: 1.5.0, sha256: $s }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "entry 'bin/site-audit' is not where a rule lives" || exit 1
cp "$P/rules/sites-are-audited.v1.md" "$P/rules/other.v1.md"
pack 4 "  - { path: rules/other.v1.md, kind: rule, sha256: $s }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "entry 'rules/other\\.v1\\.md' is a rule and pins a version or sha256, which only a tool \\(kind: bin\\) carries" || exit 1
pack 4 "  - { path: tools/site-audit, kind: bin, version: 1.5.0, sha256: $s }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "entry 'tools/site-audit' is not where a bin lives" || exit 1

# ---------------------------------------------------------------- 6. beside a kit, and a kind no reader knows
# a kit reaches a private tree without licence evidence; a public one would ask for it first
sed -i.bak 's/^  visibility: public$/  visibility: private/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
expect_grep '^  visibility: private$' .ai/repo/policy.yaml || exit 1
mkdir -p "$P/kits" && printf 'id: examplekit\ntitle: examplekit\n' > "$P/kits/examplekit.yaml"
pack 5 "  - { path: bin/site-audit, kind: bin, version: 1.5.0, sha256: $s }" "  - { path: kits/examplekit.yaml, kind: kit }"
expect_exit 0 "$MJ" rules vendor update || exit 1
[ -f "$F/kits/examplekit.yaml" ] || { echo "    the kit beside the tool was not installed"; exit 1; }
doctor || exit 1
expect_grep 'OK +rules +\.ai/repo/rules/vendor/fleet — every file matches its stamp \(fleet pack v5\); tools: site-audit 1\.5\.0' doctor.out || exit 1
pack 6 "  - { path: bin/site-audit, kind: tool, version: 1.5.0, sha256: $s }"
expect_exit 10 "$MJ" rules vendor update || exit 1
expect_grep "entry 'bin/site-audit' has kind 'tool' \\(rule \\| skill \\| kit \\| bin\\)" || exit 1
echo "ok: the fleet pack ships a tool pinned by version and checksum, installed executable and held by doctor"
