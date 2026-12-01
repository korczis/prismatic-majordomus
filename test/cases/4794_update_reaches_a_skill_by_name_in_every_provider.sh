# majordomus-covers: update
# majordomus-negative: update
# A workflow skill is reached by its name in every provider the policy names (I4823, intent
# exploration-closes-into-records#the-procedure-is-reached-by-name).
#
# `majordomus update` ends by writing one pointer per workflow skill of the layer, through the
# executable's `generate skills`, into the directory of each provider the policy's
# projections name: .claude/skills for Claude Code, .agents/skills for the others. What is
# proved, each in a fresh install:
#   1  init and update write the pointer of every active skill and no command's; the count of
#      .claude/skills directories is the count of active skills
#   2  a second update writes nothing: every pointer is unchanged, byte for byte
#   3  a policy naming Claude Code alone gets no .agents/skills, one naming only others no
#      .claude/skills
#   4  a hand-written file at a pointer's path is kept and named, and update still succeeds
#   5  --dry-run names the pointer it would create and writes nothing
#   6  without the executable, update says what it skipped; under a personal layer it writes
#      nothing into the project's directories and says why
#   7  any other exit is a `failed` line with the executable's own reason: an exit 10 under
#      --dry-run that names nothing to write is an error (an invalid policy exits 10 too), not
#      "nothing to do"; a write that failed half way is not called "nothing written"; and
#      update still exits 0; a run that left only its log is named by its last line. --help
#      says --dry-run lists only the skills already in the layer
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_BIN="$RB"

G() { git -c user.name=case -c user.email=case@example.invalid "$@"; }
# a skill of the fixture's own, so that the case does not depend on which skills a layer ships
add_skill() {
  mkdir -p "$1/.ai/repo/skills/sorting"
  cat > "$1/.ai/repo/skills/sorting/SKILL.md" <<'S'
---
schema: skill/v1
id: sorting
version: 1
title: Sorting
description: Sort a report before it is read.
status: active
tags: [t]
---
# Purpose

Sort.

# Procedure

1. Sort.

# Output

Sorted.
S
}
# keep only the projections whose provider matches the extended regular expression $2
keep_providers() {
  awk -v keep="$2" '
    /^projections:/ { inp = 1; print; next }
    inp && /^[^ ]/ { inp = 0; drop = 0 }
    inp && /^  - provider:/ { drop = ($3 !~ ("^(" keep ")$")) }
    !(inp && drop) { print }' "$1/.ai/repo/policy.yaml" > "$1/policy.new" \
    && mv "$1/policy.new" "$1/.ai/repo/policy.yaml"
}
fresh() { mkdir -p "$1" && G -C "$1" init -q . && ( cd "$1" && "$MJ" init >/dev/null ) && add_skill "$1"; }

# ------------------------------------------------------------------ 1 the pointers, once
"$MJ" init >/dev/null
add_skill .
expect_exit 0 "$MJ" update
expect_grep '^create \.claude/skills/sorting/SKILL\.md$'
expect_grep '^create \.agents/skills/sorting/SKILL\.md$'
expect_file .claude/skills/sorting/SKILL.md
expect_grep '\(\.\./\.\./\.\./\.ai/repo/skills/sorting/SKILL\.md\)' .claude/skills/sorting/SKILL.md
expect_grep '^name: sorting$' .agents/skills/sorting/SKILL.md
# a pointer per workflow skill, none per command or module
[ ! -e .claude/skills/intent ] || { echo "    a command's pointer was written: .claude/skills/intent"; exit 1; }
active="$(grep -l '^status: active' .ai/repo/skills/*/SKILL.md | wc -l | tr -d ' ')"
dirs="$(find .claude/skills -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')"
[ "$active" = "$dirs" ] || { echo "    $dirs pointer directories for $active active skill(s)"; ls .claude/skills; exit 1; }

# ------------------------------------------------------------------ 2 a second run writes nothing
sha_c="$(sha256_of_file .claude/skills/sorting/SKILL.md)"; sha_a="$(sha256_of_file .agents/skills/sorting/SKILL.md)"
expect_exit 0 "$MJ" update
expect_grep '^unchanged \.claude/skills/sorting/SKILL\.md$'
expect_grep '^unchanged \.agents/skills/sorting/SKILL\.md$'
expect_no_grep '^create '
[ "$(sha256_of_file .claude/skills/sorting/SKILL.md)" = "$sha_c" ] || { echo "    the second update rewrote the pointer"; exit 1; }
[ "$(sha256_of_file .agents/skills/sorting/SKILL.md)" = "$sha_a" ] || { echo "    the second update rewrote the shared pointer"; exit 1; }

