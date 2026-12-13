# majordomus-covers: none
# No public ingress before the acceptance matrix holds (rule
# project.public-ingress-waits-for-the-acceptance-matrix, ADR 0256 decision 12, the owner's
# review of 2026-12-13).
#
# The matrix is .ai/repo/ci/public-ingress.json: the twelve requirements of section 11 of the
# review, each with its lifecycle stage (dark, candidate, verified, published, withdrawn) and
# the evidence a stage needs. A tree is "open" when it declares the hosted hub above zero
# replicas, a public entry, an exposure of verified or published, a deployment with a machine
# that always runs, or a workflow, deploy file or script that scales the app or opens a
# Tailscale Funnel. An open tree passes only when every one of the twelve rows is verified or
# published and every row's evidence names all nine fields for one combination: one commit,
# one artifact digest, one effective configuration, one policy revision, with a passing result.
#
#   1. this checkout holds the rule: it is dark, or open with the whole matrix verified;
#   2. the check refuses, each naming why: the hub at one replica with the rows dark; a
#      declared public entry; exposure published with one row short of evidence; a row
#      deleted; evidence for two different commits; a candidate with the hub up; a withdrawn
#      exposure that keeps an entry; a deployment with min_running 1; a workflow that runs
#      `gigalixir ps:scale --replicas=1`; a script that opens a Funnel; an unknown stage;
#   3. the check accepts an open tree whose every row is verified for one combination, so a
#      refusal above is the precondition's and not a check that refuses everything.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"

REQUIRED='anonymous-sensitive-op-refused
token-without-rights-refused-on-every-projection
new-capability-not-published-without-exposure-policy
alternative-entry-guarded-or-off
edge-probes-refused-by-effective-policy
restart-without-local-state-joins-or-fails-closed
node-revocation-ends-access
lost-response-no-second-execution
wrong-runtime-is-no-stand-in
cockpit-events-over-the-public-domain
slow-client-and-forced-relay-behave-as-defined
artifact-or-policy-change-reopens-evidence'
STAGES='dark candidate verified published withdrawn'
FIELDS='commit artifact_digest effective_config policy_revision origin_identity environment time reproduction result'

