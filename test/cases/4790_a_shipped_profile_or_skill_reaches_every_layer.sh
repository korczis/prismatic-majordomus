# majordomus-covers: init update skills
# majordomus-negative: update skills doctor
# majordomus-skill: brainstorm
# A profile or skill the tool ships reaches every layer (I4820, intent
# exploration-closes-into-records#every-layer-receives-it; the owner's answer of 2026-11-28).
# init seeds share/skeleton/profiles/*.yaml and share/skeleton/ai/repo/skills/<id>/SKILL.md and
# stamps each in .ai/repo/rules/vendor/shipped/MANIFEST; update adds one where the layer has no
# file of that name, refreshes a copy whose bytes still match its row, keeps and names every
# other file of that name (one the layer had before is its own even when its bytes are the tool's,
# and is never stamped), never adds again a stamped file that was removed until its row goes,
# and trusts no row in another form. A stamped, unedited skill is proved by the tool in the
# executable's skills verify and in doctor; the same skill edited owes its proof again.
. "$ROOT/test/lib.sh"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4790.XXXXXX")"; trap 'rm -rf "$S"' EXIT
MAJORDOMUS_FLEET=off; export MAJORDOMUS_FLEET
STAMP=.ai/repo/rules/vendor/shipped/MANIFEST
SK=.ai/repo/skills/brainstorm/SKILL.md
EX=.ai/repo/profiles/explore.yaml
SHIPPED_SK="$ROOT/share/skeleton/ai/repo/skills/brainstorm/SKILL.md"
sha() { mj_sha256sum "$1" | awk '{ print $1 }'; }
row() { p="$1" awk -F'\t' '$2 == ENVIRON["p"] { print $1 }' "$STAMP"; }
unrow() { p="$1" awk -F'\t' '$2 != ENVIRON["p"]' "$STAMP" > "$S/stamp" && mv "$S/stamp" "$STAMP"; }
snapshot() { # every file of the layer and every bootstrap, with its hash
  find .ai AGENTS.md CLAUDE.md GEMINI.md -type f -not -path '.ai/local/*' 2>/dev/null | LC_ALL=C sort \
    | while IFS= read -r f; do printf '%s %s\n' "$(sha "$f")" "$f"; done
}
commit() { git add -A >/dev/null; git commit -qm "$1" >/dev/null; }
# the proof halves need the executable and jq (doctor reads the verdict with it); without them
# they are skipped and said so, as the other Rust cases do
RB="$(rust_bin)" || rc=$?
[ -n "${RB:-}" ] || [ "${rc:-0}" = 3 ] || exit 1
command -v jq >/dev/null || RB=""
if [ -n "${RB:-}" ]; then
  MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
  MAJORDOMUS_BIN="$RB"; export MAJORDOMUS_BIN
else echo "    (no executable or no jq: the proof halves are skipped)"; fi
proved() { # the brainstorm skill in this layer is proved by the tool, in both verdicts
  [ -n "$RB" ] || return 0
  expect_exit 0 "$RB" skills verify
  expect_grep '^SHIPPED \.ai/repo/skills/brainstorm/SKILL\.md: proved by the tool$'
  expect_grep ' 0 failure\(s\)'
  expect_exit 0 "$RB" skills status
  expect_grep '^brainstorm +active +shipped '
  expect_exit 0 "$RB" skills explain brainstorm
  expect_grep 'shipped +proved by the tool: \.ai/repo/rules/vendor/shipped/MANIFEST lists it with these bytes'
  LAST_OUT="$("$MJ" doctor 2>&1)" || true
  expect_grep '^OK +skill +\.ai/repo/skills/brainstorm/SKILL\.md — proved by the tool'
  expect_no_grep '^FAIL skill '
}

# ---------------------------------------------------------------- a fresh init seeds and stamps
expect_exit 0 "$MJ" init
expect_grep '\.ai/repo/skills/brainstorm/SKILL\.md'
expect_grep '\.ai/repo/rules/vendor/shipped/MANIFEST'
cmp -s "$SHIPPED_SK" "$SK" || { echo "    init did not seed the brainstorm skill the tool ships"; exit 1; }
[ "$(head -n 1 "$STAMP")" = '# ai-shipped-stamp/v1' ] || { echo "    the stamp has no ai-shipped-stamp/v1 header"; cat "$STAMP"; exit 1; }
[ "$(row "$SK")" = "$(sha "$SK")" ] || { echo "    the stamp does not name the skill's bytes"; cat "$STAMP"; exit 1; }
for f in "$ROOT"/share/skeleton/profiles/*.yaml; do
  p=".ai/repo/profiles/${f##*/}"
  cmp -s "$f" "$p" && [ "$(row "$p")" = "$(sha "$p")" ] || { echo "    $p is not the stamped copy of the shipped profile"; exit 1; }
