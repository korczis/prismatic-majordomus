# majordomus-covers: skills
# majordomus-skill: repo-review
# The skill `repo-review` names checks that a reviewer misses until a merge or a first real
# run pays for them: a digest of floating-point output recorded on one machine fails on
# another CPU; a gate with a fixture for one of its rule's two outcomes passes until the other
# one arrives; a rehearsal whose stand-in shares the code's wrong address passes; a failure
# reported without the other program's words names no cause; and a budget read with every
# range at its maximum passes the corner that exceeds it.
# Each check is pinned inside the section that must say it, so that deleting any one fails.
. "$ROOT/test/lib.sh"

SKILL="$ROOT/.ai/repo/skills/repo-review/SKILL.md"
[ -f "$SKILL" ] || { echo "    .ai/repo/skills/repo-review/SKILL.md is missing"; exit 1; }

section() { # <n>: the body of '## <n>. ...' up to the next level-one or level-two heading
  awk -v n="$1" '/^## [0-9]+\./ { on = ($2 == n "."); next } /^#{1,2} / { on = 0 } on' "$SKILL" \
    | tr -s '[:space:]' ' '
}
pin() { # <section> <text>...
  st="$1"; shift; body="$(section "$st")"
  [ -n "$body" ] || { echo "    the skill has no section $st"; exit 1; }
  for want in "$@"; do
    printf '%s\n' "$body" | grep -qF -- "$want" \
      || { echo "    section $st of the skill no longer says: $want"; exit 1; }
  done
}
grep -qF '## 4. Testing and evidence' "$SKILL" || { echo "    the skill has no section 4 heading"; exit 1; }
grep -qF '## 6. Performance' "$SKILL" || { echo "    the skill has no section 6 heading"; exit 1; }

# a digest over floating-point output is a fact about one CPU and its maths library
pin 4 'a digest recorded on one machine over floating-point output' \
  'it is a fact about that CPU and its maths library' \
  'compare within one run, or digest integer or quantised data'
# a gate over a rule with two outcomes needs a fixture for each
pin 4 'a gate over a rule with two outcomes that has a fixture for one of them only' \
  'so each branch gets a case'
# a rehearsal is made and read back by a route the code under test does not share
pin 4 'a rehearsal whose stand-in was made with the address, name or unit the code under test uses' \
  'one read-only call shows that the real target resolves'
# the other program's words travel with its failure
pin 4 "a tool that reports a failure of another program without that program's words" \
  'what may hold a secret is left out, every other line is shown'
# a budget is read where each control is most expensive, which can be its minimum
pin 6 'A budget is read where each control is most expensive, and that can be its minimum' \
  'a smaller cell, step or tile means more of them' \
  'reads both ends of every range and every option, on the slowest runner that runs it'
