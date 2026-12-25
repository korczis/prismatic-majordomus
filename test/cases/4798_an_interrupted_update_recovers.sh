# claims: installer-verifies-before-installing
# I3178: a self update killed at any stage leaves a usable installation.
#
# `majordomus self update` re-runs the published installer (ADR 0161, I2720), so the installer
# is where an update can be stopped half way: a SIGKILL from a supervisor, a reboot, a TERM
# from a timeout. This case stops the real installer, served a real fixture release over a
# real HTTP connection, at every stage — an interrupted download, the digest, the unpack, the
# health check of the unpacked executable — and then before every rename and every removal
# it makes while it swaps the trees, on an upgrade and on a reinstall of the same version,
# with SIGKILL (no trap runs) and with SIGTERM (the trap runs). After each stop:
#
#   - the launcher runs and names a version, the previous one or the new one, and before the
#     swap it is the previous one; the MCP launcher reaches an executable;
#   - the next run is not held up: a lock whose process is gone is taken over at once, a tree
#     moved aside is put back, and every leftover is swept, so the prefix ends holding the new
#     version, its two launchers and nothing else.
#
# Then two updates at once end with one winner and no torn prefix, also when they start on a
# lock a stopped installation left; and the lock's own edges are held: a lock that names no
# process, a stopped lock breaker, a live holder waited for and named, and a bound that is not
# a number.
#
# The stops are made by a shim on PATH that stands in for one command the installer runs
# (curl, the digest tool, tar, sed, mv, rm), lets every other call through to the real one,
# and on the Nth matching call signals the installer. The rename and removal stops are not
# listed here: each loop stops the Nth call for N = 1, 2, ... until a run makes fewer calls
# than N, so a rename added to the installer is stopped too. Nothing outside $T is touched.
. "$ROOT/test/lib.sh"
MJB="$(rust_bin)" || rust_bin_exit $?
command -v curl >/dev/null 2>&1 || skip "no curl"

die() { echo "    $*"; exit 1; }

FIX="$T/fixture"; mkdir -p "$FIX/releases"
start_http "$FIX" || skip "no python3 or node to serve a fixture release"
trap 'stop_http' EXIT INT TERM HUP

REAL_VERSION="$("$ROOT/scripts/release-version")"; VERSION="${REAL_VERSION%%-*}"
OLD="0.0.9"
# the older release first, then this tree's: latest.json names the newer one
for v in "$OLD" ""; do
  MAJORDOMUS_DIST_BIN="$MJB" "$ROOT/scripts/release-fixture" --out "$FIX" --base-url "$HTTP_BASE" \
    ${v:+--version "$v"} > "$T/fixture.log" 2>&1 \
    || { tail -20 "$T/fixture.log" | sed 's/^/      /'; die "the fixture release ${v:-$VERSION} could not be built"; }
