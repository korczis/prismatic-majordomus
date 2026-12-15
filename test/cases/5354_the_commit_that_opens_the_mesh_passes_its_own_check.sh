# majordomus-timeout: 300
# majordomus-covers: check finish
# The commit that opens a mesh passes its own check (I5245). The runtime obeys the trust root:
# the working tree's declaration narrowed by the trunk's copy (mesh/root.rs), so a key a branch
# adds is not trusted before the trunk holds it, and trust on first use is not honoured from a
# declaration the trunk never held. The mesh doctrine judged the working tree instead, so the
# branch that lists the first machine required a claim its own runtime refused ("not_active:
# closed"), and its pre-push `finish --check` refused it: the commit that opens a closed mesh
# could not pass its own push. Now `check`, `finish` and the edit guard judge the declaration
# in force, and a machine whose own runtime answered "closed to this key" is not asked for a
# claim it cannot make until the trunk lists that key:
#   1. trunk enabled and closed to everyone, branch lists a key: no claim is asked;
#   2. no declaration on the trunk, the branch trusts on first use: no claim is asked;
#   3. the trunk lists a key: the unclaimed task is refused, as before;
#   4. the trunk lists another machine's key: this machine's runtime is closed, check records
#      the key it was closed to and the task is not refused; once the trunk lists this
#      machine's key too, the same task is refused until it claims.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"
unset MAJORDOMUS_RUNTIME MAJORDOMUS_BIN_COMMIT

R="$T/repo"
stop_server() { "$RB" serve stop --repo "$R" >/dev/null 2>&1 || true; }
trap stop_server EXIT

mkdir -p "$R"
cd "$R" || exit 1
git init -q -b master .
git config user.email t@example.com
git config user.name t
"$MJ" init >/dev/null
"$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a
git add -A && git commit -qm base
mkdir -p "$T/state" "$T/bin"
printf '#!/bin/sh\necho "gh: not here in this case" >&2\nexit 4\n' > "$T/bin/gh"
chmod +x "$T/bin/gh"
export PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state"
printf '# Objective\nx\n\n# Current State\ny\n\n# Next Action\nz\n' > "$T/note.md"
CUR=.ai/local/state/current.yaml
LEDGER=.ai/local/state/ledger.jsonl
D=.ai/repo/mesh/majordomus.yaml
KEY_A="$(printf 'a%.0s' $(seq 1 64))"

# declare <trust block lines...>: the case's declaration, its tailnet and multicast off
declare_mesh() {
  mkdir -p .ai/repo/mesh
  {
    printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n'
    printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\n'
    printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: case-5354\n'
    printf 'trust:\n'
    for line in "$@"; do printf '  %s\n' "$line"; done
  } > "$D"
}
refused_by_mesh() {
  grep '"event":"task.refused"' "$LEDGER" 2>/dev/null | tail -n 1 \
    | jq -e '[.. | objects | .refused? // empty | .[]] | index("majordomus.task-on-the-mesh") != null' >/dev/null 2>&1
}
# a task whose start reaches no server, so it carries no claim
unclaimed_task() {
  MAJORDOMUS_RUNTIME=off "$MJ" start "$1" --scope lib >"$T/start.out" 2>&1 \
    || { echo "    start failed with the runtime off"; cat "$T/start.out"; exit 1; }
  grep -q '^mesh_claim: ' "$CUR" && { echo "    a claim was recorded with no server"; exit 1; }
  return 0
}
not_asked() { # <label>
  MAJORDOMUS_RUNTIME=off "$MJ" check >"$T/check.out" 2>&1 || true
  grep -q '^FAIL mesh' "$T/check.out" \
    && { echo "    $1: check asked for a claim the runtime cannot make"; grep mesh "$T/check.out"; exit 1; }
  MAJORDOMUS_RUNTIME=off "$MJ" finish --check >"$T/fcheck.out" 2>&1 || true
  grep -q '^FAIL mesh' "$T/fcheck.out" \
    && { echo "    $1: finish --check (the pre-push) refused it"; grep mesh "$T/fcheck.out"; exit 1; }
  MAJORDOMUS_RUNTIME=off "$MJ" finish --outcome completed >/dev/null 2>&1 || true
  refused_by_mesh && { echo "    $1: a completed finish was refused for the mesh"; exit 1; }
  [ "$(sed -n 's/^outcome: //p' "$CUR" 2>/dev/null)" = active ] \
    && "$MJ" finish --outcome partial --note "$T/note.md" >/dev/null 2>&1
  return 0
}

