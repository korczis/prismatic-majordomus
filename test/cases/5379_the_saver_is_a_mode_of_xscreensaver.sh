# majordomus-covers: none
# Proves docs/CLAIMS.yaml `saver-is-an-xscreensaver-mode`.
# The saver is a display mode XScreenSaver can run (docs/SAVER.md).
#
# XScreenSaver names a window in the environment, starts the mode with --root, and ends it with
# SIGTERM. The mode must draw on that window, and on no other, at once; take the settings its
# dialog's file offers; and be gone when it is told. A display of its own stands in for the
# daemon's: its root window is the window named.
. "$ROOT/test/lib.sh"
for need in Xvfb xwininfo import convert; do
  command -v "$need" >/dev/null 2>&1 || skip "no $need"
done
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
"$MJ" init >/dev/null

T="$(mktemp -d "${TMPDIR:-/tmp}/mj-xss.XXXXXX")"
X=""; P=""
trap 'kill $P $X 2>/dev/null; rm -rf "$T"' EXIT
"$RB" saver --repo "$PWD" --xscreensaver "$T/xss" > "$T/said" 2> "$T/err" || { echo "    the export failed"; cat "$T/err"; exit 1; }
xml="$T/xss/majordomus-saver.xml"
for scene in "$ROOT"/share/capabilities/saver-scene.*.yaml; do
  name="$(basename "$scene" .yaml)"; name="${name#saver-scene.}"
  grep -q "id=\"$name\"" "$xml" || { echo "    the dialog does not offer $name"; exit 1; }
done
if command -v xmllint >/dev/null 2>&1; then xmllint --noout "$xml"; fi

Xvfb -displayfd 3 -screen 0 800x600x24 3> "$T/display" 2> "$T/xvfb" & X=$!
for _ in $(seq 600); do [ -s "$T/display" ] && break; sleep 0.1; done
DISPLAY=":$(cat "$T/display")"; export DISPLAY
[ "$DISPLAY" != ":" ] || { echo "    Xvfb did not start"; cat "$T/xvfb"; exit 1; }

# a name that is no window is refused; it never falls back to another one
if XSCREENSAVER_WINDOW=0xnone timeout 60 "$T/xss/majordomus-saver" --root --repo "$PWD" > "$T/none" 2>&1; then echo "    it ran on no window"; exit 1; fi
grep -q XSCREENSAVER_WINDOW "$T/none" || { echo "    the refusal does not name the variable"; cat "$T/none"; exit 1; }

XSCREENSAVER_WINDOW="$(xwininfo -root | awk '/Window id:/ {print $4}')"; export XSCREENSAVER_WINDOW
"$T/xss/majordomus-saver" --root --repo "$PWD" --no-bus --cycle 0 2> "$T/live" & P=$!
colours=0
for _ in $(seq 300); do
  import -window root "$T/shot.png" 2>/dev/null || true
  colours="$(convert "$T/shot.png" -unique-colors -format %w info: 2>/dev/null || echo 0)"
  [ "$colours" -gt 5 ] && break
  kill -0 "$P" 2>/dev/null || { echo "    the mode ended by itself"; cat "$T/live"; exit 1; }
  sleep 0.1
done
[ "$colours" -gt 5 ] || { echo "    nothing was drawn: $colours colour(s)"; cat "$T/live"; exit 1; }
kill -TERM "$P"
for _ in $(seq 50); do kill -0 "$P" 2>/dev/null || { P=""; break; }; sleep 0.1; done
[ -z "$P" ] || { echo "    it outlived SIGTERM"; exit 1; }
