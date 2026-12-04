# majordomus-covers: none
# majordomus-timeout: 900
# The repair lane walks the queue by itself (I4998). `majordomus prs repair --lane` decides
# every open pull request with the integration engine's own repair decision, in the queue's
# rank order, and:
#
#   - brings master into at most --max of those behind it with no authored conflict, each
#     after a rescue ref refs/rescue/repair-lane/pr-<n>/<head> is on origin and read back,
#     as a merge with the derived driver, a fresh derive and a fast-forward push;
#   - labels a pull request whose merge conflicts on an authored path conflict:authored and
#     tells its owner the paths, once per head;
#   - leaves a draft, and everything past the bound, alone; never moves master.
#
# Against a scripted forge and a local bare origin, as case 912 does for one named repair.
#
#   #1  behind master, conflicting only on the derived gen.txt
#   #2  conflicting with master on the authored a.txt
#   #3  a draft, behind master
#   #4  behind master like #1
#   #5  behind master like #1
#
# Then the workflow that runs the lane on a clock is held to its model and to what it must
# never do.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq is not installed"
RB="$(rust_bin)" || rust_bin_exit $?

gitq() { git -c user.email=t@example.com -c user.name=t "$@"; }
ORIGIN="$T/../origin-4998.git"; W="$T/../work-4998"; STATE="$T/../forge-4998"; BIN="$T/../bin-4998"
rm -rf "$ORIGIN" "$W" "$STATE" "$BIN"; mkdir -p "$STATE" "$BIN"
gitq init -q --bare -b master "$ORIGIN"
gitq clone -q "$ORIGIN" "$W" 2>/dev/null
cd "$W" || exit 1
git config user.email t@example.com; git config user.name t
common="$(git rev-parse --path-format=absolute --git-common-dir)"
TRAIL="$common/majordomus/integration/events.jsonl"
mkdir -p scripts
cp "$ROOT/scripts/merge-derived" scripts/merge-derived
# the derive: gen.txt is a fingerprint of the authored tree. While it runs — after the rescue,
# before the push — it writes down which rescue refs origin serves.
cat > scripts/derive <<EOF
#!/bin/sh
git ls-files | grep -v '^gen.txt\$' | LC_ALL=C sort | tr '\n' ' ' > gen.txt
n=\$(ls "$STATE"/rescues-at-derive-* 2>/dev/null | wc -l | tr -d ' ')
git -C "$ORIGIN" for-each-ref --format='%(refname) %(objectname)' refs/rescue > "$STATE/rescues-at-derive-\$n"
exit 0
EOF
chmod +x scripts/derive scripts/merge-derived
printf 'gen.txt merge=derived\n' > .gitattributes
echo base > a.txt; echo 'gen 0' > gen.txt
gitq add -A; gitq commit -qm base; gitq push -q origin HEAD:master
M0="$(git rev-parse HEAD)"
branch() {   # <name> <file> <content> [<file> <content>]: one commit on M0, pushed
  gitq checkout -q -b "$1" "$M0"; echo "$3" > "$2"
  [ -z "${4:-}" ] || echo "$5" > "$4"
  gitq add -A; gitq commit -qm "$1"; gitq push -q origin "HEAD:refs/heads/$1"
}
branch feature/1 one.txt one gen.txt 'gen 1'
branch feature/2 a.txt two
branch feature/3 three.txt three gen.txt 'gen 3'
branch feature/4 four.txt four gen.txt 'gen 4'
branch feature/5 five.txt five gen.txt 'gen 5'
gitq checkout -q master
echo master > a.txt; echo 'gen M' > gen.txt; gitq commit -qam 'master moves'; gitq push -q origin HEAD:master
M1="$(git rev-parse HEAD)"
git config merge.derived.name derived
git config merge.derived.driver "$W/scripts/merge-derived %O %A %B %P"
"$MJ" init >"$STATE/init.log" 2>&1 || { echo "    majordomus init failed:"; tail -5 "$STATE/init.log"; exit 1; }

