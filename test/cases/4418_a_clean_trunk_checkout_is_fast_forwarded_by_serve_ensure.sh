# majordomus-covers: none
# A clean trunk checkout strictly behind its remote trunk is fast-forwarded by `serve
# ensure`, or offered the one command that does it; a checkout with anything to lose is
# never moved (I4418, project.a-checkout-serves-the-current-trunk).
#
# On 2026-12-11 the primary checkouts of three mesh hosts were 103 to 140 commits behind
# origin/master, each serving its sessions from that tree, until a session moved them by hand
# after the owner asked why the machines had not caught up by themselves.
#
# A bare origin moves ahead of its clones, each clean on the trunk unless the step says:
#
#   init        `majordomus init` declares checkout: fast_forward offer, trunk_distance
#               warn_behind 20 and fail_behind 200; doctor WARNs a clone 25 behind
#   offer       with no fast_forward declared, a plain ensure names the distance, eligible
#               and `majordomus serve ensure --fast-forward`, moves nothing, and the MCP
#               initialize instructions name the same command as the remedy
#   asked       `--fast-forward` moves HEAD to the remote-tracking trunk as last fetched (not
#               to the origin's newer head: nothing is fetched) and answers from and to;
#               `worktree trunk` then says 0 behind
#   apply       under fast_forward: apply a plain ensure does the same
#   off         under fast_forward: off the distance is reported with no eligible and no
#               command, and `--fast-forward` moves nothing
#   held        a modified tracked file, a staged file, a feature branch, an index.lock and a
#               local commit the origin lacks each leave HEAD and the status untouched, and
#               the answer names its condition and keeps the remedy's rescue step
#   refused     an untracked file where the trunk adds one: git's words are reported, HEAD
#               and the file are untouched, standing and exit are those of a plain ensure
#   unjudged    with checkout: removed, doctor's INFO names the skeleton's checkout: block
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq not installed"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; MAJORDOMUS_LOG=error; MAJORDOMUS_BIN="$RB"
export MAJORDOMUS_SHARE MAJORDOMUS_LOG MAJORDOMUS_BIN
W="$(mktemp -d "${TMPDIR:-/tmp}/mj4418.XXXXXX")"; W="$(cd "$W" && pwd -P)"
trap 'for c in A H R O P; do [ -d "$W/$c" ] && "$RB" serve stop --repo "$W/$c" --wait 10 >/dev/null 2>&1; done; rm -rf "$W"' EXIT

# ---------------------------------------------------------------- init declares the block
"$MJ" init >/dev/null
P=.ai/repo/policy.yaml
grep -qE '^  fast_forward: offer' "$P" \
  || { echo "    majordomus init declares no checkout.fast_forward offer:"; grep -A6 '^checkout:' "$P"; exit 1; }
grep -qE '^    warn_behind: 20( |$)' "$P" && grep -qE '^    fail_behind: 200( |$)' "$P" \
  || { echo "    majordomus init declares no checkout.trunk_distance 20/200:"; grep -A8 '^checkout:' "$P"; exit 1; }
grep -qE '^\^checkout\\\.fast_forward\$$' "$ROOT/share/allow/policy.txt" \
  || { echo "    the policy allowlist does not admit checkout.fast_forward (run majordomus generate)"; exit 1; }
[ "$(jq -c '.properties.checkout.properties.fast_forward.enum' "$ROOT/share/schemas/majordomus/policy/policy.v1.schema.json")" = '["off","offer","apply"]' ] \
  || { echo "    the policy schema does not hold checkout.fast_forward to off, offer and apply"; exit 1; }
# the clones start with no fast_forward declared: absent is offer
sed -i.bak '/^  fast_forward:/d' "$P" && rm -f "$P.bak"
git add -A >/dev/null && git commit -qm "the layer"
trunk="$(git symbolic-ref --short HEAD)"

git init -q --bare "$W/origin.git"
git remote add origin "$W/origin.git"
git push -q -u origin "$trunk" 2>/dev/null
for c in A H R up; do git clone -q "$W/origin.git" "$W/$c" 2>/dev/null; done
policy_commit() { # mode
  awk -v m="$1" '/^  fast_forward:/ { next } { print } /^checkout:/ { print "  fast_forward: " m }' \
    "$W/up/$P" > "$W/policy.next" && mv "$W/policy.next" "$W/up/$P"
  grep -q "^  fast_forward: $1" "$W/up/$P" || { echo "    the fixture could not declare fast_forward $1"; exit 1; }
  git -C "$W/up" commit -qam "fast_forward $1" && git -C "$W/up" push -q origin "$trunk" 2>/dev/null
}
policy_commit off; git clone -q "$W/origin.git" "$W/O" 2>/dev/null
policy_commit apply; git clone -q "$W/origin.git" "$W/P" 2>/dev/null
printf 'theirs\n' > "$W/up/added"; git -C "$W/up" add added
git -C "$W/up" commit -qm "adds a file"
for i in $(seq 2 25); do git -C "$W/up" commit -q --allow-empty -m "upstream $i"; done
git -C "$W/up" push -q origin "$trunk" 2>/dev/null
for c in A H R O P; do git -C "$W/$c" fetch -q origin; done

