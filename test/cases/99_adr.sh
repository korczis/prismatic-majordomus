# majordomus-covers: adr
# majordomus-negative: adr doctor
# Architecture decisions as objects: the surface, what propose writes and refuses to write,
# how an identity is allocated when several workers ask at once, and every finding the
# adr-integrity doctrine has to produce.
#
# The two guarantees this case exists for:
#
#   propose never writes `accepted`. Every assertion about status below follows a real
#   invocation, because a tool that can write `accepted` can turn its own inference into
#   repository truth by writing it down, and a reader months later cannot tell which.
#
#   two workers proposing at the same moment get two identities. This repository shipped
#   two 0005s and two 0007s before anything checked, so the concurrent case is exercised
#   with real concurrent processes rather than asserted.
# claims: adr-catalogue, adr-propose, adr-traceability
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add . && git commit -qm base

# ---------------------------------------------------------------- surface
expect_exit 2 "$MJ" adr
expect_grep 'usage: majordomus adr list'
expect_exit 2 "$MJ" adr nonsense
expect_grep 'unknown subcommand'

# a fresh layer has no decisions, and that is an answer rather than a failure
expect_exit 0 "$MJ" adr list
expect_grep '(none)'
expect_exit 0 "$MJ" adr check

# ---------------------------------------------------------------- propose
expect_exit 0 "$MJ" adr propose "The state directory is never tracked"
expect_grep 'proposed: adr-0001'
expect_grep 'accepting it is a person editing that field'
adr1="$(ls .ai/repo/adrs/0001-*.md)"
grep -q '^status: proposed$' "$adr1"
grep -q '^id: adr-0001$' "$adr1"
grep -q '^kind: adr$' "$adr1"
grep -q '^schema: adr/v1$' "$adr1"
grep -q '^  origin: authored$' "$adr1"
# the body carries the sections a reader relies on, already non-empty
grep -q '^## Context$' "$adr1"; grep -q '^## Decision$' "$adr1"; grep -q '^## Consequences$' "$adr1"

# the status is not the caller's to choose, however the caller asks
expect_exit 15 "$MJ" adr propose "Accepted by fiat" --status accepted
expect_grep 'not yours to choose'
expect_exit 15 "$MJ" adr propose "Accepted by fiat" --status=accepted
# and nothing was written by the refusal
[ "$(ls .ai/repo/adrs/[0-9]*.md 2>/dev/null | wc -l | tr -d ' ')" = 1 ]

# ---------------------------------------------------------------- provenance
# a reference is typed, and a file: reference must resolve
expect_exit 2 "$MJ" adr propose "x" --from "nonsense:1"
expect_grep 'unknown type'
expect_exit 2 "$MJ" adr propose "x" --from "file:does/not/exist.md"
expect_grep 'does not exist'
expect_exit 2 "$MJ" adr propose "x" --from "bare-value"
expect_grep 'not <type>:<value>'

# a record derived from something says so, and says what
expect_exit 0 "$MJ" adr propose "Discovery reads the index" --from "decision:t-1" --from "file:.ai/manifest.yaml" --tag records
adr2="$(ls .ai/repo/adrs/0002-*.md)"
grep -q '^  origin: extracted$' "$adr2"
grep -q '^    - decision:t-1$' "$adr2"
grep -q '^    - file:.ai/manifest.yaml$' "$adr2"
grep -q '^status: proposed$' "$adr2"

# ---------------------------------------------------------------- identity under concurrency
# sixteen workers proposing at once. The identity is allocated under a lock over the section
# directory, so the answer is sixteen identities, not one repeated.
#
# Every proposer's exit and output are kept and every one is asserted. This section used to
# background eight proposers with their output discarded, then `wait` with no pid — which
# returns 0 whatever the jobs did — then bare `[ ]` tests, which under `set -e` end the case
# having said nothing. CI printed `FAIL 99_adr` and no reason, for a proposer that had died
# on the identity lock's budget.
#
# Sixteen and not eight because the race of issue #715 needs a waiter to poll while the lock
# changes hands, and every extra proposer is another waiter: eight on a saturated runner
# produced two 0005s and two 0006s, and passed on the next run of the same tree. Each
# proposer's own answer is checked as well as the directory, so a proposer that reported an
# identity another one also reported fails here even if a file name hid it.
n=16
pids=""
for i in $(seq 1 "$n"); do
  "$MJ" adr propose "Concurrent decision $i" >"$T/propose.$i.out" 2>&1 &
  pids="$pids $!"