# number, branch, draft
printf '%s\t%s\t%s\n' 1 feature/1 false  2 feature/2 false  3 feature/3 true  4 feature/4 false  5 feature/5 false > "$STATE/prs.tsv"
: > "$STATE/comments-2"
cat > "$BIN/gh" <<EOF
#!/bin/sh
[ -n "\${DECLARATIONS:-}" ] || echo "\$*" >> "$STATE/log"
case "\$1 \$2" in
  "repo view") echo '{"nameWithOwner":"o/r","defaultBranchRef":{"name":"master"}}' ;;
  "api repos/o/r") echo '{"allow_merge_commit":true,"allow_squash_merge":true,"allow_rebase_merge":false}' ;;
  "api repos/o/r/commits/master") printf '{"sha":"%s"}\n' "\$(git -C "$ORIGIN" rev-parse master)" ;;
  "api repos/o/r/branches/master/protection") echo '{"required_status_checks":{"contexts":["ci"]}}' ;;
  "api repos/o/r/rules/branches/master") echo '[]' ;;
  # what the owner of #2 was told so far, as the bodies --jq '.[].body' prints
  "api repos/{owner}/{repo}/issues/2/comments?per_page=100") cat "$STATE/comments-2" ;;
  "api -X")
    case "\$4" in
      "repos/{owner}/{repo}/issues/2/labels") echo "LABEL \$6" >> "$STATE/labels" ;;
      "repos/{owner}/{repo}/issues/2/comments") printf '%s\n' "\$6" | sed '1s/^body=//' >> "$STATE/comments-2" ;;
      *) echo "WRITE-OR-UNEXPECTED \$*" >> "$STATE/log"; exit 1 ;;
    esac ;;
  "pr list")
    printf '['; sep=''
    while IFS='	' read -r n br draft; do
      h="\$(git -C "$ORIGIN" rev-parse "refs/heads/\$br")"
      git -C "$ORIGIN" update-ref "refs/pull/\$n/head" "\$h"
      printf '%s{"number":%s,"title":"change %s","author":{"login":"someone"},"headRefName":"%s","headRefOid":"%s","baseRefName":"master","isDraft":%s,"labels":[],"createdAt":"2026-09-0%sT00:00:00Z","updatedAt":"2026-09-0%sT00:00:00Z","body":"","statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}],"reviewDecision":"","autoMergeRequest":null,"isCrossRepository":false}' \
        "\$sep" "\$n" "\$n" "\$br" "\$h" "\$draft" "\$n" "\$n"
      sep=','
    done < "$STATE/prs.tsv"
    printf ']\n' ;;
  "api graphql")
    nodes="\$(DECLARATIONS=1 "\$0" pr list --state open | grep -o '"number":[0-9]*' | sed 's/.*/{&,"authorAssociation":"OWNER","isCrossRepository":false,"timelineItems":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}/' | paste -sd, -)"
    printf '{"data":{"repository":{"pullRequests":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[%s]}}}}\n' "\$nodes" ;;
  *) echo "WRITE-OR-UNEXPECTED \$*" >> "$STATE/log"; exit 1 ;;
esac
EOF
chmod +x "$BIN/gh"
export PATH="$BIN:$PATH"
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE
prs() { "$RB" prs --repo "$W" "$@"; }
remote() { git -C "$ORIGIN" rev-parse "refs/heads/$1"; }
heads() { for b in 1 2 3 4 5; do remote "feature/$b"; done | tr '\n' ' '; }
H1="$(remote feature/1)"; H2="$(remote feature/2)"; H3="$(remote feature/3)"
prs refresh >/dev/null 2>"$STATE/refresh.err" || { echo "    the refresh failed:"; cat "$STATE/refresh.err"; exit 1; }