done
host="$("$MJB" distribution --repo "$ROOT" build --format json 2>/dev/null | sed -n 's/.*"target": "\([^"]*\)".*/\1/p' | head -n 1)"
name="$("$MJB" distribution --repo "$ROOT" artifact --target "$host" --tag "v$VERSION" --format text 2>/dev/null | sed -n 1p)"
[ -n "$name" ] && [ -f "$FIX/$name" ] || die "the fixture serves no archive for $host at v$VERSION"

HOMEDIR="$T/home"
BIN="$HOMEDIR/.local/bin"
PREFIX="$HOMEDIR/.local/share/majordomus"
# the installer's own temporary directories stay inside $T, where a stopped run leaves them
TMPROOT="$T/tmp"; mkdir -p "$TMPROOT"
inst_env() {
  env HOME="$HOMEDIR" TMPDIR="$TMPROOT" \
      MAJORDOMUS_RELEASE_BASE_URL="$HTTP_BASE" MAJORDOMUS_INSECURE_BASE_URL=1 \
      MAJORDOMUS_LOCK_WAIT="${LOCK_WAIT:-10}" "$@"
}
install_run() { inst_env sh "$ROOT/site/static/install.sh" "$@" 2>&1; }

# --- the shim ----------------------------------------------------------------------------------
SHIM="$T/shim"; mkdir -p "$SHIM"
cat > "$SHIM/fault" <<'SH'
#!/bin/sh
# Stands in for the command it is named after. Every call goes to the real command, except
# the FAULT_NTH-th call of FAULT_CMD whose arguments contain FAULT_HAS: that one signals the
# installer (its pid is in $FAULT_DIR/pid) with FAULT_SIGNAL, before the real command runs
# (FAULT_WHEN=before), after it (after), or after it with its download cut to 4 KiB
# (partial). It runs no command it may stand in for.
me=${0##*/}
real=''
old_ifs=$IFS; IFS=:
for d in $PATH; do
  [ "$d" = "$FAULT_SHIM" ] && continue
  if [ -x "$d/$me" ]; then real="$d/$me"; break; fi
done
IFS=$old_ifs
[ -n "$real" ] || { echo "fault shim: no real $me on PATH" >&2; exit 127; }
# HOLD_RULES names a file of lines `cmd|glob|mark|until|after[|nth]`: a call of cmd whose
# arguments match the glob touches mark, waits until the file until exists (at most HOLD_LIMIT
# tenths of a second, 300 by default), runs, and then touches after. With nth, only the nth
# such call does (counted per rule, beside the rules file). Two installers are put in one
# order by them.
after=''
if [ -n "${HOLD_RULES:-}" ]; then
  h_line=0
  while IFS='|' read -r h_cmd h_glob h_mark h_until h_after h_nth; do
    h_line=$((h_line + 1))
    [ "$me" = "$h_cmd" ] || continue
    case " $* " in $h_glob) ;; *) continue ;; esac
    if [ -n "$h_nth" ]; then
      h_seen=$(( $(cat "$HOLD_RULES.$h_line" 2>/dev/null || echo 0) + 1 ))
      echo "$h_seen" > "$HOLD_RULES.$h_line"
      [ "$h_seen" = "$h_nth" ] || continue
    fi
    if [ -n "$h_mark" ]; then : > "$h_mark"; fi
    w=0
    while [ -n "$h_until" ] && [ ! -e "$h_until" ] && [ "$w" -lt "${HOLD_LIMIT:-300}" ]; do
      sleep 0.1; w=$((w + 1))
    done
    if [ -n "$h_after" ]; then after=$h_after; fi
  done < "$HOLD_RULES"
fi
if [ -n "$after" ]; then
  rc=0; "$real" "$@" || rc=$?
  : > "$after"
  exit "$rc"
fi
if [ "$me" = "${FAULT_CMD:-}" ] && [ ! -e "$FAULT_DIR/fired" ]; then
  case " $* " in
    *"$FAULT_HAS"*)
      n=$(( $(cat "$FAULT_DIR/count" 2>/dev/null || echo 0) + 1 ))
      echo "$n" > "$FAULT_DIR/count"
      if [ "$n" -eq "$FAULT_NTH" ]; then
        case "$FAULT_WHEN" in
          after) "$real" "$@" || true ;;
          partial)
            "$real" "$@" >/dev/null 2>&1 || true
            dest=''; prev=''
            for a in "$@"; do [ "$prev" = -o ] && dest=$a; prev=$a; done
            dd if="$dest" of="$dest.part" bs=1024 count=4 2>/dev/null
            cat "$dest.part" > "$dest"
            ;;
        esac
        printf '%s %s\n' "$me" "$*" > "$FAULT_DIR/fired"
        kill -"$FAULT_SIGNAL" "$(cat "$FAULT_DIR/pid")"
        exit 1
      fi
      ;;
  esac
fi
exec "$real" "$@"
SH
chmod 0755 "$SHIM/fault"
for c in curl sha256sum openssl tar sed mv rm; do
  command -v "$c" >/dev/null 2>&1 && ln -s fault "$SHIM/$c"
done
if command -v sha256sum >/dev/null 2>&1; then DIGEST=sha256sum; else DIGEST=openssl; fi

