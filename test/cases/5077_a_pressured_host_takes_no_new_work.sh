# majordomus-covers: none
# A host over its pressure limits takes no new work, and the refusal names it and each limit
# (I5134, ADR 0253, rule project.a-pressured-host-takes-no-new-work).
#
# lundra, 2026-12-10: load 40-50 on 8 cores, swap 14-15.5 of 17-18 GB, 14 processes blocked
# on IO, and an offloaded derive was sent there anyway, because the offload judged only free
# space and the queue. Here one fake host stands at those figures: ssh is a stand-in that runs
# the command locally under the host's home, and the host's /proc is a directory the case
# writes (MAJORDOMUS_PROC), so the figures are the case's and never this machine's.
#
#   saturated, default limits      probe exits 12, the host is `pressured`, both limits named
#   saturated and a calm host      the calm host is chosen; the saturated one says why not
#   negative control               the same saturated host with its limits lifted (the guard
#                                  removed) is chosen, and this case's own refusal check,
#                                  run on that answer, fails: the check sees the guard
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?

C="$T/cluster"
mkdir -p "$C/bin"
cat > "$C/bin/ssh" <<'SSH'
#!/bin/sh
while [ $# -gt 0 ]; do case $1 in -o|-i) shift 2 ;; -*) shift ;; *) break ;; esac; done
h="$CASE_HOSTS/$1"; shift
[ -d "$h" ] || { echo "ssh: connect: Connection refused" >&2; exit 255; }
cd "$h/home" || exit 255
exec env HOME="$h/home" PATH="$h/bin:$PATH" MAJORDOMUS_PROC="$h/proc" sh -c "$*"
SSH
chmod +x "$C/bin/ssh"

# host <address> <load1> <swap used %>: 8 cores, 16 GiB of swap, 8 GiB available, 100 GiB free
host() {
  h="$C/hosts/$1"; mkdir -p "$h/home" "$h/bin" "$h/proc"
  printf '#!/bin/sh\necho "Filesystem 1024-blocks Used Available Capacity Mounted on"\necho "fake 1 1 104857600 1%% /"\n' > "$h/bin/df"
  chmod +x "$h/bin/df"
  printf '%s 1.00 1.00 1/100 1\n' "$2" > "$h/proc/loadavg"
  i=0; : > "$h/proc/cpuinfo"; while [ $i -lt 8 ]; do printf 'processor\t: %s\n' $i >> "$h/proc/cpuinfo"; i=$((i+1)); done
  t=16777216; printf 'MemAvailable: 8388608 kB\nSwapTotal: %s kB\nSwapFree: %s kB\n' $t $((t * (100 - $3) / 100)) > "$h/proc/meminfo"
}
host u@lundra 50.3 86
host u@imac 1.0 0

# declaration <file> <"lifted" to lift lundra's limits, or nothing> <address>...
declaration() {
  f="$1"; own="$2"; shift 2
  { printf 'schema: derive-offload/v1\nkind: derive-offload\nid: case5077\n'
    printf 'queue:\n  directory: %s/queue\n  lock: %s/lock\n  poll_seconds: 1\n  wait_max_seconds: 5\n' "$C" "$C"
    printf 'hosts:\n'
    for a in "$@"; do
      printf '  - id: %s\n    address: %s\n' "${a#u@}" "$a"
      if [ "$a" = u@lundra ] && [ "$own" = lifted ]; then
        printf '    pressure:\n      max_load_per_core: 1000\n      max_swap_used_pct: 100\n'
      fi
    done; } > "$f"
}
probe() { (cd "$T" && CASE_HOSTS="$C/hosts" MAJORDOMUS_OFFLOAD_SSH="$C/bin/ssh" \
  "$RB" offload probe --format json --declaration "$1" 2>> "$T/probe.err"); }

# the refusal this rule requires, as a check of its own so the negative control can run it
refused_naming_lundra() {
  [ "$(jq -r .chosen <<<"$1")" = null ] || return 1
  [ "$(jq -r '.hosts[0].standing' <<<"$1")" = pressured ] || return 1
  jq -e '.hosts[0].breaches | map(.limit) == ["max_load_per_core", "max_swap_used_pct"]' <<<"$1" >/dev/null || return 1
  jq -r '.hosts[0].reason' <<<"$1" | grep -q '6.3 per core, over 3.0' || return 1
}

# ---------------------------------------------------------------- saturated: refused, each limit named
declaration "$C/one.yaml" "" u@lundra
expect_exit 12 probe "$C/one.yaml" || exit 1
refused_naming_lundra "$LAST_OUT" || { echo "    the saturated host was not refused naming its limits:"; echo "$LAST_OUT"; exit 1; }
expect_grep '"swap 86% used' || exit 1

# ---------------------------------------------------------------- a calm host takes the work
declaration "$C/two.yaml" "" u@lundra u@imac
expect_exit 0 probe "$C/two.yaml" || exit 1
[ "$(jq -r .chosen <<<"$LAST_OUT")" = imac ] || { echo "    the calm host was not chosen: $LAST_OUT"; exit 1; }
[ "$(jq -r '.hosts[0].standing' <<<"$LAST_OUT")" = pressured ] || { echo "    $LAST_OUT"; exit 1; }

# ---------------------------------------------------------------- negative control: no guard, no refusal
declaration "$C/lifted.yaml" lifted u@lundra
expect_exit 0 probe "$C/lifted.yaml" || exit 1
[ "$(jq -r .chosen <<<"$LAST_OUT")" = lundra ] || { echo "    with its limits lifted the host must be chosen: $LAST_OUT"; exit 1; }
if refused_naming_lundra "$LAST_OUT"; then
  echo "    the refusal check passed with the guard removed: it does not see the guard"; exit 1
fi

echo "    a saturated host is refused naming load per core and swap; a calm host takes the work; without the limits the check fails"