# ---------------------------------------------------------------- 0. one target, or the lane
expect_exit 2 prs repair
expect_exit 2 prs repair 1 --lane
expect_exit 2 prs repair 1 --max 2
echo "    a repair names one pull request or walks the lane, never both, never neither"

# ---------------------------------------------------------------- 1. the dry run decides and moves nothing
: > "$TRAIL"
before="$(heads)"
expect_exit 0 prs repair --lane --max 2 --format json
r="$LAST_OUT"
word() { printf '%s' "$r" | jq -r --argjson n "$1" '.entries[] | select(.pr == $n) | .action'; }
[ "$(printf '%s' "$r" | jq -r '.dry_run, .max' | tr '\n' ' ')" = "true 2 " ] || { echo "    not a dry run bounded at 2: $r"; exit 1; }
# every open pull request, in the queue's rank order
[ "$(printf '%s' "$r" | jq -r '.entries | length')" = 5 ] || { echo "    the lane does not list every open pull request: $r"; exit 1; }
ELIGIBLE="$(printf '%s' "$r" | jq -r '.entries[] | select(.action == "would_repair" or .action == "deferred") | .pr' | tr '\n' ' ')"
[ "$(printf '%s' "$r" | jq -r '[.entries[] | .action] | map(select(. == "would_repair" or . == "deferred")) | join(" ")')" = "would_repair would_repair deferred" ] \
  || { echo "    three are eligible: the first two in rank order would be repaired, the third deferred: $r"; exit 1; }
FIRST="$(echo "$ELIGIBLE" | cut -d' ' -f1)"; SECOND="$(echo "$ELIGIBLE" | cut -d' ' -f2)"; THIRD="$(echo "$ELIGIBLE" | cut -d' ' -f3)"
[ "$(word 2)" = would_tell_owner ] || { echo "    #2's authored conflict is not for its owner: $(word 2)"; exit 1; }
[ "$(printf '%s' "$r" | jq -r '.entries[] | select(.pr == 2) | .paths | join(",")')" = a.txt ] || { echo "    #2's conflicting paths are not named"; exit 1; }
[ "$(word 3)" = draft ] || { echo "    the draft #3 is not left to its author: $(word 3)"; exit 1; }
[ "$(heads)" = "$before" ] || { echo "    a dry run moved a branch"; exit 1; }
[ ! -s "$TRAIL" ] || { echo "    a dry run wrote the trail:"; cat "$TRAIL"; exit 1; }
[ -z "$(git -C "$ORIGIN" for-each-ref refs/rescue)" ] || { echo "    a dry run wrote a rescue ref"; exit 1; }
[ ! -e "$STATE/labels" ] && [ ! -s "$STATE/comments-2" ] || { echo "    a dry run wrote to the forge"; exit 1; }
expect_exit 0 prs repair --lane --max 2
expect_grep "would repair #$FIRST \(feature/$FIRST\)"
expect_grep "deferred #$THIRD \(feature/$THIRD\)"
expect_grep "would tell #2 \(feature/2\) at [0-9a-f]+'s owner: a.txt"
expect_grep "draft #3 \(feature/3\)"
expect_grep '0 repaired, 2 would repair, 1 deferred, 0 held, 1 owner\(s\) told, 0 refused, 0 with nothing to bring in'
echo "    the dry run decides every pull request in rank order and moves nothing"

# ---------------------------------------------------------------- 2. the act: rescue, repair, tell
: > "$TRAIL"
HF="$(remote "feature/$FIRST")"; HS="$(remote "feature/$SECOND")"; HT="$(remote "feature/$THIRD")"
expect_exit 0 prs repair --lane --max 2 --apply --format json
r="$LAST_OUT"
[ "$(word "$FIRST") $(word "$SECOND") $(word "$THIRD")" = "repaired repaired deferred" ] \
  || { echo "    the first two eligible were not repaired and the third deferred: $r"; exit 1; }
