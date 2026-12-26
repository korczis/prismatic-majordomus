# majordomus-covers: usecase rules
# majordomus-negative: rules
# claims: use-case-evidence
# A use-case scenario is recorded with the fleet pack off, so the evidence it records is the
# same on every machine (I4521). On 2026-10-30 a scenario recorded on the owner's
# workstation, which keeps a fleet pack, printed "fleet: pack v1 does not apply here", and the
# derived catalogue there differed from a runner's, which keeps none. mj_uc_run_one pins
# MAJORDOMUS_FLEET=off, and lib/fleet.sh reads that as no pack anywhere.
#
#   1  the pack is visible to the tool: init outside a scenario installs it
#   2  a scenario that runs init records byte-identical evidence (its step durations aside)
#      with no pack, with the pack under XDG_CONFIG_HOME and with MAJORDOMUS_FLEET_PACK naming it
#   3  with MAJORDOMUS_FLEET=off, `rules vendor update` writes nothing and names the pack path
#      it would read, and doctor reports no pack
. "$ROOT/test/lib.sh"

export XDG_CONFIG_HOME="$T/xdg"
unset MAJORDOMUS_FLEET MAJORDOMUS_FLEET_PACK MAJORDOMUS_VISIBILITY 2>/dev/null || true
P="$T/pack"
mkdir -p "$P/rules"
cat > "$P/rules/examplekit-use.v1.md" <<'R'
---
id: fleet.examplekit-use
version: 1
kind: rule
title: The UI is built on examplekit
description: Every user interface of the owner's repositories is built on examplekit.
statement: Build every user interface on examplekit, starting from its matching template.
status: active
class: advisory
depends_on: []
tags: [ui]
---

# The UI is built on examplekit

Start from the matching examplekit template; a UI that does not follow it is a defect.
R
# a pack that applies to every repository, the scenario's own among them
{ printf 'schema: ai-fleet-pack/v1\nversion: 1\n'
  printf 'applies_to:\n  remotes: []\n  paths: ["*"]\n'
  printf 'excludes: []\nentries:\n'
  printf '  - { path: rules/examplekit-use.v1.md, kind: rule }\n'
} > "$P/manifest.yaml"

# ---------------------------------------------------------------- 1. the pack is visible
mkdir seen && ( cd seen && git init -q . )
expect_exit 0 env MAJORDOMUS_FLEET_PACK="$P" "$MJ" --repo seen init || exit 1
expect_grep '^fleet: installed pack v1 into \.ai/repo/rules/vendor/fleet' || exit 1
[ -f seen/.ai/repo/rules/vendor/fleet/MANIFEST ] || { echo "    the visible pack was not installed"; exit 1; }
rm -rf seen

# ---------------------------------------------------------------- 2. byte-identical evidence
"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null && git commit -qm install
cat > .ai/repo/use-cases/adopt-the-layer.md <<'MD'
---
id: adopt-the-layer
kind: use-case
title: 'Adopt the layer in an empty repository'
summary: 'init writes the layer into a repository that has none.'
category: adoption
status: active
target: guaranteed
actors: [operator]
difficulty: basic
commands: [init]
doctrines: []
claims: []
responsibilities: []
applications: []
---

# Situation

A repository has no AI layer yet.

# Scenario

```yaml
setup: bare
given:
  - 'an empty git repository'
steps:
  - id: init
    run: ['init']
    note: 'the layer is written'
    expect:
      exit: 0
then:
  - 'the repository holds the layer'
```

# Outcome

The layer exists.
MD
git add -A >/dev/null && git commit -qm 'a use case that runs init'
EV=.ai/local/evidence/use-cases/adopt-the-layer.json
record() { # label, then env assignments
  local label="$1"; shift
  expect_exit 0 env "$@" "$MJ" usecase run adopt-the-layer || return 1
  [ -f "$EV" ] || { echo "    $label: no evidence written"; return 1; }
  # every byte but the measured duration, which is the machine's and not the scenario's
  jq -cS 'del(.steps[].timing)' "$EV" > "$T/ev.$label"
}
record none || exit 1
grep -q 'fleet' "$T/ev.none" && { echo "    the evidence names the fleet with no pack"; cat "$T/ev.none"; exit 1; }
mkdir -p "$XDG_CONFIG_HOME/majordomus" && cp -R "$P" "$XDG_CONFIG_HOME/majordomus/fleet"
record xdg || exit 1
rm -rf "$XDG_CONFIG_HOME/majordomus"
record pack MAJORDOMUS_FLEET_PACK="$P" || exit 1
for l in xdg pack; do
  cmp -s "$T/ev.none" "$T/ev.$l" \
    || { echo "    the evidence recorded with the pack ($l) differs:"; diff "$T/ev.none" "$T/ev.$l"; exit 1; }
done

# ---------------------------------------------------------------- 3. off: nothing written, path named
mkdir -p "$XDG_CONFIG_HOME/majordomus" && cp -R "$P" "$XDG_CONFIG_HOME/majordomus/fleet"
expect_exit 0 env MAJORDOMUS_FLEET=off "$MJ" rules vendor update || exit 1
expect_grep "^fleet: no pack at $XDG_CONFIG_HOME/majordomus/fleet; nothing to install$" || exit 1
[ ! -e .ai/repo/rules/vendor/fleet ] || { echo "    the pack was installed with MAJORDOMUS_FLEET=off"; exit 1; }
env MAJORDOMUS_FLEET=off "$MJ" doctor > doctor.out 2>&1 || true
LAST_OUT="$(cat doctor.out)"
expect_no_grep 'fleet pack' || exit 1
# the same doctor with the switch unset sees the pack this repository lacks
"$MJ" doctor > doctor.out 2>&1 || true
LAST_OUT="$(cat doctor.out)"
expect_grep 'the fleet pack is v1 and this repository holds none of it' || exit 1
exit 0