done
i=0; failed=0
for p in $pids; do
  i=$((i + 1)); rc=0
  wait "$p" || rc=$?
  if [ "$rc" != 0 ]; then
    failed=$((failed + 1))
    echo "    concurrent proposer $i of $n exited $rc; it said:"
    sed 's/^/    | /' "$T/propose.$i.out"
  fi
done
[ "$failed" = 0 ] || { echo "    $failed of $n concurrent proposers failed"; exit 1; }
want=$((n + 2))
files="$(ls .ai/repo/adrs/[0-9]*.md | wc -l | tr -d ' ')"
ids="$(ls .ai/repo/adrs/[0-9]*.md | sed 's|.*/||' | cut -c1-4 | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$files" = "$want" ] || { echo "    expected $want records after $n concurrent proposals, found $files:"; ls .ai/repo/adrs/; exit 1; }
[ "$ids" = "$want" ] || { echo "    $want records carry only $ids distinct identities:"; ls .ai/repo/adrs/; exit 1; }
told="$(cat "$T"/propose.*.out | sed -n 's/^proposed: \(adr-[0-9]*\) .*/\1/p' | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$told" = "$n" ] || { echo "    $n concurrent proposers reported only $told distinct identities:"; cat "$T"/propose.*.out; exit 1; }
# the identities are contiguous: 0003 up to 0018, with nothing skipped and nothing repeated
[ -n "$(ls .ai/repo/adrs/"$(printf '%04d' "$want")"-*.md 2>/dev/null)" ] \
  || { echo "    the highest identity is not $(printf '%04d' "$want"):"; ls .ai/repo/adrs/; exit 1; }
# and no lock was left behind
[ ! -e .ai/repo/adrs/.id.lock ] || { echo "    the identity lock was left behind:"; ls -la .ai/repo/adrs/.id.lock; exit 1; }
[ ! -e .ai/repo/adrs/.id.lock.break ] || { echo "    the break lock was left behind"; exit 1; }

# ---------------------------------------------------------------- a `ps` that cannot answer
# A waiter judged a holder dead by asking `ps -p` for its pid. On a saturated runner a `ps`
# that cannot run (a refused fork, an unreadable /proc) fails exactly as one that found no
# such process, so a live holder's lock was broken: two proposers were inside at once and the
# second refused with "adr-0013 was taken while this proposer held the identity lock" (I5041,
# master 1bec8ef9f83, validate run 47363743162). Here `ps` answers only for the process that
# asks about itself and fails for every other pid, and the lock is held by a live process of
# this user: the waiter must still see it alive, wait, and refuse, writing nothing.
mkdir -p "$T/failing-ps"
cat > "$T/failing-ps/ps" <<'PS'
#!/bin/sh
# answers for the caller's own pid and fails for any other, as a `ps` that could not run does
[ "$1" = -p ] && [ "$2" = "$PPID" ] && exit 0
exit 1
PS
chmod +x "$T/failing-ps/ps"
before_ps="$(ls .ai/repo/adrs/[0-9]*.md | wc -l | tr -d ' ')"
sleep 60 & holder=$!
mkdir .ai/repo/adrs/.id.lock
printf '%s %s\n' "$(uname -n)" "$holder" > .ai/repo/adrs/.id.lock/owner
expect_exit 13 env PATH="$T/failing-ps:$PATH" MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Past a live holder ps cannot see"
expect_grep "has been held for too long \(by $(uname -n) $holder\)"
[ -d .ai/repo/adrs/.id.lock ] || { echo "    a live holder's lock was broken because ps could not answer for it"; exit 1; }
[ "$(ls .ai/repo/adrs/[0-9]*.md | wc -l | tr -d ' ')" = "$before_ps" ] \
  || { echo "    a proposer wrote a record past a live holder ps could not see"; ls .ai/repo/adrs/; exit 1; }