# ingress_verdict DIR: exit 0 when DIR holds the rule, 1 naming every reason when it does not.
ingress_verdict() {
  local dir="$1" m="$1/.ai/repo/ci/public-ingress.json" why="" open="" exposure replicas entries
  [ -f "$m" ] || { echo "no matrix at .ai/repo/ci/public-ingress.json"; return 1; }
  jq -e . "$m" >/dev/null 2>&1 || { echo "the matrix is not JSON"; return 1; }
  exposure="$(jq -r '.exposure // ""' "$m")"
  replicas="$(jq -r '.hosted_hub_replicas // 0' "$m")"
  entries="$(jq -r '(.public_entries // []) | length' "$m")"
  case " $STAGES " in *" $exposure "*) ;; *) why="$why; exposure '$exposure' is no lifecycle stage" ;; esac
  for id in $REQUIRED; do
    jq -e --arg id "$id" '[.rows[] | select(.id == $id)] | length == 1' "$m" >/dev/null \
      || why="$why; row $id is missing or repeated"
  done
  bad="$(jq -r --arg s "$STAGES" '($s | split(" ")) as $ok | .rows[] | select((.stage as $x | $ok | index($x)) | not) | .id' "$m")"
  [ -z "$bad" ] || why="$why; rows with no lifecycle stage: $(echo $bad)"

  [ "$replicas" -gt 0 ] 2>/dev/null && open="$open hosted_hub_replicas=$replicas"
  [ "$entries" -gt 0 ] && open="$open public_entries=$(jq -c .public_entries "$m")"
  case "$exposure" in verified|published) open="$open exposure=$exposure" ;; esac
  for d in "$dir"/.ai/repo/deployments/*.yaml; do
    [ -f "$d" ] || continue
    mr="$(awk '/^machines:/{m=1;next} m&&/^[^ #]/{m=0} m&&$1=="min_running:"{print $2}' "$d")"
    [ -n "$mr" ] && [ "$mr" -gt 0 ] && open="$open ${d#"$dir"/}:min_running=$mr"
  done
  hits="$(cd "$dir" && for p in .github/workflows deploy scripts; do [ -e "$p" ] && grep -rEln \
    'ps:scale[^#]*replicas[= ]*[1-9]|tailscale[[:space:]]+funnel[[:space:]]+(on|[0-9]|--bg|--https)' "$p"; done)" || true
  [ -z "$hits" ] || open="$open scaling-or-funnel:$(echo $hits)"

  case "$exposure" in
    candidate|withdrawn|dark)
      if [ "$replicas" -gt 0 ] 2>/dev/null || [ "$entries" -gt 0 ]; then
        why="$why; exposure $exposure keeps the hub at zero replicas and declares no public entry"
      fi ;;
  esac
  if [ -n "$open" ]; then
    short="$(jq -r '.rows[] | select(.stage != "verified" and .stage != "published") | .id' "$m")"
    [ -z "$short" ] || why="$why; open ($open) while rows are short of verified: $(echo $short)"
    for f in $FIELDS; do
      miss="$(jq -r --arg f "$f" '.rows[] | select(((.evidence // {})[$f] // "") | tostring | length == 0) | .id' "$m")"
      [ -z "$miss" ] || why="$why; evidence field $f is empty in: $(echo $miss)"
    done
    for f in commit artifact_digest effective_config policy_revision; do
      n="$(jq -r --arg f "$f" '[.rows[] | (.evidence // {})[$f]] | unique | length' "$m")"
      [ "$n" -le 1 ] || why="$why; the rows' evidence names $n different values of $f: one combination is judged at a time"
    done
    jq -e '[.rows[].evidence.commit // ""] | all(test("^[0-9a-f]{40}$"))' "$m" >/dev/null \
      || why="$why; an evidence commit is not a 40-hex commit"
    jq -e '[.rows[].evidence.artifact_digest // ""] | all(test("^sha256:[0-9a-f]{64}$"))' "$m" >/dev/null \
      || why="$why; an artifact digest is not sha256:<64 hex>"
    jq -e '[.rows[].evidence.result // ""] | all(. == "pass")' "$m" >/dev/null \
      || why="$why; a row's result is not pass"
  fi
  [ -z "$why" ] && return 0
  printf 'public ingress refused%s\n' "$why"
  return 1
}

echo "  1. this checkout holds the rule"
expect_exit 0 ingress_verdict "$ROOT"

# ---------------------------------------------------------------- the fixture
fresh() {
  F="$PWD/tree-$1"; rm -rf "$F"
  mkdir -p "$F/.ai/repo/ci" "$F/.ai/repo/deployments" "$F/.github/workflows" "$F/scripts"
  jq '.exposure = "dark" | .hosted_hub_replicas = 0 | .public_entries = []
      | .rows |= map(.stage = "dark" | .evidence = {})' \
    "$ROOT/.ai/repo/ci/public-ingress.json" > "$F/.ai/repo/ci/public-ingress.json"
  printf 'schema: deployment/v1\nmachines:\n  count: 1\n  min_running: 0\n' > "$F/.ai/repo/deployments/majordomus.yaml"
  printf 'on: push\njobs: {}\n' > "$F/.github/workflows/deploy.yml"
  M="$F/.ai/repo/ci/public-ingress.json"
}
edit() { jq "$1" "$M" > "$M.new" && mv "$M.new" "$M"; }
COMMIT=0123456789abcdef0123456789abcdef01234567
DIGEST=sha256:$(printf '%064d' 7)
verified_all() {
  edit ".rows |= map(.stage = \"verified\" | .evidence = {commit: \"$COMMIT\", artifact_digest: \"$DIGEST\",
    effective_config: \"config@1\", policy_revision: \"policy@1\", origin_identity: \"proton\",
    environment: \"staging\", time: \"2026-12-13T05:00:00Z\", reproduction: \"probe --from ci\", result: \"pass\"})"
}

echo "  2. the check refuses an open tree the matrix does not hold"
fresh dark
expect_exit 0 ingress_verdict "$F"

fresh replicas; edit '.hosted_hub_replicas = 1'
expect_exit 1 ingress_verdict "$F"
expect_grep 'hosted_hub_replicas=1'
expect_grep 'rows are short of verified: anonymous-sensitive-op-refused'
expect_grep 'exposure dark keeps the hub at zero replicas'

fresh entry; edit '.exposure = "published" | .public_entries = ["tailscale-funnel"]'
expect_exit 1 ingress_verdict "$F"
expect_grep 'public_entries=\["tailscale-funnel"\]'

fresh one-short; edit '.exposure = "published"'; verified_all; edit '.rows[3].evidence.reproduction = ""'
expect_exit 1 ingress_verdict "$F"
expect_grep 'evidence field reproduction is empty in: alternative-entry-guarded-or-off'

fresh row-deleted; edit '.exposure = "published"'; verified_all
edit 'del(.rows[] | select(.id == "lost-response-no-second-execution"))'
expect_exit 1 ingress_verdict "$F"
expect_grep 'row lost-response-no-second-execution is missing'

fresh two-commits; edit '.exposure = "verified"'; verified_all
edit '.rows[0].evidence.commit = "fedcba9876543210fedcba9876543210fedcba98"'
expect_exit 1 ingress_verdict "$F"
expect_grep 'names 2 different values of commit'

fresh candidate-up; edit '.exposure = "candidate" | .hosted_hub_replicas = 1'
expect_exit 1 ingress_verdict "$F"
expect_grep 'exposure candidate keeps the hub at zero replicas'

fresh withdrawn-entry; edit '.exposure = "withdrawn" | .public_entries = ["gigalixir-edge"]'; verified_all
expect_exit 1 ingress_verdict "$F"
expect_grep 'exposure withdrawn keeps the hub at zero replicas and declares no public entry'

fresh always-on; sed -i.bak 's/min_running: 0/min_running: 1/' "$F/.ai/repo/deployments/majordomus.yaml"
expect_exit 1 ingress_verdict "$F"
expect_grep 'majordomus.yaml:min_running=1'

fresh scale; printf '      - run: gigalixir ps:scale -a "$APP" --replicas=1\n' >> "$F/.github/workflows/deploy.yml"
expect_exit 1 ingress_verdict "$F"
expect_grep 'scaling-or-funnel:.github/workflows/deploy.yml'

fresh funnel; printf '#!/bin/sh\ntailscale funnel --bg 8080\n' > "$F/scripts/expose"
expect_exit 1 ingress_verdict "$F"
expect_grep 'scaling-or-funnel:scripts/expose'

fresh stage; edit '.rows[5].stage = "almost"'
expect_exit 1 ingress_verdict "$F"
expect_grep 'rows with no lifecycle stage: restart-without-local-state-joins-or-fails-closed'

echo "  3. an open tree whose every row is verified for one combination passes"
fresh open; edit '.exposure = "published" | .hosted_hub_replicas = 1 | .public_entries = ["gigalixir-edge"]'; verified_all
printf '      - run: gigalixir ps:scale -a "$APP" --replicas=1\n' >> "$F/.github/workflows/deploy.yml"
expect_exit 0 ingress_verdict "$F"
