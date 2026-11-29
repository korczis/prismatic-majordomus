# majordomus-exclusive: reads and briefly mutates docs/generated/ of this checkout
# majordomus-covers: none
# claims: generated-artifacts-typed
# Every generated artifact of *this* checkout is typed, and the manifest is the tree.
#
# apps/majordomus-cli/tests/generated_documents.rs proves the property over a plan the
# executable builds in memory, and proves that each clause, broken, is refused. This case
# proves the same thing about the files that are actually committed here — a plan can be
# right while the committed tree is stale, which is exactly the failure `--check` exists
# for — and it proves the one claim Rust cannot make on its own: that a `.yaml` encoding
# is real YAML and decodes to the same document as its `.json` sibling, read by a YAML
# parser this repository does not own.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null || skip "jq absent"
MAN="$ROOT/docs/generated/artifacts.json"
expect_file "$MAN"

# --- the manifest is a manifest
[ "$(jq -r '.schema' "$MAN")" = "majordomus/generated-artifacts/v1" ] \
  || { echo "    $MAN is not a majordomus/generated-artifacts/v1 document"; exit 1; }
jq -e '.generated | startswith("GENERATED FILE")' "$MAN" >/dev/null \
  || { echo "    the manifest does not say it is generated"; exit 1; }
n="$(jq '.artifacts | length' "$MAN")"
[ "$n" -gt 20 ] || { echo "    the manifest lists only $n artifacts"; exit 1; }