kill "$holder" 2>/dev/null; wait "$holder" 2>/dev/null || true
rm -f .ai/repo/adrs/.id.lock/owner
rmdir .ai/repo/adrs/.id.lock

# ---------------------------------------------------------------- a lock outliving its holder
# A proposer killed while holding the lock leaves it behind. A lock whose owner is provably
# dead is broken; any lock that cannot be proven abandoned is waited on and then refused —
# never proceeded past, because proceeding without the lock is how two workers take one number.
before="$(ls .ai/repo/adrs/[0-9]*.md | wc -l | tr -d ' ')"
sleep 0 & dead=$!; wait "$dead"
mkdir .ai/repo/adrs/.id.lock
printf '%s %s\n' "$(uname -n)" "$dead" > .ai/repo/adrs/.id.lock/owner
expect_exit 0 env MJ_ADR_LOCK_WAIT=20 "$MJ" adr propose "After a dead holder"
expect_grep "proposed: adr-$(printf %04d $((want + 1)))"
[ ! -e .ai/repo/adrs/.id.lock ] || { echo "    the dead holder's lock is still there"; exit 1; }
# a live holder on this host: refused, and nothing written
mkdir .ai/repo/adrs/.id.lock
printf '%s %s\n' "$(uname -n)" "$$" > .ai/repo/adrs/.id.lock/owner
expect_exit 13 env MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Past a live holder"
expect_grep "has been held for too long \(by $(uname -n) $$\)"
# a holder on another host, whose process table this one cannot read: refused
printf 'some-other-host 1\n' > .ai/repo/adrs/.id.lock/owner
expect_exit 13 env MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Past a foreign holder"
# a lock that names no owner: refused
rm -f .ai/repo/adrs/.id.lock/owner
expect_exit 13 env MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Past an unnamed holder"
expect_grep 'by an owner it does not name'
[ -d .ai/repo/adrs/.id.lock ] || { echo "    a refused proposer removed a lock it did not hold"; exit 1; }
# a dead holder behind a `.break` that outlived its breaker: not broken, because only a person
# can tell an abandoned break from a slow one, and the refusal names both
printf '%s %s\n' "$(uname -n)" "$dead" > .ai/repo/adrs/.id.lock/owner
mkdir .ai/repo/adrs/.id.lock.break
expect_exit 13 env MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Past a stuck breaker"
expect_grep 'id\.lock\.break, which stops a dead holder'
[ -d .ai/repo/adrs/.id.lock ] || { echo "    a dead holder's lock was broken under a held .break"; exit 1; }
rm -f .ai/repo/adrs/.id.lock/owner
rmdir .ai/repo/adrs/.id.lock
# Releasing is exclusive with breaking (issue #715), so a holder whose release finds `.break`
# held keeps its record and leaves the lock, saying so, rather than release without it ...
expect_exit 0 env MJ_ADR_LOCK_WAIT=10 "$MJ" adr propose "Released past a stuck breaker"
expect_grep 'could not release the identity lock'
[ -d .ai/repo/adrs/.id.lock ] || { echo "    a release went past a held .break"; exit 1; }
rmdir .ai/repo/adrs/.id.lock.break
# ... and the lock it left names a process that has ended, so the next proposer breaks it
expect_exit 0 env MJ_ADR_LOCK_WAIT=20 "$MJ" adr propose "After a holder that could not release"
[ ! -e .ai/repo/adrs/.id.lock ] || { echo "    the lock of a holder that could not release is still there"; exit 1; }
after="$(ls .ai/repo/adrs/[0-9]*.md | wc -l | tr -d ' ')"
[ "$after" = "$((before + 3))" ] \
  || { echo "    expected three records from the seven proposals against held locks, found $((after - before))"; ls .ai/repo/adrs/; exit 1; }
[ ! -e .ai/repo/adrs/.id.lock.break ] || { echo "    the break lock was left behind"; exit 1; }

git add . && git commit -qm decisions

