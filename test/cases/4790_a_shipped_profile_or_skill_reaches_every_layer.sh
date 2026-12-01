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
# and trusts no stamp in another form: one it cannot read wholly as its own delivers nothing. A
# symlink at a destination is the layer's own. A refused update writes no shipped file, and a
# failed copy or stamp write leaves nothing written and says so. A stamped, unedited skill whose
# bytes are the ones the executable's distribution ships is proved by the tool in skills verify
# and in doctor; the same skill edited, or a skill a repository stamped for itself, owes its proof.
. "$ROOT/test/lib.sh"
# a section that fails while a directory is read-only leaves it so; the exit gives it back
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4790.XXXXXX")"; trap 'chmod -R u+w .ai "$S" 2>/dev/null; rm -rf "$S"' EXIT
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
staged="$(printf '%s\n' "$LAST_OUT" | sed -n 's/^generated .* from policy \([0-9a-f]*\);.*/\1/p')"
expect_grep "^shipped: kept \.ai/repo/profiles/debugging\.yaml \(the layer's own\)$"
[ -z "$(row .ai/repo/profiles/debugging.yaml)" ] || { echo "    update stamped a profile the layer already had"; cat "$STAMP"; exit 1; }
cmp -s "$SHIPPED_SK" "$SK" && [ "$(row "$SK")" = "$(sha "$SK")" ] && [ "$(row "$EX")" = "$(sha "$EX")" ] \
  || { echo "    update did not add and stamp the shipped profile and skill"; cat "$STAMP"; exit 1; }
# the projections were stamped with the policy that holds the new profile, in the same run: the
# profiles staged for the hash are the ones the delivery landed, so the next run hashes the same
expect_exit 0 "$MJ" update --dry-run
expect_no_grep '^(update|create) '
expect_no_grep '^shipped: (would|added|refreshed)'
expect_exit 0 "$MJ" update
landed="$(printf '%s\n' "$LAST_OUT" | sed -n 's/^generated .* from policy \([0-9a-f]*\);.*/\1/p')"
[ -n "$staged" ] && [ "$staged" = "$landed" ] \
  || { echo "    the staged profiles hashed to $staged, the delivered ones to $landed"; exit 1; }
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
# an adopter that upgraded the tool and has not run update yet: its copy is older than the one
# the tool now ships, and stays the tool's, with a warning that update takes the newer one;
# the verdict does not fail on the upgrade alone
if [ -n "$RB" ]; then
  expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$RB" skills verify
  expect_grep '^WARN stale +\.ai/repo/skills/brainstorm/SKILL\.md: the tool ships newer bytes; run majordomus update'
  expect_grep '^SHIPPED \.ai/repo/skills/brainstorm/SKILL\.md: proved by the tool$'
  expect_grep ' 0 failure\(s\)'
  expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$RB" skills status
  expect_grep '^brainstorm +active +shipped '
  LAST_OUT="$(MAJORDOMUS_SHARE="$S/share" "$MJ" doctor 2>&1)" || true
  expect_grep '^OK +skill +\.ai/repo/skills/brainstorm/SKILL\.md — proved by the tool'
  expect_grep '^WARN skill +\.ai/repo/skills/brainstorm/SKILL\.md — stale: the tool ships newer bytes; run majordomus update'
  expect_no_grep '^FAIL skill '
fi
expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$MJ" update
expect_grep "^shipped: refreshed $EX$"
expect_grep "^shipped: refreshed $SK$"
expect_grep "^shipped: kept \.ai/repo/profiles/debugging\.yaml \(the layer's own\)$"
cmp -s "$S/debugging.own" .ai/repo/profiles/debugging.yaml || { echo "    a later version overwrote a profile the layer already had"; exit 1; }
cmp -s "$S/share/skeleton/ai/repo/skills/brainstorm/SKILL.md" "$SK" && [ "$(row "$SK")" = "$(sha "$SK")" ] \
  && cmp -s "$S/share/skeleton/profiles/explore.yaml" "$EX" && [ "$(row "$EX")" = "$(sha "$EX")" ] \
  || { echo "    the refreshed copies are not the tool's newer bytes, stamped"; cat "$STAMP"; exit 1; }
