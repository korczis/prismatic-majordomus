# The mesh decides by consensus, not by asking the owner (I5058, the owner's order of 2026-12-05).
#
# Rule project.the-mesh-decides-by-consensus says that an order the owner gave is carried out
# without asking the owner again, that a blocker goes to the board, that peers decide by one mesh
# review to all with a 10-minute consent window, that a seat silent for 15 minutes on a direct ask
# is superseded for that work, and that the owner is asked only for what no rule allows. A rule
# nobody reads changes nothing, so this case holds:
#
#   1  the rule is active and blocking, and states both windows and the owner's words;
#   2  the three provider templates carry one identical paragraph that opens "The mesh decides,
#      not the owner", names the rule and both windows, and every bootstrap generated from them
#      carries the same paragraph, so every worker of every provider reads it first;
#   3  docs/MESH.md has the section "Consensus, not the owner", which names the rule and both
#      windows;
#   4  the judge refuses a paragraph that sends a blocker to the owner, shown by mutation.
#
# Read from the tracked files themselves; nothing is built and no network is reached.
. "$ROOT/test/lib.sh"
fail=0
note() { printf '    %s\n' "$1"; fail=1; }

RULE="$ROOT/.ai/repo/rules/project/the-mesh-decides-by-consensus.v1.md"
[ -f "$RULE" ] || { echo "    ${RULE#"$ROOT"/} is missing"; exit 1; }

# ---------------------------------------------------------------- 1. the rule
grep -qx 'id: project.the-mesh-decides-by-consensus' "$RULE" || note "the rule's id is not project.the-mesh-decides-by-consensus"
grep -qx 'status: active' "$RULE" || note "the rule is not active"
grep -qx 'class: blocking' "$RULE" || note "the rule is not blocking"
for phrase in "10-minute consent window" "within 15 minutes" "never to the owner" \
  "radeji dojdete jako ai/llm/nodes/mesh ke consensus" "test/cases/5055_the_mesh_decides_by_consensus.sh"; do
  grep -qF "$phrase" "$RULE" || note "the rule does not state \"$phrase\""
done

# ---------------------------------------------------------------- 2. the paragraph
paragraph() { awk '/^The mesh decides, not the owner/{p=1} p&&/^$/{exit} p' "$1"; }

judge() {
  local text="$1" bad=0 flat
  [ -n "$text" ] || { echo "no 'The mesh decides, not the owner' paragraph"; return 1; }
  flat="$(printf '%s' "$text" | tr '\n' ' ')"
  case "$flat" in *"ask the owner"*|*"to the owner for"*) echo "sends a decision to the owner"; bad=1 ;; esac
  for phrase in "carried out without" "board for the coordinator" "one mesh review" \
    "10 minutes" "15 minutes" "project.the-mesh-decides-by-consensus"; do
    case "$flat" in *"$phrase"*) ;; *) echo "does not say \"$phrase\""; bad=1 ;; esac
  done
  return "$bad"
}

reference=""
for t in claude-code agents gemini; do
  tmpl="$ROOT/.ai/repo/providers/$t.tmpl"
  [ -f "$tmpl" ] || { note ".ai/repo/providers/$t.tmpl is missing"; continue; }
  text="$(paragraph "$tmpl")"
  if ! out="$(judge "$text")"; then
    while IFS= read -r line; do note ".ai/repo/providers/$t.tmpl $line"; done <<EOF_OUT
$out
EOF_OUT
  fi
  if [ -z "$reference" ]; then
    reference="$text"
  elif [ "$text" != "$reference" ]; then
    note ".ai/repo/providers/$t.tmpl carries a different paragraph from claude-code.tmpl"
  fi
done

for f in CLAUDE.md AGENTS.md GEMINI.md; do
  [ -f "$ROOT/$f" ] || { note "$f is missing"; continue; }
  [ "$(paragraph "$ROOT/$f")" = "$reference" ] \
    || note "$f does not carry the templates' paragraph: run majordomus update"
done

# ---------------------------------------------------------------- 3. the manual
section="$(awk '/^### Consensus, not the owner$/{p=1; next} p&&/^##/{exit} p' "$ROOT/docs/MESH.md")"
if [ -z "$section" ]; then
  note "docs/MESH.md has no section 'Consensus, not the owner'"
else
  flat="$(printf '%s' "$section" | tr '\n' ' ')"
  for phrase in "project.the-mesh-decides-by-consensus" "10 minutes" "15 minutes"; do
    case "$flat" in *"$phrase"*) ;; *) note "docs/MESH.md's consensus section does not say \"$phrase\"" ;; esac
  done
fi

# ---------------------------------------------------------------- 4. the judge refuses
mutated="$(printf '%s' "$reference" | sed 's/a blocker goes to the board for the coordinator/a blocker goes to the owner for a decision/')"
judge "$mutated" >/dev/null && note "the judge passed a paragraph that sends a blocker to the owner"

[ "$fail" -eq 0 ] || exit 1
echo "    the rule is active, every bootstrap says the mesh decides, and docs/MESH.md names both windows"