# ---------------------------------------------------------------- list and show
expect_exit 0 "$MJ" adr list
expect_grep 'adr-0001'
expect_exit 0 "$MJ" adr list --status proposed
expect_grep 'adr-0002'
expect_exit 2 "$MJ" adr list --status invented
expect_grep 'must be one of'
# a person refers to a decision by its number
expect_exit 0 "$MJ" adr show 0001
expect_grep 'The state directory is never tracked'
expect_exit 0 "$MJ" adr show adr-0001
expect_exit 12 "$MJ" adr show adr-0777
expect_grep 'no decision with id'
"$MJ" adr list --json | grep -q '"id":"adr-0001"'
"$MJ" adr list --json | grep -q '"status":"proposed"'
"$MJ" adr list --json | grep -q '"valid":true'

# ---------------------------------------------------------------- the doctrine, finding by finding
# Each check below mutates the one thing it is about and puts the tree back afterwards, so
# a validator that passed for the wrong reason cannot hide behind an earlier mutation.
probe() { # description, the text the finding must carry, then the mutation as a command
  local what="$1" want="$2"; shift 2
  cp "$adr1" "$T/keep.md"
  "$@"
  git add . >/dev/null
  "$MJ" adr check >"$T/out" 2>&1 && { echo "    adr check passed despite: $what"; exit 1; }
  grep -qF "$want" "$T/out" || { echo "    the finding for '$what' does not name the reason; got:"; cat "$T/out"; exit 1; }
  "$MJ" doctor >"$T/dr" 2>&1 || true
  grep -q '^FAIL adr' "$T/dr" || { echo "    doctor did not fail on: $what"; sed -n '/adr/p' "$T/dr"; exit 1; }
  cp "$T/keep.md" "$adr1"; git add . >/dev/null
}
mutate() { sed -i.bak "$1" "$adr1" && rm -f "$adr1.bak"; }

probe "an unknown status" 'status must be one of' mutate 's/^status: proposed$/status: maybe/'
probe "an unknown front-matter key" 'unknown front-matter key' mutate 's/^kind: adr$/kind: adr\
confidence: 0.93/'
probe "a schema version nothing reads" 'schema must be adr/v1' mutate 's|^schema: adr/v1$|schema: adr/v9|'
probe "superseded with no replacement" 'superseded_by is missing' mutate 's/^status: proposed$/status: superseded/'
probe "a supersedes target that does not exist" 'which is not a decision here' mutate 's/^status: proposed$/status: proposed\
supersedes:\
  - adr-0777/'
probe "a body section removed" 'missing or empty in section' mutate 's/^## Consequences$/## Aftermath/'
probe "no front matter at all" 'no front matter' sed -i.bak '1,10d' "$adr1"

# an extracted record may not claim to have been accepted: this is the check that stops a
# machine's inference becoming repository truth by being written down
cp "$adr2" "$T/keep2.md"
sed -i.bak 's/^status: proposed$/status: accepted/' "$adr2" && rm -f "$adr2.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'proposed until a person accepts it'
cp "$T/keep2.md" "$adr2"; git add . >/dev/null

# an extracted record with no evidence is an assertion, and is refused as one
sed -i.bak 's/^  derived_from:$/  derived_from_removed:/' "$adr2" && rm -f "$adr2.bak"
sed -i.bak '/^    - decision:t-1$/d; /^    - file:.ai\/manifest.yaml$/d; /^  derived_from_removed:$/d' "$adr2" && rm -f "$adr2.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'derived_from names nothing'
cp "$T/keep2.md" "$adr2"; git add . >/dev/null

# ---------------------------------------------------------------- duplicate identity
# The failure this whole doctrine exists for. Two records claiming one identity is caught
# by identity and, separately, by file-name number, so neither check alone carries it.
cp "$adr1" .ai/repo/adrs/0090-a-second-claim.md
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'identity adr-0001 is claimed by more than one record'
rm -f .ai/repo/adrs/0090-a-second-claim.md; git add . >/dev/null

# the same number under two file names, before either record is even parsed
cp "$adr1" .ai/repo/adrs/0001-another-file.md
sed -i.bak 's/^id: adr-0001$/id: adr-0031/' .ai/repo/adrs/0001-another-file.md && rm -f .ai/repo/adrs/0001-another-file.md.bak
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'file-name number 0001 is used by more than one file'
rm -f .ai/repo/adrs/0001-another-file.md; git add . >/dev/null