commit "the refreshed copies"
MAJORDOMUS_SHARE="$S/share" proved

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
cp "$S/sk.good" "$SK"
expect_exit 0 env MAJORDOMUS_SHARE="$S/share" "$MJ" update
expect_grep "^shipped: refreshed $SK$"
commit "the edit undone, and the newer copy taken"
MAJORDOMUS_SHARE="$S/share" proved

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

# ---------------------------------------------------------------- a stamp not wholly ours delivers nothing
# a removed explore profile with no row would be added; over a stamp the reader cannot take
# wholly as its own, nothing is, the stamp is left byte for byte, and its rows survive
cp "$STAMP" "$S/stamp.good"
rm -f "$EX"
z="$(printf '0%.0s' $(seq 64))"
foreign() { # what the stamp is made into, and the reason update must give
  rm -rf "${STAMP:?}"; cp "$S/stamp.good" "$STAMP"; "$1"; cp "$STAMP" "$S/stamp.foreign"
  expect_exit 0 "$MJ" update
  expect_grep "^shipped: \.ai/repo/rules/vendor/shipped/MANIFEST is not a stamp this version wrote \($2\); no shipped profile or skill is added or refreshed until it is"
  expect_no_grep '^shipped: (added|refreshed)'
  [ ! -e "$EX" ] && cmp -s "$S/stamp.foreign" "$STAMP" || { echo "    update delivered over, or rewrote, a stamp it does not own ($2)"; exit 1; }
}
junk() { printf '%s\tlib/x.yaml\tprofile\tprofiles/x.yaml\n' "$z" >> "$STAMP"; }
fleet() { printf '%s\t.ai/repo/skills/fleet-x/SKILL.md\tskill\tai/repo/skills/fleet-x/SKILL.md\n' "$z" >> "$STAMP"; }
twice() { { cat "$S/stamp.good"; tail -n 1 "$S/stamp.good"; } > "$STAMP"; }
bom() { { printf '\357\273\277'; cat "$S/stamp.good"; } > "$STAMP"; }
other() { sed '1s/.*/# ai-fleet-stamp\/v1/' "$S/stamp.good" > "$STAMP"; }
empty() { : > "$STAMP"; }
foreign junk 'line [0-9]+ is not a row this version writes'
[ ! -e lib/x.yaml ] || { echo "    a foreign row wrote a file"; exit 1; }
foreign fleet 'line [0-9]+ is not a row this version writes'
[ ! -e .ai/repo/skills/fleet-x ] || { echo "    a fleet row wrote a file"; exit 1; }
foreign twice 'line [0-9]+ names .* a second time'
foreign bom 'its first line is not "# ai-shipped-stamp/v1"'
foreign other 'its first line is not "# ai-shipped-stamp/v1"'
foreign empty 'it is empty'
# init --extend over it adds nothing either, and names it
expect_exit 0 "$MJ" init --extend
expect_grep 'is not a stamp this version wrote \(it is empty\)'
[ ! -e "$EX" ] || { echo "    init --extend delivered over a stamp it does not own"; exit 1; }
# and the skill is not proved by the tool until the stamp is its own again
if [ -n "$RB" ]; then
  other
  expect_exit 10 "$RB" skills verify
  expect_grep "FAIL untested +\.ai/repo/skills/brainstorm/SKILL\.md"
