# majordomus-timeout: 600
# majordomus-covers: session knowledge context capture
# majordomus-skill: evolve
# claim: evolve-readiness-is-derived
# Each episode's close derives once whether evolving the layer is due (I3163, ADR 0183):
# skip, defer or run, with every factor, as one evolve.readiness line; and the next session
# is told, with a directive to run the evolve skill when it is run.
#
# The case drives real sessions in a fixture repository, through the provider's own start
# and end hooks, the real executable and the real lib: start, observe, close, and the next
# start's briefing. Each situation is a step of its own:
#   (a) fresh candidate evidence closes with run, and the next briefing directs the session
#       to run the evolve skill now, with the reason;
#   (b) after an evolve.run, a close with no newer evidence skips;
#   (c) a live mesh claim on the evolve scope defers, and so does a held landing seat and a
#       mesh the repository declares enabled whose claims cannot be read;
#   (d) an episode holding an evolve.run skips, with 'this episode evolved';
#   and the cooldown and the budget skip. The verdict is never written by knowledge derive.
# The mutant step removes the verdict call from mj_session_close in a copy of the tool and
# watches this case's own assertion refuse the episode it closed.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"
unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID MAJORDOMUS_NOW

PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null || true; done' EXIT

"$MJ" init >/dev/null; "$MJ" update >/dev/null
sed 's/^  ensure_server_on_start: true /  ensure_server_on_start: false /' .ai/repo/policy.yaml > "$T/pol" \
  && cp "$T/pol" .ai/repo/policy.yaml
grep -q '^  evolve_cooldown_hours: 12 ' .ai/repo/policy.yaml \
  || { echo "    init wrote no session.evolve_cooldown_hours from the skeleton"; exit 1; }
mkdir -p lib && echo a > lib/a
git add -A >/dev/null 2>&1; git commit -qm base >/dev/null 2>&1 || true
"$MJ" capture install >/dev/null
PATH="$(dirname "$MJ"):$PATH"; export PATH
mkdir -p "$T/xdg"; export XDG_STATE_HOME="$T/xdg"

STATE=.ai/local/state
LED="$STATE/ledger.jsonl"
start_event() { printf '{"session_id":"%s","source":"startup"}' "$1" | ./.claude/hooks/majordomus-session-start; }
end_event()   { printf '{"session_id":"%s","reason":"clear"}' "$1" | ./.claude/hooks/majordomus-session-end; }
sid_of() { sed -n 's/^session_id: //p' "$STATE/sessions-open/$1.yaml" | head -n 1; }
observe() { MJ_SESSION_KEY="$1" "$MJ" knowledge observe --kind friction --subject lib/a \
  --evidence file:lib/a "step $1 met the parser twice" >/dev/null; }
# One episode: open it through the start hook, run what it does, close it through the end
# hook. Its episode id is left in $SID.
episode() { # <provider session> [observe|evolve|none]
  start_event "$1" > "$T/brief.$1" 2>&1
  SID="$(sid_of "$1")"
  [ -n "$SID" ] || { echo "    episode $1 did not open"; sed 's/^/    | /' "$T/brief.$1"; exit 1; }
  case "${2:-none}" in
    observe) observe "$1" ;;
    evolve)
      MJ_SESSION_KEY="$1" "$MJ" knowledge evolve-run --phase start >"$T/run.$1" 2>&1 \
        || { echo "    evolve-run --phase start refused"; cat "$T/run.$1"; exit 1; }
      MJ_SESSION_KEY="$1" "$MJ" context > "$T/context.$1" 2>&1 || true
      observe "$1"
      MJ_SESSION_KEY="$1" "$MJ" knowledge evolve-run --phase end >>"$T/run.$1" 2>&1 \
        || { echo "    evolve-run --phase end refused"; cat "$T/run.$1"; exit 1; }
      ;;
  esac
  end_event "$1" > "$T/end.$1" 2>&1
  [ ! -f "$STATE/sessions-open/$1.yaml" ] || { echo "    episode $1 did not close"; sed 's/^/    | /' "$T/end.$1"; exit 1; }
}
# The one evolve.readiness line of an episode, or a failure: none, or more than one.
verdict_line() { # <episode id> -> $T/verdict
  jq -c --arg e "$1" 'select(.event == "evolve.readiness" and .episode == $e)' "$LED" > "$T/verdict"
  local n; n="$(grep -c . "$T/verdict" || true)"
  [ "$n" = 1 ] || { printf '    episode %s closed with %s evolve.readiness line(s), not one\n' "$1" "$n"; return 1; }
}
expect_verdict() { # <episode id> <verdict> <reason ERE>
  verdict_line "$1" || exit 1
  jq -e --arg v "$2" '.verdict == $v' "$T/verdict" >/dev/null \
    || { echo "    episode $1: expected $2"; cat "$T/verdict"; exit 1; }
  jq -r '.reason' "$T/verdict" | grep -Eq "$3" \
    || { echo "    episode $1: the reason does not match /$3/"; cat "$T/verdict"; exit 1; }
  # every factor is listed, whichever decided
  for f in 'evolve.run' 'new evidence since it' 'cooldown' 'budget' 'candidates awaiting review'; do
    jq -r '.factors' "$T/verdict" | grep -qF "$f" \
      || { echo "    episode $1: the factors do not name '$f'"; cat "$T/verdict"; exit 1; }
  done
  # the verdict is a line of its episode: before its close, and stamped with it
  jq -e --arg e "$1" '.session == $e' "$T/verdict" >/dev/null \
    || { echo "    the verdict of $1 is not stamped with its episode"; exit 1; }
  awk -v e="$1" 'index($0, "\"event\":\"evolve.readiness\"") && index($0, "\"episode\":\"" e "\"") { v = NR }
    index($0, "\"event\":\"session.closed\"") && index($0, "\"session\":\"" e "\"") { c = NR }
    END { exit !(v && c && v < c) }' "$LED" \
    || { echo "    the verdict of $1 does not precede its session.closed line"; exit 1; }
}

