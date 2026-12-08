# majordomus-covers: usecase
# claims: use-case-evidence
# A nested use-case run executes inside the scenario repository. Its setup helpers still
# belong to Majordomus's distribution, so ROOT must not be rebound to that repository.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null
"$MJ" update >/dev/null
cp "$ROOT/.ai/repo/use-cases/add-a-use-case-and-prove-it.md" .ai/repo/use-cases/
git add -A >/dev/null && git commit -qm installed

expect_exit 0 "$MJ" usecase run add-a-use-case-and-prove-it
expect_grep '^add-a-use-case-and-prove-it +pass'
grep -q '"result":"pass"' .ai/local/evidence/use-cases/add-a-use-case-and-prove-it.json \
  || { echo "    nested scaffold scenario did not record passing evidence"; exit 1; }