for pair in "$FIRST:$HF" "$SECOND:$HS"; do
  n="${pair%%:*}"; old="${pair#*:}"
  new="$(printf '%s' "$r" | jq -r --argjson n "$n" '.entries[] | select(.pr == $n) | .head_after')"
  rescue="$(printf '%s' "$r" | jq -r --argjson n "$n" '.entries[] | select(.pr == $n) | .rescue')"
  [ "$rescue" = "refs/rescue/repair-lane/pr-$n/$old" ] || { echo "    #$n's rescue is $rescue"; exit 1; }
  [ "$(git -C "$ORIGIN" rev-parse "$rescue")" = "$old" ] || { echo "    origin does not serve #$n's old head at $rescue"; exit 1; }
  [ "$(remote "feature/$n")" = "$new" ] || { echo "    origin's feature/$n is not the reported $new"; exit 1; }
  [ "$(git -C "$ORIGIN" rev-parse "$new^1" "$new^2" | tr '\n' ' ')" = "$old $M1 " ] \
    || { echo "    $new is not the merge of $old and $M1: a fast-forward of the head, carrying master"; exit 1; }
done
# each rescue was on origin while its repair derived, before anything was pushed
grep -q "refs/rescue/repair-lane/pr-$FIRST/$HF $HF" "$STATE/rescues-at-derive-0" \
  || { echo "    #$FIRST was derived before its rescue was on origin:"; cat "$STATE/rescues-at-derive-0"; exit 1; }
grep -q "refs/rescue/repair-lane/pr-$SECOND/$HS $HS" "$STATE/rescues-at-derive-1" \
  || { echo "    #$SECOND was derived before its rescue was on origin"; exit 1; }
[ ! -e "$STATE/rescues-at-derive-2" ] || { echo "    the bound of 2 was not kept: a third repair derived"; exit 1; }
[ "$(remote "feature/$THIRD")" = "$HT" ] || { echo "    the deferred #$THIRD moved"; exit 1; }
[ "$(remote feature/3)" = "$H3" ] || { echo "    the draft moved"; exit 1; }
[ "$(remote feature/2)" = "$H2" ] || { echo "    the authored conflict's branch moved"; exit 1; }
[ "$(remote master)" = "$M1" ] || { echo "    the lane moved master"; exit 1; }
# the owner of #2: labelled, and told the paths with this head's marker
grep -qx 'LABEL labels\[\]=conflict:authored' "$STATE/labels" || { echo "    #2 was not labelled conflict:authored:"; cat "$STATE/labels"; exit 1; }
grep -q "<!-- majordomus-repair-lane head=$H2 -->" "$STATE/comments-2" || { echo "    the note to #2's owner carries no marker of its head"; cat "$STATE/comments-2"; exit 1; }
grep -q '^- `a.txt`$' "$STATE/comments-2" || { echo "    the note to #2's owner does not name a.txt"; cat "$STATE/comments-2"; exit 1; }
[ "$(word 2)" = owner_told ] || { echo "    #2 is $(word 2), not owner_told"; exit 1; }
if grep -q 'WRITE-OR-UNEXPECTED\|pr merge' "$STATE/log"; then echo "    the forge was asked something else:"; grep 'WRITE\|merge' "$STATE/log"; exit 1; fi
# the trail: each repair selected and attempted, naming its rescue, before it was repaired
[ "$(jq -r 'select(.action == "repair_attempted") | .detail' "$TRAIL" | grep -c 'rescued at refs/rescue/repair-lane/')" = 2 ] \
  || { echo "    the attempts on the trail do not name their rescues:"; jq -r .detail "$TRAIL"; exit 1; }
[ "$(jq -r '.action' "$TRAIL" | grep -c '^repaired$')" = 2 ] || { echo "    the trail does not record two repairs"; exit 1; }
jq -r 'select(.action == "repair_refused" and .pr == 2) | .detail' "$TRAIL" | grep -q 'labelled conflict:authored and its owner told' \
  || { echo "    the trail does not record that #2's owner was told"; exit 1; }