# --- every artifact declares the document it projects, the encoding it is written in and
#     its source (generated-artifacts-typed); the schema is checked below where one is named
untyped="$(jq -r '.artifacts[] | select((.document // "") == "" or (.format // "") == ""
  or (.source // "") == "") | .path' "$MAN")"
[ -z "$untyped" ] || {
  echo "    artifact(s) declaring no document, encoding or source:"
  printf '%s\n' "$untyped" | sed 's/^/      /'; exit 1; }

# --- every file it names exists, and its bytes and hash are what the manifest recorded
jq -r '.artifacts[] | [.path, (.bytes // "-"), (.sha256 // "-"), .format, .document] | @tsv' "$MAN" \
| while IFS="$(printf '\t')" read -r path bytes sha format document; do
  f="$path"; case "$path" in /*) ;; *) f="$ROOT/$path" ;; esac
  [ -f "$f" ] || { echo "    the manifest names $path and no such file exists"; exit 1; }
  [ -n "$document" ] || { echo "    $path projects no document"; exit 1; }
  if [ "$sha" = "-" ]; then
    # the manifest's own encodings: `generate --check` compares them byte for byte
    jq -e --arg p "$path" '.artifacts[] | select(.path==$p) | .describes_itself == true' "$MAN" >/dev/null \
      || { echo "    $path carries no hash and does not say it describes itself"; exit 1; }
    continue
  fi
  got="$(wc -c < "$f" | tr -d ' ')"
  [ "$got" = "$bytes" ] || { echo "    $path is $got bytes and the manifest records $bytes"; exit 1; }
  gh="$(sha256_of_file "$f")"
  [ "$gh" = "$sha" ] || { echo "    $path hashes to $gh and the manifest records $sha"; exit 1; }
  # --- and it carries a provenance header in the form its encoding allows
  # a provider bootstrap stamps itself, and a document with generated regions (I4263) is its
  # author's: each region carries its own marker, and the file carries no banner of the tool's
  case "$document" in providers/*|regions/*) continue ;; esac
  # An editor reads these files, and its format decides where the banner can go (ADR 0140):
  # after the front matter of a skill, which must open the file, and as `//` lines in a task
  # list, which is a JSON array and has no member to carry it. `editors::banner_is_present`
  # is the source; this is the same two forms.
  case "$document" in editors/*)
    case "$format" in
      markdown) awk 'NR==1 && $0!="---" {exit 1} NR>1 && $0=="---" {getline; exit ($0 ~ /^<!-- GENERATED FILE/) ? 0 : 1} NR>20 {exit 1}' "$f" \
                  || { echo "    $path carries no banner after its front matter"; exit 1; } ;;
      json) head -n 1 "$f" | grep -q '^// GENERATED FILE' \
              || { echo "    $path carries no // banner"; exit 1; }
            grep -v '^//' "$f" | jq -e . >/dev/null \
              || { echo "    $path is not JSON below its banner"; exit 1; } ;;
      *) echo "    $path is an editor projection in the unexpected encoding $format"; exit 1 ;;
    esac
    continue ;;
  esac
  case "$format" in
    markdown) head -n 2 "$f" | grep -q '^<!-- GENERATED FILE' || { echo "    $path carries no banner"; exit 1; } ;;
    # A generated script cannot carry its banner first: the first line belongs to the
    # interpreter. The banner is still required, on the line after the shebang.
    #
    # `text` is every encoding with no schema, and they do not share a comment syntax: a
    # stylesheet opens one with `/*` and an SVG with `<!--`, where a `#` would be a syntax
    # error. The generator already knows this — `generate::text_comment_opening` maps the
    # suffix to the opening, with doctests — and this case did not, so it read the correct
    # banner of eight design artifacts as no banner at all. The mapping below is that
    # function's; if one moves, the other must, and `majordomus generate` is the source.
    yaml|text)
      case "$format" in
        yaml) open='#' ;;
        *) case "$path" in
             *.css|*.js|*.mjs) open='/\*' ;;
             *.svg|*.html|*.xml) open='<!--' ;;
             *) open='#' ;;
           esac ;;
      esac
      if head -n 1 "$f" | grep -q '^#!'; then line=2; else line=1; fi
      head -n "$line" "$f" | tail -n 1 | grep -q "^$open GENERATED FILE" \
        || { echo "    $path carries no banner ($open GENERATED FILE, the form its encoding allows)"; exit 1; } ;;
    json) jq -e '(.generated // .["x-majordomus-generated"] // "") | startswith("GENERATED FILE")' "$f" >/dev/null \
            || { echo "    $path says nothing about being generated"; exit 1; } ;;
    *) echo "    $path declares the unknown encoding $format"; exit 1 ;;
  esac
done || exit 1

# --- every generated file under docs/generated is in the manifest: a file the index does
#     not name is a file nothing regenerates
for f in "$ROOT"/docs/generated/*.* "$ROOT"/docs/generated/modules/*.*; do
  [ -f "$f" ] || continue
  rel="${f#"$ROOT"/}"
  jq -e --arg p "$rel" 'any(.artifacts[]; .path == $p)' "$MAN" >/dev/null \
    || { echo "    $rel exists and the manifest does not name it"; exit 1; }
done

# --- a document committed in both encodings is one value rendered twice
#
# The rule requires that a document be written in every encoding it is committed in from
# one value; it does not require every JSON document to be committed as YAML as well. A
# JSON Schema, a release manifest and a site dataset are JSON because their consumers read
# JSON, and the earlier form of this check said otherwise and then carried a hand-written
# list of the exceptions — which is the drift this repository refuses everywhere else. The
# check is now what the rule says, and needs no list.
YAML_READER=""
if command -v ruby >/dev/null 2>&1 && ruby -ryaml -rjson -e '' 2>/dev/null; then YAML_READER=ruby
elif python3 -c 'import yaml' 2>/dev/null; then YAML_READER=python; fi
for id in $(jq -r '.documents[] | select((.formats | index("json")) and (.formats | index("yaml"))) | .id' "$MAN"); do
  j="$ROOT/docs/generated/$id.json"; y="$ROOT/docs/generated/$id.yaml"
  expect_file "$j"; expect_file "$y"
  case "$YAML_READER" in
    ruby)
      ruby -ryaml -rjson -e '
        y = YAML.safe_load(File.read(ARGV[1]), permitted_classes: [], aliases: false)
        j = JSON.parse(File.read(ARGV[0]))
        abort("the YAML and the JSON of #{ARGV[2]} are different documents") unless y == j
      ' "$j" "$y" "$id" || exit 1 ;;
    python)
      python3 -c '
import json, sys, yaml
j = json.load(open(sys.argv[1])); y = yaml.safe_load(open(sys.argv[2]))
if j != y: sys.exit("the YAML and the JSON of %s are different documents" % sys.argv[3])
' "$j" "$y" "$id" || exit 1 ;;
  esac
done
[ -n "$YAML_READER" ] || echo "    note: no YAML parser (ruby/psych or python3/PyYAML); the encodings were compared by declaration only"

# --- every schema a document names is published and pins that document
for s in $(jq -r '.documents[] | select(.schema) | .schema' "$MAN" | LC_ALL=C sort -u); do
  grep -rl "\"$s\"" "$ROOT/share/schemas/generated"/*.schema.json >/dev/null 2>&1 \
    || { echo "    the document schema $s has no published contract under share/schemas/generated/"; exit 1; }
done
for f in "$ROOT"/share/schemas/generated/*.schema.json; do
  jq -e '.properties.schema.const' "$f" >/dev/null \
    || { echo "    ${f#"$ROOT"/} pins no document (properties.schema.const)"; exit 1; }
done

# --- and the whole tree is what the executable would write right now
RB="$(rust_bin)" || rust_bin_exit $?
expect_exit 0 "$RB" generate --check --repo "$ROOT"
expect_grep 'in sync'

# --- the mutation: a hand edit to any encoding is refused, and the encodings are restored
#     together. Done in a copy, because this checkout is the repository under test.
orig="$(mktemp "${TMPDIR:-/tmp}/mj-registry-yaml.XXXXXX")"
cp "$ROOT/docs/generated/registry.yaml" "$orig"
printf '\n' >> "$ROOT/docs/generated/registry.yaml"
rc=0; "$RB" generate --check --repo "$ROOT" >/dev/null 2>&1 || rc=$?
cp "$orig" "$ROOT/docs/generated/registry.yaml"; rm -f "$orig"
[ "$rc" = 10 ] || { echo "    a hand edit to docs/generated/registry.yaml was not refused (exit $rc)"; exit 1; }
expect_exit 0 "$RB" generate --check --repo "$ROOT"
