# majordomus-covers: none
# I3753. Check the vocabulary in the guide used for every Czech translation.
# Inject each regression separately so an unrelated failure cannot satisfy a negative case.
. "$ROOT/test/lib.sh"
GUIDE="$ROOT/site/i18n/cs/guide.json"

guide_faults() {
  jq -er '
    .glossary as $terms |
    [
      (("contract", "worker", "surface", "domain", "intent", "supervisory control layer")
       as $term |
       select(($terms[$term] // "" | test("\\S")) | not) |
       "missing rendering for \($term)"),
      (select($terms["supervisory control layer"] // "" |
              contains("\u0159\u00eddic\u00ed dozorov\u00e1")) |
       "doubled noun phrase"),
      (select((.instructions // "" |
              (contains("Command names") and contains("verbatim"))) | not) |
       "command names must stay verbatim")
    ] | join("\n")
  ' "$1"
}

expect_faults() {
  actual="$(guide_faults "$1")" || exit 1
  if [ "$actual" != "$2" ]; then
    printf '    %s expected "%s", got "%s"\n' "$1" "$2" "$actual"
    exit 1
  fi
}

expect_faults "$GUIDE" ''
for term in contract worker surface domain intent 'supervisory control layer'; do
  jq --arg term "$term" 'del(.glossary[$term])' "$GUIDE" > planted.json
  expect_faults planted.json "missing rendering for $term"
  jq --arg term "$term" '.glossary[$term] = "  "' "$GUIDE" > planted.json
  expect_faults planted.json "missing rendering for $term"
done

jq '.glossary["supervisory control layer"] = "\u0159\u00eddic\u00ed dozorov\u00e1 vrstva"' \
  "$GUIDE" > planted.json
expect_faults planted.json 'doubled noun phrase'

for instruction in 'Command names' 'Keep verbatim' 'Natural Czech.'; do
  jq --arg text "$instruction" '.instructions = $text' "$GUIDE" > planted.json
  expect_faults planted.json 'command names must stay verbatim'
done

echo '    The Czech glossary uses one vocabulary and preserves command names.'
