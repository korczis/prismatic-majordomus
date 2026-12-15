# majordomus-covers: none
# The owner sees what was done (project.land-and-publish clause 10, the owner's policy of
# 2026-12-15: "dokud to neni pushed, deployed, nasazane, overene v browseru live, pokryto
# testy, tak neni hotovo, chci videt na vlastni oci, toto je policy from now on").
#
# A report that calls work done carries the live URL, the served commit read from production
# and a real-browser capture of the page against production. This case holds the places that
# say so, each of which a worker reads before reporting:
#
#   1  clause 10 of the rule, the reporting step of the integrator skill (6, Close the loop)
#      and the reporting step of the evolve skill (6, Tell everyone) each name all three:
#      "live URL", "served commit" read "from production", and "real-browser capture"
#   2  each also names the clause it carries out (the skills) or the owner's words (the rule)
#   3  a copy of any of the three files with any one of the three things removed is refused,
#      so the holds are not vacuous
. "$ROOT/test/lib.sh"

fail() { printf '    %s\n' "$*"; exit 1; }

RULE="$ROOT/.ai/repo/rules/project/land-and-publish.v1.md"
INTEGRATOR="$ROOT/.ai/repo/skills/integrator/SKILL.md"
EVOLVE="$ROOT/.ai/repo/skills/evolve/SKILL.md"

# names_all <file>: the file names the three things a done report carries
names_all() {
  local f="$1" what
  for what in 'live URL' 'served commit' 'from production' 'real-browser capture'; do
    grep -qF -- "$what" "$f" || { echo "    $f does not name '$what'"; return 1; }
  done
}

echo "  the rule and both skills name the live URL, the served commit and the capture"
for f in "$RULE" "$INTEGRATOR" "$EVOLVE"; do
  [ -f "$f" ] || fail "no file at $f"
  names_all "$f" || fail "a done report would not show the owner what it claims"
done

echo "  the rule quotes the owner, and each skill names the clause it carries out"
grep -qF 'chci videt na vlastni oci' "$RULE" || fail "clause 10 does not quote the owner's words"
grep -qF '10. **The owner sees it with their own eyes.**' "$RULE" || fail "clause 10 is gone"
for f in "$INTEGRATOR" "$EVOLVE"; do
  grep -qF '`project.land-and-publish`' "$f" || fail "$f does not name the rule it carries out"
  grep -qF 'clause 10' "$f" || fail "$f does not name clause 10"
done

echo "  a copy with any one of the three removed is refused"
for f in "$RULE" "$INTEGRATOR" "$EVOLVE"; do
  for what in 'live URL' 'served commit' 'real-browser capture'; do
    grep -vF -- "$what" "$f" > "$T/mutant"
    if names_all "$T/mutant" >/dev/null; then
      fail "removing '$what' from $f went unnoticed"
    fi
  done
done