# ---------------------------------------------------------------- (a) fresh evidence: run, and the briefing says so
episode a1 observe; A1="$SID"
expect_verdict "$A1" run 'new evidence'
jq -r '.factors' "$T/verdict" | grep -qF 'last evolve.run: none' \
  || { echo "    a first run does not say that no evolve.run precedes it"; cat "$T/verdict"; exit 1; }
grep -q 'evolve readiness: run' "$T/end.a1" \
  || { echo "    the close did not say its verdict"; sed 's/^/    | /' "$T/end.a1"; exit 1; }
# the next session's start briefing names the verdict and gives the directive
start_event a2 > "$T/brief.a2" 2>&1
grep -qF "Evolve readiness (episode $A1" "$T/brief.a2" \
  || { echo "    the briefing does not name the newest verdict"; sed 's/^/    | /' "$T/brief.a2"; exit 1; }
grep -qF 'Directive: run the evolve skill now (.ai/repo/skills/evolve/SKILL.md), because' "$T/brief.a2" \
  || { echo "    the briefing gives no directive on run"; sed 's/^/    | /' "$T/brief.a2"; exit 1; }
grep -q '^Factors: .*last evolve.run: none' "$T/brief.a2" \
  || { echo "    the briefing does not list the factors"; sed 's/^/    | /' "$T/brief.a2"; exit 1; }
# knowledge derive, by hand, writes no verdict: once per episode, at its close
"$MJ" knowledge derive --episode "$A1" >/dev/null 2>&1 || true
verdict_line "$A1" || { echo "    a hand derive wrote a second verdict"; exit 1; }
end_event a2 >/dev/null 2>&1

# ---------------------------------------------------------------- (d) an episode that evolved: skip
episode d1 evolve; D1="$SID"
expect_verdict "$D1" skip '^this episode evolved$'
jq -e --arg e "$D1" 'select(.event == "evolve.run" and .session == $e) | select(.phase == "start" or .phase == "end") | select(.from != "" and .to != "")' "$LED" >/dev/null \
  || { echo "    the evolve run left no marker with its commit range"; grep evolve.run "$LED"; exit 1; }
[ "$(jq -c --arg e "$D1" 'select(.event == "evolve.run" and .session == $e)' "$LED" | grep -c .)" = 2 ] \
  || { echo "    the evolve run did not mark both its start and its end"; exit 1; }
# while the run is under way, majordomus context names the run verdict it discharges
grep -q '^An evolve.run followed it at ' "$T/context.d1" \
  || { echo "    majordomus context does not say the directed run was carried out"; sed 's/^/    | /' "$T/context.d1"; exit 1; }
grep -qF 'Directive: run the evolve skill now' "$T/context.d1" \
  && { echo "    majordomus context still directs a run an evolve.run followed"; exit 1; }
# a run with no episode is refused: the marker belongs to the episode that carries it out
expect_exit 10 "$MJ" knowledge evolve-run --phase start
expect_exit 2 "$MJ" knowledge evolve-run --phase middle
# after an evolve.run the briefing gives no directive
start_event d2 > "$T/brief.d2" 2>&1
grep -qF 'Directive: run the evolve skill now' "$T/brief.d2" \
  && { echo "    the briefing directs a run after a skip"; sed 's/^/    | /' "$T/brief.d2"; exit 1; }
grep -qF "Evolve readiness (episode $D1" "$T/brief.d2" \
  || { echo "    the briefing does not name the skip"; sed 's/^/    | /' "$T/brief.d2"; exit 1; }
end_event d2 >/dev/null 2>&1

# ---------------------------------------------------------------- (b) no evidence newer than the last evolve.run: skip
episode b1 none; B1="$SID"
expect_verdict "$B1" skip 'no candidate evidence is newer than the last evolve.run'