fi
nonascii() { cp "$S/stamp.good" "$STAMP"; printf '# caf\303\251\n' >> "$STAMP"; }
foreign nonascii 'line [0-9]+ holds a byte that is not printable ASCII'
# a stamp that is a symlink, even to a stamp of the right form, or a directory, is not ours
cp "$S/stamp.good" "$S/stamp.kept"
for form in symlink directory; do
  rm -rf "${STAMP:?}"
  if [ "$form" = symlink ]; then ln -s "$S/stamp.good" "$STAMP"; else mkdir "$STAMP"; fi
  expect_exit 0 "$MJ" update
  expect_grep 'is not a stamp this version wrote \(it is not a regular file\)'
  expect_no_grep '^shipped: (added|refreshed)'
  [ ! -e "$EX" ] || { echo "    update delivered over a stamp that is a $form"; exit 1; }
  if [ "$form" = symlink ]; then [ -L "$STAMP" ] && cmp -s "$S/stamp.good" "$S/stamp.kept"; else [ -d "$STAMP" ]; fi \
    || { echo "    update replaced a stamp that is a $form"; exit 1; }
done
rm -rf "${STAMP:?}"; cp "$S/stamp.good" "$STAMP"
# a stamp saved with CRLF line ends is read as the one written with LF: its rows hold, so a
# removed file stays removed, and the add that follows rewrites it in its own form
sed 's/$/\r/' "$S/stamp.good" > "$STAMP"
rm -rf .ai/repo/skills/brainstorm
expect_exit 0 "$MJ" update
expect_no_grep 'is not a stamp this version wrote'
expect_grep "^shipped: $SK was removed after it was added"
expect_grep "^shipped: added $EX$"
[ ! -e "$SK" ] && ! grep -q "$(printf '\r')" "$STAMP" && [ -n "$(row "$EX")" ] \
  || { echo "    a CRLF stamp was not read as the delivery's own"; od -c "$STAMP" | head; exit 1; }
unrow "$SK"
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $SK$"
[ -z "$RB" ] || expect_exit 0 "$RB" skills verify

# ---------------------------------------------------------------- a symlink is the layer's own
unrow "$EX"; rm -f "$EX"; ln -s "$S/nowhere.yaml" "$EX"
unrow "$SK"; rm -rf .ai/repo/skills/brainstorm; mkdir -p "$S/elsewhere"; ln -s "$S/elsewhere" .ai/repo/skills/brainstorm
expect_exit 0 "$MJ" update
expect_grep "^shipped: kept $EX \(the layer's own\)$"
expect_grep "^shipped: kept $SK \(the layer's own\)$"
expect_no_grep '^shipped: (added|refreshed)'
[ -L "$EX" ] && [ "$(readlink "$EX")" = "$S/nowhere.yaml" ] && [ ! -e "$S/nowhere.yaml" ] \
  && [ -L .ai/repo/skills/brainstorm ] && [ ! -e "$S/elsewhere/SKILL.md" ] && [ -z "$(row "$EX")$(row "$SK")" ] \
  || { echo "    update wrote through or over a symlink"; ls -la "$EX" .ai/repo/skills; exit 1; }
rm -f "$EX" .ai/repo/skills/brainstorm
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $EX$"
expect_grep "^shipped: added $SK$"
commit "both delivered again"

# ---------------------------------------------------------------- a destination that cannot be read is the layer's own
chmod 000 "$SK"
if [ -r "$SK" ]; then echo "    (this account reads a file it may not: the unreadable half is skipped)"
else
  cp "$STAMP" "$S/stamp.before"
  expect_exit 0 "$MJ" update
  expect_grep "^shipped: kept $SK \(the layer's own\)$"
  cmp -s "$S/stamp.before" "$STAMP" || { echo "    an unreadable copy was judged, refreshed or restamped"; exit 1; }
fi
chmod 644 "$SK"
cmp -s "$SHIPPED_SK" "$SK" || { echo "    an unreadable copy was changed"; exit 1; }