# faulted <label> <signal> <cmd> <has> <nth> <when> [installer args...]
# Runs the installer under the shim; sets FD (its fault directory), FIRED, KILLED (its pid)
# and RC. The installer is reaped before this returns, so its pid is a process that is gone.
run_n=0
faulted() {
  label=$1 sig=$2 cmd=$3 has=$4 nth=$5 when=$6; shift 6
  run_n=$((run_n + 1)); FD="$T/fault.$run_n"; mkdir -p "$FD"
  inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" FAULT_DIR="$FD" FAULT_CMD="$cmd" \
      FAULT_HAS="$has" FAULT_NTH="$nth" FAULT_WHEN="$when" FAULT_SIGNAL="$sig" \
      sh -c 'echo $$ > "$FAULT_DIR/pid"; exec sh "$0" "$@"' "$ROOT/site/static/install.sh" "$@" \
      > "$FD/out" 2>&1 &
  RC=0; wait $! || RC=$?
  KILLED=$(cat "$FD/pid")
  FIRED=0; [ -e "$FD/fired" ] && FIRED=1
  return 0
}

# --- the two states every stop starts from -------------------------------------------------------
snap() { rm -rf "$T/snap.$1"; cp -Rp "$HOMEDIR" "$T/snap.$1"; }
restore() { rm -rf "$HOMEDIR"; cp -Rp "$T/snap.$1" "$HOMEDIR"; }
mkdir -p "$HOMEDIR"
out="$(install_run --version "v$OLD")" || die "the older release did not install: $out"
[ "$("$BIN/majordomus" version)" = "majordomus $OLD" ] || die "the older release is not what runs"
snap old
out="$(install_run)" || die "the upgrade did not install: $out"
[ "$("$BIN/majordomus" version)" = "majordomus $VERSION" ] || die "the upgrade is not what runs"
clean_launcher="$(sha256_of_file "$BIN/majordomus")"
clean_mcp="$(sha256_of_file "$BIN/majordomus-mcp")"
snap new

# usable <label> <versions...>: the launcher runs and names one of the versions given, and the
# MCP launcher reaches an executable.
usable() {
  ulabel=$1; shift
  v="$("$BIN/majordomus" version 2>&1)" || die "$ulabel: the launcher does not run: $v"
  ok=0
  for want in "$@"; do [ "$v" = "majordomus $want" ] && ok=1; done
  [ "$ok" = 1 ] || die "$ulabel: the launcher says '$v', not one of: $*"
  reach=0
  for t in $(sed -n 's/.*exec "\([^"]*\)".*/\1/p' "$BIN/majordomus-mcp"); do
    [ -x "$t" ] && reach=1
  done
  [ "$reach" = 1 ] || { cat "$BIN/majordomus-mcp"; die "$ulabel: the MCP launcher reaches no executable"; }
}

# recovered <label>: the next run, bounded to a few seconds of waiting, installs; a lock the
# stopped run left is taken over by name, a tree it moved aside is put back, and the prefix
# ends holding the new version, its two launchers and nothing else.
recovered() {
  rlabel=$1
  left_lock=0; [ -d "$PREFIX/.lock" ] && left_lock=1
  aside=0
  if [ ! -d "$PREFIX/versions/$VERSION" ]; then
    for x in "$PREFIX/versions/.$VERSION.replaced."*; do
      if [ -e "$x" ]; then aside=1; fi
    done
  fi
  out="$(LOCK_WAIT=3 install_run --force)" || die "$rlabel: the next run failed: $out"
  printf '%s\n' "$out" | grep -q "installed successfully" || die "$rlabel: the next run did not install: $out"
  if [ "$left_lock" = 1 ]; then
    printf '%s\n' "$out" | grep -q "took over the lock of an installation that was stopped" \
      || die "$rlabel: the stale lock was not taken over by name: $out"
  fi
  if [ "$aside" = 1 ]; then
    printf '%s\n' "$out" | grep -q "restoring $PREFIX/versions/$VERSION" \
      || die "$rlabel: the tree moved aside was not put back by name: $out"
  fi
  [ "$("$BIN/majordomus" version)" = "majordomus $VERSION" ] || die "$rlabel: the next run left another version"
  [ "$(ls -A "$PREFIX" | tr '\n' ' ')" = "versions " ] || die "$rlabel: the prefix holds more than its trees: $(ls -A "$PREFIX")"
  [ "$(ls -A "$PREFIX/versions" | tr '\n' ' ')" = "$VERSION " ] || die "$rlabel: the trees are $(ls -A "$PREFIX/versions")"
  [ "$(ls -A "$BIN" | tr '\n' ' ')" = "majordomus majordomus-mcp " ] || die "$rlabel: the launcher directory holds $(ls -A "$BIN")"
  [ "$(sha256_of_file "$BIN/majordomus")" = "$clean_launcher" ] || { cat "$BIN/majordomus"; die "$rlabel: the launcher is not the one a clean install writes"; }
  [ "$(sha256_of_file "$BIN/majordomus-mcp")" = "$clean_mcp" ] || die "$rlabel: the MCP launcher is not the one a clean install writes"
}

