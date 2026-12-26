# majordomus-covers: rules
# A colon followed by a space in an unquoted description or statement was
# accepted by the tool's line reader, but broke the whole block for adopters
# rendering these documents with a YAML parser (#3085).
. "$ROOT/test/lib.sh"

# Ask an independent parser, as in case 128. A document needs a mapping.
if ruby -ryaml -e 'exit 0' >/dev/null 2>&1; then
  mapping() {
    ruby -ryaml -e '
      begin
        abort "expected a mapping" unless YAML.safe_load(STDIN.read).is_a?(Hash)
      rescue Psych::Exception => err
        abort err.message
      end'
  }
elif python3 -I -c 'import yaml' >/dev/null 2>&1; then
  mapping() {
    python3 -I -c '
import sys, yaml
try:
    if not isinstance(yaml.safe_load(sys.stdin), dict):
        sys.exit("expected a mapping")
except yaml.YAMLError as err:
    sys.exit(str(err))'
  }
else
  echo "    need Ruby with Psych or Python 3 with PyYAML to read shipped front matter"
  exit 1
fi

check_front_matter() {
  local data why
  if ! data="$(awk '
    NR == 1 { if ($0 != "---") exit 1; next }
    $0 == "---" { closed = 1; exit }
    { print }
    END { if (!closed) exit 1 }
  ' "$1")"; then
    echo "    missing front matter delimiter in $1"
    return 1
  fi
  if ! why="$(mapping <<<"$data" 2>&1)"; then
    printf '    invalid YAML in %s: %s\n' "$1" "$why"
    return 1
  fi
}

count=0
bad=0
while IFS= read -r -d '' f; do
  [ "$(head -n 1 "$ROOT/$f")" = "---" ] || continue
  count=$((count + 1))
  check_front_matter "$ROOT/$f" || bad=$((bad + 1))
done < <(git -C "$ROOT" ls-files -z -- 'share/*.md')
[ "$count" -gt 0 ] || { echo "    no shipped front matter found"; exit 1; }

"$MJ" init >/dev/null
check_front_matter .ai/README.md || bad=$((bad + 1))
[ "$bad" -eq 0 ] || { echo "    $bad invalid front matter block(s)"; exit 1; }
echo "    $count shipped documents and the README written by init have YAML mappings"