# ---------------------------------------------------------------- 1. the opening commit
declare_mesh 'policy: deny_unknown' 'allow: []'
git add -A && git commit -qm "the seed: enabled and closed to everyone"
git checkout -q -b enrol
declare_mesh 'policy: deny_unknown' 'allow:' "  - $KEY_A  # the first machine"
git add -A && git commit -qm "enrol the first machine"
unclaimed_task "Open the mesh"
not_asked "the branch that lists the first key"

# ---------------------------------------------------------------- 2. trust on first use, never on the trunk
git checkout -q master
git checkout -q -b tofu
git rm -q "$D" && git commit -qm "no declaration on this line"
git branch -q -f master HEAD
declare_mesh 'policy: tofu'
git add -A && git commit -qm "trust on first use, uncommitted on the trunk"
unclaimed_task "Trust on first use"
not_asked "a tofu declaration the trunk never held"

# ---------------------------------------------------------------- 3. the trunk lists a key: a claim is due
git checkout -q master
declare_mesh 'policy: deny_unknown' 'allow:' "  - $KEY_A  # the first machine"
git add -A && git commit -qm "the first machine is on the trunk"
git checkout -q -b work
unclaimed_task "On the mesh"
MAJORDOMUS_RUNTIME=off "$MJ" check >"$T/check3" 2>&1 || true
grep -q '^FAIL mesh .*never claimed on it' "$T/check3" \
  || { echo "    an open mesh did not ask for the claim"; grep mesh "$T/check3"; exit 1; }
expect_exit 10 env MAJORDOMUS_RUNTIME=off "$MJ" finish --outcome completed
refused_by_mesh || { echo "    the refusal does not name the rule"; tail -n 2 "$LEDGER"; exit 1; }
"$MJ" finish --outcome partial --note "$T/note.md" >/dev/null 2>&1

# ---------------------------------------------------------------- 4. open, but not to this machine
unclaimed_task "A machine the trunk does not list"
"$MJ" check >"$T/check4" 2>&1 || true
grep -q '^FAIL mesh' "$T/check4" \
  && { echo "    a machine its runtime is closed to was asked for a claim"; grep mesh "$T/check4"; exit 1; }
MINE="$(sed -n 's/^mesh_closed: //p' "$CUR" | head -n 1)"
[ "${#MINE}" = 64 ] \
  || { echo "    check did not record the key its runtime was closed to"; grep mesh "$T/check4"; cat "$CUR"; exit 1; }
grep -q "^INFO mesh .*$MINE" "$T/check4" \
  || { echo "    check did not say which key the runtime was closed to"; grep mesh "$T/check4"; exit 1; }
MAJORDOMUS_RUNTIME=off "$MJ" finish --check >"$T/fcheck4" 2>&1 || true
grep -q '^FAIL mesh' "$T/fcheck4" \
  && { echo "    the pre-push refused a machine its runtime is closed to"; grep mesh "$T/fcheck4"; exit 1; }
# the trunk lists this machine's key: the excuse is spent, the claim is due
stop_server
git checkout -q master
declare_mesh 'policy: deny_unknown' 'allow:' "  - $KEY_A  # the first machine" "  - $MINE  # this machine"
git add -A && git commit -qm "this machine is on the trunk"
git checkout -q work && git merge -q --ff-only master
MAJORDOMUS_RUNTIME=off "$MJ" finish --check >"$T/fcheck5" 2>&1 || true
grep -q '^FAIL mesh .*never claimed on it' "$T/fcheck5" \
  || { echo "    a key the trunk lists still excused the claim"; grep mesh "$T/fcheck5"; exit 1; }
# and check, with the runtime on, now claims it
"$MJ" check >"$T/check5" 2>&1 || true
grep -q '^mesh_claim: ' "$CUR" \
  || { echo "    check did not claim on a mesh open to this machine"; grep mesh "$T/check5"; exit 1; }
exit 0
