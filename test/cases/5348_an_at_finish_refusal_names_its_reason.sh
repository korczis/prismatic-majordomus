# majordomus-covers: finish
# majordomus-negative: finish
# An at-finish refusal names the reason its gate gave (I5223).
#
# A gate the CI model marks at-finish answers 0, 10 or anything else, and finish quotes one
# line of what it printed. Exits 0 and 12 have always quoted the last line. Exit 10 quoted
# only a line starting with FAIL, and a downstream adopter's done gate prints one line,
# `not yet: <reason>`, and no FAIL line: finish refused with "the published site is not a
# projection of the trunk: " and nothing after the colon, the one fact the worker needed.
#
#   prints `not yet: <reason>` only          REFUSED, the reason after the colon
#   prints a FAIL line and then an ok line   REFUSED, the FAIL line and never the ok line
#
# test/cases/275_publication_is_current.sh walks the rest of the three-way verdict.
. "$ROOT/test/lib.sh"
# The completion-gates validator runs beside this one at finish and refuses `completed` when
# it cannot read a verdict, so the fixture is handed a reader that can.
BIN="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_BIN="$BIN" MAJORDOMUS_SHARE="$ROOT/share"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5348.XXXXXX")"; trap 'rm -rf "$S"' EXIT
"$MJ" init >/dev/null; "$MJ" update >/dev/null
printf '# Objective\n\nx\n\n# Current State\n\nx\n\n# Next Action\n\nx\n' > "$S/note.md"

mkdir -p .ai/repo/ci scripts/ci lib
cat > scripts/ci/done <<'GATE'
#!/usr/bin/env bash
case "$(cat "${MJ5348_SAYS:?}")" in
  not-yet) echo "not yet: 1a2b3c4d5e6f is not on origin/main"; exit 10 ;;
  fail-then-ok)
    echo "FAIL  Pages serves 0f0f0f0f0f0f, which does not contain 1a2b3c4d5e6f"
    echo "ok    GitHub's own build of gh-pages did not error"
    exit 10 ;;
esac
GATE
chmod +x scripts/ci/done
says() { printf '%s\n' "$1" > "$S/says"; }
export MJ5348_SAYS="$S/says"

cat > .ai/repo/ci/gates.yaml <<'YAML'
version: 1
gates:
  - id: lint
    job: structure
    always: true
    runs: "true"
    summary: every script parses
  - id: done
    job: pages
    at-finish: true
    runs: scripts/ci/done
    summary: the head is on the trunk and the deployment serves it
classes:
  - id: src
    paths: [lib/**]
    gates: [lint]
YAML
sed -i.bak 's/^    - note_present$/    - note_present\n    - publication_current/' .ai/repo/policy.yaml
rm -f .ai/repo/policy.yaml.bak
grep -q '^    - publication_current$' .ai/repo/policy.yaml || {
  echo "    the fixture policy was not amended; finish_requires reads:"; sed -n '/finish_requires/,/^[a-z]/p' .ai/repo/policy.yaml; exit 1; }
echo 'a() { :; }' > lib/a.sh
git add -A >/dev/null && git commit -qm base

# --------------------------------------------------- no FAIL line: the last line is the reason
says not-yet
expect_exit 0 "$MJ" start "adopter work" --scope lib/
echo 'b() { :; }' >> lib/a.sh
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'FAIL gate +done'
expect_grep 'the published site is not a projection of the trunk: not yet: 1a2b3c4d5e6f is not on origin/main'
expect_no_grep 'not a projection of the trunk: *$'
expect_exit 0 "$MJ" finish --outcome blocked --note "$S/note.md"

# --------------------------------------------------- a FAIL line outranks the last line
# A gate that prints a verdict per check (this repository's pages-check does) ends on
# whichever check ran last, which may be one that passed; the reason is the failure.
says fail-then-ok
expect_exit 0 "$MJ" start "more adopter work" --scope lib/
echo 'c() { :; }' >> lib/a.sh
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -d .ai" --note "$S/note.md"
expect_grep 'not a projection of the trunk: FAIL  Pages serves 0f0f0f0f0f0f, which does not contain 1a2b3c4d5e6f'
expect_no_grep "not a projection of the trunk: ok "
exit 0
