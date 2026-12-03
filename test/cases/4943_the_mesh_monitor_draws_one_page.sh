# majordomus-covers: none
# majordomus-skill: mesh-monitor
# majordomus-timeout: 300
# The mesh monitor draws the whole mesh on one page of exactly the size it was given, colours
# without moving a character, answers every key, and runs every line it ships.
#
# scripts/mesh-monitor is a read-only python program (the skill mesh-monitor, docs/MONITOR.md,
# "One page of the whole mesh"). It reads the installed majordomus, gh, git, tailscale, ssh and
# the machine's own counters. Here each of those is a stub on PATH that prints the invented
# fixture under test/fixtures/mesh-monitor (machines alpha to foxtrot, nothing real), so the
# page is a function of the fixture and the case needs no mesh, network or GitHub.
#
# EVERY LINE RUNS. Every invocation runs under the standard library's `trace` and accumulates
# into one counts file; the end of the case reads the annotated source and fails on any line
# that no run reached, unless the line itself says `# untested: <reason>`. Those exemptions are
# printed on every run, so the list stays visible.
. "$ROOT/test/lib.sh"
mj_runs python3 || skip "no python3; the mesh monitor is a python program"

F="$ROOT/test/fixtures/mesh-monitor"
S="$PWD/mm"
mkdir -p "$S/bin" "$S/home/.local/bin" "$S/home/.local/state/mesh-monitor" "$S/repo"
export F

# --- stubs: each prints its part of the fixture; STUB_* variables make one of them fail ------
cat > "$S/home/.local/bin/majordomus" <<'EOF'
#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) echo "not json"; exit 1;; esac
case "${STUB_ODD:-no} $1 $2" in "yes mesh peers") echo "[]"; exit 0;; esac
case "$1 $2" in
  "mesh peers") cat "$F/peers.json";;
  "mesh nodes") cat "$F/nodes.json";;
  "mesh status") cat "$F/status.json";;
  "mesh state") cat "$F/state.json";;
  "monitor --since") cat "$F/monitor.json";;
esac
EOF
cat > "$S/bin/gh" <<'EOF'
#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) exit 1;; esac
case "${STUB_ODD:-no} $1 $2" in "yes pr list") echo "[{}]"; exit 0;; esac
case "$1 $2" in "pr list") cat "$F/prs.json";; "run list") cat "$F/runs.json";; esac
EOF
cat > "$S/bin/tailscale" <<'EOF'
#!/bin/sh
cat "$F/tailscale.txt"
EOF
cat > "$S/bin/ssh" <<'EOF'
#!/bin/sh
case "${STUB_SSH:-ok}" in
  ok) cat "$F/ssh-bravo.txt";;
  bad) printf 'x\ny\nz\nw\nv\n';;
  none) exit 255;;
esac
EOF
cat > "$S/bin/memory_pressure" <<'EOF'
#!/bin/sh
[ "${STUB_MEM:-ok}" = ok ] && echo "System-wide memory free percentage: 25%"
exit 0
EOF
cat > "$S/bin/sysctl" <<'EOF'
#!/bin/sh
[ "${STUB_MEM:-ok}" = ok ] && [ "$2" = kern.boottime ] && echo "{ sec = $(( $(date +%s) - 3600 )), usec = 0 }"
exit 0
EOF
chmod +x "$S/bin/"* "$S/home/.local/bin/majordomus"

# --- a repository with a release tag behind origin/master ---------------------------------
( cd "$S/repo" && git init -q . && git config user.email t@example.com && git config user.name t \
  && git commit -q --allow-empty -m one && git tag v1.4.0 \
  && git commit -q --allow-empty -m "two: the newest commit" \
  && git update-ref refs/remotes/origin/master HEAD )

# --- history: three earlier minutes, so trends, rates and sparklines have something to draw;
# a line a writer left half written and a line that is not a sample are passed over -------
python3 - "$S/home/.local/state/mesh-monitor/history.jsonl" <<'EOF'
import json, sys, time
now = int(time.time())
rows = [{"t": now - 60 * k, "sessions": 4 + k, "rt_live": 4, "claims": 8, "accepted": 50000 - 900 * k,
         "prs": 5, "runs_active": 1, "load": {"bravo": 20.0 + k, "alpha": 3.0},
         "rtt": {"bravo": 40 + k, "c3": None}} for k in (4, 3, 2)]
