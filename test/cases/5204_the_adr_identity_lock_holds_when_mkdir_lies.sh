# majordomus-covers: adr
# I5161: the adr identity lock holds when `mkdir` exits 0 on EEXIST.
#
# Master 84f3d183a009's validate run 48971524017 failed case 99_adr in suite-shard 4 with
# "adr-0005 was taken while this proposer held the identity lock". GitHub's ubuntu-latest is
# Ubuntu 26.04, whose `mkdir` is uutils coreutils 0.8.0: it stats the path, calls mkdir(2), and
# when the call fails answers 0 if the path is a directory (uutils issue #13970). Two
# proposers racing for an absent lock both exited 0 from `mkdir` and both went in. The lock
# now holds on the owner file, created O_EXCL by bash's noclobber, which no `mkdir` can alter.
#
# Both halves put a `mkdir` on PATH that answers as that binary does, and run the real one
# underneath. The first makes the loser's answer certain: `mkdir` exits 0 whenever the
# directory exists, so a live holder's lock and a live breaker's `.break` are each met by a
# `mkdir` that says "taken", and the proposer must still wait and refuse, write nothing, and
# leave the holder's owner as it was. The second is the race itself: sixteen proposers whose
# `mkdir` has the 0.8.0 window between its stat and its mkdir(2), every one of which must
# take its own identity. Before I5161 the first half wrote through a live holder and the
# second refused proposers with the message CI printed.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add . && git commit -qm base
adrs=.ai/repo/adrs
host="$(uname -n)"
real_mkdir="$(command -v mkdir)"
mkdir -p "$T/lies" "$T/race"
# exits 0 whenever the one directory it was given exists afterwards
cat > "$T/lies/mkdir" <<EOF
#!/bin/sh
[ \$# = 1 ] || exec "$real_mkdir" "\$@"
case "\$1" in -*) exec "$real_mkdir" "\$@" ;; esac
"$real_mkdir" "\$1" 2>/dev/null
[ -d "\$1" ]
EOF
# uutils 0.8.0: refuses a path its stat finds, else calls mkdir(2) and answers 0 for a
# directory however the call went; the sleep is the window a loaded runner opens
cat > "$T/race/mkdir" <<EOF
#!/bin/sh
[ \$# = 1 ] || exec "$real_mkdir" "\$@"
case "\$1" in -*) exec "$real_mkdir" "\$@" ;; esac
[ -e "\$1" ] && { echo "mkdir: cannot create directory '\$1': File exists" >&2; exit 1; }
sleep 0.02
"$real_mkdir" "\$1" 2>/dev/null || [ -d "\$1" ]
EOF
chmod +x "$T/lies/mkdir" "$T/race/mkdir"
records() { ls "$adrs"/[0-9]*.md 2>/dev/null | wc -l | tr -d ' '; }
lying() { env PATH="$T/lies:$PATH" MJ_ADR_LOCK_WAIT=5 "$MJ" "$@"; }

# ---------------------------------------------------------------- a live holder
mkdir "$adrs/.id.lock"
printf '%s %s\n' "$host" "$$" > "$adrs/.id.lock/owner"
expect_exit 13 lying adr propose "Past a live holder, told it is free"
expect_grep "has been held for too long \(by $host $$\)"
[ "$(records)" = 0 ] || { echo "    a proposer wrote through a live holder's lock:"; ls "$adrs"; exit 1; }
[ "$(cat "$adrs/.id.lock/owner")" = "$host $$" ] \
  || { echo "    the live holder's owner was replaced: $(cat "$adrs/.id.lock/owner")"; exit 1; }

# ---------------------------------------------------------------- a live breaker
# the holder is dead, and a live breaker holds `.break`: the lock is that breaker's to break
sleep 0 & dead=$!; wait "$dead"
printf '%s %s\n' "$host" "$dead" > "$adrs/.id.lock/owner"
mkdir "$adrs/.id.lock.break"
printf '%s %s\n' "$host" "$$" > "$adrs/.id.lock.break/owner"
expect_exit 13 lying adr propose "Past a live breaker, told it is free"
expect_grep 'id\.lock\.break, which stops a dead holder'
[ "$(records)" = 0 ] || { echo "    a proposer broke a lock under a live breaker:"; ls "$adrs"; exit 1; }
[ "$(cat "$adrs/.id.lock/owner")" = "$host $dead" ] \
  || { echo "    the lock under a live breaker was broken"; exit 1; }

# a proposer that holds the lock waits for the live breaker to release, and gives up saying so
rm -f "$adrs/.id.lock/owner"; rmdir "$adrs/.id.lock"
expect_exit 0 lying adr propose "Released past a live breaker"
expect_grep 'could not release the identity lock'
[ "$(records)" = 1 ] || { echo "    expected the one record, found $(records)"; exit 1; }
[ -f "$adrs/.id.lock/owner" ] || { echo "    a release went past a live breaker's .break"; exit 1; }
[ "$(cat "$adrs/.id.lock.break/owner")" = "$host $$" ] \
  || { echo "    the live breaker's .break was taken from it"; exit 1; }
rm -f "$adrs/.id.lock.break/owner"; rmdir "$adrs/.id.lock.break"
# its lock names a process that has ended, and the next proposer breaks it
expect_exit 0 lying adr propose "After the holder that could not release"
[ ! -e "$adrs/.id.lock" ] || { echo "    the lock was left behind"; exit 1; }
[ ! -e "$adrs/.id.lock.break" ] || { echo "    the break lock was left behind"; exit 1; }
[ "$(records)" = 2 ] || { echo "    expected two records, found $(records)"; exit 1; }

# ---------------------------------------------------------------- the race
n=16
pids=""
for i in $(seq 1 "$n"); do
  env PATH="$T/race:$PATH" "$MJ" adr propose "Raced decision $i" >"$T/race.$i.out" 2>&1 &
  pids="$pids $!"
done
i=0; failed=0
for p in $pids; do
  i=$((i + 1)); rc=0
  wait "$p" || rc=$?
  if [ "$rc" != 0 ]; then
    failed=$((failed + 1))
    echo "    raced proposer $i of $n exited $rc; it said:"
    sed 's/^/    | /' "$T/race.$i.out"
  fi
done
[ "$failed" = 0 ] || { echo "    $failed of $n raced proposers failed"; exit 1; }
want=$((n + 2))
ids="$(ls "$adrs"/[0-9]*.md | sed 's|.*/||' | cut -c1-4 | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$(records)" = "$want" ] && [ "$ids" = "$want" ] \
  || { echo "    $n raced proposals left $(records) records with $ids identities:"; ls "$adrs"; exit 1; }
told="$(cat "$T"/race.*.out | sed -n 's/^proposed: \(adr-[0-9]*\) .*/\1/p' | LC_ALL=C sort -u | wc -l | tr -d ' ')"
[ "$told" = "$n" ] || { echo "    $n raced proposers reported $told distinct identities"; exit 1; }
[ ! -e "$adrs/.id.lock" ] && [ ! -e "$adrs/.id.lock.break" ] \
  || { echo "    the race left a lock behind"; ls -la "$adrs"; exit 1; }
