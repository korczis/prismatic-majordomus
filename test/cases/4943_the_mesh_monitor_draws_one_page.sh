# majordomus-covers: none
# majordomus-skill: mesh-monitor
# majordomus-timeout: 300
# The mesh monitor draws the whole mesh on one page of exactly the size it was given, colours
# without moving a character, marks only one-box lines for a transcript, answers every key and
# gives the terminal back.
#
# `majordomus mesh top` (I4993; the skill mesh-monitor, docs/MONITOR.md, "One page of the
# whole mesh") reads the installed majordomus, gh, git, tailscale, ssh and the machine's own
# counters. Here each of those is a stub on PATH that prints the invented fixture under
# test/fixtures/mesh-monitor (machines alpha to golf, nothing real), so the page is a function
# of the fixture and the case needs no mesh, network or GitHub. Every line of the command is
# run by its unit tests and by tests/mesh_top.rs; this case holds the contract from outside,
# the way a person or a chat runs it.
. "$ROOT/test/lib.sh"
MAJORDOMUS_BIN="$(rust_bin)" || rust_bin_exit $?
mj_runs python3 || skip "no python3 to measure terminal cells and drive a pseudo-terminal"

F="$ROOT/test/fixtures/mesh-monitor"
S="$PWD/mm"
mkdir -p "$S/bin" "$S/home/.local/bin" "$S/home/.local/state/mesh-monitor" "$S/repo"
export F

# --- stubs: each prints its part of the fixture; STUB_* variables make one of them fail ------
cat > "$S/home/.local/bin/majordomus" <<'EOF'
#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) echo "not json"; exit 1;; esac
case "$1 $2" in
  "mesh peers") cat "$F/peers.json";;
  "mesh nodes") cat "$F/nodes.json";;
  "mesh status") cat "$F/status.json";;
  "mesh state") cat "$F/state.json";;
  "monitor --since") cat "$F/monitor.json";;
  "blackboard --format") cat "$F/blackboard.json";;
  "decision list") cat "$F/decisions.txt";;
esac
EOF
cat > "$S/bin/gh" <<'EOF'
#!/bin/sh
case " $* " in *" ${STUB_FAIL:-none} "*) exit 1;; esac
case "$1 $2" in
  "pr list") cat "$F/prs.json";;
  "run list") case " $* " in *" queued "*) cat "$F/queued.json";; *) cat "$F/runs.json";; esac;;
  "api repos/{owner}/{repo}/commits/master") cat "$F/master.json";;
  "api repos/{owner}/{repo}/actions/runners") cat "$F/runners.json";;
  "repo view") echo "${STUB_TRUNK:-master}";;
  "api repos/{owner}/{repo}/releases/latest") echo v1.4.0;;
  "api repos/{owner}/{repo}/compare/v1.4.0...master") echo 3;;
esac
EOF
cat > "$S/bin/tailscale" <<'EOF'
#!/bin/sh
cat "$F/tailscale.txt"
EOF
cat > "$S/bin/ssh" <<'EOF'
#!/bin/sh
case "$5" in
  bravo) cat "$F/ssh-bravo.txt";;
  delta) echo "Host key verification failed." >&2; exit 255;;
  *) echo "Permission denied (publickey)." >&2; exit 255;;
esac
EOF
chmod +x "$S/bin/"* "$S/home/.local/bin/majordomus"

# --- a repository with a release tag behind origin/master ---------------------------------
( cd "$S/repo" && git init -q . && git config user.email t@example.com && git config user.name t \
  && git commit -q --allow-empty -m one && git tag v1.4.0 \
  && git commit -q --allow-empty -m "two: the newest commit" \
  && git update-ref refs/remotes/origin/master HEAD )

