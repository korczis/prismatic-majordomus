# majordomus-covers: none
# scripts/wait-until is the bounded watcher an agent runs instead of a zsh loop (I4899).
#
# On 2026-10-26 and 2026-11-30 background watchers of the form
# `trap 'kill 0' EXIT TERM INT; for ...; do out=$(...); ...; sleep N; done`, run by an agent's
# zsh, grew to 15-141 GB RSS, filled swap and took the disk under the push floor. Measured
# in isolated process groups: once zsh 5.9 runs a `trap 'kill 0'` that catches TERM, the
# handler signals its own group, runs again, and the shell never exits while RSS grows about
# 9.5 MB/s (.ai/repo/knowledge/curated/a-background-watcher-is-a-bounded-bash-script.md).
#
# What is proved:
#   1  a success prints the command's stdout of that round and exits 0, as bash command line
#      and as argument vector
#   2  a deadline exits 11 and names the last exit and the last stderr
#   3  a hung command is bounded by the deadline too
#   4  the RSS bound stops it with 13 (a bound of 1 MB, which no bash fits)
#   5  TERM to its pid, and TERM to its process group, end it within 2 s with 143, and leave
#      neither the command nor the command's own child alive, nor its temporary directory
#   6  280 rounds at 0.01 s keep its RSS flat (within 1 MB)
#   7  usage errors exit 2
#   8  no tracked automation traps TERM, INT or HUP with `kill 0` (the guard)
. "$ROOT/test/lib.sh"
W="$ROOT/scripts/wait-until"
[ -x "$W" ] || { echo "    scripts/wait-until is missing or not executable"; exit 1; }
command -v ps >/dev/null 2>&1 || skip "no ps, so neither the RSS bound nor the children can be measured"
ps -o rss= -p $$ >/dev/null 2>&1 || skip "ps -o rss= does not answer on this host"

S="$PWD/s"; mkdir -p "$S"
export TMPDIR="$S/tmp"; mkdir -p "$TMPDIR"

echo "  1 a success prints that round's stdout"
expect_exit 0 "$W" --every 0.1 --for 5 -- 'echo ready; true'
[ "$LAST_OUT" = ready ] || { echo "    expected 'ready', got: $LAST_OUT"; exit 1; }
expect_exit 0 "$W" --every 0.1 --for 5 -- printf '%s\n' a-vector
[ "$LAST_OUT" = a-vector ] || { echo "    expected 'a-vector', got: $LAST_OUT"; exit 1; }
echo 0 > "$S/count"
expect_exit 0 "$W" --every 0.05 --for 10 -- \
  "n=\$(cat '$S/count'); echo \$((n+1)) > '$S/count'; [ \$n -ge 3 ] && echo third-time"
[ "$LAST_OUT" = third-time ] || { echo "    expected 'third-time', got: $LAST_OUT"; exit 1; }

echo "  2 a deadline is exit 11, naming the last exit and stderr"
expect_exit 11 "$W" --every 0.2 --for 1 -- 'echo not-yet >&2; exit 3'
expect_grep 'no success within 1 s' <<<"$LAST_OUT"
expect_grep 'last exit 3' <<<"$LAST_OUT"
expect_grep 'not-yet' <<<"$LAST_OUT"

echo "  3 a hung command is bounded by the deadline"
t0=$SECONDS
expect_exit 11 "$W" --every 10 --for 1 -- 'sleep 60; echo late'
[ $((SECONDS - t0)) -le 5 ] || { echo "    a hung command held it $((SECONDS - t0)) s past a 1 s deadline"; exit 1; }

echo "  4 the RSS bound stops it with 13"
expect_exit 13 "$W" --every 0.1 --for 10 --max-rss-mb 1 -- false
expect_grep 'passed the bound of 1 MB' <<<"$LAST_OUT"