# ---------------------------------------------------------------- a refused update writes nothing shipped
unrow "$EX"; rm -f "$EX"; cp "$STAMP" "$S/stamp.before"
printf 'a hand edit\n' >> AGENTS.md
expect_exit 15 "$MJ" update
expect_grep 'REFUSE projection +AGENTS\.md'
expect_no_grep '^shipped: (added|refreshed)'
[ ! -e "$EX" ] && cmp -s "$S/stamp.before" "$STAMP" || { echo "    a refused update wrote a shipped file or its row"; exit 1; }
git checkout -q -- AGENTS.md

# ---------------------------------------------------------------- a failed copy or stamp write leaves nothing written
writable() { touch "$1/.probe" 2>/dev/null && rm -f "$1/.probe"; }
no_tmp() { [ -z "$(find .ai -name '*.mj-tmp' -o -name '*.mj-old' | head -n 1)" ] || { echo "    a staged file was left behind"; find .ai -name '*.mj-*'; exit 1; }; }
unrow "$SK"; rm -rf .ai/repo/skills/brainstorm; cp "$STAMP" "$S/stamp.before"; cp AGENTS.md "$S/agents.before"
chmod 555 .ai/repo/skills
if writable .ai/repo/skills; then echo "    (this account writes into a read-only directory: the failed-write halves are skipped)"
else
  # the skill cannot be written: the profile staged before it is taken back, no row is written
  expect_exit 13 "$MJ" update
  expect_grep "shipped: cannot write $SK; nothing shipped was written"
  expect_no_grep '^shipped: added'
  [ ! -e "$EX" ] && [ ! -e "$SK" ] && cmp -s "$S/stamp.before" "$STAMP" && cmp -s "$S/agents.before" AGENTS.md \
    || { echo "    a failed copy left a file, a row or a projection behind"; exit 1; }
  no_tmp
  chmod 755 .ai/repo/skills
  # the stamp cannot be written: every file staged for it is taken back
  chmod 555 .ai/repo/rules/vendor/shipped
  expect_exit 13 "$MJ" update
  expect_grep "shipped: cannot write $STAMP; nothing shipped was written"
  [ ! -e "$EX" ] && [ ! -e "$SK" ] && cmp -s "$S/stamp.before" "$STAMP" \
    || { echo "    a failed stamp write left a file without its row"; exit 1; }
  no_tmp
  chmod 755 .ai/repo/rules/vendor/shipped
  # a shipped file this distribution cannot read: nothing is planned on an empty hash
  cp -R "$ROOT/share" "$S/unreadable"; chmod 000 "$S/unreadable/skeleton/profiles/explore.yaml"
  expect_exit 13 env MAJORDOMUS_SHARE="$S/unreadable" "$MJ" update
  expect_grep "shipped: cannot read .*/skeleton/profiles/explore\.yaml, which this distribution ships"
  [ ! -e "$EX" ] && cmp -s "$S/stamp.before" "$STAMP" || { echo "    an unreadable shipped file was planned"; exit 1; }
  chmod 644 "$S/unreadable/skeleton/profiles/explore.yaml"
fi
chmod 755 .ai/repo/skills .ai/repo/rules/vendor/shipped
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $EX$"
expect_grep "^shipped: added $SK$"
no_tmp
# delivered as before, byte for byte: the tree is the one committed before the refusals
[ -z "$(git status --porcelain)" ] || { echo "    the layer is not as it was before the failed writes:"; git status --porcelain; exit 1; }

# ---------------------------------------------------------------- a rename failing mid-landing puts back what landed
# mv is reached through PATH, so a shim placed first refuses the one rename whose destination
# ends as named, once (a marker says it has), and hands every other to the real mv: the
# put-back renames it then makes are its own and pass
mkdir -p "$S/shim"
cat > "$S/shim/mv" <<'SHIM'
#!/bin/sh
for last in "$@"; do :; done
if [ ! -e "$MJ_MV_ONCE" ]; then
  case "$last" in *"$MJ_MV_REFUSE") : > "$MJ_MV_ONCE"; echo "mv: refused by the case's shim: $last" >&2; exit 1 ;; esac