# after_kill <label>: what a SIGKILL leaves before the recovery is asked of it
lock_names_killed() {
  [ -d "$PREFIX/.lock" ] || die "$1: no lock was left, so the takeover is not exercised"
  [ "$(cat "$PREFIX/.lock/pid" 2>/dev/null)" = "$KILLED" ] || die "$1: the lock does not name the stopped installer $KILLED"
}

# --- 1-4. a stop before the swap: the previous version runs, untouched --------------------------
# The archive is unpacked twice and its launcher asked for its version twice: once into a
# directory of its own before the lock, where the native executable is probed (I2106), and
# once into the staging tree under the lock. <nth> names which matching call is stopped.
stage() { # <label> <cmd> <has> <nth> <when> <lock left: 0|1>
  restore old
  faulted "$1" KILL "$2" "$3" "$4" "$5"
  [ "$FIRED" = 1 ] || die "$1: the stop never happened (the installer made no matching $2 call): $(cat "$FD/out")"
  [ "$RC" != 0 ] || die "$1: a stopped installer exited 0"
  usable "$1" "$OLD"
  [ -d "$PREFIX/versions/$VERSION" ] && die "$1: a tree of the new version exists before the swap"
  if [ "$6" = 1 ]; then
    lock_names_killed "$1"
    [ -d "$PREFIX/.staging.$KILLED" ] || die "$1: the staging tree it was killed in is not there"
  else
    [ -e "$PREFIX/.lock" ] && die "$1: a lock was taken before the archive was verified"
  fi
  recovered "$1"
}
stage "an interrupted download" curl "$name" 1 partial 0
stage "a kill while verifying the digest" "$DIGEST" "$name" 1 before 0
stage "a kill after unpacking the probe" tar "-xzf" 1 after 0
stage "a kill after unpacking" tar ".staging." 1 after 1
stage "a kill during the health check" sed '\(.*\)' 2 before 1

# --- 5. every rename and every removal of the swap, killed and terminated -------------------------
every_call() { # <from snapshot> <signal> <cmd> <label> [installer args...]
  from=$1 sig=$2 cmd=$3 label=$4; shift 4
  nth=1
  while :; do
    restore "$from"
    faulted "$label #$nth" "$sig" "$cmd" "" "$nth" before "$@"
    if [ "$FIRED" = 0 ]; then
      [ "$RC" = 0 ] || die "$label: a run past its last $cmd failed: $(cat "$FD/out")"
      [ "$nth" -gt 1 ] || die "$label: the installer made no $cmd call at all"
      break
    fi
    usable "$label #$nth ($(cat "$FD/fired"))" "$OLD" "$VERSION"
    if [ "$sig" = TERM ]; then
      [ -e "$PREFIX/.lock" ] && die "$label #$nth: a terminated installer kept its lock"
      for x in "$PREFIX"/.staging.*; do
        if [ -e "$x" ]; then die "$label #$nth: a terminated installer kept its staging tree $x"; fi
      done
    fi
    recovered "$label #$nth"
    nth=$((nth + 1))
  done
  echo "    $label: $((nth - 1)) stop(s)"
}
every_call old KILL mv "an upgrade killed before rename"
every_call old KILL rm "an upgrade killed before removal"
every_call new KILL mv "a reinstall killed before rename" --force
every_call new KILL rm "a reinstall killed before removal" --force
every_call new TERM mv "a reinstall terminated before rename" --force