open(sys.argv[1], "w").write('{"t": 1, "sess\n[1, 2]\n'
                             + "".join(json.dumps(r) + "\n" for r in rows))
EOF

# the interpreter by its real path: a version manager's shim reads its pin from HOME, which
# every run below replaces
PY="$(python3 -c 'import sys; print(sys.executable)')"
STDLIB="$("$PY" -c 'import sysconfig; print(sysconfig.get_paths()["stdlib"])')"
mm() {
  env -u XDG_STATE_HOME -u MESHMON_STATE -u MESHMON_MAJORDOMUS HOME="$S/home" \
    ${STATE_DIR:+MESHMON_STATE="$STATE_DIR"} PATH="$S/bin:$PATH" MESHMON_REPO="${REPO_DIR:-$S/repo}" MESHMON_SSH=bravo MESHMON_ALIASES=charlie=c3 \
    MESHMON_PROC="${PROC_DIR:-$F/proc}" \
    "$PY" -m trace --count -C "$S/runs" --file "$S/counts" --ignore-dir "$STDLIB" \
    "$ROOT/scripts/mesh-monitor" "$@"
}
# terminal cells, not bytes or characters: box drawing is one cell, a CJK character two and a
# combining accent none
widths() { "$PY" -c 'import sys, unicodedata as u
w = lambda s: sum(0 if u.combining(c) else 2 if u.east_asian_width(c) in "WF" else 1 for c in s)
print(" ".join(sorted({str(w(x)) for x in open(sys.argv[1], encoding="utf-8").read().splitlines()})))' "$1"; }
"$PY" -c 'import pickle, sys; pickle.dump(({}, {}, {}), open(sys.argv[1], "wb"))' "$S/counts"

# --- one page, every size: exactly height lines, every line exactly width characters ------
for size in "182 43" "236 58" "150 30" "118 40" "100 30"; do
  set -- $size
  mm --width "$1" --height "$2" > "$S/page-$1.txt"
  [ "$(wc -l < "$S/page-$1.txt" | tr -d ' ')" = "$2" ] || { echo "    $1x$2 drew $(wc -l < "$S/page-$1.txt") lines"; exit 1; }
  [ "$(widths "$S/page-$1.txt")" = "$1" ] || { echo "    $1x$2 has line widths $(widths "$S/page-$1.txt")"; exit 1; }
done
P="$S/page-182.txt"
# the grid: header, machines beside health, four columns, work beside signals
for want in 'MAJORDOMUS MESH MONITOR' '■ CRITICAL' '\[1\] MACHINES' '\[2\] HEALTH' '\[4\] TRENDS' \
            '\[7\] GITHUB' '\[8\] WORK IN FLIGHT' '\[9\] SIGNALS' '★ alpha' ' bravo ' ' c3 ' \
            'tailnet offline 1: foxtrot' 'RELEASE v1.4.0\+1' 'Write the release notes' \
            'FOR YOU 2' 'Translate 日本語 cafe' '^│ ! alpha'; do
  expect_grep "$want" "$P"
done
# a peer's text never reaches the terminal as a control sequence
expect_no_grep "$(printf '\033')" "$P"
# the health findings, each derived from the fixture
mm --zoom 2 --width 182 --height 43 > "$S/health.txt"
for want in 'ci     master failed: ci' 'claims 1 conflicted' 'load   bravo: 25.0 on 8 cores' \
            'disk   bravo: 5 GiB free' 'memory bravo: 94% used' 'absent golf runtime' \
            'stale  1 expired runtimes' 'stale  1 superseded runtimes' \
            'old    present runtimes on 1.3.0' 'claims 3 suspended' \
            'blocked alpha/board-p3: asks the owner a question' \
            'blocked alpha/board-p4: waits on a person' 'stalled 1 sessions hold 3 claims'; do
  expect_grep "$want" "$S/health.txt"
done
# the stacked layout keeps the most important panels when the page is small
expect_grep '\[2\] HEALTH' "$S/page-100.txt"
expect_no_grep '\[0\] SPARKLINES' "$S/page-100.txt"

# --- every panel zooms to the whole page ---------------------------------------------------
for k in 1 3 4 5 6 7 8 9 0; do
  mm --zoom "$k" --width 160 --height 40 > "$S/zoom-$k.txt"
  expect_grep "^┌─ \[$k\] " "$S/zoom-$k.txt"
done
expect_grep 'review   feature/example → bravo' "$S/zoom-6.txt"
expect_grep 'handover feature/handed I0001 from c3' "$S/zoom-6.txt"
expect_grep 'load bravo' "$S/zoom-0.txt"
expect_grep '» mesh +review_requested' "$S/zoom-9.txt"
expect_grep 'session_left +×2 board-p9, board-p8' "$S/zoom-9.txt"
expect_grep '… [0-9]+ more · key [0-9] shows all' "$S/page-100.txt"

# --- rates: a counter set back is no rate, and large rates are shortened (k, M) -------------
mkdir -p "$S/state3"
python3 - "$S/state3/history.jsonl" <<'EOF'
import json, sys, time
now = int(time.time())
rows = [{"t": now - 60 * k, "accepted": a} for k, a in ((4, 0), (3, 30000000), (2, 10000), (1, 20000))]
open(sys.argv[1], "w").write("".join(json.dumps(r) + "\n" for r in rows))
EOF
STATE_DIR="$S/state3" mm --zoom 4 --width 160 --height 40 > "$S/rates.txt"
expect_grep 'events / min · now 30k' "$S/rates.txt"
expect_grep '30M ┤' "$S/rates.txt"

# --- a chat transcript's only colour: a ```diff block's - (red) and + (green) lines -----------
mm --diff-colour --width 182 --height 43 > "$S/diff.txt"
[ "$(widths "$S/diff.txt")" = 182 ] || { echo "    the diff page is not 182 columns"; exit 1; }
expect_grep '^-║ ◆ MAJORDOMUS MESH MONITOR +■ CRITICAL' "$S/diff.txt"
expect_no_grep '^[^ +-]' "$S/diff.txt"

# --- record one collection, replay it, and replay one with no time --------------------------
mm --record "$S/rec.json"
python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert d["peers"]["active"]; d.pop("at"); json.dump(d, open(sys.argv[2], "w"))' "$S/rec.json" "$S/rec-no-at.json"
MESHMON_REPLAY="$S/rec.json" mm --width 182 --height 43 > "$S/replay.txt"
expect_grep '★ alpha' "$S/replay.txt"
MESHMON_REPLAY="$S/rec-no-at.json" mm --width 182 --height 43 > /dev/null

# --- colour wraps characters in ANSI codes and moves none of them (the same collection) -----
MESHMON_REPLAY="$S/rec.json" mm --colour --width 182 --height 43 > "$S/colour.txt"
grep -q "$(printf '\033')\[" "$S/colour.txt" || { echo "    --colour printed no ANSI code"; exit 1; }
python3 - "$S/colour.txt" "$S/replay.txt" <<'EOF'
import re, sys
c = [re.sub(r"\x1b\[[0-9;]*m", "", x) for x in open(sys.argv[1]).read().splitlines()]
p = open(sys.argv[2]).read().splitlines()
assert [len(x) for x in c] == [len(x) for x in p], "colour changed a line's width"
# two runs differ in counters, loads, ages and history length, never in words or where they stand
mask = lambda ls: [re.sub("[0-9\u2581-\u2588\u2589-\u258f\u00b7\u2500 ]", "#", x) for x in ls]
bad = [(a, b) for a, b in zip(mask(c[4:]), mask(p[4:])) if a != b]
assert not bad, "colour moved text:\n" + "\n".join(a + "\n" + b for a, b in bad[:3])
EOF

# --- sources that fail are findings, never a crash ------------------------------------------
STUB_FAIL=state STUB_SSH=bad STUB_MEM=none PROC_DIR="$S/no-proc" mm --zoom 2 --width 160 --height 40 > "$S/fail.txt"
expect_grep 'source state did not answer' "$S/fail.txt"
# a repository that is gone: git, df and every command run in it fail, and the page still draws
STUB_SSH=none PROC_DIR="$S/no-proc" REPO_DIR="$S/gone" mm --width 160 --height 40 > /dev/null
# nothing answers at all: no majordomus, no gh, a directory that is not a repository
STUB_FAIL=list mm --width 160 --height 40 > /dev/null   # warm the history with a full sample
# (a PATH of the stubs, git and the system only: no installed majordomus can answer)
env -u MESHMON_MAJORDOMUS HOME="$S/nohome" PATH="$S/bin:$(dirname "$(command -v git)"):/usr/bin:/bin" STUB_FAIL=list MESHMON_REPO="$S" \
  MESHMON_STATE="$S/state2" MESHMON_PROC="$F/proc" \
  "$PY" -m trace --count -C "$S/runs" --file "$S/counts" --ignore-dir "$STDLIB" \
  "$ROOT/scripts/mesh-monitor" --zoom 2 --width 150 --height 40 > "$S/down.txt"
env -u MESHMON_MAJORDOMUS HOME="$S/nohome" PATH="$S/bin:$(dirname "$(command -v git)"):/usr/bin:/bin" STUB_FAIL=list MESHMON_REPO="$S" \
  MESHMON_STATE="$S/state2" MESHMON_PROC="$F/proc" \
  "$PY" -m trace --count -C "$S/runs" --file "$S/counts" --ignore-dir "$STDLIB" \
  "$ROOT/scripts/mesh-monitor" --zoom 0 --width 150 --height 40 > "$S/down-sparks.txt"
expect_grep 'mesh DOWN' "$S/down.txt"
expect_grep 'source peers did not answer' "$S/down.txt"
# a source that answers with the wrong shape counts as silent, and a field a panel needs and
# does not get costs that panel, never the page
STUB_ODD=yes mm --zoom 7 --width 160 --height 40 > "$S/odd.txt"
expect_grep 'this panel failed: KeyError' "$S/odd.txt"
# nowhere to keep the history: the page is drawn and nothing is remembered
: > "$S/afile"
STATE_DIR="$S/afile/state" mm --width 160 --height 40 > "$S/nostate.txt"
expect_grep '\[1\] MACHINES' "$S/nostate.txt"
# a collection no model can be made of: one line that names it, on stderr
printf '{"peers": {"machines": [{}]}}' > "$S/broken.json"
MESHMON_REPLAY="$S/broken.json" mm --width 160 --height 40 > /dev/null 2> "$S/broken.err"
expect_grep 'the page could not be drawn: KeyError' "$S/broken.err"

# --- one page with no size given and no terminal anywhere above it: the fallback size --------
# Two forks leave the program's parent orphaned, so the walk up its ancestors meets no terminal.
( ( mm > "$S/orphan.txt"; echo $? > "$S/orphan.done" ) & )
"$PY" -c 'import os, sys, time
end = time.time() + 120
while not os.path.exists(sys.argv[1]) and time.time() < end:
    time.sleep(0.2)' "$S/orphan.done"
[ "$(cat "$S/orphan.done")" = 0 ] || { echo "    the orphaned run failed"; exit 1; }
[ "$(grep -c '' "$S/orphan.txt")" = 43 ] || { echo "    the fallback page is not 43 rows"; exit 1; }
[ "$(widths "$S/orphan.txt")" = 182 ] || { echo "    the fallback page is not 182 columns"; exit 1; }

# --- watch mode in a real pseudo-terminal: every key, then q --------------------------------
cat > "$S/drive.py" <<'EOF'
import fcntl, os, pty, select, struct, sys, termios, time
keys, argv = sys.argv[1], sys.argv[2:]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(argv[0], argv)
import signal
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("hhhh", 50, 190, 0, 0))
buf = b""
def pump(t):
    global buf
    end = time.time() + t
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            try:
                buf += os.read(fd, 1 << 16)
            except OSError:
                return
