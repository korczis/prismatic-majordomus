# majordomus-covers: start check finish context
# majordomus-negative: start check finish
# An explore task changes no source (I4821, intent exploration-closes-into-records,
# criterion a-brainstorm-builds-nothing).
#
# The explore profile declares verification.writes: records. What is proved, in a fresh install:
#   1  start refuses a scope entry outside the record sections (the manifest's project, adrs and
#      sessions), the rest of .ai/ included, and names the entry and the way out; containment
#      is one way, so .ai itself is refused and a path inside a section is accepted
#   2  context tells the worker the constraint
#   3  check and finish --outcome completed refuse every touched path outside the record
#      sections, .ai/repo/policy.yaml as well as source, one finding per path, with the way
#      out; partial closes with the paths named (an intent the task wrote is its tracked
#      record, which every explore finish asks for, I4824; case 4788 holds that)
#   4  a merge=derived projection beside a record is admitted, as under any scope
#   5  a misspelt value restricts; a section the manifest does not declare is no record section
#   6  a profile without the key is judged as before (routine: a policy edit is the layer's, a
#      changed file asks for a verify command)
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null
"$MJ" update >/dev/null
# the installed layer is committed, so that what a task writes is the task's own change
git add -A >/dev/null 2>&1; git commit -qm "the installed layer" >/dev/null 2>&1 || true
note() { printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover >/dev/null; }
close() { printf '# Objective\no\n\n# Current State\ns\n\n# Next Action\nn\n' | "$MJ" handover --close >/dev/null; }
SECTIONS='\(\.ai/repo/project, \.ai/repo/adrs, \.ai/repo/sessions\)'
RECORDS_ONLY='profile explore writes records only \(verification\.writes: records\)'

# 1: the help says it; a scope outside the record sections is refused, naming the entry
expect_exit 0 "$MJ" start --help
expect_grep 'verification\.writes: records \(explore\)'
expect_exit 15 "$MJ" start "which cache" --scope lib --profile explore
expect_grep "scope entry 'lib' is outside the record sections $SECTIONS: $RECORDS_ONLY"
expect_grep 'implement it under its own profile: majordomus start "<task>" --profile implementation --scope <paths>'
expect_exit 12 "$MJ" check
expect_grep 'no active task'
# the rest of the layer is not a record
expect_exit 15 "$MJ" start "which cache" --scope .ai/repo/project,.ai/repo/policy.yaml --profile explore
expect_grep "scope entry '\.ai/repo/policy\.yaml' is outside the record sections"
# a directory holding the sections holds the policy too
expect_exit 15 "$MJ" start "which cache" --scope .ai --profile explore
expect_grep "scope entry '\.ai' is outside the record sections"
# every section, and a path inside one, is a scope an explore task may take
expect_exit 0 "$MJ" start "which cache" --scope .ai/repo/adrs,.ai/repo/sessions,.ai/repo/project/issues --profile explore
expect_grep 'profile=explore  scope=\.ai/repo/adrs,\.ai/repo/sessions,\.ai/repo/project/issues'

# 2: the worker is told
expect_exit 0 "$MJ" context
expect_grep 'decision record, writes records only \(verification\.writes: records\)'
close