# --- 6. two updates at once: one winner, no torn prefix ---------------------------------------------
# Whichever takes the lock stops at its unpack into the staging tree, under the lock, until the
# other has said that it waits. A fixed pause there was a guess about the runner: on 2026-12-06
# the two never overlapped and the case failed with no fault in the installer. So was the
# shim's 30 s bound on that hold: the lock is taken only after the download, both digests and
# the probe of the unpacked executable, and on 2026-12-14 (master validate 49263950521, a
# shard running ten cases at once) the other update reached it more than 30 s after the first,
# the holder went on alone, and again neither waited (I5207). The hold and the watch that ends
# it are bounded together by RACE_LIMIT, far beyond any runner's stagger and still an end.
RACE_LIMIT=2400 # tenths of a second
race() { # <label> [more hold rules for both, with @me and @other for the two sides]
  H="$T/hold-race"; rm -rf "$H"; mkdir -p "$H"
  for side in a b; do
    rm -rf "$T/race.$side"; mkdir -p "$T/race.$side"; : > "$T/race.$side/out"
    if [ "$side" = a ]; then other=b; else other=a; fi
    printf '%s\n' "tar|*.staging.*||$H/waits|" ${2:+"$2"} \
      | sed -e "s#@me#$H/$side#g" -e "s#@other#$H/$other#g" > "$H/$side.rules"
  done
  ( n=0
    while [ "$n" -lt "$RACE_LIMIT" ]; do
      if grep -q "waiting for another installation" "$T/race.a/out" "$T/race.b/out"; then : > "$H/waits"; break; fi
      sleep 0.1; n=$((n + 1))
    done ) & watch=$!
  LOCK_WAIT=60 inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/a.rules" \
    HOLD_LIMIT="$RACE_LIMIT" sh "$ROOT/site/static/install.sh" --force > "$T/race.a/out" 2>&1 & a=$!
  LOCK_WAIT=60 inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/b.rules" \
    HOLD_LIMIT="$RACE_LIMIT" \
    sh "$ROOT/site/static/install.sh" --force --version "v$OLD" > "$T/race.b/out" 2>&1 & b=$!
  ra=0; wait "$a" || ra=$?
  rb=0; wait "$b" || rb=$?
  kill "$watch" 2>/dev/null || true; wait "$watch" 2>/dev/null || true
  [ "$ra" = 0 ] || die "$1: the first update failed: $(cat "$T/race.a/out")"
  [ "$rb" = 0 ] || die "$1: the second update failed: $(cat "$T/race.b/out")"
  cat "$T/race.a/out" "$T/race.b/out" > "$T/race.out"
  [ "$(grep -c "waiting for another installation" "$T/race.out")" = 1 ] \
    || die "$1: the two updates did not meet at the lock exactly once: $(cat "$T/race.out")"
  winner="$("$BIN/majordomus" version | sed 's/^majordomus //')"
  case "$winner" in "$OLD"|"$VERSION") ;; *) die "$1: the launcher names $winner" ;; esac
  [ "$(ls -A "$PREFIX" | tr '\n' ' ')" = "versions " ] || die "$1: the prefix holds $(ls -A "$PREFIX")"
  [ "$(ls -A "$PREFIX/versions" | tr '\n' ' ')" = "$winner " ] || die "$1: the winner is $winner and the trees are $(ls -A "$PREFIX/versions")"
  grep -q "versions/$winner/bin/majordomus-mcp" "$BIN/majordomus-mcp" || die "$1: the MCP launcher is not the winner's"
  [ "$(ls -A "$BIN" | tr '\n' ' ')" = "majordomus majordomus-mcp " ] || die "$1: the launcher directory holds $(ls -A "$BIN")"
}
restore old
race "two updates at once"
# ... and again, starting on the lock a killed installer left: both meet at it before either
# reads it, and exactly one takes it over
restore old
sh -c 'exit 0' & gone=$!; wait "$gone" 2>/dev/null || true
mkdir "$PREFIX/.lock" && echo "$gone" > "$PREFIX/.lock/pid"
race "two updates at once on a stale lock" "sed|*/.lock/pid *|@me.looks|@other.looks||1"
[ "$(grep -c "took over the lock of an installation that was stopped" "$T/race.out")" = 1 ] \
  || die "the stale lock was not taken over exactly once: $(cat "$T/race.out")"
