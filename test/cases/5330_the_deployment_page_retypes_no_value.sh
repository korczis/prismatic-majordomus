# majordomus-covers: none
# The deployment is documented, reachable from the generated documentation index, and its
# page retypes no value of the deployment object (I0926, slice 1).
#
# A deployment value copied into prose is wrong the first time the object changes. The page
# names the object's fields and the commands that read them; this case reads the values from
# the object itself and refuses the page when one of them appears in it:
#
#   1. docs/DEPLOYMENT.md exists and docs/README.md lists it, which is what the site's
#      documentation hub, its navigation and /docs/index.json are generated from;
#   2. no value a reader could retype is in it: every number of two digits or more anywhere
#      in .ai/repo/deployments/majordomus.yaml, the region, and the provider's application,
#      stack and URL and the health routes, each read from the object here, never typed;
#   3. every field it names as `<block>.<key>` is a field of the object, so a renamed field
#      fails here rather than leaving the page pointing at nothing;
#   4. every relative link it carries resolves to a file of the tree;
#   5. it answers what the issue asks: architecture and provider, container, workflow, CI and
#      rollback, security, cost, troubleshooting and scaling each have a section.
. "$ROOT/test/lib.sh"

DOC="$ROOT/docs/DEPLOYMENT.md"
OBJ="$ROOT/.ai/repo/deployments/majordomus.yaml"
IDX="$ROOT/docs/README.md"
[ -f "$OBJ" ] || { echo "    $OBJ is missing"; exit 1; }

fail=0
note() { echo "    $1"; fail=1; }

# ---------------------------------------------------------------- 1. it exists and is listed
if [ ! -f "$DOC" ]; then
  echo "    docs/DEPLOYMENT.md is missing: the deployment has no page"
  exit 1
fi
grep -q '](DEPLOYMENT.md)' "$IDX" \
  || note "docs/README.md does not list DEPLOYMENT.md, so no generated index or navigation reaches it"

# ---------------------------------------------------------------- the object's fields and values
# `block.key<TAB>value` for every two-level scalar, `key<TAB>value` for a top-level one;
# comments and quotes stripped. The object is flat enough for this reading (deployment/v1).
awk '
  /^[[:space:]]*#/ || /^[[:space:]]*$/ { next }
  /^[a-z_]+:[[:space:]]*$/ { block = $1; sub(/:$/, "", block); next }
  /^[a-z_]+:[[:space:]]+[^[:space:]]/ {
    k = $1; sub(/:$/, "", k); v = $0; sub(/^[a-z_]+:[[:space:]]+/, "", v)
    sub(/[[:space:]]+#.*$/, "", v); gsub(/"/, "", v); block = ""; print k "\t" v; next }
  /^  [a-z_]+:[[:space:]]+[^[:space:]]/ && block != "" {
    k = $1; sub(/:$/, "", k); v = $0; sub(/^  [a-z_]+:[[:space:]]+/, "", v)
    sub(/[[:space:]]+#.*$/, "", v); gsub(/"/, "", v); print block "." k "\t" v; next }
  /^  [a-z_]+:[[:space:]]*$/ && block != "" { k = $1; sub(/:$/, "", k); print block "." k "\t"; next }
' "$OBJ" > "$PWD/fields.tsv"
[ -s "$PWD/fields.tsv" ] || { echo "    the deployment object read as no field"; exit 1; }

# ---------------------------------------------------------------- 2. no value is retyped
while IFS="$(printf '\t')" read -r field value; do
  [ -n "$value" ] || continue
  case "$field" in
    region|provider.app|provider.stack|provider.url|health.liveness|health.readiness) ;;
    # any other field: a number of two digits or more (a single digit is too common a word)
    *) case "$value" in *[!0-9]*) continue ;; esac; [ "${#value}" -ge 2 ] || continue ;;
  esac
  if grep -n -F -w -- "$value" "$DOC" > "$PWD/hit" 2>/dev/null; then
    note "docs/DEPLOYMENT.md retypes $field ($value) instead of naming the field:"
    sed 's/^/      /' "$PWD/hit" | head -3
  fi
done < "$PWD/fields.tsv"

# ---------------------------------------------------------------- 3. every named field exists
grep -o -E '`(build|listen|health|resources|machines|budgets|provider|region|status|application)(\.[a-z_]+)?`' "$DOC" \
  | tr -d '`' | LC_ALL=C sort -u > "$PWD/named"
[ -s "$PWD/named" ] || note "docs/DEPLOYMENT.md names no field of the object; it would describe nothing it can be checked against"
while IFS= read -r f; do
  cut -f1 "$PWD/fields.tsv" | grep -q -x -F -- "$f" && continue
  # a block named alone is a field when some key lives under it
  cut -f1 "$PWD/fields.tsv" | grep -q -F -- "$f." && continue
  note "docs/DEPLOYMENT.md names \`$f\`, which the deployment object does not have"
done < "$PWD/named"

# ---------------------------------------------------------------- 4. relative links resolve
grep -o -E '\]\([^)#:]+(#[^)]*)?\)' "$DOC" | sed -E 's/^\]\(//; s/\)$//; s/#.*$//' | LC_ALL=C sort -u > "$PWD/links"
while IFS= read -r l; do
  [ -n "$l" ] || continue
  [ -e "$ROOT/docs/$l" ] || note "docs/DEPLOYMENT.md links $l, which is not in the tree"
done < "$PWD/links"

# ---------------------------------------------------------------- 5. it answers what was asked
for topic in Architecture Container Workflow Rollback Security Cost Troubleshooting Scaling; do
  grep -q -i -E "^##+ .*$topic" "$DOC" || note "docs/DEPLOYMENT.md has no section on $topic"
done

exit "$fail"