# ---------------------------------------------------------------- cooldown and budget
episode e1 observe; E1="$SID"
expect_verdict "$E1" skip 'inside the 12h cooldown'
# thirteen hours on, past the cooldown; a budget of one run a week is already spent
MAJORDOMUS_NOW="$(date -u -v+13H +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -d '+13 hours' +%Y-%m-%dT%H:%M:%SZ)"
export MAJORDOMUS_NOW
sed 's/^  evolve_budget_per_week: 7 /  evolve_budget_per_week: 1 /' .ai/repo/policy.yaml > "$T/pol" && cp "$T/pol" .ai/repo/policy.yaml
episode e2 observe; E2="$SID"
expect_verdict "$E2" skip 'the budget is spent: 1 evolve run'
sed 's/^  evolve_budget_per_week: 1 /  evolve_budget_per_week: 7 /' .ai/repo/policy.yaml > "$T/pol" && cp "$T/pol" .ai/repo/policy.yaml

# ---------------------------------------------------------------- (c) a live claim on the evolve scope: defer
mkdir -p .ai/repo/mesh
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 300\n  repository: case-4786\n' >> .ai/repo/mesh/majordomus.yaml
git add -A >/dev/null 2>&1; git commit -qm "mesh enabled" >/dev/null 2>&1
( exec "$RB" serve --port 0 --idle 0 --discovery filesystem </dev/null >"$T/serve.log" 2>&1 ) &
SERVER=$!; PIDS="$PIDS $SERVER"
ready() { [ -n "$(jq -r '.url // empty' "$STATE/mcp/server.json" 2>/dev/null)" ]; }
i=0; until ready; do i=$((i + 1)); [ "$i" -lt 300 ] || { cat "$T/serve.log"; exit 1; }; sleep 0.2; done
"$RB" mesh claim .ai/repo/knowledge --session evolve-elsewhere --intent "an evolve run elsewhere" \
  --format json > "$T/claim.json" 2>"$T/claim.err" \
  || { echo "    the evolve scope could not be claimed"; cat "$T/claim.err"; exit 1; }
KEY="$(jq -r '.key' "$T/claim.json")"
episode c1 observe; C1="$SID"
expect_verdict "$C1" defer 'the evolve scope .ai/repo/knowledge is claimed [(]exclusive[)] by evolve-elsewhere'
start_event c2 > "$T/brief.c2" 2>&1
grep -qF 'Directive: run the evolve skill now' "$T/brief.c2" \
  && { echo "    the briefing directs a run on defer"; exit 1; }
end_event c2 >/dev/null 2>&1
# the same episode with the claim gone runs: the claim, and nothing else, deferred it
"$RB" mesh release "$KEY" >/dev/null 2>&1 || { echo "    the claim could not be released"; exit 1; }
episode c3 observe; C3="$SID"
expect_verdict "$C3" run 'nothing claims the evolve scope'
jq -r '.factors' "$T/verdict" | grep -qF 'claims: none covers the evolve scope' \
  || { echo "    a run does not say the claims were read and none covered the scope"; cat "$T/verdict"; exit 1; }
# a held landing seat defers
"$RB" mesh claim seat/landing --session landing-seat --intent "lands every green head" \
  --format json > "$T/seat.json" 2>/dev/null || { echo "    the landing seat could not be claimed"; exit 1; }
episode c4 observe; C4="$SID"
expect_verdict "$C4" defer 'a landing or release seat is held [(]exclusive[)] by landing-seat'
"$RB" mesh release "$(jq -r '.key' "$T/seat.json")" >/dev/null 2>&1 || true
# a mesh the repository declares enabled, whose claims cannot be read, defers: unread is not absent
kill "$SERVER" 2>/dev/null || true; wait "$SERVER" 2>/dev/null || true
episode c5 observe; C5="$SID"
expect_verdict "$C5" defer 'declares its mesh enabled and its claims could not be read'

# ---------------------------------------------------------------- the mutant: no verdict call, and the case refuses
M="$T/mutant"; mkdir -p "$M"
cp -R "$ROOT/bin" "$ROOT/lib" "$ROOT/share" "$M/"
grep -q 'mj_knowledge_evolve_readiness "$sid"' "$M/lib/session.sh" \
  || { echo "    mj_session_close does not call the verdict, so there is nothing to remove"; exit 1; }
sed 's/(mj_knowledge_evolve_readiness "$sid")/(true)/' "$M/lib/session.sh" > "$T/session.sh" && cp "$T/session.sh" "$M/lib/session.sh"
grep -q 'mj_knowledge_evolve_readiness "$sid"' "$M/lib/session.sh" && { echo "    the mutant kept the call"; exit 1; }
PATH="$M/bin:$PATH" MJ="$M/bin/majordomus" episode m1 observe; M1="$SID"
if (verdict_line "$M1") >/dev/null 2>&1; then
  echo "    with the verdict call removed, the episode still closed with a verdict: the case proves nothing"; exit 1
fi
exit 0