done
grep -q '^    - id: exploration$' .ai/repo/policy.yaml || { echo "    the seeded policy declares no exploration exemption class"; exit 1; }
# everything is already here and stamped: update has nothing to say about it
expect_exit 0 "$MJ" update
expect_no_grep '^shipped: '
commit "a fresh install"
proved

# ---------------------------------------------------------------- a layer initialised before the tool shipped them
# the tool of October shipped neither: its share is this one without them, and it wrote no stamp
cp -R "$ROOT/share" "$S/october"
rm -rf "$S/october/skeleton/profiles/explore.yaml" "$S/october/skeleton/ai/repo/skills/brainstorm"
rm -rf "$EX" .ai/repo/skills/brainstorm
MAJORDOMUS_SHARE="$S/october" "$MJ" update >/dev/null
rm -rf .ai/repo/rules/vendor/shipped
commit "a layer that never received explore or brainstorm"
before="$(git status --porcelain)"
expect_exit 0 "$MJ" update --dry-run
expect_grep "^shipped: would add $EX$"
expect_grep "^shipped: would add $SK$"
# the profiles the layer already had are its own, even with the tool's bytes: kept, never stamped
expect_grep "^shipped: kept \.ai/repo/profiles/debugging\.yaml \(the layer's own\)$"
# the dry run hashes the profiles the real run will have, so it says the bootstraps change
expect_grep '^update AGENTS\.md$'
expect_exit 0 "$MJ" update --diff AGENTS.md
expect_no_grep '^shipped: '
[ "$(git status --porcelain)" = "$before" ] && [ ! -e "$EX" ] && [ ! -e "$STAMP" ] \
  || { echo "    a dry run or a diff wrote something"; git status --porcelain; exit 1; }
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $EX$"
expect_grep "^shipped: added $SK$"
expect_grep "^shipped: kept \.ai/repo/profiles/debugging\.yaml \(the layer's own\)$"
[ -z "$(row .ai/repo/profiles/debugging.yaml)" ] || { echo "    update stamped a profile the layer already had"; cat "$STAMP"; exit 1; }
cmp -s "$SHIPPED_SK" "$SK" && [ "$(row "$SK")" = "$(sha "$SK")" ] && [ "$(row "$EX")" = "$(sha "$EX")" ] \
  || { echo "    update did not add and stamp the shipped profile and skill"; cat "$STAMP"; exit 1; }
# the projections were stamped with the policy that holds the new profile, in the same run
expect_exit 0 "$MJ" update --dry-run
expect_no_grep '^(update|create) '
expect_no_grep '^shipped: (would|added|refreshed)'
commit "the update that delivered them"
proved

# ---------------------------------------------------------------- a second update writes nothing
snapshot > "$S/before"
expect_exit 0 "$MJ" update
expect_no_grep '^shipped: (added|refreshed)'
snapshot > "$S/after"
cmp -s "$S/before" "$S/after" || { echo "    a second update changed the layer:"; diff "$S/before" "$S/after"; exit 1; }

# ---------------------------------------------------------------- a later version of the tool's copy
cp -R "$ROOT/share" "$S/share"
printf '# a later version of the profile\n' >> "$S/share/skeleton/profiles/explore.yaml"
printf '\nA later sentence of the procedure.\n' >> "$S/share/skeleton/ai/repo/skills/brainstorm/SKILL.md"
# and a later version of a profile the layer had before anything was delivered: its own, untouched
printf '# a later version of the profile\n' >> "$S/share/skeleton/profiles/debugging.yaml"
cp .ai/repo/profiles/debugging.yaml "$S/debugging.own"
expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$MJ" update
expect_grep "^shipped: refreshed $EX$"
expect_grep "^shipped: refreshed $SK$"
expect_grep "^shipped: kept \.ai/repo/profiles/debugging\.yaml \(the layer's own\)$"
cmp -s "$S/debugging.own" .ai/repo/profiles/debugging.yaml || { echo "    a later version overwrote a profile the layer already had"; exit 1; }
cmp -s "$S/share/skeleton/ai/repo/skills/brainstorm/SKILL.md" "$SK" && [ "$(row "$SK")" = "$(sha "$SK")" ] \
  && cmp -s "$S/share/skeleton/profiles/explore.yaml" "$EX" && [ "$(row "$EX")" = "$(sha "$EX")" ] \
  || { echo "    the refreshed copies are not the tool's newer bytes, stamped"; cat "$STAMP"; exit 1; }
commit "the refreshed copies"
proved