pump(4)
for k in [k for k in keys.split(",") if k]:
    try:
        if k[0] == "W" and k[1:].isdigit():  # W6: let six seconds pass
            pump(int(k[1:]))
            continue
        if k == "TSTP":  # Ctrl-Z as the shell sends it, then wait until the program stops
            os.kill(pid, signal.SIGTSTP)
            end = time.time() + 30
            while time.time() < end:
                got, st = os.waitpid(pid, os.WNOHANG | os.WUNTRACED)
                if got and os.WIFSTOPPED(st):
                    break
                pump(0.2)
            continue
        if k == "CONT":  # fg: only now, so that the stop and the resume cannot cross
            os.kill(pid, signal.SIGCONT)
        else:
            os.write(fd, (k.replace("ESC", "\x1b")).encode())
    except OSError:
        break  # the program ended: its exit status says why
    pump(0.8)
pump(3)
_, status = os.waitpid(pid, 0)
code = os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128 + os.WTERMSIG(status)
sys.stdout.write(buf.decode(errors="ignore"))
if code:
    sys.stderr.write("    the program exited %d; its last output:\n%s\n" % (code, buf.decode(errors="ignore")[-1500:]))
sys.exit(code)
EOF
WATCH_KEYS="1,1,2,?,?,g,ESC,f,f,f,f,f,f,s,s,s,s,p,W6,p,TSTP,CONT,r,c,x,c,q"
# an array, so that a PATH with spaces in it stays one word
MMCMD=(env -u XDG_STATE_HOME -u MESHMON_STATE -u MESHMON_MAJORDOMUS "HOME=$S/home"
  "PATH=$S/bin:$PATH" "MESHMON_REPO=$S/repo" MESHMON_SSH=bravo "MESHMON_PROC=$F/proc"
  "$PY" -m trace --count -C "$S/runs" --file "$S/counts" --ignore-dir "$STDLIB"
  "$ROOT/scripts/mesh-monitor")