# ---------------------------------------------------------------- one-sided supersession
# A chain walkable from one end only is not a chain; the record standing in for another
# must be named by it.
sed -i.bak 's/^status: proposed$/status: proposed\
supersedes:\
  - adr-0002/' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'does not name adr-0001 in superseded_by'
# name it back, and both ends resolve
sed -i.bak 's/^status: proposed$/status: superseded\
superseded_by: adr-0001/' "$adr2" && rm -f "$adr2.bak"
git add . >/dev/null
expect_exit 0 "$MJ" adr check

# ---------------------------------------------------------------- what a decision put in force
# `related` is the forward edge, and every type is checked where that type says the target
# lives. The reverse direction is never written: it is this graph read backwards.
cp "$adr1" "$T/keep1.md"
mkdir -p docs test/cases
printf '# a case this repository has, so that a test: reference has something to resolve to\n' > test/cases/99_probe.sh
# a repository that declares where its cases live gets test nodes; without the class the
# reference is to a tracked file the graph has no node for, which is silence, not a finding
printf '  - id: test\n    kind: test\n    discovery: vcs\n    pathspec: \x27:(glob)test/cases/*.sh\x27\n    required: false\n' >> .ai/repo/knowledge/sources.yaml
printf 'version: 1\nclaims:\n  - id: state-untracked\n    claim: The state directory is never tracked\n' > docs/CLAIMS.yaml
sed -i.bak 's|^status: proposed$|status: proposed\
related:\
  - rule:majordomus.adr-integrity\
  - claim:state-untracked\
  - file:.ai/manifest.yaml\
  - test:test/cases/99_probe.sh|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 0 "$MJ" adr check
# each reference became an edge of the graph, with the key that stated it as provenance
"$MJ" knowledge edges > edges.txt
expect_grep '^declares +adr:adr-0001 +rule:majordomus\.adr-integrity +.*:related\.0$' edges.txt
expect_grep '^supports +adr:adr-0001 +claim:state-untracked +.*:related\.1$' edges.txt
expect_grep '^tested_by +adr:adr-0001 +test:test/cases/99_probe\.sh +.*:related\.3$' edges.txt
rm -f edges.txt
# a rule the effective set does not have
sed -i.bak 's|^  - rule:majordomus.adr-integrity$|  - rule:majordomus.no-such-rule|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'names a rule the effective set does not have'
sed -i.bak 's|^  - rule:majordomus.no-such-rule$|  - rule:majordomus.adr-integrity|' "$adr1" && rm -f "$adr1.bak"
# a claim the matrix does not have
sed -i.bak 's|^  - claim:state-untracked$|  - claim:no-such-claim|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'names a claim docs/CLAIMS\.yaml does not have'
sed -i.bak 's|^  - claim:no-such-claim$|  - claim:state-untracked|' "$adr1" && rm -f "$adr1.bak"
# a path the repository does not contain
sed -i.bak 's|^  - file:.ai/manifest.yaml$|  - file:lib/gone.sh|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'related "file:lib/gone.sh" names a path that does not exist'
sed -i.bak 's|^  - file:lib/gone.sh$|  - file:.ai/manifest.yaml|' "$adr1" && rm -f "$adr1.bak"
# a type that is not one a decision may state forward: provenance has its own vocabulary
sed -i.bak 's|^  - test:test/cases/99_probe.sh$|  - session:s-1|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null
expect_exit 10 "$MJ" adr check
expect_grep 'unknown front-matter key|has an unknown type "session"'
cp "$T/keep1.md" "$adr1"; rm -f docs/CLAIMS.yaml; git add -A >/dev/null
expect_exit 0 "$MJ" adr check

# ---------------------------------------------------------------- what a change set reaches
# The forward edge read in the direction a reviewer needs: this file has a decision behind
# it. Review notes only — the exit code never says a decision stopped holding.
cp "$adr1" "$T/keep1.md"
mkdir -p docs test/cases
printf '# a case this repository has\n' > test/cases/99_probe.sh
printf 'x\n' > docs/governed.md
git add . >/dev/null; git commit -qm "the file a decision will name"
sed -i.bak 's|^status: proposed$|status: proposed\
related:\
  - file:docs/governed.md\
  - test:test/cases/99_probe.sh|' "$adr1" && rm -f "$adr1.bak"