echo "  5 TERM ends it within 2 s, with every child gone"
term_case() {
  local how=$1 d="$S/term-$1" w c g i rc
  mkdir -p "$d"
  set -m
  "$W" --every 30 --for 120 -- "echo \$\$ > '$d/c'; sleep 100 & echo \$! > '$d/g'; wait" \
    >/dev/null 2>"$d/err" &
  w=$!
  set +m
  for i in $(seq 1 100); do [ -s "$d/g" ] && break; sleep 0.05; done
  [ -s "$d/g" ] || { echo "    the watched command never started"; kill -KILL -- "-$w"; exit 1; }
  c=$(cat "$d/c"); g=$(cat "$d/g")
  if [ "$how" = group ]; then kill -TERM -- "-$w"; else kill -TERM "$w"; fi
  for i in $(seq 1 20); do kill -0 "$w" 2>/dev/null || break; sleep 0.1; done
  if kill -0 "$w" 2>/dev/null; then
    echo "    TERM to its $how did not end it within 2 s (rss $(ps -o rss= -p "$w") KB)"
    kill -KILL -- "-$w" "-$c" 2>/dev/null; exit 1
  fi
  rc=0; wait "$w" || rc=$?
  [ "$rc" = 143 ] || { echo "    TERM to its $how: exit $rc, expected 143"; exit 1; }
  for i in $(seq 1 20); do kill -0 "$c" 2>/dev/null || kill -0 "$g" 2>/dev/null || break; sleep 0.1; done
  for p in "$c" "$g"; do
    if kill -0 "$p" 2>/dev/null; then
      echo "    TERM to its $how left child $p alive"; kill -KILL "$p"; exit 1
    fi
  done
}
term_case pid
term_case group
left=$(find "$TMPDIR" -name 'wait-until.*' | wc -l | tr -d ' ')
[ "$left" = 0 ] || { echo "    $left temporary directories outlived their watcher"; exit 1; }

echo "  6 280 rounds keep its RSS flat"
echo 0 > "$S/n"
# The counter is replaced by a rename, so a read here never meets a file the round is
# still writing (an empty read is not a number).
"$W" --every 0.01 --for 120 -- \
  "n=\$(cat '$S/n'); echo \$((n+1)) > '$S/n.new' && mv '$S/n.new' '$S/n'; [ \$n -ge 400 ]" \
  >/dev/null 2>&1 &
w=$!
for _ in $(seq 1 200); do [ "$(cat "$S/n")" -ge 20 ] && break; sleep 0.05; done
r1=$(ps -o rss= -p "$w" | tr -d ' '); n1=$(cat "$S/n")
for _ in $(seq 1 1200); do [ "$(cat "$S/n")" -ge 300 ] && break; sleep 0.05; done
r2=$(ps -o rss= -p "$w" | tr -d ' '); n2=$(cat "$S/n")
rc=0; wait "$w" || rc=$?
[ "$rc" = 0 ] || { echo "    the long run ended $rc"; exit 1; }
[ -n "$r1" ] && [ -n "$r2" ] || { echo "    RSS could not be read ($r1, $r2)"; exit 1; }
echo "    RSS ${r1} KB at round $n1, ${r2} KB at round $n2"
[ $((r2 - r1)) -le 1024 ] || { echo "    RSS grew by $((r2 - r1)) KB over $((n2 - n1)) rounds"; exit 1; }

echo "  7 usage errors exit 2"
expect_exit 2 "$W" --every 1 --for 1
expect_exit 2 "$W" --every 0 --for 1 -- true
expect_exit 2 "$W" --every x --for 1 -- true
expect_exit 2 "$W" --every 1 --for 1.5 -- true
expect_exit 2 "$W" --every 1 --for 1 --max-rss-mb 0 -- true

echo "  8 no tracked automation traps TERM, INT or HUP with kill 0"
# A comment may name the pattern (this case, the script's own header); a command may not.
git -C "$ROOT" ls-files -- bin lib scripts share .githooks .claude/hooks test .github justfile '*.just' \
  > "$S/files"
: > "$S/hits"
while IFS= read -r f; do
  [ -f "$ROOT/$f" ] || continue
  grep -nE "trap[[:space:]].*kill[[:space:]]+0.*(TERM|INT|HUP)" "$ROOT/$f" 2>/dev/null \
    | grep -vE '^[0-9]+:[[:space:]]*#' | sed "s|^|$f:|" >> "$S/hits" || true
done < "$S/files"
if [ -s "$S/hits" ]; then
  echo "    a trap that answers TERM with kill 0 signals its own group and, in zsh, never exits:"
  sed 's/^/      /' "$S/hits"
  exit 1
fi
echo "  ok"
