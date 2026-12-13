# majordomus-covers: script:scripts/ci/highlighter-check
# No surface loads a second code highlighter, and the gate refuses one planted (I2747, ADR 0166
# decision 7).
#
#   1. this repository passes scripts/ci/highlighter-check: the handbook's reading room no
#      longer fetches highlight.js from cdnjs, and no other surface names an engine beside
#      syntect;
#   2. a highlighter planted on a surface is refused, exit 10, the finding naming the file and
#      the line: highlight.js from a CDN in a /ui script, Prism in a site template, Shiki in a
#      handbook script, an hljs class in a stylesheet;
#   3. prose is not a surface: a decision or a document that names the engine it retired is
#      not refused, and neither is a word that merely contains one (Prismatic);
#   4. a root that is not a git work tree is exit 12, never a pass.
. "$ROOT/test/lib.sh"

GATE="$ROOT/scripts/ci/highlighter-check"
[ -x "$GATE" ] || { echo "    $GATE is missing or not executable"; exit 1; }

fail=0
note() { echo "    $1"; fail=1; }

# ---------------------------------------------------------------- 1. this repository passes
rc=0; out="$(bash "$GATE" "$ROOT" 2>&1)" || rc=$?
if [ "$rc" != 0 ]; then
  note "highlighter-check refuses this repository (exit $rc):"
  printf '%s\n' "$out" | head -12 | sed 's/^/      /'
fi

# ---------------------------------------------------------------- the fixture
fixture() {
  F="$PWD/hl-$1"; rm -rf "$F"; mkdir -p "$F"
  git -C "$F" init -q
  mkdir -p "$F/share/ui" "$F/site/templates" "$F/handbook/cs" "$F/docs" "$F/.ai/repo/adrs"
  printf 'export const ui = 1;\n' > "$F/share/ui/ui.js"
  printf '<footer>Prismatic Majordomus</footer>\n' > "$F/site/templates/base.html"
  printf 'pre code { font-family: monospace; }\n' > "$F/handbook/cs/widgets.css"
  printf 'highlight.js 11.9 was fetched from cdnjs; syntect replaced it.\n' > "$F/docs/HISTORY.md"
  printf 'hljs and Prism and shiki are retired.\n' > "$F/.ai/repo/adrs/0001-one-highlighter.md"
}
track() { git -C "$F" add -A >/dev/null; }

# ---------------------------------------------------------------- 3. a clean surface, prose that names the engines
fixture clean; track
rc=0; out="$(bash "$GATE" "$F" 2>&1)" || rc=$?
[ "$rc" = 0 ] || { note "a clean fixture whose prose names the retired engines was refused (exit $rc):"; printf '%s\n' "$out" | sed 's/^/      /'; }

# ---------------------------------------------------------------- 2. each planted highlighter is refused
plant() { # <name> <file> <line>
  fixture "$1"
  printf '%s\n' "$3" >> "$F/$2"; track
  rc=0; out="$(bash "$GATE" "$F" 2>&1)" || rc=$?
  if [ "$rc" != 10 ]; then
    note "a highlighter planted in $2 ($1) was not refused: exit $rc"
  else
    case "$out" in
      *"$2:2:"*) ;;
      *) note "the refusal of $1 does not name $2:2:"; printf '%s\n' "$out" | sed 's/^/      /' ;;
    esac
  fi
}
plant cdn share/ui/ui.js "load('https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.9.0/highlight.min.js');"
plant prism site/templates/base.html '<script src="/js/prism.min.js"></script>'
plant shiki handbook/cs/widgets.css '/* rendered by shiki */'
plant hljs-class handbook/cs/widgets.css '.hljs-keyword { color: red; }'

# an untracked file is not a surface the repository publishes
fixture untracked; track
printf 'import "highlight.js";\n' > "$F/share/ui/extra.js"
rc=0; bash "$GATE" "$F" >/dev/null 2>&1 || rc=$?
[ "$rc" = 0 ] || note "an untracked file was read as a surface (exit $rc)"

# ---------------------------------------------------------------- 4. not a work tree
# outside the fixture: the case's own directory is a repository, and a child of it is inside one
NOGIT="$(mktemp -d "${TMPDIR:-/tmp}/mj-2747.XXXXXX")"
trap 'rm -rf "$NOGIT"' EXIT
rc=0; bash "$GATE" "$NOGIT" >/dev/null 2>&1 || rc=$?
[ "$rc" = 12 ] || note "a root that is not a git work tree answered exit $rc, not 12"

exit "$fail"