ensure() { # dir [args...]
  local d="$1"; shift
  "$RB" serve ensure --repo "$d" --port 0 --idle 30 "$@"
}
head_of() { git -C "$1" rev-parse HEAD; }
behind_of() { git -C "$1" rev-list --count "HEAD..origin/$trunk"; }
J() { printf '%s' "$OUT" | jq -r "$1"; }

# ---------------------------------------------------------------- doctor judges by init's numbers
[ "$(behind_of "$W/P")" = 25 ] || { echo "    the fixture clone is not 25 behind: $(behind_of "$W/P")"; exit 1; }
( cd "$W/P" && "$MJ" doctor ) > "$W/doctor-p.txt" 2>&1 || true
grep -qE "^WARN clone +trunk — this checkout is 25 commit\\(s\\) behind and 0 ahead of origin/$trunk; lagging: at or past checkout.trunk_distance.warn_behind 20" "$W/doctor-p.txt" \
  || { echo "    doctor does not judge 25 behind as lagging under init's numbers:"; grep clone "$W/doctor-p.txt"; exit 1; }

# ---------------------------------------------------------------- offer: named, not moved
A="$W/A"; a_before="$(head_of "$A")"; a_behind="$(behind_of "$A")"
OUT="$(ensure "$A" --wait 0 --format json 2>/dev/null)" || true
[ "$(J '.trunk | "\(.behind) \(.ahead) \(.eligible) \(.command)"')" = "$a_behind 0 true majordomus serve ensure --fast-forward" ] \
  || { echo "    a plain ensure does not offer the fast-forward:"; printf '%s\n' "$OUT"; exit 1; }
[ "$(J '.trunk.fast_forwarded')" = null ] || { echo "    an offer fast-forwarded"; exit 1; }
[ "$(head_of "$A")" = "$a_before" ] || { echo "    an offer moved HEAD"; exit 1; }
line="$(ensure "$A" --wait 0 2>/dev/null)" || true
case "$line" in
  *"; trunk $a_behind commit(s) behind origin/$trunk: \`majordomus serve ensure --fast-forward\` fast-forwards it, losing nothing") ;;
  *) echo "    the one-line answer does not offer the fast-forward: $line"; exit 1 ;;
esac
init_frame="$(printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case4418","version":"0"}}}\n' \
  | "$RB" mcp --standalone --repo "$A" 2>/dev/null | head -1)"
printf '%s' "$init_frame" | jq -r '.result.instructions' \
  | grep -qF "Remedy: majordomus serve ensure --fast-forward (it loses nothing)." \
  || { echo "    the MCP instructions do not offer the fast-forward:"; printf '%s\n' "$init_frame" | jq -r '.result.instructions' | head -c 900; echo; exit 1; }

# ---------------------------------------------------------------- asked: moved, nothing fetched
fetched="$(git -C "$A" rev-parse "refs/remotes/origin/$trunk")"
refs_before="$(git -C "$A" for-each-ref refs/remotes)"
git -C "$W/up" commit -q --allow-empty -m "after the clones' last fetch"
git -C "$W/up" push -q origin "$trunk" 2>/dev/null
OUT="$(ensure "$A" --wait 0 --fast-forward --format json 2>/dev/null)" || true
[ "$(J '.trunk.fast_forwarded | "\(.from) \(.to)"')" = "$a_before $fetched" ] \
  || { echo "    --fast-forward does not answer the move from HEAD to the fetched trunk:"; printf '%s\n' "$OUT"; exit 1; }
[ "$(head_of "$A")" = "$fetched" ] || { echo "    HEAD is not the remote-tracking trunk as last fetched"; exit 1; }
[ "$fetched" != "$(git -C "$W/origin.git" rev-parse "$trunk")" ] || { echo "    the fixture's origin did not move on"; exit 1; }
[ "$(git -C "$A" for-each-ref refs/remotes)" = "$refs_before" ] || { echo "    serve ensure fetched"; exit 1; }
[ "$(J '.trunk | "\(.behind) \(.command)"')" = "0 null" ] || { echo "    the answer after the move is not 0 behind:"; printf '%s\n' "$OUT"; exit 1; }
[ "$("$RB" worktree trunk --repo "$A" --format json 2>/dev/null | jq -r '.checkout.behind')" = 0 ] \
  || { echo "    worktree trunk does not say 0 behind after the fast-forward"; exit 1; }

