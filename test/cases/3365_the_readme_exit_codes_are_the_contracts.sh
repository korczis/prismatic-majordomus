# The README's command table states each command's exit codes as the command model declares
# them (I2963), and states every public command (I4861). The table said "Exit codes are a
# contract", and 13 of its 14 rows were wrong: `check` was "0 / 10" where share/commands.yaml
# declares [0, 2, 10, 12, 13]. Then it fell behind the model, row by row, as commands were
# added and nobody added the row. It is now the `commands` region of the README, generated
# from share/commands.yaml (apps/majordomus-cli/src/document_regions.rs), and this case holds
# the region to the model's projection, site/data/generated/commands.json: the same commands,
# the same codes, and the exit-code legend equal to the constants lib/common.sh declares.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
README="$ROOT/README.md"
MODEL="$ROOT/site/data/generated/commands.json"
expect_file "$README"; expect_file "$MODEL"

region() { # <readme> -> the text of the commands region
  awk '/^<!-- majordomus:begin region=commands /{ on = 1; next } /^<!-- majordomus:end region=commands -->$/{ exit } on' "$1"
}
rows() { # <region text> -> "<command>\t<codes joined by space>" for each row of its table
  printf '%s\n' "$1" | awk '
    /^\| command \| answers \| class \| exit \|$/ { on = 1; next }
    on && /^\|---/ { next }
    on && /^\| \[`/ {
      name = $0; sub(/^\| \[`/, "", name); sub(/`.*/, "", name)
      n = split($0, cell, " \\| "); codes = cell[n]; sub(/ *\|$/, "", codes); gsub(/ \/ /, " ", codes)
      print name "\t" codes; next
    }
    on { exit }
  '
}
text="$(region "$README")"
[ -n "$text" ] || { echo "    the README has no commands region"; exit 1; }
table="$(rows "$text")"
[ "$(printf '%s\n' "$table" | grep -c .)" -ge 10 ] || { echo "    the commands region holds no table: '$table'"; exit 1; }

judge() { # <rows> -> mismatches, one per line
  printf '%s\n' "$1" | while IFS="$(printf '\t')" read -r name codes; do
    if ! jq -e --arg n "$name" 'any(.commands[]; .name == $n)' "$MODEL" >/dev/null; then
      echo "$name: no such command in the model"; continue
    fi
    want="$(jq -r --arg n "$name" '.commands[] | select(.name == $n) | .exit_codes | map(tostring) | join(" ")' "$MODEL")"
    [ "$codes" = "$want" ] || echo "$name: README says '$codes', the model declares '$want'"
  done
  # and every command of the model is a row: a table that leaves one out is not the contract
  jq -r '.commands[].name' "$MODEL" | while read -r name; do
    printf '%s\n' "$1" | cut -f1 | grep -qx "$name" || echo "$name: in the model and not in the README"
  done
}
bad="$(judge "$table")"
if [ -n "$bad" ]; then
  echo "    the README's command table is not the contract:"
  printf '%s\n' "$bad" | sed 's/^/      /'
  exit 1
fi
# and the comparison is held: a row stating one code fewer is refused, and so is a missing row
mutated="$(printf '%s\n' "$table" | awk -F '\t' 'NR == 1 { sub(/ [0-9]+$/, "", $2) } { print $1 "\t" $2 }')"
[ -n "$(judge "$mutated")" ] || { echo "    a row missing a code was not told apart"; exit 1; }
[ -n "$(judge "$(printf '%s\n' "$table" | sed 1d)")" ] || { echo "    a missing row was not told apart"; exit 1; }

# the legend is the constants: every MJ_EX_* lib/common.sh declares, in its order
want="$(grep -oE '^MJ_EX_[A-Z]+=[0-9]+(; *MJ_EX_[A-Z]+=[0-9]+)*' "$ROOT/lib/common.sh" \
  | grep -oE '=[0-9]+' | tr -d '=' | paste -sd' ' -)"
got="$(printf '%s\n' "$text" | grep '^Exit codes are a contract: ' | grep -oE '`[0-9]+`' | tr -d '`' | paste -sd' ' -)"
[ -n "$got" ] && [ "$got" = "$want" ] || {
  echo "    the README's exit-code legend names '$got' and lib/common.sh declares '$want'"; exit 1; }
exit 0
