# majordomus-covers: none
# A deployment is checked before it runs (I0925, rule project.a-deployment-is-checked): each
# constraint the rule names is refused by a check that executes, and this case is how CI runs
# them (the shell-suite gate). The rule reuses what already holds a constraint and adds none.
#
#   1  the repository's own deployment object passes deploy.check (asked over MCP, as a
#      client asks it): no refusal, at least one deployment decided
#   2  the generated provider files come from the object: a hand edit of the Procfile is
#      refused by `generate deployment --check`, naming the file (exit 10)
#   3  a credential never enters the object: a key the schema does not have (provider.api_token)
#      is refused under --strict, naming the key and never its value, and no generated file
#      carries the value
#   4  the runtime image runs as a user that is not root: the image definition generated from
#      the object ends on a non-root USER, the repository's too, and the image smoke test CI
#      runs refuses an image whose user is root
#   5  a health route no capability registers is refused by deploy.check, naming the file,
#      the key and the route
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
command -v jq >/dev/null 2>&1 || skip "jq absent"
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
S="$(mktemp -d "${TMPDIR:-/tmp}/mj5293.XXXXXX")"; trap 'rm -rf "$S"' EXIT

# check <repo> — the deploy.check answer for one tree, over a standalone MCP session
check() {
  {
    printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case5293","version":"0"}}}\n'
    printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_deploy_check","arguments":{}}}\n'
  } | "$RB" mcp --standalone --repo "$1" 2>/dev/null | sed -n '2p' | jq -r '.result.content[0].text // empty'
}

# ---------------------------------------------------------------- 1. the repository passes
check "$ROOT" > "$S/own.json"
jq -e '.ok == true and .decided >= 1 and .refusals == []' "$S/own.json" >/dev/null \
  || { echo "    the repository's deployment is refused:"; cat "$S/own.json"; exit 1; }

# ---------------------------------------------------------------- the fixture: this object
"$MJ" init >/dev/null 2>&1
mkdir -p .ai/repo/deployments
cp "$ROOT/.ai/repo/deployments/majordomus.yaml" .ai/repo/deployments/app.yaml
cp "$ROOT/rust-toolchain.toml" rust-toolchain.toml
expect_exit 0 "$RB" generate deployment || exit 1
git add -A >/dev/null && git commit -qm 'a deployment and its generated files' >/dev/null
expect_exit 0 "$RB" generate deployment --check || exit 1

# ---------------------------------------------------------------- 2. a hand edit is drift
cp deploy/gigalixir/Procfile "$S/Procfile.orig"
printf 'web: sleep 1\n' >> deploy/gigalixir/Procfile
expect_exit 10 "$RB" generate deployment --check || exit 1
expect_grep 'stale: deploy/gigalixir/Procfile' || exit 1
cp "$S/Procfile.orig" deploy/gigalixir/Procfile

# ---------------------------------------------------------------- 3. no credential in the object
cp .ai/repo/deployments/app.yaml "$S/app.orig"
sed 's|^  stack: \(.*\)$|  stack: \1\
  api_token: case5293-value|' "$S/app.orig" > .ai/repo/deployments/app.yaml
grep -q '^  api_token: case5293-value$' .ai/repo/deployments/app.yaml \
  || { echo "    could not plant the key"; exit 1; }
expect_exit 10 "$RB" generate deployment --strict || exit 1
expect_grep 'provider\.api_token' || exit 1
expect_no_grep 'case5293-value' || exit 1
if grep -rq 'case5293-value' deploy .dockerignore; then
  echo "    a generated file carries the value"; exit 1
fi
cp "$S/app.orig" .ai/repo/deployments/app.yaml

# ---------------------------------------------------------------- 4. the image runs non-root
for dockerfile in deploy/Dockerfile "$ROOT/deploy/Dockerfile"; do
  user="$(awk '/^USER /{u=$2} END{print u}' "$dockerfile")"
  case "$user" in
    ''|root|0|0:*) echo "    $dockerfile runs as '${user:-root}'"; exit 1 ;;
  esac
done
grep -q "case \"\$user\" in ''|root|0|0:\*)" "$ROOT/.github/actions/image-smoke/action.yml" \
  || { echo "    the image smoke test no longer refuses a root user"; exit 1; }

# ---------------------------------------------------------------- 5. a route nobody serves
sed -i.bak 's|^  readiness: .*|  readiness: /api/v1/case5293-nowhere|' .ai/repo/deployments/app.yaml
rm -f .ai/repo/deployments/app.yaml.bak
git add -A >/dev/null && git commit -qm 'a readiness route nobody serves' >/dev/null
check "$T" > "$S/fixture.json"
jq -e '.ok == false and any(.refusals[];
    .file == ".ai/repo/deployments/app.yaml" and .key == "health.readiness"
    and .found == "/api/v1/case5293-nowhere")' "$S/fixture.json" >/dev/null \
  || { echo "    the unserved readiness route was not refused:"; cat "$S/fixture.json"; exit 1; }
