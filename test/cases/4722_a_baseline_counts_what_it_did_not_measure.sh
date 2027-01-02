# majordomus-exclusive: starts servers in disposable checkouts and samples their processes; a busy pool changes what it measures
# majordomus-covers: none
# majordomus-timeout: 600
#
# scripts/fabric-baseline is the evidence of gate G1 (I4722), so what it reports has to be what
# happened. Case 4663 proves the measurement at L1 and L2; this one proves that it does not
# mistake something else for one. Most of it runs the real executable behind a stand-in that
# answers only `mcp`, so the refusals are exact and need no broken server:
#
#   A. a run without bash 5's clock is measured with jq's, and the document says when, on how
#      many processors, at what load and by which command, and names no path of the machine;
#   B. a tool error carries the call's id like a success does, and is a failed attachment. The
#      marked fixture of A is used again, and the answer kept there is not taken for this one;
#   C. a JSON-RPC error is a failed attachment as well;
#   D. half a line is not an answer: the wait ends, and is timed, at the complete one;
#   E. refused (exit 3) with nothing made: a temporary directory inside a git work tree, a
#      marker that is a symbolic link, and a machine whose process table cannot be read.
#      --help names the exit code, with the others.
#   F. a launcher supplied through the environment or --bin is rejected before fixture setup.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || skip "jq not installed"
command -v lsof >/dev/null 2>&1 || skip "lsof not installed"
FB="$ROOT/scripts/fabric-baseline"
# Beside the case's own temporary repository, for the reason case 4663 gives.
FX="$(mktemp -d "${TMPDIR:-/tmp}/mj-4722.XXXXXX")"; FX="$(cd "$FX" && pwd -P)"
trap 'rm -rf "$FX"' EXIT

export BASELINE_REAL_BIN="$RB"
cat > "$FX/majordomus" <<'STUB'
#!/usr/bin/env bash
[ "$1" = mcp ] || exec "$BASELINE_REAL_BIN" "$@"
case "$BASELINE_ANSWER" in
  tool-error) printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[]}}' ;;
  rpc-error)  printf '%s\n' '{"jsonrpc": "2.0", "id": 2, "error": {"code": -32603, "message": "no"}}' ;;
  in-halves)  printf '%s' '{"jsonrpc":"2.0","id":2,'; sleep 2; printf '%s\n' '"result":{"content":[]}}' ;;
esac
cat >/dev/null
STUB
chmod +x "$FX/majordomus"

measure() {   # measure <name> <executable> <fixture> [env assignments...]
  local name="$1" bin="$2" fixture="$3" rc=0; shift 3
  env "$@" "$FB" --level L1 --runs 1 --hold 3 --bin "$bin" --fixture "$fixture" --out "$T/$name.json" 2> "$T/$name.err" || rc=$?
  [ "$rc" = 0 ] || { echo "    $name: the baseline exited $rc"; sed 's/^/    | /' "$T/$name.err"; exit 1; }
}
holds() {   # holds <name> <jq condition> <what is wrong when it does not>
  jq -e "$2" "$T/$1.json" >/dev/null || { echo "    $1: $3:"; jq -c '{machine, run: .runs[0]}' "$T/$1.json"; exit 1; }
}

# ------------------------------------------------------------- A. the clock, and the conditions
mkdir "$FX/reused"
echo 'unset EPOCHREALTIME' > "$FX/no-clock"   # what bash 3.2 and 4 have: every bash reads this first
before="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
measure clock "$RB" "$FX/reused" BASH_ENV="$FX/no-clock"
after="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
holds clock '.runs[0] | .failures == {enter: 0, ready: 0, attach: 0} and (.attach_ms | length) == 1 and .attach_ms[0] > 0 and .attach_ms[0] < 30000' \
  "no plausible latency without EPOCHREALTIME"
holds clock ".machine.measured_at >= \"$before\" and .machine.measured_at <= \"$after\"" "the document does not say when it was measured"
holds clock '(.machine.cpus | type) == "number" and .machine.cpus >= 1 and (.machine.load_1m | type) == "number"' \
  "the document does not say how many processors or what load"
holds clock '.machine.command == "scripts/fabric-baseline --level L1 --runs 1 --hold 3"' "the document does not name its command"
if grep -F "$FX" "$T/clock.json" >/dev/null; then echo "    the document names a path of this machine"; exit 1; fi