# 3: a policy edit and a source file refuse completed, each once; the record does not
expect_exit 0 "$MJ" start "how to shard" --scope .ai/repo/project --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
mkdir -p .ai/repo/project/intents
printf 'id: shard-by-tenant\n' > .ai/repo/project/intents/shard-by-tenant.yaml
printf '# a note\n' >> .ai/repo/policy.yaml
printf 'x\n' > src.txt
expect_exit 10 "$MJ" check --rule majordomus.scope-integrity
expect_grep "FAIL scope +\.ai/repo/policy\.yaml — outside the record sections $SECTIONS: $RECORDS_ONLY"
expect_grep "FAIL scope +src\.txt — outside the record sections"
expect_no_grep 'src\.txt — outside claimed scope'
expect_no_grep 'shard-by-tenant\.yaml'
expect_grep 'INFO scope .* profile explore changes no source: finish --outcome partial, naming what changed, then implement it under its own profile'
expect_no_grep 'if the work grew'
# watch judges it too: its context-builder check loads the profile in a subshell, which must
# not remove the task's profile from under the scope doctrine that runs after it
LAST_OUT="$("$MJ" watch 2>&1)" || true
expect_grep "scope +\.ai/repo/policy\.yaml — outside the record sections $SECTIONS: $RECORDS_ONLY"
expect_no_grep "can't open file"
expect_exit 0 "$MJ" decision add "shard by tenant" --why "ranked first on isolation"
note
expect_exit 10 "$MJ" finish --outcome completed --verify-command "test -f src.txt"
expect_grep "FAIL scope +\.ai/repo/policy\.yaml — outside the record sections"
expect_grep '^- majordomus\.scope-integrity$'
note
expect_exit 0 "$MJ" finish --outcome partial
expect_grep "WARN scope +\.ai/repo/policy\.yaml — outside the record sections $SECTIONS"
expect_grep "WARN scope +src\.txt — outside the record sections"
expect_grep '2 file\(s\) outside scope or the record sections; outcome is partial'
expect_grep "finish: $id partial"
git checkout -q -- .ai/repo/policy.yaml; rm -f src.txt .ai/repo/project/intents/shard-by-tenant.yaml

# 4: a projection a derive wrote beside a record is admitted
printf 'status.md merge=derived\n' >> .gitattributes
git add .gitattributes; git commit -qm "a derived projection"
expect_exit 0 "$MJ" start "where the queue lives" --scope .ai/repo/project --profile explore
id="$(sed -n 's/^id: //p' .ai/local/state/current.yaml)"
mkdir -p .ai/repo/project/intents
printf 'id: the-queue-stays-local\n' > .ai/repo/project/intents/the-queue-stays-local.yaml
printf 'derived\n' > status.md
expect_exit 0 "$MJ" decision add "the queue stays local" --why "ranked first on latency"
note
expect_exit 0 "$MJ" finish --outcome completed
expect_grep 'derived from them \(merge=derived\)'
expect_grep "finish: $id completed"
git add -A >/dev/null 2>&1; git commit -qm "the record" >/dev/null 2>&1 || true

# 5: a misspelt value restricts rather than loosens
sed -e 's/^name: explore$/name: sketch/' -e 's/^  writes: records$/  writes: recrods/' \
  .ai/repo/profiles/explore.yaml > .ai/repo/profiles/sketch.yaml
grep -q '^  writes: recrods$' .ai/repo/profiles/sketch.yaml || { echo "    the fixture profile carries no misspelt writes"; exit 1; }
expect_exit 15 "$MJ" start "a sketch" --scope lib --profile sketch
expect_grep 'profile sketch writes records only \(verification\.writes: recrods\)'
rm -f .ai/repo/profiles/sketch.yaml
# the optional sessions section, when the manifest declares none, is no record section
cp .ai/manifest.yaml manifest.saved
sed '/^  sessions: /d' manifest.saved > .ai/manifest.yaml
grep -q '^  sessions: ' .ai/manifest.yaml && { echo "    the fixture manifest still declares sessions"; exit 1; }
expect_exit 15 "$MJ" start "a sketch" --scope .ai/repo/sessions --profile explore
expect_grep "scope entry '\.ai/repo/sessions' is outside the record sections \(\.ai/repo/project, \.ai/repo/adrs\):"
mv manifest.saved .ai/manifest.yaml

# 6: a profile without the key: the layer's files are the layer's, a file asks for a verify
expect_exit 0 "$MJ" start "tidy the notes" --scope notes --profile routine
mkdir -p notes; printf 'x\n' > notes/x.md
printf '# a note\n' >> .ai/repo/policy.yaml
expect_exit 0 "$MJ" check --rule majordomus.scope-integrity
expect_no_grep 'record sections'
note
expect_exit 10 "$MJ" finish --outcome completed
expect_grep 'profile routine requires --verify-command'
expect_no_grep 'record sections'
git checkout -q -- .ai/repo/policy.yaml
note
expect_exit 0 "$MJ" finish --outcome partial
