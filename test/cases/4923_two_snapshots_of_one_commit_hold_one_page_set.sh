# majordomus-covers: none
# A snapshot's page set is the commit's (I4925): two readings of one commit under one bound
# hold the same pages in the same files and list the same pages left out, for the UI and for
# the Cockpit, and neither holds a view of a route that draws what the forge or a run said at
# the minute of the read.
#
#   one page set    `web report ui-snapshot --limit 40`, twice: the same .pages and .left_out
#   the Cockpit     `web report cockpit-snapshot --limit 80`, twice, each after the UI's: the
#                   same, because its seeds are the UI's and the UI's are the commit's
#   nothing of the  no page is a view by what only the minute had: the PR Drain's pull
#   minute          requests, tabs and search (`/ui/prs?pr=…`), a node of the Mesh
#                   (`/ui/mesh?node=…`), any view of `/cockpit/integration` or `/cockpit/trains`
#
# The Rust test two_snapshots_of_one_commit_hold_one_page_set is the half that makes the
# forge answer differently between the two readings; this case holds the executable a
# publication runs to the same.
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN, as the other Rust cases do.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "    jq is not installed"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm install

# read <surface> <limit> <copy>: one snapshot, its page list and what it left out kept as <copy>
read_once() {
  "$RB" web report "$1-snapshot" --limit "$2" > out.txt 2> err.txt \
    || { echo "    the $1 snapshot was not written:"; tail -5 err.txt | sed 's/^/    | /'; exit 1; }
  jq -S '{pages, left_out, stopped_by}' "target/web/$1-snapshot/snapshot.json" > "$3"
}

read_once ui 40 ui.1.json
read_once cockpit 80 cockpit.1.json
read_once ui 40 ui.2.json
read_once cockpit 80 cockpit.2.json

for s in ui cockpit; do
  [ "$(jq '.pages | length' "$s.1.json")" -ge 10 ] \
    || { echo "    the $s snapshot holds fewer than ten pages:"; jq -c '.pages | keys' "$s.1.json" | sed 's/^/    | /'; exit 1; }
  cmp -s "$s.1.json" "$s.2.json" || {
    echo "    two $s snapshots of one commit differ:"
    diff "$s.1.json" "$s.2.json" | head -20 | sed 's/^/    | /'
    exit 1
  }
done
[ "$(jq -r .stopped_by ui.1.json)" = limit ] \
  || { echo "    the UI's reading was not ended by its bound of 40 but by $(jq -r .stopped_by ui.1.json): the case proves nothing about a share"; exit 1; }

minute="$(jq -r '.pages | keys[], (.left_out // [])[]' ui.1.json cockpit.1.json \
  | grep -E '^/ui/prs[?](pr|disposition|lane|q)=|^/ui/mesh[?]node=|^/cockpit/(integration|trains)[?]' || true)"
[ -z "$minute" ] || { echo "    a snapshot holds or lists a view of what the forge said at the minute:"; printf '%s\n' "$minute" | sed 's/^/    | /'; exit 1; }

echo "    two readings of one commit hold one page set, the UI's and the Cockpit's, and no view of the minute"