# ------------------------------------------------- B. a tool error, in the fixture A has used
measure tool-error "$FX/majordomus" "$FX/reused" BASELINE_ANSWER=tool-error
holds tool-error '.runs[0] | .attempts.attach == 1 and .failures.attach == 1 and .attach_ms == []' "a tool error was counted as an attachment"
[ "$(find "$FX/reused" -mindepth 1 -maxdepth 1 -name 'measurement.*' | wc -l | tr -d ' ')" = 2 ] \
  || { echo "    two measurements in one marked fixture shared a directory:"; ls -A "$FX/reused"; exit 1; }

# ------------------------------------------------------------------------ C. a JSON-RPC error
mkdir "$FX/c"
measure rpc-error "$FX/majordomus" "$FX/c" BASELINE_ANSWER=rpc-error
holds rpc-error '.runs[0] | .attempts.attach == 1 and .failures.attach == 1 and .attach_ms == []' "a JSON-RPC error was counted as an attachment"

# ----------------------------------------------------------------------------- D. half a line
mkdir "$FX/d"
measure in-halves "$FX/majordomus" "$FX/d" BASELINE_ANSWER=in-halves
holds in-halves '.runs[0] | .failures.attach == 0 and (.attach_ms | length) == 1 and .attach_ms[0] >= 2000' \
  "the wait ended before the answer was complete"

# ------------------------------------------------------------------------------- E. refusals
refused() {   # refused <name> <what the refusal says> <command...>
  local name="$1" says="$2" rc=0; shift 2
  "$@" > /dev/null 2> "$T/$name.err" || rc=$?
  [ "$rc" = 3 ] || { echo "    $name: not refused (exit $rc)"; sed 's/^/    | /' "$T/$name.err"; exit 1; }
  grep -F "$says" "$T/$name.err" >/dev/null || { echo "    $name: the refusal does not say why:"; cat "$T/$name.err"; exit 1; }
}
"$FB" --help | grep -F '# Exit: 0 measured' >/dev/null || { echo "    --help ends before the exit codes"; exit 1; }
mkdir -p "$FX/work-tree/tmp"; git -C "$FX/work-tree" init -q .
refused work-tree 'the temporary directory is inside a git work tree' \
  env TMPDIR="$FX/work-tree/tmp" "$FB" --level L1 --runs 1 --bin "$RB"
[ -z "$(ls -A "$FX/work-tree/tmp")" ] || { echo "    a refused temporary directory was written to"; exit 1; }

mkdir "$FX/linked"; echo keep > "$FX/linked/user-file"
ln -s user-file "$FX/linked/.fabric-baseline-fixture"
refused linked-marker 'is not empty and does not carry' "$FB" --level L1 --runs 1 --bin "$RB" --fixture "$FX/linked"
[ "$(cat "$FX/linked/user-file")" = keep ] || { echo "    the file behind a linked marker was changed"; exit 1; }

mkdir "$FX/no-ps" "$FX/e"
printf '#!/bin/sh\nexit 1\n' > "$FX/no-ps/ps"; chmod +x "$FX/no-ps/ps"
refused no-process-table 'the process table is unavailable' \
  env PATH="$FX/no-ps:$PATH" "$FB" --level L1 --runs 1 --bin "$RB" --fixture "$FX/e"
[ -z "$(find "$FX/e" -name 'measurement.*')" ] || { echo "    a measurement was begun without a process table"; exit 1; }

# The missing directory would give exit 3 if the launcher guard ran too late.
launcher="$ROOT/bin/majordomus"
expect_exit 12 env MAJORDOMUS_BIN="$launcher" "$FB" --level L1 --fixture "$FX/missing"
expect_exit 12 env MAJORDOMUS_BIN="$RB" "$FB" --level L1 --bin "$launcher" --fixture "$FX/missing"
[[ "$LAST_OUT" == *'MAJORDOMUS_BIN names'*'launcher'* ]] || {
  echo "    the baseline did not identify the launcher"; exit 1
}
expect_exit 3 env MAJORDOMUS_BIN="$launcher" "$FB" --level L1 --bin "$RB" --fixture "$FX/missing"
