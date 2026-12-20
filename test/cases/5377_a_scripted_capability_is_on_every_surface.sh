# majordomus-covers: none
# Proves docs/CLAIMS.yaml `scripted-capability-is-on-every-surface`.
# A scripted capability is two files and nothing else, and it is on every surface (I1801, ADR 0264).
#
# A repository commits a definition and a Rhai script under .ai/repo/capabilities/. No other file
# changes, and nothing is compiled. This case proves from outside the executable that the same
# capability is then listed, run from the command line, described by OpenAPI, answered over HTTP
# and offered and called over MCP; that a script's error names its file, line and column on each;
# that what is not committed does not run; and that a broken definition is named and takes nothing
# else down with it.
. "$ROOT/test/lib.sh"
command -v curl >/dev/null 2>&1 || skip "no curl"
command -v jq >/dev/null 2>&1 || skip "no jq"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
MAJORDOMUS_HTTP_HOST=127.0.0.1; export MAJORDOMUS_HTTP_HOST

"$MJ" init >/dev/null
D=.ai/repo/capabilities; mkdir -p "$D"
cat > "$D/demo.sum.yaml" <<'YAML'
schema: capability/v1
id: demo.sum
title: Sum
description: Adds two whole numbers. Reads only.
input:
  required: [a, b]
  properties:
    a:
      type: integer
    b:
      type: integer
output:
  type: integer
cases:
  - name: small
    input:
      a: 1
      b: 2
YAML
printf 'fn run(i) {\n    if i.a == 13 {\n        throw "unlucky";\n    }\n    i.a + i.b\n}\n' > "$D/demo.sum.rhai"

said() { "$RB" run demo.sum --input "$1" --format json 2>&1; }
bad() { printf '    %s\n' "$1"; shift; printf '%s\n' "$@" | tail -20 | sed 's/^/    | /'; serve_down 2>/dev/null; exit 1; }

# not committed: named, and not run
out="$(said '{"a":1,"b":2}')" && bad "an uncommitted definition ran" "$out"
git add -A >/dev/null; git commit -qm "a scripted capability" >/dev/null

# the command line
out="$(said '{"a":1,"b":2}')" || bad "the capability does not run" "$out"
out="$(said '{"a":1}')" && bad "an input without b was accepted" "$out"
out="$(said '{"a":13,"b":2}')" && bad "a script that throws was a success" "$out"
printf '%s' "$out" | grep -q 'demo\.sum\.rhai:3:' || bad "the command line does not name the line" "$out"
"$RB" capabilities list --format json 2>/dev/null | grep -q '"demo.sum"' || bad "it is not in the list"

# HTTP, OpenAPI and MCP, from one server
T="$(mktemp -d "${TMPDIR:-/tmp}/mj-scripted.XXXXXX")"
serve_up "$T/out" "$T/err" || exit 1
route=/api/v1/demo/sum
got="$(curl -s -m 20 "$U$route?a=20&b=22")"
printf '%s' "$got" | jq -e '[.. | numbers] | any(. == 42)' >/dev/null || bad "HTTP does not answer 42" "$got"
got="$(curl -s -m 20 "$U$route?a=13&b=1")"
printf '%s' "$got" | grep -q 'demo\.sum\.rhai:3:' || bad "the HTTP error names no line" "$got"
curl -s -m 20 "$U/openapi.json" | jq -e --arg r "$route" '.paths[$r].get' >/dev/null || bad "OpenAPI has no $route"
rpc() { curl -s -m 20 -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' "$U/mcp" "${@:2}" -d "$1"; }
rpc '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case","version":"1"}}}' -D "$T/head" >/dev/null
sid="$(tr -d '\r' < "$T/head" | awk 'tolower($1)=="mcp-session-id:" {print $2}')"
[ -n "$sid" ] || bad "MCP opens no session" "$(cat "$T/head")"
got="$(rpc '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' -H "mcp-session-id: $sid")"
printf '%s' "$got" | grep -q '"majordomus_demo_sum"' || bad "MCP does not offer the tool" "$(printf '%s' "$got" | head -c 600)"
got="$(rpc '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_demo_sum","arguments":{"a":13,"b":1}}}' -H "mcp-session-id: $sid")"
printf '%s' "$got" | grep -q 'demo\.sum\.rhai:3:' || bad "the MCP error names no line" "$got"

# the shipped ones answer over the same transport: a script of share/, and the capabilities the
# saver draws from. `holds TOOL ARGUMENTS FILTER WHY` judges what the tool answered, which the
# protocol carries as structured content or as the text of it.
holds() {
  got="$(rpc "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}" -H "mcp-session-id: $sid")"
  printf '%s' "$got" | jq -e "(.result.isError != true) and ([.. | objects, (strings | fromjson? | .. | objects)] | any(.[]; $3))" >/dev/null || bad "$4" "$(printf '%s' "$got" | head -c 900)"
}
holds majordomus_attention_list '{"most":1}' '(.items? | type) == "array" and (.items | length) <= 1 and has("left_out")' "the attention list keeps no bound"
holds majordomus_contracts '{}' '(.contracts? | type) == "array" and any(.contracts[]; .host == "saver.frame" and any(.members[]; . == "saver-scene.rain"))' "no contract names the saver as its host and the rain as its member"
holds majordomus_saver_model '{"bus":false}' 'has("mood") and has("bands") and has("strands")' "the saver's model has no mood, bands or strands"
holds majordomus_saver_frame '{"scene":"rain","width":60,"height":16,"bus":false}' '.scene? == "rain" and .width == 60 and .height == 16 and (.rows | length) == 16 and (.text | test("[^ \\n]"))' "the saver draws no still of the rain at the size asked"
serve_down

# one broken definition is named, and the good one still runs
printf 'schema: capability/v1\nid: demo.broken\ntitel: x\n' > "$D/demo.broken.yaml"
git add -A >/dev/null; git commit -qm "a broken one" >/dev/null
out="$(said '{"a":1,"b":2}')" || bad "a broken definition took the good one down" "$out"
printf '%s' "$out" | grep -q 'demo\.broken' || "$RB" validate 2>&1 | grep -q 'demo\.broken' || bad "nothing names the broken definition" "$out"

# a changed script is not what the commit holds
printf 'fn run(i) { 0 }\n' > "$D/demo.sum.rhai"
out="$(said '{"a":1,"b":2}')" && bad "a script that differs from its commit ran" "$out"
rm -rf "$T"