elif [ -n "${MJ_MV_THEN:-}" ] && [ ! -e "$MJ_MV_ONCE.then" ]; then
  case "$last" in *"$MJ_MV_THEN") : > "$MJ_MV_ONCE.then"; echo "mv: refused by the case's shim: $last" >&2; exit 1 ;; esac
fi
exec /bin/mv "$@"
SHIM
cat > "$S/shim/cp" <<'SHIM'
#!/bin/sh
for last in "$@"; do :; done
if [ -n "${MJ_CP_SPOIL:-}" ] && [ ! -e "$MJ_CP_ONCE" ]; then
  case "$last" in *"$MJ_CP_SPOIL")
    : > "$MJ_CP_ONCE"
    if [ "$MJ_CP_HOW" = partial ]; then printf 'half a cop' > "$last"; echo "cp: failed by the case's shim" >&2; exit 1; fi
    printf 'other bytes than the tool ships\n' > "$last"; exit 0 ;;
  esac
fi
exec /bin/cp "$@"
SHIM
chmod +x "$S/shim/mv" "$S/shim/cp"
landing_fails() { # suffix of the destination the shim refuses, the share, the path update must name
  rm -f "$S/mv.once"
  expect_exit 13 env MJ_MV_REFUSE="$1" MJ_MV_ONCE="$S/mv.once" PATH="$S/shim:$PATH" MAJORDOMUS_SHARE="$2" "$MJ" update
  [ -e "$S/mv.once" ] || { echo "    the shim never saw a rename to *$1"; exit 1; }
  expect_grep "shipped: cannot replace $3; nothing shipped was written"
  expect_no_grep '^shipped: (added|refreshed)'
  cmp -s "$S/stamp.before" "$STAMP" || { echo "    a failed landing wrote a row"; exit 1; }
  no_tmp
}
# two adds, and the second cannot land: the first is taken away again
unrow "$EX"; unrow "$SK"; rm -f "$EX" "$SK"; cp "$STAMP" "$S/stamp.before"
landing_fails "/$SK" "$ROOT/share" "$SK"
[ ! -e "$EX" ] && [ ! -e "$SK" ] || { echo "    a file that landed before the failure was left"; exit 1; }
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $SK$"
# two refreshes (the later share's copies), and the second cannot land: the first is put back
# byte for byte, and so is the second, already moved aside
cp "$EX" "$S/ex.before"; cp "$SK" "$S/sk.before"; cp "$STAMP" "$S/stamp.before"
landing_fails "/$SK" "$S/share" "$SK"
cmp -s "$S/ex.before" "$EX" && cmp -s "$S/sk.before" "$SK" \
  || { echo "    a refresh was not put back when the next file could not land"; exit 1; }
# the second cannot even be moved aside: the first is put back, the second never moved
landing_fails "/$SK.mj-old" "$S/share" "$SK"
cmp -s "$S/ex.before" "$EX" && cmp -s "$S/sk.before" "$SK" \
  || { echo "    a refresh was not put back when the next file could not be moved aside"; exit 1; }
# every file landed and the stamp cannot: both are put back
landing_fails "/$STAMP" "$S/share" "$STAMP"
cmp -s "$S/ex.before" "$EX" && cmp -s "$S/sk.before" "$SK" \
  || { echo "    the files that landed were not put back when the stamp could not"; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "    the layer is not as it was before the failed landings:"; git status --porcelain; exit 1; }

# a put-back that fails too is named, and every other put-back is still made: the landing of
# the second refresh is refused, then the putting back of the first; update exits 13 naming the
# one it could not put back, which keeps its previous bytes beside it as .mj-old
rm -f "$S/mv.once" "$S/mv.once.then"
expect_exit 13 env MJ_MV_REFUSE="/$SK" MJ_MV_THEN="/$EX" MJ_MV_ONCE="$S/mv.once" PATH="$S/shim:$PATH" \
  MAJORDOMUS_SHARE="$S/share" "$MJ" update
