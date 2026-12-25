# majordomus-covers: plan
# majordomus-negative: plan
# `done` ends the lifecycle; it does not replace it — in both engines.
#
# Until this case neither transition engine checked the status an issue was in before
# completing it. A READY issue could be moved straight to DONE, with no plan_start ever
# recorded, and the shell engine wrote completed_at onto a CANCELLED issue that the
# executable refused. Two writers of one record may exist only while they are one guard, so
# every refusal is asserted through both: `majordomus plan done` (lib/plan.sh) and the
# plan.transition capability over MCP (plan.rs), which is also what HTTP reaches.
#
# A refusal writes nothing, in either engine — not the record, not the ledger — and the
# legal move (ACTIVE -> DONE) still works in both.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
S="$(mktemp -d "${TMPDIR:-/tmp}/mj582.XXXXXX")"; trap 'rm -rf "$S"' EXIT
L=.ai/local/state/ledger.jsonl
I=.ai/repo/project/issues

fail=0
note() { printf '    %s\n' "$1"; fail=1; }

tool() { # <tool> <arguments-json>; isError in $TOOL_ERR, the message in $TOOL_TEXT
  {
    printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case582","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"%s","arguments":%s}}\n' "$1" "$2"
  } | "$RB" mcp 2>"$S/mcp.err" > "$S/frames" || { sed 's/^/    | /' "$S/mcp.err"; return 1; }
  mcp_frame "$S/frames" > "$S/answer" || return 1
  TOOL_ERR="$(jq -r '.result.isError' "$S/answer")"
  TOOL_TEXT="$(jq -r '.result.content[0].text // ""' "$S/answer")"
}
move() { tool majordomus_plan_transition "$(jq -nc --arg i "$1" --arg t "$2" '{issue:$i,transition:$t}')"; }

"$MJ" init >/dev/null 2>&1
pj_init
pj_milestone M000 0
pj_issue I0001 M000   # READY, with its evidence: only its status stands between it and DONE
pj_issue I0002 M000   # CANCELLED, with its evidence
pj_issue I0003 M000   # ACTIVE through the shell, done through the shell
pj_issue I0004 M000   # ACTIVE through the shell, done through the capability
printf 'cancelled: true\n' >> "$I/I0002.yaml"
git add -A >/dev/null 2>&1; git commit -qm fixture >/dev/null 2>&1
for i in I0001 I0002; do
  "$MJ" plan evidence "$i" --covers proof --type test --command true --result ok >/dev/null 2>&1 \
    || note "attaching evidence to $i failed"
done
for i in I0003 I0004; do
  "$MJ" plan start "$i" >/dev/null 2>&1 || note "plan start $i failed"
  "$MJ" plan evidence "$i" --covers proof --type test --command true --result ok >/dev/null 2>&1 \
    || note "attaching evidence to $i failed"
done
git add -A >/dev/null 2>&1; git commit -qm evidence >/dev/null 2>&1

