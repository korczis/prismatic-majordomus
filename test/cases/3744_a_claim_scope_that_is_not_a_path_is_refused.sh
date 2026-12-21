# majordomus-covers: none
# A claim's scope names a path, or the record of the plan it stands for (I3771).
#
# On 2026-10-20 four owners took exclusive claims on milestone:<id>. Claims meet by path, so
# those met neither the milestone's file nor anything else: four claims read as held and
# excluded nobody. This case asks a served runtime, over the command line, and proves that a
# claim on milestone:<id> or issue:<id> excludes a claim on the record's file, that a name which
# is no path is refused and leaves no event, and that seats and reserved numbers are unchanged.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

R="$T/repo"
mkdir -p "$R" "$T/state"
cd "$R" || exit 1
export XDG_STATE_HOME="$T/state"
git init -q .
git config user.email t@example.com
git config user.name t
"$MJ" init >/dev/null
"$MJ" update >/dev/null
mkdir -p .ai/repo/mesh
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: case-3744\n' >> .ai/repo/mesh/majordomus.yaml
git add -A && git commit -qm "mesh enabled"
( exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
PIDS="$PIDS $!"
ready() { [ -n "$(jq -r '.url // empty' .ai/local/state/mcp/server.json 2>/dev/null)" ]; }
i=0; until ready; do i=$((i + 1)); [ "$i" -lt 200 ] || { cat "$T/serve.log"; exit 1; }; sleep 0.2; done

scopes() { "$RB" mesh state --full --format json 2>/dev/null | jq -c '[.state.claims[].scope[]] | sort'; }

# a claim on a record of the plan holds the record's file, and says so
expect_exit 0 "$RB" mesh claim milestone:idd-workspace --session owner
expect_grep '^scope +\.ai/repo/project/milestones/idd-workspace\.yaml$'
expect_exit 10 "$RB" mesh claim .ai/repo/project/milestones/idd-workspace.yaml --session other
expect_grep 'claim_conflict'
expect_exit 0 "$RB" mesh claim .ai/repo/project/issues/I2781.yaml --session owner
expect_exit 10 "$RB" mesh claim issue:I2781 --session other
expect_grep 'claim_conflict'

# a name that is no path is refused, named with what is accepted, and nothing is written
before="$(scopes)"
for scope in intent:anything milestone: issue:../x; do
  expect_exit 10 "$RB" mesh claim "$scope" --session other
  expect_grep 'scope_not_a_path'
  expect_grep 'milestone:<id> or issue:<id>'
done
[ "$(scopes)" = "$before" ] || { echo "    a refused claim was written: $(scopes)"; exit 1; }

# what is no file but is a path, and a reserved number, mean what they meant
for scope in release/seat campaign/c1/landing refs/heads/fix-x id:adr/264; do
  expect_exit 0 "$RB" mesh claim "$scope" --session seats
  expect_grep "^scope +$scope\$"
done
echo "    ok: a claim on a milestone or an issue excludes its record, and a name that is no path is refused"
