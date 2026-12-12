# majordomus-covers: script:scripts/derive
# I5162: no lock trusts `mkdir`'s exit status.
#
# GitHub's ubuntu-latest is Ubuntu 26.04, whose `mkdir` is uutils coreutils 0.8.0: when
# mkdir(2) fails on a path that is a directory it still exits 0 (uutils #13970, fixed upstream
# after 0.8.0). I5161 found it when two `adr propose` runs both entered the identity lock
# (case 5204). Every other lock of the tree was the same `while ! mkdir "$lock"`, and each
# now holds on an owner file created O_EXCL by the shell's noclobber, which no `mkdir` binary
# can alter:
#
#   lib/common.sh         mj_lock_take, the generic lock (session close, the session pointer,
#                         the outbox drain), through mj_dir_lock_take
#   share/install/...     the installer's prefix lock, in the public install.sh, which must
#                         stay POSIX sh: it is run here by sh, and by dash and bash when present
#   lib/machine_lock.sh   the derive's machine lock, through `scripts/derive --locked`
#
# scripts/github-sync's apply lock uses mj_dir_lock_take too; case 894 meets it with a lying
# `mkdir`, in its own fixture.
#
# Each lock is met twice. First by a `mkdir` that exits 0 whenever the directory exists
# (mkdir_that_lies), so a held lock is always reported free: the locker must still wait, or
# give up as it did before, and leave the holder's owner as it was. Then by the race itself
# (mkdir_that_races): many lockers at once, each of which checks that it is alone inside.
# Before I5162 the first half of every section took a held lock.
. "$ROOT/test/lib.sh"
fail() { printf '    %s\n' "$*"; exit 1; }
mkdir_that_lies "$T/lies"
mkdir_that_races "$T/race"
LIES="$T/lies:$PATH"
RACE="$T/race:$PATH"
sleep 300 & live=$!
trap 'kill "$live" 2>/dev/null' EXIT
sh -c 'exit 0' & gone=$!; wait "$gone" 2>/dev/null || true

# One critical section, shared by every locker below: it fails loudly when somebody else is in.
cat > "$T/inside.sh" <<'EOF'
# inside.sh <dir>: enter, stay a moment, leave; a second process inside is a breach
[ -e "$1/inside" ] && echo breach >> "$1/breaches"
: > "$1/inside"
sleep 0.05
rm -f "$1/inside"
echo done >> "$1/entered"
EOF
# race <label> <n> <dir> <command...>: n lockers at once, each through the critical section
race() {
  local label="$1" n="$2" dir="$3" i pids="" p rc failed=0
  shift 3
  mkdir -p "$dir"; rm -f "$dir/breaches" "$dir/entered" "$dir/inside"
  for i in $(seq 1 "$n"); do
    "$@" > "$dir/out.$i" 2>&1 &
    pids="$pids $!"
  done
  i=0
  for p in $pids; do
    i=$((i + 1)); rc=0
    wait "$p" || rc=$?
    [ "$rc" = 0 ] || { failed=$((failed + 1)); echo "    $label: locker $i exited $rc:"; sed 's/^/    | /' "$dir/out.$i"; }
  done
  [ "$failed" = 0 ] || fail "$label: $failed of $n lockers failed"
  [ ! -s "$dir/breaches" ] || fail "$label: $(wc -l < "$dir/breaches" | tr -d ' ') breach(es) of the lock among $n lockers"
  [ "$(wc -l < "$dir/entered" | tr -d ' ')" = "$n" ] || fail "$label: $(wc -l < "$dir/entered" | tr -d ' ') of $n lockers went through"
  echo "    $label: $n lockers, one at a time"
}

# ---------------------------------------------------------------- mj_lock_take
cat > "$T/take.sh" <<'EOF'
# take.sh <lock> <section dir|-> : mj_lock_take, then the section, then mj_lock_release
. "$ROOT/lib/common.sh"
mj_lock_take "$1" || { echo "proceeded without the lock"; exit 9; }
echo "took it"
[ "$2" = - ] || sh "$T/inside.sh" "$2"
mj_lock_release
EOF
L="$T/state/locks/session-pointer"
take() { env PATH="$1" ROOT="$ROOT" T="$T" MJ_LOCK_WAIT="${WAIT:-100}" bash "$T/take.sh" "$L" "${2:--}"; }

