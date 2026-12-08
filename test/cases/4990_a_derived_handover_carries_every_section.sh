# majordomus-covers: handover
# majordomus-negative: handover
# A derived handover carries every section the handover prompt asks for, and its next action
# is the one git says is outstanding.
#
# The provider's SessionEnd hook writes the only handover most episodes ever get, by
# `handover --derive`. Measured across 761 records on one machine on 2026-12-07, one had all
# eight sections of the handover prompt and 26 had a Verification section: the derived body
# emitted the three required sections plus a pointer to `majordomus context`, so a branch
# whose commits existed only in one clone was handed over as "run majordomus context". The
# derived body now has Completed, Risks and Open Work, measured from git and the ledger, and
# a next action that names the uncommitted, unpushed or unlanded work first.
. "$ROOT/test/lib.sh"

"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a && git add -A && git commit -qm base

# a bare remote, so the trunk is known (refs/remotes/origin/HEAD)
git init -q --bare "$T/remote.git" && echo remote.git >> .git/info/exclude
git remote add origin "$T/remote.git"
trunk="$(git symbolic-ref --short HEAD)"
git push -q origin "$trunk" && git remote set-head origin "$trunk" >/dev/null

section() { awk -v s="# $2" '$0==s{f=1;next} /^# /{f=0} f' "$1"; }
every_section() {
  local s
  for s in Objective "Current State" "Next Action" Completed Decisions Verification Risks "Open Work"; do
    grep -qx "# $s" "$1" || { echo "    derived handover lacks # $s"; sed 's/^/    | /' "$1"; exit 1; }
    [ -n "$(section "$1" "$s" | grep '[^[:space:]]')" ] || { echo "    # $s is empty"; exit 1; }
  done
}

# 1. a branch with a commit no remote holds, and an uncommitted change
git switch -qc feature/x
echo b >> lib/a && git commit -qam "feat: the x change"
echo c > lib/c
"$MJ" start "x" --scope lib >/dev/null
expect_exit 0 "$MJ" handover --derive
f="$LAST_OUT"; [ -f "$f" ] || { echo "    no record: $f"; exit 1; }
every_section "$f"
section "$f" "Next Action" | grep -q '^Commit the 1 uncommitted path' \
  || { echo "    dirty work is not the next action"; section "$f" "Next Action" | sed 's/^/    | /'; exit 1; }
section "$f" Risks | grep -q 'uncommitted path(s): removing' || { echo "    risk of the dirty path missing"; exit 1; }
section "$f" Risks | grep -q 'has no upstream: its 1 commit(s) exist only in this clone' \
  || { echo "    the unpushed branch is not a risk"; section "$f" Risks | sed 's/^/    | /'; exit 1; }
section "$f" Completed | grep -q 'feat: the x change' || { echo "    Completed does not name the commit"; exit 1; }
section "$f" "Open Work" | grep -q "Land 1 commit(s) of feature/x on origin/$trunk" \
  || { echo "    Open Work does not name the unlanded commit"; section "$f" "Open Work" | sed 's/^/    | /'; exit 1; }

# 2. committed but not pushed: the next action is the push
git add -A && git commit -qm "feat: the c file"
expect_exit 0 "$MJ" handover --derive
f="$LAST_OUT"; every_section "$f"
section "$f" "Next Action" | grep -q '^Push feature/x (`git push -u origin feature/x`): no remote holds its 2 commit' \
  || { echo "    the push is not the next action"; section "$f" "Next Action" | sed 's/^/    | /'; exit 1; }

# 3. pushed, not landed: the next action is landing, and nothing is at risk of loss
git push -q -u origin feature/x
expect_exit 0 "$MJ" handover --derive
f="$LAST_OUT"; every_section "$f"
section "$f" "Next Action" | grep -q "^Land feature/x on origin/$trunk: 2 commit(s)" \
  || { echo "    landing is not the next action"; section "$f" "Next Action" | sed 's/^/    | /'; exit 1; }
section "$f" Risks | grep -q 'exist only in this clone' && { echo "    a pushed branch is still called unpushed"; exit 1; }

# 4. negative: no task and nothing outstanding still yields eight non-empty sections and
# the briefing pointer, never an invented action
"$MJ" checkpoint --derive >/dev/null
"$MJ" handover --derive --close >/dev/null
git switch -q "$trunk"
expect_exit 0 "$MJ" handover --derive --no-task
f="$LAST_OUT"; every_section "$f"
section "$f" "Next Action" | grep -q '^Run `majordomus context`' \
  || { echo "    a clean trunk got an invented action"; section "$f" "Next Action" | sed 's/^/    | /'; exit 1; }
section "$f" Risks | grep -q '^None that git or the ledger shows' || { echo "    a clean trunk reports a risk"; section "$f" Risks | sed 's/^/    | /'; exit 1; }
exit 0