# ---------------------------------------------------------------- an edited copy is kept, and owes its proof
cp "$SK" "$S/sk.good"
printf '\nA local addition.\n' >> "$SK"; cp "$SK" "$S/sk.edited"
printf '\nAn even later sentence.\n' >> "$S/share/skeleton/ai/repo/skills/brainstorm/SKILL.md"
expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$MJ" update
expect_grep "^shipped: kept $SK \(edited since it was added\)$"
cmp -s "$S/sk.edited" "$SK" || { echo "    update replaced an edited copy"; exit 1; }
commit "a local edit"
if [ -n "$RB" ]; then
  expect_exit 10 "$RB" skills verify
  expect_grep "FAIL untested +\.ai/repo/skills/brainstorm/SKILL\.md"
  expect_no_grep '^SHIPPED '
  LAST_OUT="$("$MJ" doctor 2>&1)" || true
  expect_grep '^FAIL skill +\.ai/repo/skills/brainstorm/SKILL\.md — untested'
fi
cp "$S/sk.good" "$SK"; commit "the edit undone"
proved

# ---------------------------------------------------------------- a same-named file of the layer's own
unrow "$EX"
sed 's/^effort: .*/effort: low/' "$EX" > "$S/own" && mv "$S/own" "$EX"; cp "$EX" "$S/own"
expect_exit 0 "$MJ" update
expect_grep "^shipped: kept $EX \(the layer's own\)$"
cmp -s "$S/own" "$EX" && [ -z "$(row "$EX")" ] || { echo "    update replaced or stamped the layer's own profile"; exit 1; }
# the bytes the tool ships, without a row, are still the layer's own: kept, never stamped, and a
# later version of the tool's copy does not touch them
cp "$ROOT/share/skeleton/profiles/explore.yaml" "$EX"
expect_exit 0 "$MJ" update
expect_grep "^shipped: kept $EX \(the layer's own\)$"
expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$MJ" update
expect_grep "^shipped: kept $EX \(the layer's own\)$"
cmp -s "$ROOT/share/skeleton/profiles/explore.yaml" "$EX" && [ -z "$(row "$EX")" ] \
  || { echo "    the layer's own copy of the tool's bytes was stamped or replaced"; exit 1; }

# ---------------------------------------------------------------- removed after it was added
rm -rf .ai/repo/skills/brainstorm
expect_exit 0 "$MJ" update
expect_grep "^shipped: $SK was removed after it was added; delete its row in $STAMP to take it again$"
[ ! -e "$SK" ] || { echo "    update added again a skill the layer removed"; exit 1; }
expect_exit 0 "$MJ" init --extend
[ ! -e "$SK" ] || { echo "    init --extend added again a skill the layer removed"; exit 1; }
unrow "$SK"
expect_exit 0 "$MJ" init --extend
expect_grep "$SK"
expect_no_grep "$STAMP"
cmp -s "$SHIPPED_SK" "$SK" && [ "$(row "$SK")" = "$(sha "$SK")" ] || { echo "    init --extend did not add and stamp the skill once its row went"; exit 1; }

# ---------------------------------------------------------------- a row is data, never a path to trust
z="$(printf '0%.0s' $(seq 64))"
printf '%s\tlib/x.yaml\tprofile\tprofiles/x.yaml\n%s\t.ai/repo/skills/fleet-x/SKILL.md\tskill\tai/repo/skills/fleet-x/SKILL.md\n' "$z" "$z" >> "$STAMP"
expect_exit 0 "$MJ" update
expect_no_grep 'lib/x|fleet-x|^shipped: (would|added|refreshed)'
[ ! -e lib/x.yaml ] && [ ! -e .ai/repo/skills/fleet-x ] || { echo "    a foreign row wrote a file"; exit 1; }
# a stamp in another form proves nothing: every file is the layer's own, nothing is written, and
# the skill is not proved by the tool until the stamp is its own again
cp "$STAMP" "$S/stamp.good"
sed '1s/.*/# ai-fleet-stamp\/v1/' "$STAMP" > "$S/stamp" && mv "$S/stamp" "$STAMP"; cp "$STAMP" "$S/stamp.foreign"
expect_exit 0 "$MJ" update
expect_grep "^shipped: kept $SK \(the layer's own\)$"
expect_no_grep '^shipped: (added|refreshed)'
cmp -s "$S/stamp.foreign" "$STAMP" || { echo "    update rewrote a stamp in another form"; exit 1; }
if [ -n "$RB" ]; then
  expect_exit 10 "$RB" skills verify
  expect_grep "FAIL untested +\.ai/repo/skills/brainstorm/SKILL\.md"
  cp "$S/stamp.good" "$STAMP"
  expect_exit 0 "$RB" skills verify
fi
