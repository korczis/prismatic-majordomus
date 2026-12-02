# claims: memory-benchmark-reports-only-recorded-runs
# The memory benchmark is answered over MCP (majordomus_memory_benchmark) with the figures of the
# committed report and nothing else: every result's F1 is the report's own, a filter narrows to
# the named adapter, and failures come only when asked for and each names its adapter (a
# repository with no report is answered present:false, held by the module's own tests). One MCP
# session per call, against this checkout alone (case 620's idiom).
. "$ROOT/test/lib.sh"
S="$(mktemp -d "${TMPDIR:-/tmp}/mj4940.XXXXXX")"; trap 'rm -rf "$S"' EXIT
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || { echo "    jq is required by this case"; exit 1; }

call() { # repo tool arguments -> the typed answer on stdout
  { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case4940","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"%s","arguments":%s}}\n' "$2" "$3"
  } | env -u MAJORDOMUS_SHARE "$RB" mcp --standalone --repo "$1" 2>"$S/err" | sed -n 2p \
    | jq -e '.result.structuredContent' \
    || { echo "    $2 returned no typed answer"; sed 's/^/    | /' "$S/err" | head -5; exit 1; }
}

report="$ROOT/.ai/repo/benchmarks/memory/report.json"
call "$ROOT" majordomus_memory_benchmark '{}' > "$S/all.json"
jq -e '.present == true and .path == ".ai/repo/benchmarks/memory/report.json"' "$S/all.json" >/dev/null \
  || { jq -c . "$S/all.json" | head -c 600; echo "    the report was not read"; exit 1; }
want="$(jq -c '[.results[] | {suite, adapter: .adapter.name, f1: .f1.mean}]' "$report")"
got="$(jq -c '[.results[] | {suite, adapter, f1: .f1_mean}]' "$S/all.json")"
# compared as JSON values, not text: the report may write 0 where the typed answer writes 0.0
jq -en --argjson w "$want" --argjson g "$got" '$w == $g' >/dev/null || { echo "    the answer's figures are not the report's"; echo "    want $want"; echo "    got  $got"; exit 1; }
jq -e '(.failures | length) == 0 and (.published | length) == ($n | tonumber)' --arg n "$(jq '.published | length' "$report")" "$S/all.json" >/dev/null \
  || { echo "    failures were listed unasked, or the published tables were not carried"; exit 1; }

call "$ROOT" majordomus_memory_benchmark '{"suite":"end_to_end","adapter":"majordomus-terms","failures":true}' > "$S/one.json"
n="$(jq '[.results[] | select(.suite == "end_to_end" and .adapter.name == "majordomus-terms") | .failures | length] | add' "$report")"
jq -e --argjson n "$n" '(.results | length) == 1 and .results[0].adapter == "majordomus-terms" and (.failures | length) == $n and all(.failures[]; .adapter == "majordomus-terms" and .suite == "end_to_end")' "$S/one.json" >/dev/null \
  || { jq -c '{results: (.results | length), failures: (.failures | length)}' "$S/one.json"; echo "    the filter or the failures do not match the report ($n failures)"; exit 1; }