# ... and on a stale lock and a stopped lock breaker's lock, both naming a process that is
# gone, in the one order that lost the breaker's exclusion (#3222): both judge the stopped
# breaker's lock stale; A takes it over and holds a fresh one; only then does B rename it,
# finds A alive in it and puts it back, and A breaks the main lock under its own breaker
# lock. The shim's hold rules force that order; neither may fail and exactly one breaks.
# Two installers that each wait on a lock without end are the defect these steps look for, so
# the bound on the pair is the case's: at most 120 s, then both are stopped and the step fails.
wait_pair() { # <label> <hold dir>
  ( sleep 120; : > "$2/dog"; kill "$a" "$b" ) > /dev/null 2>&1 & dog=$!
  ra=0; wait "$a" || ra=$?
  rb=0; wait "$b" || rb=$?
  kill "$dog" 2>/dev/null || true
  cat "$T/race.a/out" "$T/race.b/out" > "$T/race.out"
  [ -e "$2/dog" ] && die "$1: the two installations were still waiting after 120 s: $(cat "$T/race.out")"
  [ "$ra" = 0 ] || die "$1: A failed: $(cat "$T/race.a/out")"
  [ "$rb" = 0 ] || die "$1: B failed: $(cat "$T/race.b/out")"
}
restore old
sh -c 'exit 0' & gone=$!; wait "$gone" 2>/dev/null || true
sh -c 'exit 0' & gone_breaker=$!; wait "$gone_breaker" 2>/dev/null || true
mkdir "$PREFIX/.lock" && echo "$gone" > "$PREFIX/.lock/pid"
mkdir "$PREFIX/.lock.break" && echo "$gone_breaker" > "$PREFIX/.lock.break/pid"
H="$T/hold"; rm -rf "$H"; mkdir -p "$H" "$T/race.a" "$T/race.b"
printf '%s\n' "mv|*/.lock.break */.lock.break.stale.*|$H/a.enter|$H/b.enter|" \
  "rm|* -rf */.lock |$H/a.holds|$H/b.back|" > "$H/a.rules"
printf '%s\n' "mv|*/.lock.break */.lock.break.stale.*|$H/b.enter|$H/a.holds|" \
  "mv|*/.lock.break.stale.* */.lock.break |||$H/b.back" > "$H/b.rules"
inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/a.rules" \
  sh "$ROOT/site/static/install.sh" --force > "$T/race.a/out" 2>&1 & a=$!
inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/b.rules" \
  sh "$ROOT/site/static/install.sh" --force --version "v$OLD" > "$T/race.b/out" 2>&1 & b=$!
wait_pair "a breaker race" "$H"
for m in a.enter b.enter a.holds b.back; do
  [ -e "$H/$m" ] || die "a breaker race: the order was not forced ($m never happened): $(cat "$T/race.out")"
done
[ "$(grep -c "took over the lock of a lock breaker that was stopped: .*(process $gone_breaker is gone)" "$T/race.a/out")" = 1 ] \
  || die "a breaker race: A did not take over the stopped breaker by its pid: $(cat "$T/race.a/out")"
grep -q "took over the lock of a lock breaker" "$T/race.b/out" \
  && die "a breaker race: B took over a breaker lock whose holder was alive: $(cat "$T/race.b/out")"
[ "$(grep -c "took over the lock of an installation that was stopped" "$T/race.out")" = 1 ] \
  || die "a breaker race: the stale lock was not broken exactly once: $(cat "$T/race.out")"
