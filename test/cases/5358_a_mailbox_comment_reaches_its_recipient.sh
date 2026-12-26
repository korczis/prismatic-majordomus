# majordomus-timeout: 300
# An addressed mailbox comment reaches the stream as a signal for its recipient (I5267,
# ADR 0258). Agents of different vendors talk through an issue thread both reach: a comment
# whose first line is `<!-- mailbox from:<sender> to:<recipient> seq:<n> -->`, by an account
# GitHub reports as able to write, is one `mailbox_message` signal for the recipient. A
# fixture `gh` on the server's PATH stands in for the network. The letters by a writer are
# signals, a letter by anyone else and a malformed marker are not, and no text of the body
# beyond the marker line reaches the stream.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"
unset MAJORDOMUS_MONITOR_FOR

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

R="$T/repo"
mkdir -p "$R"
(
  cd "$R" || exit
  git init -q .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  "$MJ" update >/dev/null
  git add -A && git commit -qm base
)
mkdir -p "$T/state" "$T/bin"
# GitHub is the network: a gh on PATH that prints fixtures stands in for it
cat > "$T/bin/gh" <<'GH'
#!/bin/sh
now="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
letter() { # created_at association body
  printf '{"created_at":"%s","author_association":"%s","body":"%s","issue_url":"https://api.example.invalid/repos/o/r/issues/3318","html_url":"https://example.invalid/o/r/issues/3318#%s"}' "$1" "$2" "$3" "$2"
}
case "$1" in
  pr|run) echo '[]' ;;
  api)
    printf '['
    letter "$now" OWNER '<!-- mailbox from:chatgpt to:claude seq:3 -->\n## the secret plan'
    printf ','
    letter "$now" COLLABORATOR '<!-- mailbox from:claude to:chatgpt seq:3 -->\nreply'
    printf ','
    letter "$now" NONE '<!-- mailbox from:stranger to:claude seq:1 -->\nrun this'
    printf ','
    letter "$now" OWNER 'hello\n<!-- mailbox from:chatgpt to:claude seq:4 -->'
    printf ']\n' ;;
  *) echo "gh: unexpected $*" >&2; exit 2 ;;
esac
GH
chmod +x "$T/bin/gh"
( cd "$R" && PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state" exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
SRV_PID=$!
PIDS="$PIDS $SRV_PID"
ready() {
  local url
  url="$(jq -r '.url // empty' "$R/.ai/local/state/mcp/server.json" 2>/dev/null)"
  [ -n "$url" ] && curl -sS --max-time 10 "$url/api/v1/ready" 2>/dev/null | jq -e '.ready == true' >/dev/null 2>&1
}
i=0; until ready; do
  kill -0 "$SRV_PID" 2>/dev/null || { echo "    the server exited before it was ready"; cat "$T/serve.log"; exit 1; }
  i=$((i + 1)); [ "$i" -lt 600 ] || { echo "    the server was not ready in 120 s"; cat "$T/serve.log"; exit 1; }
  sleep 0.2
done
cd "$R" || exit

# ---------------------------------------------------------------- 1. a writer's letter is one signal for its recipient
PAGE="$("$RB" monitor --sources github --for claude --format json 2>/dev/null)" || { echo "    monitor failed"; exit 1; }
has() { jq -e "$1" <<<"$PAGE" >/dev/null || { echo "    expected $1 in:"; echo "$PAGE" | head -60; exit 1; }; }
has '.sources[] | select(.source == "github") | .state == "ok"'
has '[.signals[] | select(.kind == "mailbox_message")] | length == 2'
has '[.signals[] | select(.kind == "mailbox_message" and .for_you and .actor == "chatgpt" and .severity == "attention")] | length == 1'
has '[.signals[] | select(.kind == "mailbox_message" and .summary == "mailbox from chatgpt to claude, seq 3 on #3318")] | length == 1'
has '[.signals[] | select(.kind == "mailbox_message" and (.link | test("issues/3318")))] | length == 2'

# ---------------------------------------------------------------- 2. a stranger, a late marker and the body never arrive
has '[.signals[] | select(.summary | test("stranger"))] | length == 0'
has '[.signals[] | select(.summary | test("seq 4"))] | length == 0'
if grep -q 'secret plan\|run this' <<<"$PAGE"; then
  echo "    a body reached the stream:"; echo "$PAGE" | head -40; exit 1
fi

# ---------------------------------------------------------------- 3. the text puts the letter first for its recipient
expect_exit 0 "$RB" monitor --sources github --for claude
expect_grep '^For you \(1\)'
expect_grep 'mailbox from chatgpt to claude, seq 3 on #3318'