# a live holder, and `mkdir` says the lock is free: the wait runs out, and the holder keeps it
mkdir -p "$L" && printf '%s\n' "$live" > "$L/owner"
WAIT=3 expect_exit 9 take "$LIES"
expect_grep 'session-pointer has been held for 0s; continuing without it'
[ "$(cat "$L/owner")" = "$live" ] || fail "mj_lock_take replaced a live holder's owner: $(cat "$L/owner")"
# an abandoned lock is broken by its age, as before, and taken
touch -t 202001010000 "$L"
expect_exit 0 take "$LIES"
expect_grep '^took it$'
[ ! -e "$L" ] || fail "mj_lock_take left the lock it released: $(ls -A "$L")"
# the release leaves a lock that names another process: it was broken and taken meanwhile
cat > "$T/taken-meanwhile.sh" <<'EOF'
. "$ROOT/lib/common.sh"
mj_lock_take "$1" || exit 9
printf 'another\n' > "$1/owner"
mj_lock_release
EOF
expect_exit 0 env PATH="$LIES" ROOT="$ROOT" bash "$T/taken-meanwhile.sh" "$L"
[ "$(cat "$L/owner" 2>/dev/null)" = another ] || fail "mj_lock_release removed a lock another process holds"
rm -rf "$L"
# the race
race "mj_lock_take" 12 "$T/sec.common" take "$RACE" "$T/sec.common"
[ ! -e "$L" ] || fail "the race left the lock behind"

# ---------------------------------------------------------------- the installer's lock
# Its functions, without the call to main; the shell is the one a user's `curl | sh` runs.
sed '/^main "\$@"$/d' "$ROOT/site/static/install.sh" > "$T/installer-lib.sh"
grep -q '^lock_prefix()' "$T/installer-lib.sh" || fail "site/static/install.sh has no lock_prefix"
cat > "$T/lock-prefix.sh" <<'EOF'
# lock-prefix.sh <prefix> <section dir|->: the installer's lock, its section and its release
. "$T/installer-lib.sh"
MJ_PREFIX="$1"
trap cleanup EXIT INT TERM HUP
lock_prefix
echo "took it"
[ "$2" = - ] || sh "$T/inside.sh" "$2"
EOF
P="$T/prefix"; mkdir -p "$P"
shells="sh"
for s in dash bash; do if command -v "$s" >/dev/null 2>&1; then shells="$shells $s"; fi; done
for s in $shells; do
  lock_prefix_in() { env PATH="$1" T="$T" MAJORDOMUS_LOCK_WAIT="${WAIT:-120}" "$s" "$T/lock-prefix.sh" "$P" "${2:--}"; }
  # a live installation holds the prefix, and `mkdir` says it is free
  mkdir -p "$P/.lock" && printf '%s\n' "$live" > "$P/.lock/pid"
  rc=0; out="$(WAIT=1 lock_prefix_in "$LIES" 2>&1)" || rc=$?
  [ "$rc" != 0 ] || fail "$s: an installation took a live installation's lock: $out"
  printf '%s\n' "$out" | grep -q "another installation is in progress" || fail "$s: the refusal was not said: $out"
  printf '%s\n' "$out" | grep -q "held by process $live, which is still running" || fail "$s: the holder was not named: $out"
  [ "$(cat "$P/.lock/pid")" = "$live" ] || fail "$s: a live installation's pid was replaced: $(cat "$P/.lock/pid")"
  # a stopped installation's lock is still taken over at once
  printf '%s\n' "$gone" > "$P/.lock/pid"
  rc=0; out="$(lock_prefix_in "$LIES" 2>&1)" || rc=$?
  [ "$rc" = 0 ] || fail "$s: a stopped installation's lock was not taken over: $out"
  printf '%s\n' "$out" | grep -q "took over the lock of an installation that was stopped: .*(process $gone is gone)" \
    || fail "$s: the takeover was not said: $out"
  [ ! -e "$P/.lock" ] || fail "$s: the installer left its lock behind: $(ls -A "$P/.lock")"
  race "install.sh under $s" 6 "$T/sec.install.$s" lock_prefix_in "$RACE" "$T/sec.install.$s"
  [ ! -e "$P/.lock" ] || fail "$s: the race left the lock behind"
done

# ---------------------------------------------------------------- the derive's machine lock
D="$ROOT/scripts/derive"
export MAJORDOMUS_DERIVE_LOCK="$T/machine/.derive.lock"
export MAJORDOMUS_DERIVE_PRIORITY="$T/machine/.derive.priority"
export MAJORDOMUS_DERIVE_POLL=1
mkdir -p "$T/machine"
mkdir "$MAJORDOMUS_DERIVE_LOCK" && printf 'other-session %s\n' "$live" > "$MAJORDOMUS_DERIVE_LOCK/owner"
derive_locked() { env PATH="$1" MAJORDOMUS_DERIVE_WAIT_MAX="${WAIT:-600}" "$D" --locked -- sh "$T/inside.sh" "${2:-$T}"; }
WAIT=2 expect_exit 75 derive_locked "$LIES"
expect_grep "waiting: .*held by other-session $live"
expect_grep 'gave up after'
grep -qx "other-session $live" "$MAJORDOMUS_DERIVE_LOCK/owner" \
  || fail "a derive took a live owner's machine lock: $(cat "$MAJORDOMUS_DERIVE_LOCK/owner")"
rm -rf "$MAJORDOMUS_DERIVE_LOCK"
race "scripts/derive --locked" 4 "$T/sec.derive" derive_locked "$RACE" "$T/sec.derive"
[ ! -e "$MAJORDOMUS_DERIVE_LOCK" ] || fail "the race left the machine lock behind"