records() { cat "$I"/*.yaml | cksum; }
before_records="$(records)"; before_ledger="$(cksum < "$L")"

# ---------------------------------------------------------------- the refusals, both engines
refused() { # <issue> <status>
  expect_exit 15 "$MJ" plan "done" "$1" || fail=1
  expect_grep "$1 is $2; only an ACTIVE or VERIFY issue can move to DONE" || fail=1
  move "$1" "done" || { note "the MCP server failed on done $1"; return; }
  [ "$TOOL_ERR" = true ] || { note "the capability completed $2 $1"; return; }
  case "$TOOL_TEXT" in
    *"$1 is $2; only an ACTIVE or VERIFY issue can move to DONE"*) ;;
    *) note "the capability refused done on $2 $1 with: $TOOL_TEXT" ;;
  esac
}
refused I0001 READY
refused I0002 CANCELLED
[ "$(pj_status I0001)" = READY ] || note "a refused done moved I0001 to $(pj_status I0001)"
[ "$(pj_status I0002)" = CANCELLED ] || note "a refused done moved I0002 to $(pj_status I0002)"
[ "$(records)" = "$before_records" ] || note "a refused done changed a record"
[ "$(cksum < "$L")" = "$before_ledger" ] || note "a refused done appended to the ledger"
grep -q '^completed_at' "$I/I0002.yaml" && note "the cancelled issue was given a completed_at"

# ---------------------------------------------------------------- the legal move, both engines
expect_exit 0 "$MJ" plan "done" I0003 || fail=1
[ "$(pj_status I0003)" = DONE ] || note "ACTIVE I0003 done through the shell is $(pj_status I0003)"
git add -A >/dev/null 2>&1; git commit -qm "I0003 done" >/dev/null 2>&1
move I0004 "done" || note "the MCP server failed on done I0004"
[ "$TOOL_ERR" = false ] || note "the capability refused done on ACTIVE I0004: $TOOL_TEXT"
[ "$(pj_status I0004)" = DONE ] || note "ACTIVE I0004 done through the capability is $(pj_status I0004)"

# ...and DONE is not a status done may be applied to again: the stamp would be rewritten.
git add -A >/dev/null 2>&1; git commit -qm "I0004 done" >/dev/null 2>&1
expect_exit 15 "$MJ" plan "done" I0004 || fail=1
expect_grep 'I0004 is DONE; only an ACTIVE or VERIFY issue can move to DONE' || fail=1
move I0003 "done" || note "the MCP server failed on done I0003"
[ "$TOOL_ERR" = true ] || note "the capability completed DONE I0003 a second time"
expect_exit 0 "$MJ" plan validate || fail=1

# ---------------------------------------------------------------- one engine for done (I1504)
# `majordomus plan done` is plan.transition's move: the shell asks the executable and writes
# nothing itself. Without the executable it refuses rather than stamp the record a second way;
# with one that answers DONE and writes nothing, nothing is written — the stamp is the
# capability's or no one's. I0005 is ACTIVE with its evidence, so only the engine is in question.
pj_issue I0005 M000
"$MJ" plan start I0005 >/dev/null 2>&1 || note "plan start I0005 failed"
"$MJ" plan evidence I0005 --covers proof --type test --command true --result ok >/dev/null 2>&1 \
  || note "attaching evidence to I0005 failed"
git add -A >/dev/null 2>&1; git commit -qm "I0005 active" >/dev/null 2>&1
before_records="$(records)"; before_ledger="$(cksum < "$L")"
expect_exit 12 env MAJORDOMUS_BIN="$S/no-such-executable" "$MJ" plan "done" I0005 || fail=1
expect_grep 'no-such-executable is not an executable' || fail=1
expect_grep 'the runtime that moves an issue is not built' || fail=1
printf '#!/bin/sh\nprintf %s\n' "'{\"output\":{\"to\":\"DONE\"}}'" > "$S/answers-only"; chmod +x "$S/answers-only"
expect_exit 0 env MAJORDOMUS_BIN="$S/answers-only" "$MJ" plan "done" I0005 || fail=1
[ "$(records)" = "$before_records" ] || note "plan done wrote a record the capability did not"
[ "$(cksum < "$L")" = "$before_ledger" ] || note "plan done appended to the ledger the capability did not"
[ "$(pj_status I0005)" = ACTIVE ] || note "I0005 moved to $(pj_status I0005) with no capability writing it"

# Every other answer keeps the command line's contract, one arm per branch of mj_plan_done,
# and none of them writes: the shell renders the runtime's answer and owns nothing of the move.
answer() { # <name> <exit> <text>: an executable that prints <text> and exits <exit>
  { printf '#!/bin/sh\n'; printf "cat <<'%s'\n%s\n%s\n" ANSWER "$3" ANSWER; printf 'exit %s\n' "$2"; } > "$S/$1"
  chmod +x "$S/$1"
}
# a lookup miss: exit 12, in the command's own words
answer not-found 1 '{"error":{"code":"not_found","message":"no issue I0005"}}'
expect_exit 12 env MAJORDOMUS_BIN="$S/not-found" "$MJ" plan "done" I0005 || fail=1
expect_grep "no issue 'I0005'" || fail=1
# an evidence refusal whose tokens the shell sees attached: the capability's sentence, exit 10
answer evidence-held 1 '{"error":{"code":"refused","message":"I0005 has evidence for 0 of 1 requirement(s) (run: majordomus plan evidence I0005 --covers <token> ...)"}}'
expect_exit 10 env MAJORDOMUS_BIN="$S/evidence-held" "$MJ" plan "done" I0005 || fail=1
expect_grep 'I0005 has evidence for 0 of 1 requirement' || fail=1
# any other refusal: exit 15 with the capability's sentence
answer refused 1 '{"error":{"code":"refused","message":"I0005 cannot be DONE while I0004 is not DONE"}}'
expect_exit 15 env MAJORDOMUS_BIN="$S/refused" "$MJ" plan "done" I0005 || fail=1
expect_grep 'I0005 cannot be DONE while I0004 is not DONE' || fail=1
# a runtime that fails without an answer: exit 10, and it says that nothing was written
answer broken 3 'not json'
expect_exit 10 env MAJORDOMUS_BIN="$S/broken" "$MJ" plan "done" I0005 || fail=1
expect_grep 'the runtime could not move I0005 \(exit 3\); this command wrote nothing' || fail=1
# no jq: the answer could not be read, so the runtime is not asked at all
mkdir -p "$S/nojq"
printf '%s\n' "$PATH" | tr ':' '\n' | while IFS= read -r d; do
  [ -d "$d" ] || continue
  for x in "$d"/*; do
    [ -e "$x" ] || continue
    n="${x##*/}"; [ "$n" = jq ] || [ -e "$S/nojq/$n" ] || ln -s "$x" "$S/nojq/$n"
  done