python3 "$S/drive.py" "$WATCH_KEYS" "${MMCMD[@]}" --watch --interval 2 > "$S/watch.txt"
for want in '\[\?1049h' 'collecting from the mesh' '\[1\] MACHINES' '\[\?\] HELP' \
            'PAUSED' 'STALE ' 'host=alpha' 'sort fresh' 'sort host' 'sort client' \
            'sort attention' '1-9/0 zoom' '\[\?1049l'; do
  expect_grep "$want" "$S/watch.txt"
done
# one page sized by the pseudo-terminal it runs in, found through the process's ancestors
python3 "$S/drive.py" "" "${MMCMD[@]}" > "$S/pty-page.txt"
[ "$(grep -c '' "$S/pty-page.txt")" -ge 39 ] || { echo "    the pty page is not 40 rows"; exit 1; }
# watch mode without a terminal on stdin redraws until it is terminated
"${MMCMD[@]}" --watch --interval 2 < /dev/null > "$S/watch-notty.txt" 2>&1 &
W=$!
python3 -c 'import time; time.sleep(4)'
kill -TERM "$W"
wait "$W" || true
expect_grep '\[1\] MACHINES' "$S/watch-notty.txt"
# a collector that fails says so on the page and keeps trying; a frame that cannot be drawn
# says so and the monitor keeps running
for replay in missing broken; do
  MESHMON_REPLAY="$S/$replay.json" "${MMCMD[@]}" --watch --interval 2 < /dev/null > "$S/watch-$replay.txt" 2>&1 &
  W=$!
  python3 -c 'import time; time.sleep(4)'
  kill -TERM "$W"
  wait "$W" || true
done
expect_grep 'collector FileNotFoundError' "$S/watch-missing.txt"
expect_grep 'this frame failed: KeyError' "$S/watch-broken.txt"

# --- every line ran ------------------------------------------------------------------------
"$PY" -m trace --report --missing --file "$S/counts" -C "$S/cover" > /dev/null
python3 - "$S/cover" <<'EOF'
import glob, os, sys
# the report names its file after the path it ran from; the counts hold only this program
covers = glob.glob(os.path.join(sys.argv[1], "*.cover"))
assert len(covers) == 1, f"expected one annotated source, found {covers}"
cover = covers[0]
missed, exempt = [], []
for n, line in enumerate(open(cover).read().splitlines(), 1):
    if line.startswith(">>>>>>"):
        (exempt if "# untested:" in line else missed).append((n, line[7:].strip()))
for n, src in exempt:
    print(f"    exempt  line {n}: {src}")
for n, src in missed:
    print(f"    MISSED  line {n}: {src}")
sys.exit(1 if missed else 0)
EOF