grep -q "process $gone is gone" "$T/race.a/out" || die "a breaker race: A did not break the lock: $(cat "$T/race.out")"
winner="$("$BIN/majordomus" version | sed 's/^majordomus //')"
case "$winner" in "$OLD"|"$VERSION") ;; *) die "a breaker race: the launcher names $winner" ;; esac
[ "$(ls -A "$PREFIX" | tr '\n' ' ')" = "versions " ] || die "a breaker race: the prefix holds $(ls -A "$PREFIX")"
[ "$(ls -A "$PREFIX/versions" | tr '\n' ' ')" = "$winner " ] || die "a breaker race: the trees are $(ls -A "$PREFIX/versions")"
echo "    a breaker race: one breaker, A; B put the live breaker lock back"
# ... and in the order in which a breaker loses sight of its own lock: B judges the stopped
# breaker's lock stale; A takes it over and makes its own; B renames A's lock aside, and while
# it is aside A looks for it twice (before breaking and before releasing), finds nothing and
# leaves it; only then does B find A alive in it and put it back. The lock now names A, a live
# process, and before the fix neither installation ever took it again: both waited on it
# without end, past any bound. A releases its own lock when it meets it, and the two finish.
restore old
sh -c 'exit 0' & gone=$!; wait "$gone" 2>/dev/null || true
sh -c 'exit 0' & gone_breaker=$!; wait "$gone_breaker" 2>/dev/null || true
mkdir "$PREFIX/.lock" && echo "$gone" > "$PREFIX/.lock/pid"
mkdir "$PREFIX/.lock.break" && echo "$gone_breaker" > "$PREFIX/.lock.break/pid"
H="$T/hold-own"; rm -rf "$H"; mkdir -p "$H" "$T/race.a" "$T/race.b"
printf '%s\n' "mv|*/.lock.break */.lock.break.stale.*|$H/a.enter|$H/b.enter|" \
  "sed|*/.lock.break/pid *|$H/a.check|$H/b.renamed||2" \
  "sed|*/.lock.break/pid *|||$H/a.released|3" \
  "sed|*/.lock/pid *||$H/b.back||4" > "$H/a.rules"
printf '%s\n' "mv|*/.lock.break */.lock.break.stale.*|$H/b.enter|$H/a.check|" \
  "mv|*/.lock.break.stale.* */.lock.break |$H/b.renamed|$H/a.released|$H/b.back" > "$H/b.rules"
inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/a.rules" \
  sh "$ROOT/site/static/install.sh" --force > "$T/race.a/out" 2>&1 & a=$!
inst_env PATH="$SHIM:$PATH" FAULT_SHIM="$SHIM" HOLD_RULES="$H/b.rules" \
  sh "$ROOT/site/static/install.sh" --force --version "v$OLD" > "$T/race.b/out" 2>&1 & b=$!
wait_pair "a lost breaker lock" "$H"
for m in a.enter b.enter a.check b.renamed a.released b.back; do
  [ -e "$H/$m" ] || die "a lost breaker lock: the order was not forced ($m never happened): $(cat "$T/race.out")"
done
[ "$(grep -c "took over the lock of a lock breaker that was stopped: .*(process $gone_breaker is gone)" "$T/race.a/out")" = 1 ] \
  || die "a lost breaker lock: A did not take over the stopped breaker: $(cat "$T/race.a/out")"
grep -q "took over the lock of a lock breaker" "$T/race.b/out" \
  && die "a lost breaker lock: B took over a breaker lock whose holder was alive: $(cat "$T/race.b/out")"
grep -q "released its own lock breaker's lock, which another installation had put back" "$T/race.a/out" \
  || die "a lost breaker lock: A did not release its own lock: $(cat "$T/race.a/out")"
[ "$(grep -c "took over the lock of an installation that was stopped" "$T/race.out")" = 1 ] \
  || die "a lost breaker lock: the stale lock was not broken exactly once: $(cat "$T/race.out")"
winner="$("$BIN/majordomus" version | sed 's/^majordomus //')"
case "$winner" in "$OLD"|"$VERSION") ;; *) die "a lost breaker lock: the launcher names $winner" ;; esac
[ "$(ls -A "$PREFIX" | tr '\n' ' ')" = "versions " ] || die "a lost breaker lock: the prefix holds $(ls -A "$PREFIX")"
[ "$(ls -A "$PREFIX/versions" | tr '\n' ' ')" = "$winner " ] || die "a lost breaker lock: the trees are $(ls -A "$PREFIX/versions")"
echo "    a lost breaker lock: A released its own lock that B put back, and both finished"