[ -e "$S/mv.once.then" ] || { echo "    the shim never refused the put-back"; exit 1; }
expect_grep "shipped: cannot replace $SK; could not put back: $EX "
cmp -s "$S/ex.before" "$EX.mj-old" && cmp -s "$S/sk.before" "$SK" && cmp -s "$S/stamp.before" "$STAMP" \
  || { echo "    a failed put-back stopped the others, or lost the previous bytes"; exit 1; }
mv "$EX.mj-old" "$EX"; no_tmp

# ---------------------------------------------------------------- a failed copy cleans up after itself
spoil() { # suffix of the copy the shim spoils, how (partial | other), the message update must give
  rm -f "$S/cp.once"
  expect_exit 13 env MJ_CP_SPOIL="$1" MJ_CP_HOW="$2" MJ_CP_ONCE="$S/cp.once" PATH="$S/shim:$PATH" "$MJ" update
  [ -e "$S/cp.once" ] || { echo "    the shim never saw a copy to *$1"; exit 1; }
  expect_grep "shipped: $3; nothing shipped was written"
  cmp -s "$S/stamp.before" "$STAMP" || { echo "    a spoiled copy wrote a row"; exit 1; }
  no_tmp
}
# a copy that fails half written, into a directory this delivery made: both go
unrow "$SK"; rm -rf .ai/repo/skills/brainstorm; cp "$STAMP" "$S/stamp.before"
spoil "/$SK.mj-tmp" partial "cannot write $SK"
[ ! -e .ai/repo/skills/brainstorm ] || { echo "    the directory the failed copy was made for was left"; ls -la .ai/repo/skills/brainstorm; exit 1; }
# a copy that succeeds with other bytes than the tool ships is refused, and goes
spoil "/$SK.mj-tmp" other "the copy written at $SK does not hold the bytes the tool ships"
[ ! -e .ai/repo/skills/brainstorm ] || { echo "    a refused copy's directory was left"; exit 1; }
# the row of a staged copy cannot be recorded
rm -f "$S/mv.once"
expect_exit 13 env MJ_MV_REFUSE="/rows" MJ_MV_ONCE="$S/mv.once" PATH="$S/shim:$PATH" "$MJ" update
expect_grep "shipped: cannot record $SK; nothing shipped was written"
[ ! -e .ai/repo/skills/brainstorm ] && cmp -s "$S/stamp.before" "$STAMP" || { echo "    an unrecorded copy was left"; exit 1; }
no_tmp
expect_exit 0 "$MJ" update
expect_grep "^shipped: added $SK$"
[ -z "$(git status --porcelain)" ] || { echo "    the layer is not as it was before the failed copies:"; git status --porcelain; exit 1; }

# ---------------------------------------------------------------- a repository cannot certify its own skill
# a row of the delivery's form for a skill the distribution does not ship proves nothing
if [ -n "$RB" ]; then
  mkdir -p .ai/repo/skills/mine
  printf -- '---\nschema: skill/v1\nid: mine\nversion: 1\ntitle: Mine\ndescription: A procedure of this repository alone.\nstatus: active\n---\n# Purpose\n\nWhy.\n\n# Procedure\n\n1. Do it.\n\n# Output\n\nA report.\n' \
    > .ai/repo/skills/mine/SKILL.md
  printf '%s\t.ai/repo/skills/mine/SKILL.md\tskill\tai/repo/skills/mine/SKILL.md\n' "$(sha .ai/repo/skills/mine/SKILL.md)" >> "$STAMP"
  commit "a skill stamped by the repository itself"
  expect_exit 10 "$RB" skills verify
  expect_grep "FAIL untested +\.ai/repo/skills/mine/SKILL\.md"
  expect_grep '^SHIPPED \.ai/repo/skills/brainstorm/SKILL\.md: proved by the tool$'
  expect_no_grep '^SHIPPED \.ai/repo/skills/mine/'
fi
