# majordomus-covers: none
# claims: document-regions
# The README states a figure of the repository only through a generated region or a live
# badge (project.readme-figures-are-generated, I4861). This case holds this repository's own
# README to that: every region the policy gives it is there and unedited, its prose outside the
# regions and code fences states no figure of the layer, and the badges the site publishes are
# the glance's figures in the shape shields.io reads. Each clause has its negative control.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
mj_runs node || skip "$(mj_runs_why node)"
README="$ROOT/README.md"
expect_file "$README"

# --- the badges and charts the site build writes, as data (scripts/lib/readme-live.mjs)
node --test "$ROOT/scripts/lib/readme-live.test.mjs" > unit.txt 2>&1 \
  || { echo "    the live badges' and charts' unit tests fail"; grep -E '^not ok|Error' unit.txt | head -20; exit 1; }

# --- every region the policy gives the README is present and current, as the executable
#     judges it (`generate --check regions` names each region and where it stands)
regions="$(awk '/^documents:/{d=1} d && /^    - target: README.md$/{getline; sub(/.*region: /, ""); print}' "$ROOT/.ai/repo/policy.yaml")"
for r in glance plan-status profiles commands; do
  printf '%s\n' "$regions" | grep -qx "$r" || { echo "    the policy gives README.md no '$r' region"; exit 1; }
done
states() { "$ROOT/bin/majordomus-cli" generate --check regions --repo "$ROOT" "$@" 2>/dev/null | sed -n 's/^region //p'; }
judged="$(states)"
for r in $regions; do
  st="$(printf '%s\n' "$judged" | awk -v r="$r" '$2 == "README.md" && $3 == r { print $1 }')"
  [ "$st" = ok ] || { echo "    README.md region '$r' is '${st:-not judged}' (run: majordomus update)"; exit 1; }
done
# negative control: the same judgement over a copy whose region was edited by hand
mkdir -p copy; cp "$README" copy/README.md
awk '/^<!-- majordomus:end region=profiles -->$/ { print "| `extra` | typed by hand |" } { print }' copy/README.md > copy/r && mv copy/r copy/README.md
states --out "$PWD/copy" | grep -qx 'edited README.md profiles' \
  || { echo "    a hand-edited region of a copy was not told apart"; exit 1; }

# --- the prose outside the regions and the code fences states no figure of the layer
FIGURE='(^|[^0-9.,])[0-9][0-9,]* (capabilities|commands|subcommands|rules|ADRs|decisions|skills|issues|milestones|test cases|cases|releases|MCP tools|tools|routes|modules|profiles)([^a-z]|$)'
prose() { # <markdown> -> its lines outside generated regions and fenced blocks
  awk '
    /^<!-- majordomus:begin region=/ { inr = 1; next }
    /^<!-- majordomus:end region=/  { inr = 0; next }
    inr { next }
    /^[ \t]*(```|~~~)/ { inf = !inf; next }
    !inf { print }' "$1"
}
found="$(prose "$README" | grep -nE "$FIGURE" || true)"
[ -z "$found" ] || { echo "    README.md states a figure of the layer by hand; name the page or the command that has it:"; printf '%s\n' "$found" | sed 's/^/      /'; exit 1; }
# negative controls: a figure in the prose is found; the same figure inside a region, or in a
# fence, is not
printf 'The tool has 235 capabilities.\n' > neg.md
[ -n "$(prose neg.md | grep -E "$FIGURE")" ] || { echo "    a figure in the prose was not found"; exit 1; }
printf '<!-- majordomus:begin region=glance x -->\n| capabilities | 235 capabilities |\n<!-- majordomus:end region=glance -->\n```text\n12 rules\n```\n' > pos.md
[ -z "$(prose pos.md | grep -E "$FIGURE")" ] || { echo "    a figure inside a region or a fence was taken for prose"; exit 1; }

# --- the glance carries badges and no figure, and every badge opens its page
glance="$(awk '/^<!-- majordomus:begin region=glance /{on=1; next} /^<!-- majordomus:end region=glance -->$/{exit} on' "$README")"
printf '%s\n' "$glance" | grep -q 'https://img.shields.io/endpoint?url=https%3A%2F%2Fmajordomus.dev%2Fbadges%2F' \
  || { echo "    the glance region carries no live badge"; exit 1; }
unlinked="$(printf '%s\n' "$glance" | grep '<img ' | grep -v '<a href="https://majordomus.dev/' || true)"
[ -z "$unlinked" ] || { echo "    a badge of the glance opens no page:"; printf '%s\n' "$unlinked"; exit 1; }

# --- and the badges are the generator's figures: one per fact of the committed glance
G="$ROOT/docs/generated/glance.json"
expect_file "$G"
node "$ROOT/scripts/lib/readme-live.mjs" pub "$ROOT" > live.txt 2>&1 || { cat live.txt; exit 1; }
for id in $(jq -r '.facts[].id' "$G"); do
  printf '%s\n' "$glance" | grep -q "badges%2F$id.json" || { echo "    the glance region has no badge for '$id'"; exit 1; }
  want="$(jq -r --arg i "$id" '.facts[] | select(.id == $i) | .value' "$G")"
  [ "$(jq -r .message "pub/badges/$id.json")" = "$want" ] || { echo "    /badges/$id.json does not say $want"; exit 1; }
done
exit 0