# ---------------------------------------------------------------- apply: a plain ensure moves
p_target="$(git -C "$W/P" rev-parse "origin/$trunk")"
OUT="$(ensure "$W/P" --wait 0 --format json 2>/dev/null)" || true
[ "$(J '.trunk.fast_forwarded.to')" = "$p_target" ] && [ "$(head_of "$W/P")" = "$p_target" ] \
  || { echo "    under apply a plain ensure does not fast-forward:"; printf '%s\n' "$OUT"; exit 1; }

# ---------------------------------------------------------------- off: the distance alone
o_before="$(head_of "$W/O")"; o_behind="$(behind_of "$W/O")"
OUT="$(ensure "$W/O" --wait 0 --format json 2>/dev/null)" || true
[ "$(J '.trunk | "\(.behind) \(has("eligible")) \(has("command"))"')" = "$o_behind false false" ] \
  || { echo "    under off the answer is not the distance alone:"; printf '%s\n' "$OUT"; exit 1; }
OUT="$(ensure "$W/O" --wait 0 --fast-forward --format json 2>/dev/null)" || true
[ "$(head_of "$W/O")" = "$o_before" ] || { echo "    under off --fast-forward moved HEAD"; exit 1; }
J '.trunk.held' | grep -qF "checkout.fast_forward is off" || { echo "    under off --fast-forward does not say why:"; printf '%s\n' "$OUT"; exit 1; }

# ---------------------------------------------------------------- held: anything to lose
H="$W/H"
held() { # condition-prefix
  local head status
  head="$(head_of "$H")"; status="$(git -C "$H" status --porcelain)"
  OUT="$(ensure "$H" --wait 0 --fast-forward --format json 2>/dev/null)" || true
  [ "$(head_of "$H")" = "$head" ] && [ "$(git -C "$H" status --porcelain)" = "$status" ] \
    || { echo "    a checkout held by '$1' was moved"; exit 1; }
  case "$(J '.trunk.held')" in "$1"*) ;; *) echo "    the answer does not name '$1':"; printf '%s\n' "$OUT"; exit 1 ;; esac
  [ "$(J '.trunk | "\(.eligible) \(.fast_forwarded)"')" = "false null" ] || { echo "    '$1' is called eligible"; exit 1; }
  J '.trunk.remedy' | grep -qF "rescue" || { echo "    the remedy for '$1' lost its rescue step: $(J '.trunk.remedy')"; exit 1; }
}
printf '# mine\n' >> "$H/$P"; held "uncommitted tracked changes: 1 path(s)"; git -C "$H" checkout -q -- "$P"
printf 'n\n' > "$H/new"; git -C "$H" add new; held "uncommitted tracked changes: 1 path(s)"
git -C "$H" rm -q --cached new; rm -f "$H/new"
git -C "$H" checkout -q -b feature/x; held "not the trunk branch"; git -C "$H" checkout -q "$trunk"
: > "$H/.git/index.lock"; held "an operation in progress: index.lock exists"; rm -f "$H/.git/index.lock"
git -C "$H" commit -q --allow-empty -m "mine"; held "ahead of the remote trunk: 1 commit(s)"

# ---------------------------------------------------------------- refused: git's words, nothing moved
R="$W/R"; printf 'mine\n' > "$R/added"; r_before="$(head_of "$R")"
rc_plain=0; OUT="$(ensure "$R" --wait 40 --format json 2>/dev/null)" || rc_plain=$?
plain_standing="$(J '.standing')"
rc_ff=0; OUT="$(ensure "$R" --wait 40 --fast-forward --format json 2>/dev/null)" || rc_ff=$?
J '.trunk.refused' | grep -qF "untracked" \
  || { echo "    a refused fast-forward does not carry git's words:"; printf '%s\n' "$OUT"; exit 1; }
[ "$(head_of "$R")" = "$r_before" ] && [ "$(cat "$R/added")" = mine ] \
  || { echo "    a refused fast-forward moved HEAD or the untracked file"; exit 1; }
[ "$rc_ff $(J '.standing')" = "$rc_plain $plain_standing" ] \
  || { echo "    a refused fast-forward changed the answer: $rc_ff $(J '.standing') against $rc_plain $plain_standing"; exit 1; }

# ---------------------------------------------------------------- unjudged names the skeleton
sed -i.bak '/^checkout:/,/^    fail_behind:/d' "$H/$P" && rm -f "$H/$P.bak"
( cd "$H" && "$MJ" doctor ) > "$W/doctor-h.txt" 2>&1 || true
grep -qE "^INFO clone +trunk — unjudged: " "$W/doctor-h.txt" \
  || { echo "    doctor does not call an undeclared distance unjudged:"; grep clone "$W/doctor-h.txt"; exit 1; }
grep -E "^INFO clone +trunk" "$W/doctor-h.txt" | grep -qF "add a checkout: block declaring trunk_distance to .ai/repo/policy.yaml; see share/skeleton/policy.yaml" \
  || { echo "    doctor's unjudged line does not name the skeleton's checkout: block:"; grep clone "$W/doctor-h.txt"; exit 1; }
exit 0
