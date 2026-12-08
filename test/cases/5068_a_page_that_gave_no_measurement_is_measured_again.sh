# majordomus-covers: none
# One browser process measures all widths of a route, and writes them only once every frame has
# loaded. On 2026-12-06 one slow page per run turned a whole validate red: /plan/i1803/ on master
# (run 47597782266) and /plan/i2872/ on #3496 (run 47626962966), each at every width (I5106).
# The route worker is driven directly with a stub browser, so no site is built:
#
#   recovers   no measurement, then a whole one: no finding, and a NOTE names the second attempt
#   partial    a measurement that lacks one width is measured again as well
#   refused    no measurement twice: one finding per width, after exactly two attempts
#   defect     an overflow measured the first time is a finding, and is not asked about again
#   timeout    a browser that does not answer is a finding after one attempt
. "$ROOT/test/lib.sh"
# the worker refuses to start without a built site, and reads no file of it: a root of the probe,
# the library it sources, the design dataset and an empty site/public is enough
mkdir -p root/scripts root/lib root/site/public root/site/data/registry
cp "$ROOT/scripts/site-probe" root/scripts/; cp "$ROOT/lib/runnable.sh" root/lib/
cp "$ROOT/site/data/registry/design.json" root/site/data/registry/
P="$PWD/root/scripts/site-probe"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"
FP="$(jq -r .design "$ROOT/site/data/registry/design.json")"

cat > chrome <<'STUB'
#!/bin/sh
n=$(($(cat "$STUB_DIR/calls") + 1)); echo "$n" > "$STUB_DIR/calls"
[ -f "$STUB_DIR/hang" ] && exec sleep 30
[ -f "$STUB_DIR/answer.$n" ] && cat "$STUB_DIR/answer.$n"
exit 0
STUB
chmod +x chrome

m() { printf 'w%s vw=%s sw=%s mermaid=0/0 design=%s font=system-ui heads=none wide=none' "$1" "$1" "$2" "$FP"; }
title() { printf '<html><head><title>%s</title></head></html>\n' "$1"; }
WHOLE="$(m 320 320) ;; $(m 390 390)"

probe() { # $1 scenario; its answers are in $1/answer.N
  mkdir -p "$1/work/srv" "$1/work/res"; echo 0 > "$1/calls"
  STUB_DIR="$PWD/$1" CHROME_BIN="$PWD/chrome" SITE_PROBE_WIDTHS='320 390' SITE_PROBE_TIMEOUT=2 \
    SITE_PROBE_WORK="$PWD/$1/work" SITE_PROBE_PREFIX='' SITE_PROBE_PORT=1 \
    "$P" --route 0001 /page/ > "$1/out" 2>&1 || { echo "    FAIL: $1: the worker exited $?"; cat "$1/out"; exit 1; }
}
expect() { # $1 scenario, $2 attempts, $3 findings, $4 notes
  c="$(cat "$1/calls")"; f="$(grep -c '^FAIL' "$1/work/res/0001" || true)"; k="$(grep -c '^NOTE' "$1/out" || true)"
  [ "$c/$f/$k" = "$2/$3/$4" ] || {
    echo "    FAIL: $1: attempts/findings/notes are $c/$f/$k, expected $2/$3/$4"; cat "$1/out" "$1/work/res/0001"; exit 1; }
}
mkdir recovers partial refused defect timeout

title probe > recovers/answer.1; title "$WHOLE" > recovers/answer.2
probe recovers; expect recovers 2 0 1
grep -q '/page/: no measurement at 320 390, measuring it once more' recovers/out || { echo "    FAIL: the NOTE does not name the route and widths"; cat recovers/out; exit 1; }
echo "    ok: a page that gave no measurement once is measured again, and the run says so"

title "$(m 320 320)" > partial/answer.1; title "$WHOLE" > partial/answer.2
probe partial; expect partial 2 0 1
grep -q 'no measurement at 390,' partial/out || { echo "    FAIL: the NOTE does not name the missing width"; cat partial/out; exit 1; }
echo "    ok: a measurement that lacks a width is measured again"

title probe > refused/answer.1; title probe > refused/answer.2; title "$WHOLE" > refused/answer.3
probe refused; expect refused 2 2 1
grep -q '/page/ @320: no measurement in two attempts (page did not load)' refused/work/res/0001 || { echo "    FAIL: the finding does not say two attempts"; cat refused/work/res/0001; exit 1; }
echo "    ok: a page that gives no measurement twice is refused at every width"

title "$(m 320 999) ;; $(m 390 390)" > defect/answer.1; title "$WHOLE" > defect/answer.2
probe defect; expect defect 1 1 0
grep -q '^FAIL overflow' defect/work/res/0001 || { echo "    FAIL: the overflow is not the finding"; cat defect/work/res/0001; exit 1; }
echo "    ok: a measured defect is a finding at once, never retried away"

touch timeout/hang
probe timeout; expect timeout 1 1 0
grep -q 'did not answer within 2s' timeout/work/res/0001 || { echo "    FAIL: the timeout is not the finding"; cat timeout/work/res/0001; exit 1; }
echo "    ok: a browser that does not answer is a finding after one attempt"