done
expect_exit 10 env PATH="$S/nojq" MAJORDOMUS_BIN="$S/answers-only" "$MJ" plan "done" I0005 || fail=1
expect_grep 'jq is not installed' || fail=1
[ "$(records)" = "$before_records" ] || note "a failed plan done wrote a record"
[ "$(cksum < "$L")" = "$before_ledger" ] || note "a failed plan done appended to the ledger"
[ "$(pj_status I0005)" = ACTIVE ] || note "a failed plan done moved I0005 to $(pj_status I0005)"

expect_exit 0 "$MJ" plan "done" I0005 || fail=1
[ "$(pj_status I0005)" = DONE ] || note "ACTIVE I0005 done through the executable is $(pj_status I0005)"

# ---------------------------------------------------------------- the resolver's executable (I5050)
# `plan done` runs the executable every command of this tree runs (mj_rust_resolve, ADR 0224).
# On 2026-12-05 it refused in a fresh worktree where every other command answered through the
# installed release of the tree's generation. Here MAJORDOMUS_BIN is unset and the tree's own
# executable is missing (CARGO_TARGET_DIR names an empty directory, which also leaves no
# sibling worktree to ask): a release stamped with this tree's commit answers and is named on
# stderr; one stamped with another commit does not, and done exits 12 with the resolver's
# reason and writes nothing. The release is a stand-in that hands its words to $RB.
mkdir -p "$S/empty-target" "$S/versions/9.9.9/bin"
REL="$S/versions/9.9.9/bin/majordomus"
# a heredoc, so that the stub's own `exit 0` is not read as this case leaving early (case 413)
cat > "$REL" <<STUB
#!/bin/sh
[ "\$1" = --version ] && { echo "majordomus 9.9.9"; exit 0; }
"$RB" "\$@"
STUB
chmod +x "$REL"
stamp() { printf '{\n  "schema": "majordomus/build/v1",\n  "version": "9.9.9",\n  "commit": "%s"\n}\n' "$1" > "$S/versions/9.9.9/RELEASE.json"; }
released() { env -u MAJORDOMUS_BIN -u MAJORDOMUS_BIN_COMMIT -u CARGO_BUILD_TARGET_DIR \
  CARGO_TARGET_DIR="$S/empty-target" MAJORDOMUS_INSTALLED_BIN="$REL" "$@"; }
for i in I0006 I0007; do
  pj_issue "$i" M000
  "$MJ" plan start "$i" >/dev/null 2>&1 || note "plan start $i failed"
  "$MJ" plan evidence "$i" --covers proof --type test --command true --result ok >/dev/null 2>&1 \
    || note "attaching evidence to $i failed"
done
git add -A >/dev/null 2>&1; git commit -qm "I0006 and I0007 active" >/dev/null 2>&1
stamp "$(git -C "$ROOT" rev-parse HEAD)"
expect_exit 0 released "$MJ" plan "done" I0006 || fail=1
expect_grep "plan done: .* is missing; answering through the installed release $REL" || fail=1
expect_grep 'plan: I0006 DONE' || fail=1
[ "$(pj_status I0006)" = DONE ] || note "I0006 done through a release of this generation is $(pj_status I0006)"
# the same resolver brings `start` its executable for the mesh claim (lib/common.sh)
# shellcheck disable=SC2016 # the words are the script's, expanded where it runs
[ "$(released bash -c '. "$1/lib/common.sh"; MJ_HOME="$1"; MJ_LIB_DIR="$1/lib"
       mj_mesh_task_bin && printf %s "$MJ_MESH_BIN"' _ "$ROOT" 2>/dev/null)" = "$REL" ] \
  || note "the mesh claim of start does not take the release of this generation"
git add -A >/dev/null 2>&1; git commit -qm "I0006 done" >/dev/null 2>&1
before_records="$(records)"; before_ledger="$(cksum < "$L")"
stamp 0000000000000000000000000000000000000000
expect_exit 12 released "$MJ" plan "done" I0007 || fail=1
expect_grep "is not of this tree's generation" || fail=1
expect_grep 'run: just build' || fail=1
expect_grep 'the runtime that moves an issue is not built' || fail=1
[ "$(records)" = "$before_records" ] || note "a done no executable answered changed a record"
[ "$(cksum < "$L")" = "$before_ledger" ] || note "a done no executable answered appended to the ledger"
[ "$(pj_status I0007)" = ACTIVE ] || note "a done no executable answered moved I0007 to $(pj_status I0007)"

[ "$fail" = 0 ] || exit 1
echo "    done requires a started issue in both engines: READY, CANCELLED and DONE are refused and write nothing; the shell's done is the capability's"