# ------------------------------------------------------------------ 3 only the providers named
C="$T/claude-only"; fresh "$C"; keep_providers "$C" 'claude-code'
( cd "$C" && expect_exit 0 "$MJ" update ) || exit 1
[ -f "$C/.claude/skills/sorting/SKILL.md" ] || { echo "    Claude Code is named and got no pointer"; exit 1; }
[ ! -e "$C/.agents/skills" ] || { echo "    no other provider is named, and .agents/skills was written"; exit 1; }
A="$T/others-only"; fresh "$A"; keep_providers "$A" 'agents|gemini'
( cd "$A" && expect_exit 0 "$MJ" update ) || exit 1
[ -f "$A/.agents/skills/sorting/SKILL.md" ] || { echo "    the other providers are named and got no pointer"; exit 1; }
[ ! -e "$A/.claude/skills" ] || { echo "    Claude Code is not named, and .claude/skills was written"; exit 1; }

# ------------------------------------------------------------------ 4 a hand-written file is kept
mine=$'---\nname: sorting\ndescription: my own\n---\nmy own words\n'
printf '%s' "$mine" > .claude/skills/sorting/SKILL.md
expect_exit 0 "$MJ" update
expect_grep '^keep \.claude/skills/sorting/SKILL\.md — written by hand \(no generated banner\): /sorting reaches it, not \.ai/repo/skills/sorting/SKILL\.md'
[ "$(cat .claude/skills/sorting/SKILL.md)" = "$(printf '%s' "$mine")" ] || { echo "    the hand-written file was overwritten"; exit 1; }
rm .claude/skills/sorting/SKILL.md

# ------------------------------------------------------------------ 5 --dry-run writes nothing
expect_exit 0 "$MJ" update --dry-run
expect_grep '^create \.claude/skills/sorting/SKILL\.md$'
[ ! -e .claude/skills/sorting/SKILL.md ] || { echo "    --dry-run wrote the pointer"; exit 1; }

# ------------------------------------------------------------------ 6 what is skipped, and why
expect_exit 0 env MAJORDOMUS_BIN="$T/nowhere/majordomus" "$MJ" update
expect_grep '^skip workflow-skill pointers: the executable is not here \('"$T"'/nowhere/majordomus\)'
[ ! -e .claude/skills/sorting/SKILL.md ] || { echo "    a pointer was written without the executable"; exit 1; }
P="$T/personal"; mkdir -p "$P" && G -C "$P" init -q . && printf 'a project\n' > "$P/README.md" \
  && G -C "$P" add -A && G -C "$P" commit -qm first
( cd "$P" && "$MJ" init --personal >/dev/null 2>&1 ) && add_skill "$P"
( cd "$P" && expect_exit 0 "$MJ" update && expect_grep "^skip workflow-skill pointers: this layer is personal" ) || exit 1
[ ! -e "$P/.claude/skills" ] && [ ! -e "$P/.agents/skills" ] || { echo "    a personal layer wrote into the project's skill directories"; exit 1; }

# ------------------------------------------------------------------ 7 a failure says so, and why
# fixture executables: what the real one prints when the policy is invalid (10, no line on
# stdout), and when a write fails after it named its pointers (13)
F="$T/fixtures"; mkdir -p "$F"
cat > "$F/invalid-policy" <<'X'
#!/bin/sh
echo '2026-11-28T00:00:00.000000Z  INFO repository found' >&2
echo 'majordomus: policy .ai/repo/policy.yaml is invalid: unknown field `bogus`' >&2
exit 10
X
cat > "$F/half-written" <<'X'
#!/bin/sh
echo 'create .agents/skills/sorting/SKILL.md'
echo 'create .claude/skills/sorting/SKILL.md'
echo 'majordomus: io error at .claude/skills/sorting/SKILL.md: permission denied' >&2
exit 13
X
# a refusal that leaves only its progress log: the reason is the last line it wrote
cat > "$F/log-only" <<'X'
#!/bin/sh
echo '2026-11-28T00:00:00.000000Z  INFO repository found' >&2
echo '2026-11-28T00:00:01.000000Z ERROR the generation of this executable is not the tree'"'"'s' >&2
exit 15
X
chmod +x "$F/invalid-policy" "$F/half-written" "$F/log-only"
expect_exit 0 env MAJORDOMUS_BIN="$F/invalid-policy" "$MJ" update --dry-run
expect_grep '^failed workflow-skill pointers: majordomus-cli generate skills exited 10; nothing written'
expect_grep '^  majordomus: policy \.ai/repo/policy\.yaml is invalid: unknown field'
expect_no_grep 'INFO repository found'
expect_exit 0 env MAJORDOMUS_BIN="$F/half-written" "$MJ" update
expect_grep '^create \.claude/skills/sorting/SKILL\.md$'
expect_grep '^failed workflow-skill pointers: majordomus-cli generate skills exited 13; some of the pointers named above may not have been written'
expect_grep '^  majordomus: io error at \.claude/skills/sorting/SKILL\.md: permission denied$'
expect_no_grep 'nothing written'
expect_exit 0 env MAJORDOMUS_BIN="$F/log-only" "$MJ" update --dry-run
expect_grep '^failed workflow-skill pointers: majordomus-cli generate skills exited 15; nothing written'
expect_grep "^  2026-11-28T00:00:01\\.000000Z ERROR the generation of this executable is not the tree's$"
expect_no_grep 'INFO repository found'
expect_exit 0 "$MJ" update --help
expect_grep 'lists the pointers of the skills already in the layer'