git add . >/dev/null; git commit -qm "the decision names it"
# a clean tree reaches nothing
expect_exit 0 "$MJ" adr affected
expect_grep 'no decision names anything this change set touches'
# touching a named file names the decision, and says why
printf 'more\n' >> docs/governed.md
expect_exit 0 "$MJ" adr affected
expect_grep 'WARN adr adr-0001 .*names docs/governed\.md'
expect_grep 'decision\(s\) to read'
# a path no decision names reaches nothing
git checkout -- docs/governed.md
printf 'y\n' > docs/unrelated.md
expect_exit 0 "$MJ" adr affected
expect_grep 'no decision names anything'
rm -f docs/unrelated.md
# the record's own file changing is its own reason
printf '\nmore prose\n' >> "$adr1"
expect_exit 0 "$MJ" adr affected
expect_grep 'the record itself changed'
"$MJ" adr affected --json | grep -q '"reason":"record"'
cp "$T/keep1.md" "$adr1"; rm -rf docs/governed.md test/cases/99_probe.sh; git add -A >/dev/null
expect_exit 0 "$MJ" adr check

# ---------------------------------------------------------------- the tree is sound again
expect_exit 0 "$MJ" adr check
expect_grep 'every identity unique'
"$MJ" adr check --json | grep -q '"ok":true'
"$MJ" doctor 2>&1 | grep -q '^OK   adr'

# ---------------------------------------------------------------- identity across the repository
# One directory is not the repository. A number is taken when any branch has ever used it,
# and when any other worktree holds it right now — including work that is authored and not
# yet committed, which no ref can answer for.
#
# This is a regression. A session here proposed 0028, found it held by a peer's uncommitted
# record, took 0029, and found that one claimed by master while the branch was being
# written; both had to be renumbered by hand. The allocator read one directory and the lock
# it holds is exclusive over one worktree, which says nothing about the thirty others.
git add -A >/dev/null; git commit -qm "before the branch" >/dev/null 2>&1 || true

# a number used on another branch and not present here at all
git checkout -q -b other-branch
"$MJ" adr propose "Decided on a branch" >/dev/null
git add -A >/dev/null && git commit -qm "a decision on a branch" >/dev/null
high="$(ls .ai/repo/adrs/[0-9][0-9][0-9][0-9]-*.md | sed 's|.*/||; s|-.*||' | LC_ALL=C sort -n | tail -1)"
git checkout -q -
# the record is gone from this tree; the number is not free
test ! -e ".ai/repo/adrs/$high-decided-on-a-branch.md"
expect_exit 0 "$MJ" adr propose "After the branch"
next="$(printf '%04d' "$((10#$high + 1))")"
test -e ".ai/repo/adrs/$next-after-the-branch.md" \
  || { echo "    a number used on another branch was handed out again: wanted $next"; ls .ai/repo/adrs/; exit 1; }
git add -A >/dev/null && git commit -qm "after the branch" >/dev/null

# a number held by a sibling worktree, uncommitted: the case a ref cannot see
git worktree add -q "$T/sibling" -b sibling >/dev/null 2>&1
sib="$(printf '%04d' "$((10#$next + 7))")"
printf -- '---\nschema: adr/v1\nid: adr-%s\nkind: adr\ntitle: Held in a sibling\nstatus: proposed\n---\n' "$sib" \
  > "$T/sibling/.ai/repo/adrs/$sib-held-in-a-sibling.md"
expect_exit 0 "$MJ" adr propose "After the sibling"
after="$(printf '%04d' "$((10#$sib + 1))")"
test -e ".ai/repo/adrs/$after-after-the-sibling.md" \
  || { echo "    a number held uncommitted in a sibling worktree was handed out again: wanted $after"; ls .ai/repo/adrs/; exit 1; }
rm -f ".ai/repo/adrs/$after-after-the-sibling.md"
git worktree remove --force "$T/sibling" >/dev/null 2>&1 || true
