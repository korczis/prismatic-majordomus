# majordomus-covers: doctor
# A shell wait loop older than its bound is a doctor finding (I4584, rule
# project.every-wait-is-bounded): one WARN per loop with its pid, age, resident size and
# command; a loop stopped, or younger than the bound, is not named; a bound that is not a
# number is said and the default used. The runner turns the scan off for every other case
# (MAJORDOMUS_WAIT_LOOPS=off); this one turns it back on.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null && git commit -qm install
unset MAJORDOMUS_WAIT_LOOPS

# --- a real loop, past a bound of one second
bash -c 'until false; do sleep 1; done' &
loop=$!
trap 'kill "$loop" 2>/dev/null || true' EXIT
sleep 3
MAJORDOMUS_WAIT_LOOP_BOUND_SECONDS=1 "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq "^WARN +process +pid $loop — a shell wait loop has run for [0-9]+m[0-9]{2}s \(bound 1s\), resident [0-9.]+ MiB: bash -c until false; do sleep 1; done — rule project\.every-wait-is-bounded +\[reproduce: .*kill $loop\)\]" "$T/doctor.out" || {
  echo "    doctor does not name the wait loop $loop"; grep -E 'process|wait' "$T/doctor.out"; exit 1; }

# --- a bound that is not a number is said, and the default (30 minutes) used: a loop seconds old is not named
MAJORDOMUS_WAIT_LOOP_BOUND_SECONDS=soon "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq "^WARN +process +wait-loops — MAJORDOMUS_WAIT_LOOP_BOUND_SECONDS='soon' is not a number of seconds; the default 1800 is used" "$T/doctor.out" || {
  echo "    a bound that is not a number is not reported"; grep -E 'process' "$T/doctor.out"; exit 1; }
grep -q "pid $loop " "$T/doctor.out" && { echo "    the default bound was not used"; exit 1; }

# --- the loop stopped: the finding is gone
kill "$loop"; wait "$loop" 2>/dev/null || true
MAJORDOMUS_WAIT_LOOP_BOUND_SECONDS=1 "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -q "pid $loop " "$T/doctor.out" && { echo "    a stopped loop is still named"; exit 1; }

# --- a fake clock: a process table whose loops are hours and days old, under the default bound
mkdir -p "$T/stub"
token="$(printf 'x%.0s' $(seq 1 40))"
cat > "$T/table.txt" <<TABLE
  4101 2-01:00:00 51380224 /bin/zsh -c until grep -q done /tmp/x.log; do sleep 30; done
  4102 01:02:03  20480 -zsh
  4103 01:02:03  20480 /usr/bin/python3 -c while True: sleep(1)
  4104 45:00  2048 bash -c while :; do sleep 5; done
  4105 10:00  2048 bash -c while :; do sleep 5; done
  4106 03:00:00  1024 bash -c until false; do sleep 9; done
  4107 03:00:00  1024 bash -c until curl -s -H 'Authorization: Bearer $token' https://service.invalid/a/path/long/enough/to/reach/the/cut/of/the/line; do sleep 9; done
  4108 03:00:00  1024 bash -c until test -f /a/path/that/is/long/enough/to/push/the/header/onto/the/place/where/the/line/is/cut/ready; do curl -s -H 'Authorization: Bearer $token'; sleep 9; done
TABLE
printf '#!/bin/sh\ncat "%s"\n' "$T/table.txt" > "$T/stub/ps"
chmod +x "$T/stub/ps"
PATH="$T/stub:$PATH" "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq '^WARN +process +pid 4101 — a shell wait loop has run for 2d01h \(bound 1800s\), resident 50176\.0 MiB: /bin/zsh -c until grep -q done /tmp/x\.log; do sleep 30; done' "$T/doctor.out" || {
  echo "    a loop two days old is not named with its age and size"; grep -E 'process' "$T/doctor.out"; exit 1; }
grep -Eq '^WARN +process +pid 4104 — a shell wait loop has run for 45m00s ' "$T/doctor.out" || {
  echo "    a loop 45 minutes old is not named"; grep -E 'process' "$T/doctor.out"; exit 1; }
for p in 4102 4103 4105; do
  grep -q "pid $p " "$T/doctor.out" && { echo "    pid $p is not a shell wait loop past the bound, and is named"; exit 1; }
done
grep -Eq '^WARN +process +pid 4106 — a shell wait loop has run for 3h00m ' "$T/doctor.out" || {
  echo "    a loop three hours old is not named in hours"; grep -E 'process' "$T/doctor.out"; exit 1; }

# --- a credential in a loop's command line is not printed, not even the half a cut would leave
for p in 4107 4108; do
  grep -q "pid $p — a shell wait loop" "$T/doctor.out" || { echo "    the loop $p is not named"; grep process "$T/doctor.out"; exit 1; }
done
grep -q 'xxxxx' "$T/doctor.out" && { echo "    doctor printed a credential of a loop's command line"; exit 1; }
grep -qF '[redacted:bearer-token]' "$T/doctor.out" || { echo "    the redaction is not named"; exit 1; }

# --- a process table that cannot be read is said, never taken for a machine with no loop
printf '#!/bin/sh\nexit 1\n' > "$T/stub/ps"
PATH="$T/stub:$PATH" "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -Eq "^WARN +process +wait-loops — the account's processes could not be read" "$T/doctor.out" || {
  echo "    an unreadable process table is not reported"; grep process "$T/doctor.out"; exit 1; }

# --- the scan turned off says nothing about any loop
MAJORDOMUS_WAIT_LOOPS=off PATH="$T/stub:$PATH" "$MJ" doctor > "$T/doctor.out" 2>&1 || true
grep -q '^WARN  *process ' "$T/doctor.out" && { echo "    MAJORDOMUS_WAIT_LOOPS=off still scans"; exit 1; }
exit 0
