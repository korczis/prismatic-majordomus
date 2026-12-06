# panel-toml.awk: the flat TOML subset a site panel declaration is written in, as JSON lines.
#
#   awk -f scripts/lib/panel-toml.awk site/data/handover-panel.toml | jq -s .
#
# One line per key: {"table": T, "n": N, "key": K, "value": V}. T is "" at the top, the name
# of a [table], or the name of an [[array]] whose entries count N from 0. V is the value as
# written, which in this subset is JSON already: a basic string ("...") or a flat array of
# them (["a", "b"]). Anything else (a literal string, a number, an inline table, a multi-line
# value) is not this subset: the line is printed with "error" set, and the caller refuses it.
# Comments and blank lines are skipped; a trailing comment after a value is not supported.
function esc(s) { gsub(/\\/, "\\\\", s); gsub(/"/, "\\\"", s); return s }
BEGIN { table = ""; n = 0; count[""] = 0 }
/^[ \t]*(#|$)/ { next }
/^[ \t]*\[\[[A-Za-z0-9_-]+\]\][ \t]*$/ {
  t = $0; gsub(/[ \t\[\]]/, "", t)
  table = t; n = (t in count) ? count[t] + 1 : 0; count[t] = n; next
}
/^[ \t]*\[[A-Za-z0-9_-]+\][ \t]*$/ {
  t = $0; gsub(/[ \t\[\]]/, "", t)
  table = t; n = 0; next
}
{
  line = $0
  if (match(line, /^[ \t]*[A-Za-z0-9_-]+[ \t]*=[ \t]*/)) {
    k = substr(line, RSTART, RLENGTH); sub(/[ \t]*=.*/, "", k); gsub(/[ \t]/, "", k)
    v = substr(line, RSTART + RLENGTH); sub(/[ \t]+$/, "", v)
    if (v ~ /^"([^"\\]|\\.)*"$/ || v ~ /^\[[ \t]*("([^"\\]|\\.)*"[ \t]*,[ \t]*)*("([^"\\]|\\.)*"[ \t]*)?\]$/) {
      printf "{\"table\":\"%s\",\"n\":%d,\"key\":\"%s\",\"value\":%s}\n", table, n, k, v
      next
    }
  }
  printf "{\"table\":\"%s\",\"n\":%d,\"line\":%d,\"error\":\"%s\"}\n", table, n, NR, esc(line)
}