# --- 7. the lock's own edges ------------------------------------------------------------------------
# a lock that names no process: an older installer's, or one killed between the two writes
restore new
mkdir "$PREFIX/.lock" && touch -t 202001010000 "$PREFIX/.lock"
out="$(LOCK_WAIT=3 install_run --force)" || die "an old lock naming no process blocked the install: $out"
printf '%s\n' "$out" | grep -q "it names no process" || die "the anonymous lock was not named: $out"
[ -e "$PREFIX/.lock" ] && die "the anonymous lock survived"
# a lock breaker stopped mid-decision, over a stale lock
restore new
sh -c 'exit 0' & gone=$!; wait "$gone" 2>/dev/null || true
mkdir "$PREFIX/.lock" && echo "$gone" > "$PREFIX/.lock/pid"
mkdir "$PREFIX/.lock.break" && touch -t 202001010000 "$PREFIX/.lock.break"
out="$(LOCK_WAIT=5 install_run --force)" || die "a stopped lock breaker blocked the install: $out"
printf '%s\n' "$out" | grep -q "took over the lock of a lock breaker that was stopped" || die "the stopped breaker was not named: $out"
printf '%s\n' "$out" | grep -q "process $gone is gone" || die "the stale lock's process was not named: $out"
[ -e "$PREFIX/.lock" ] || [ -e "$PREFIX/.lock.break" ] && die "a lock survived the takeover"
# a live holder is waited for, named, and never taken over
restore new
sleep 60 & live=$!
trap 'kill $live 2>/dev/null; stop_http' EXIT INT TERM HUP
mkdir "$PREFIX/.lock" && echo "$live" > "$PREFIX/.lock/pid"
rc=0; out="$(LOCK_WAIT=2 install_run --force)" || rc=$?
[ "$rc" != 0 ] || die "an install went ahead under a live lock"
printf '%s\n' "$out" | grep -qF "waiting for another installation into $PREFIX (held by process $live, which is still running)" || die "the wait did not name its holder: $out"
printf '%s\n' "$out" | grep -q "process $live, which is still running" || die "the live holder was not named: $out"
[ "$(cat "$PREFIX/.lock/pid")" = "$live" ] || die "a live lock was taken over"
usable "a live lock" "$VERSION"
kill "$live" 2>/dev/null; wait "$live" 2>/dev/null || true
trap 'stop_http' EXIT INT TERM HUP
# a fresh lock that names no process yet is a live one: waited for, never broken
rm -rf "$PREFIX/.lock"; mkdir "$PREFIX/.lock"
rc=0; out="$(LOCK_WAIT=2 install_run --force)" || rc=$?
[ "$rc" != 0 ] || die "an install went ahead under a fresh lock"
printf '%s\n' "$out" | grep -q "an installation that names no process" || die "the fresh anonymous lock was not named: $out"
[ -d "$PREFIX/.lock" ] || die "a fresh lock was broken"
rm -rf "$PREFIX/.lock"
# the bound is a number of seconds
rc=0; out="$(LOCK_WAIT=soon install_run --force)" || rc=$?
[ "$rc" != 0 ] || die "a lock wait that is not a number was accepted"
printf '%s\n' "$out" | grep -q "MAJORDOMUS_LOCK_WAIT is not a number of seconds: soon" || die "the bad bound was not named: $out"

# --- 8. leftovers of a stopped run, planted, are swept by name -----------------------------------------
restore new
mkdir -p "$PREFIX/.staging.99999" "$PREFIX/versions/.$VERSION.replaced.99998"
echo half > "$BIN/.majordomus.99997"; echo half > "$BIN/.majordomus-mcp.99997"
out="$(LOCK_WAIT=3 install_run --force)" || die "planted leftovers blocked the install: $out"
for l in "$PREFIX/.staging.99999" "$PREFIX/versions/.$VERSION.replaced.99998" "$BIN/.majordomus.99997" "$BIN/.majordomus-mcp.99997"; do
  printf '%s\n' "$out" | grep -qF "removing $l, left by an installation that was stopped" || die "the leftover $l was not named: $out"
  [ -e "$l" ] && die "the leftover $l survived"
done
recovered "planted leftovers"
exit 0