[ "$(git -C "$W" worktree list | wc -l | tr -d ' ')" = 1 ] || { echo "    a scratch worktree was left behind:"; git -C "$W" worktree list; exit 1; }
echo "    the lane rescued, repaired two in rank order, deferred the third and told #2's owner"

# ---------------------------------------------------------------- 3. the next run: the deferred one, and no second note
prs refresh >/dev/null 2>"$STATE/refresh.err" || { echo "    the second refresh failed:"; cat "$STATE/refresh.err"; exit 1; }
expect_exit 0 prs repair --lane --max 2 --apply --format json
r="$LAST_OUT"
[ "$(word "$THIRD")" = repaired ] || { echo "    the deferred #$THIRD was not taken by the next run: $(word "$THIRD")"; exit 1; }
[ "$(word "$FIRST") $(word "$SECOND")" = "nothing nothing" ] || { echo "    the repaired ones were not left alone: $r"; exit 1; }
[ "$(word 2)" = owner_already_told ] || { echo "    #2's owner was not recognised as told: $(word 2)"; exit 1; }
[ "$(grep -c 'majordomus-repair-lane head=' "$STATE/comments-2")" = 1 ] || { echo "    #2's owner was told twice at one head"; exit 1; }
[ "$(grep -c LABEL "$STATE/labels")" = 1 ] || { echo "    #2 was labelled twice"; exit 1; }
echo "    the next run takes what was deferred and tells nobody twice"

# ---------------------------------------------------------------- 4. the workflow runs it on a clock, and only it
WF="$ROOT/.github/workflows/repair-lane.yml"
MODEL="$ROOT/.ai/repo/ci/repair-lane.yaml"
CODE="$T/repair-lane-code.yml"
grep -vE '^[[:space:]]*#' "$WF" > "$CODE"
cron="$(sed -n "s/^    - cron: '\(.*\)'$/\1/p" "$WF" | head -n 1)"
declared="$(sed -n "s/^  schedule: '\(.*\)'$/\1/p" "$MODEL" | head -n 1)"
[ -n "$cron" ] && [ "$cron" = "$declared" ] || { echo "    the model says '$declared' and the workflow says '$cron'"; exit 1; }
grep -q 'prs repair --lane --max "$MAX" --apply' "$CODE" || { echo "    the workflow does not run the lane"; exit 1; }
grep -q 'command: majordomus prs repair --lane --max 3 --apply' "$MODEL" || { echo "    the model does not name the lane's command"; exit 1; }
grep -q "MAX: \${{ github.event.inputs.max || '3' }}" "$CODE" || { echo "    the workflow's bound is not the model's 3"; exit 1; }
grep -q 'scripts/merge-derived %O %A %B %P"' "$CODE" || { echo "    the workflow does not install the derived merge driver"; exit 1; }
grep -q "conclusion == 'success'" "$CODE" || { echo "    the workflow would merge a red master into branches"; exit 1; }
grep -q "vars.MJ_REPAIR_RUNNER || 'ubuntu-latest'" "$CODE" || { echo "    the workflow does not say where its builder runs"; exit 1; }
grep -q 'group: repair-lane' "$CODE" || { echo "    two lanes could run at once"; exit 1; }
grep -q 'gh workflow run validate.yml --ref "$branch" -f plan=change' "$CODE" || { echo "    a pushed head is not judged by validate"; exit 1; }
grep -qE 'gh pr merge|prs drain|cleanup --apply|--force|push -f|refs/tags|git push' "$CODE" \
  && { echo "    the workflow does something the lane must never do: merge, close, force, tag or push by hand"; exit 1; }
grep -q '\[ "$rc" != 12 \]' "$CODE" || { echo "    an unusable lane does not fail the job"; exit 1; }
echo "    the workflow runs the lane on its model's clock, after a green master, and never merges, forces or tags"
