# majordomus-covers: none
# `majordomus mesh doctor --pressure` reports this machine over its pressure limits, naming
# each limit with its figure, and exits non-zero while it is (I5134, ADR 0253, rule
# project.a-pressured-host-takes-no-new-work). The limits are the offload declaration's;
# the machine's /proc is a directory the case writes (MAJORDOMUS_PROC), so the figures are
# the case's and never this machine's.
#
#   calm                      the pressure check passes with its figures, exit 0
#   saturated, default limits the check fails naming load per core and swap, exit 10
#   declared limits           a declaration that raises the limits makes the same figures
#                             pass: the check judges the declared limits, not fixed ones
#   no --pressure             the doctor measures nothing and reports no pressure check
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?

R="$T/repo"
fixture_repo "$R" >/dev/null
git -C "$R" init -q .
git -C "$R" -c user.email=t@example.com -c user.name=t add -A >/dev/null
git -C "$R" -c user.email=t@example.com -c user.name=t commit -qm fixture >/dev/null
STATE="$T/state"; P="$T/proc"
mkdir -p "$STATE" "$P"

# stand <load1> <swap used %>: 8 cores, 16 GiB of swap, 8 GiB available
stand() {
  printf '%s 1.00 1.00 1/100 1\n' "$1" > "$P/loadavg"
  i=0; : > "$P/cpuinfo"; while [ $i -lt 8 ]; do printf 'processor\t: %s\n' $i >> "$P/cpuinfo"; i=$((i+1)); done
  t=16777216; printf 'MemAvailable: 8388608 kB\nSwapTotal: %s kB\nSwapFree: %s kB\n' $t $((t * (100 - $2) / 100)) > "$P/meminfo"
}
mj() { (cd "$R" && MAJORDOMUS_SHARE="$R/share" XDG_STATE_HOME="$STATE" MAJORDOMUS_PROC="$P" "$RB" "$@"); }

stand 2.0 5
expect_exit 0 mj mesh doctor --pressure || exit 1
expect_grep 'under every limit: 0.2 per core \(max 3.0\), swap 5% \(max 80%\)' || exit 1

stand 50.3 86
expect_exit 10 mj mesh doctor --pressure || exit 1
expect_grep 'load 50.3 on 8 cores is 6.3 per core, over 3.0' || exit 1
expect_grep 'swap 86% used \(14090 of 16384 MiB\), over 80%' || exit 1
expect_grep 'never kill another session' || exit 1

mkdir -p "$R/.ai/repo/offload"
cat > "$R/.ai/repo/offload/derive.yaml" <<YAML
schema: derive-offload/v1
kind: derive-offload
id: case5078
pressure:
  max_load_per_core: 8.0
  max_swap_used_pct: 95
hosts:
  - id: h0
    address: u@h0
YAML
# the layer is read through the version-control index: the declaration is tracked
git -C "$R" add .ai/repo/offload/derive.yaml
git -C "$R" -c user.email=t@example.com -c user.name=t commit -qm declaration >/dev/null
expect_exit 0 mj mesh doctor --pressure || exit 1
expect_grep 'under every limit: 6.3 per core \(max 8.0\), swap 86% \(max 95%\)' || exit 1

expect_exit 0 mj mesh doctor || exit 1
expect_no_grep 'per core' || exit 1

echo "    mesh doctor --pressure passes a calm machine, fails a saturated one naming each limit, and judges the declared limits"
