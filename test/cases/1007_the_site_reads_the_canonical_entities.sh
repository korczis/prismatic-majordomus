# majordomus-covers: script:scripts/generate-site-data script:scripts/ci/entity-check
# The site's entity projection is generated once, by the canonical generation, and the site
# generator only reads it (I1007, slice 2).
#
# `majordomus generate` writes docs/generated/entities.json from the composed graph and
# site/data/publication.toml (the Entities target, I1007 slice 1). Until this slice,
# scripts/generate-site-data computed the same document a second time, with an awk reader of
# the declaration and a jq walk of docs/generated/graph.json: two generators of one artifact,
# the second universe the issue refuses. This case measures:
#
#   1. scripts/generate-site-data reads docs/generated/entities.json and neither walks
#      docs/generated/graph.json nor reads site/data/publication.toml itself;
#   2. the site's committed copy is the canonical document with only its two provenance
#      fields dropped, byte for byte, so the pages render what the server answers from;
#   3. the refusal the shell reader carried and the executable does not — a declaration that
#      names one kind twice — is now made by scripts/ci/entity-check, the declaration's gate,
#      so moving the derivation dropped no check.
. "$ROOT/test/lib.sh"

command -v jq >/dev/null 2>&1 || skip "jq absent"
GEN="$ROOT/scripts/generate-site-data"
GATE="$ROOT/scripts/ci/entity-check"
CANON="$ROOT/docs/generated/entities.json"
SITE="$ROOT/site/data/generated/entities.json"
for f in "$GEN" "$GATE" "$CANON" "$SITE"; do
  [ -f "$f" ] || { echo "    $f is missing"; exit 1; }
done

fail=0
note() { echo "    $1"; fail=1; }

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-1007.XXXXXX")"
trap 'rm -rf "$S"' EXIT

# ---------------------------------------------------------------- 1. the generator is an adapter
# the entities phase: from its banner to the next phase banner
awk '/^# -+ entities\.json and one page per entity/ { on = 1; next }
     on && /^# -{16,} / { exit }
     on { print }' "$GEN" > "$S/phase.sh"
[ -s "$S/phase.sh" ] || note "scripts/generate-site-data has no entities phase to read"
# the phase's code: no comment line, and no message line (a refusal may name the declaration)
code() { grep -v '^[[:space:]]*#' "$S/phase.sh" | grep -v 'echo '; }
code | grep -q 'docs/generated/entities\.json' \
  || note "the entities phase does not read docs/generated/entities.json, the canonical projection"
if code | grep -q 'graph\.json'; then
  note "the entities phase walks docs/generated/graph.json: a second generator of entities.json"
fi
if code | grep -q 'publication\.toml\|publication\.json'; then
  note "the entities phase reads the publication declaration itself: a second reader of it"
fi

# ---------------------------------------------------------------- 2. the site's copy is the canonical one
jq 'del(.generated, .generator)' "$CANON" > "$S/expected.json"
if ! cmp -s "$S/expected.json" "$SITE"; then
  note "site/data/generated/entities.json is not docs/generated/entities.json without its provenance:"
  diff "$S/expected.json" "$SITE" | head -5 | sed 's/^/      /'
fi
jq -e '.generated | test("GENERATED FILE")' "$CANON" >/dev/null 2>&1 \
  || note "docs/generated/entities.json does not say it is generated"

# ---------------------------------------------------------------- 3. no refusal was dropped
MJ="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_BIN="$MJ"
# the first [[kinds]] table, declared a second time at the end of an otherwise valid copy
awk '/^\[\[kinds\]\]/ { n++ } n == 1 { print }' "$ROOT/site/data/publication.toml" > "$S/first.toml"
{ cat "$ROOT/site/data/publication.toml"; printf '\n'; cat "$S/first.toml"; } > "$S/twice.toml"
twice="$(sed -n 's/^kind = "\(.*\)"$/\1/p' "$S/first.toml" | head -1)"
[ -n "$twice" ] || note "site/data/publication.toml has no first kind to duplicate"
rc=0
out="$(cd "$ROOT" && MAJORDOMUS_PUBLICATION="$S/twice.toml" env -u MAJORDOMUS_SHARE bash "$GATE" 2>&1)" || rc=$?
if [ "$rc" = 0 ]; then
  note "entity-check accepted a declaration that names kind '$twice' twice"
else
  case "$out" in
    *"declares kind '$twice' twice"*) ;;
    *) note "entity-check refused the duplicated declaration without naming kind '$twice' twice:"
       printf '%s\n' "$out" | tail -5 | sed 's/^/      /' ;;
  esac
fi

exit "$fail"