mm() {
  env -u XDG_STATE_HOME -u MESHMON_STATE -u MESHMON_MAJORDOMUS -u MESHMON_REPLAY -u COLORTERM \
    HOME="$S/home" PATH="$S/bin:$PATH" MESHMON_REPO="$S/repo" MESHMON_SSH=bravo \
    MESHMON_ALIASES=charlie=c3 MESHMON_PROC="$F/proc" "$@"
}
# terminal cells, not bytes or characters: box drawing is one cell, a CJK character two and a
# combining accent none
widths() { python3 -c 'import sys, unicodedata as u
w = lambda s: sum(0 if u.combining(c) else 2 if u.east_asian_width(c) in "WF" else 1 for c in s)
print(" ".join(sorted({str(w(x)) for x in open(sys.argv[1], encoding="utf-8").read().splitlines()})))' "$1"; }

# --- one page, every size: exactly height lines, every line exactly width cells ------------
for size in "182 43" "236 58" "150 30" "118 40" "100 30"; do
  set -- $size
  mm "$MAJORDOMUS_BIN" mesh top --width "$1" --height "$2" > "$S/page-$1.txt"
  [ "$(wc -l < "$S/page-$1.txt" | tr -d ' ')" = "$2" ] || { echo "    $1x$2 drew $(wc -l < "$S/page-$1.txt") lines"; exit 1; }
  [ "$(widths "$S/page-$1.txt")" = "$1" ] || { echo "    $1x$2 has line widths $(widths "$S/page-$1.txt")"; exit 1; }
done
P="$S/page-182.txt"
# the grid: header, the NOW strip, machines beside the blackboard, four columns, work beside
# changes and signals
for want in 'MAJORDOMUS MESH MONITOR' '■ CRITICAL' '\[n\] NOW' '\[1\] MACHINES' '\[b\] BLACKBOARD' \
            '\[4\] TRENDS' '\[7\] GITHUB' '\[8\] WORK IN FLIGHT' '★ alpha' ' bravo ' ' c3 ' \
            'tailnet offline 1: foxtrot' 'RELEASE v1.4.0\+3' 'Write the release notes' \
            'FOR YOU 2' 'Translate 日本語 cafe' '⚠ key refused'; do
  expect_grep "$want" "$P"
done
# a peer's text never reaches the terminal as a control sequence
expect_no_grep "$(printf '\033')" "$P"
# the health findings, each derived from the fixture
mm "$MAJORDOMUS_BIN" mesh top --zoom 2 --width 182 --height 60 > "$S/health.txt"
for want in 'ci     master failed: ci \(run 0, ' 'claims 1 conflicted' 'load   bravo: 25.0 on 8 cores' \
            'disk   bravo: 5 GiB free' 'memory bravo: 94% used' 'absent golf: 1 runtime' \
            'probe  delta: no load, memory or disk \(host key unknown\)' \
            'stale  1 expired runtimes' 'stale  1 superseded runtimes' \
            'old    present runtimes on 1.3.0' 'claims 3 suspended' \
            'blocked alpha/board-p3: asks the owner a question' \
            'blocked alpha/board-p4: waits on a person' 'stalled 1 sessions hold 3 claims' \
            'idle   1 task sessions' 'runner delta-1 offline'; do
  expect_grep "$want" "$S/health.txt"
done

# --- every panel zooms to the whole page ---------------------------------------------------
for k in 1 2 3 4 5 6 7 8 9 0 k n h b a; do
  mm "$MAJORDOMUS_BIN" mesh top --zoom "$k" --width 160 --height 40 > "$S/zoom-$k.txt"
  expect_grep "^╭─ \[$k\] " "$S/zoom-$k.txt"
done
expect_grep 'review   feature/example → bravo' "$S/zoom-6.txt"
expect_grep 'handover feature/handed I0001 from c3' "$S/zoom-6.txt"
expect_grep '×3 telemetry' "$S/zoom-9.txt"
expect_grep '^│ z alpha' "$S/zoom-8.txt"
expect_grep 'runners  2/3 online · 1 busy · 1 runs queued' "$S/zoom-a.txt"
expect_grep 'decisions 2 recorded, newest first' "$S/zoom-a.txt"

# --- the trunk is derived, never assumed: GitHub's default branch is main here -----------------
mm env STUB_TRUNK=main "$MAJORDOMUS_BIN" mesh top --zoom 2 --width 182 --height 60 > "$S/main.txt"
expect_no_grep 'master failed' "$S/main.txt"
expect_grep '… [0-9]+ more · key [0-9a-z] shows all' "$S/page-100.txt"

# --- record one collection; colour wraps characters in ANSI codes and moves none ------------
mm "$MAJORDOMUS_BIN" mesh top --record "$S/rec.json"
: > "$S/afile"  # a state directory that cannot be made: one sample a run, no history between them
mm env MESHMON_REPLAY="$S/rec.json" MESHMON_STATE="$S/afile/state" "$MAJORDOMUS_BIN" mesh top --width 182 --height 43 > "$S/replay.txt"
mm env MESHMON_REPLAY="$S/rec.json" MESHMON_STATE="$S/afile/state" COLORTERM=truecolor "$MAJORDOMUS_BIN" mesh top --colour --width 182 --height 43 > "$S/colour.txt"
grep -q "$(printf '\033')\[" "$S/colour.txt" || { echo "    --colour printed no ANSI code"; exit 1; }
python3 - "$S/colour.txt" "$S/replay.txt" <<'EOF'
import re, sys
c = [re.sub(r"\x1b\[[0-9;]*m", "", x) for x in open(sys.argv[1]).read().splitlines()]
p = open(sys.argv[2]).read().splitlines()
bad = [(a, b) for a, b in zip(c, p) if a != b]
assert len(c) == len(p) and not bad, "colour moved text:\n" + "\n".join(a + "\n" + b for a, b in bad[:3])
EOF

# --- a chat transcript's only colour: ```diff lines, and only on a line one box wide --------
mm env MESHMON_REPLAY="$S/rec.json" "$MAJORDOMUS_BIN" mesh top --diff-colour --width 182 --height 43 > "$S/diff.txt"
[ "$(widths "$S/diff.txt")" = 182 ] || { echo "    the diff page is not 182 columns"; exit 1; }
expect_grep '^-│ ■ CRIT' "$S/diff.txt"
expect_no_grep '^[^ +-]' "$S/diff.txt"
python3 - "$S/diff.txt" <<'EOF'
import sys
for line in open(sys.argv[1]).read().splitlines():
    if line[0] in "+-":
        assert line[1:].count("│") == 2, "a row of several panels was coloured: " + line
EOF

# --- sources that fail are findings, never a crash ------------------------------------------
mm env STUB_FAIL=state "$MAJORDOMUS_BIN" mesh top --zoom 2 --width 160 --height 40 > "$S/fail.txt"
expect_grep 'source state did not answer' "$S/fail.txt"
mm env STUB_FAIL=list MESHMON_REPO="$S/gone" "$MAJORDOMUS_BIN" mesh top --zoom 2 --width 150 --height 40 > "$S/down.txt"
expect_grep 'mesh DOWN' "$S/down.txt"
expect_grep 'source peers did not answer' "$S/down.txt"
mm env MESHMON_REPLAY="$S/missing.json" "$MAJORDOMUS_BIN" mesh top > /dev/null 2> "$S/missing.err" && { echo "    a missing replay drew a page"; exit 1; }
expect_grep '^mesh top: the page could not be drawn: cannot read' "$S/missing.err"

# --- watch mode in a real pseudo-terminal: keys, then q; the terminal is given back ----------
cat > "$S/drive.py" <<'EOF'
import fcntl, os, pty, select, struct, sys, termios, time
keys, argv = sys.argv[1], sys.argv[2:]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(argv[0], argv)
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
pump(8)
for k in keys.split(","):
    os.write(fd, k.replace("ESC", "\x1b").encode())
    pump(0.8)
pump(3)
_, status = os.waitpid(pid, 0)
sys.stdout.write(buf.decode(errors="ignore"))
sys.exit(os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128 + os.WTERMSIG(status))
EOF
mm python3 "$S/drive.py" "1,1,?,?,g,s,f,c,q" "$MAJORDOMUS_BIN" mesh top --watch --interval 2 > "$S/watch.txt" \
  || { echo "    the watching page did not end cleanly"; tail -c 1500 "$S/watch.txt"; exit 1; }
for want in '\[\?1049h' '\[1\] MACHINES' '\[\?\] HELP' 'sort fresh' 'host=' '1-9/0' '\[\?1049l'; do
  expect_grep "$want" "$S/watch.txt"
done
