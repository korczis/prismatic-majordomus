# majordomus-covers: script:scripts/ui
# The UI audit waits for the server it starts by time, not by a count of polls (I5256).
#
# On 2026-12-16 ui-shard (4) of master's run 49553197892 ended at exit 12 on a loaded
# self-hosted runner, 32 s after its server was started and while that server was still
# loading the repository: the wait was 150 polls of 0.2 s, about 30 s when the port refuses at
# once. scripts/ui now polls until MJ_UI_READY_SECONDS after the start (180 by default).
#
# A stand-in executable plays a server that never listens. With MJ_UI_READY_SECONDS=3, the
# audit's navbar check must refuse with exit 12 no sooner than 3 s and name the 3 seconds;
# with 6 it must wait at least 6. A count of polls passes neither: its wait does not follow
# the variable.
. "$ROOT/test/lib.sh"
unset MAJORDOMUS_BIN MAJORDOMUS_BIN_COMMIT

fail() { printf '    %s\n' "$*"; exit 1; }
# A copy of scripts/ui and the libraries it sources, in a tree of its own whose stylesheet is a
# placeholder: the audit refuses before any server without one, and this checkout's is a build
# output the suite does not make.
mkdir -p repo/scripts repo/site/static stand-in
cp "$ROOT/scripts/ui" repo/scripts/ui
cp -R "$ROOT/lib" repo/lib
: > repo/site/static/app.css
cat > stand-in/majordomus <<'STANDIN'
#!/usr/bin/env bash
# a server that is slow to start: alive, never listening
exec sleep 120
STANDIN
chmod +x stand-in/majordomus
# a port nothing on the host listens on, so every poll is refused at once
port=$(( 20000 + $$ % 20000 ))

wait_for() {
  local seconds=$1 started ended status=0
  started=$(date +%s)
  MAJORDOMUS_BIN="$PWD/stand-in/majordomus" MJ_UI_READY_SECONDS=$seconds \
    repo/scripts/ui navbar --port "$port" >out.txt 2>err.txt || status=$?
  ended=$(date +%s)
  [ "$status" = 12 ] || fail "MJ_UI_READY_SECONDS=$seconds: exit $status, expected 12: $(tail -3 err.txt)"
  [ $((ended - started)) -ge "$seconds" ] \
    || fail "MJ_UI_READY_SECONDS=$seconds: gave up after $((ended - started)) s"
  # the stand-in never names the port it listens on, so the refusal names no origin (I5295)
  grep -q "did not answer on the address it never named within $seconds s" err.txt \
    || fail "MJ_UI_READY_SECONDS=$seconds: the refusal does not name the seconds: $(tail -1 err.txt)"
}

wait_for 3
wait_for 6
echo "ok: the audit's server is waited for by time, and the refusal names the seconds"
