#!/usr/bin/env bash
# shellcheck disable=SC2034  # MJ_DOCTRINE_SKIPPED is read by the dispatcher in doctrine.sh
# finish — evaluate the finish contract; refuse if unmet. --check evaluates without writing.
#
# The contract is a doctrine bundle, not a list in this file. Every line comes from
# the effective rule set (the rules whose enforced_by names finish), and the policy's
# verification.finish_requires selects which of them this repository applies. A refusal
# names the doctrines that caused it.
# shellcheck source=check.sh
. "$MJ_LIB_DIR/check.sh"
# shellcheck source=handover.sh
. "$MJ_LIB_DIR/handover.sh"

MJ_FINISH_OUTCOME=""; MJ_FINISH_VERIFY=""; MJ_FINISH_NOTE=""
MJ_FINISH_VEXIT=""; MJ_FINISH_VSECS=""; MJ_FINISH_VTREE=""
MJ_FINISH_VLOG=""; MJ_FINISH_VLOG_BYTES=""; MJ_FINISH_VLOG_LINES=""
# How many verify logs state/verify/ keeps, and how many of a refused run's last lines are shown.
MJ_FINISH_VLOGS_KEPT=20; MJ_FINISH_VLOG_TAIL=20
export MJ_FINISH_OUTCOME

mj_cmd_finish() {
  local outcome="" verify="" check=0 note="" pushed="" pushed_given=0
  while [ $# -gt 0 ]; do case "$1" in
    --outcome) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--outcome needs a value"; outcome="$2"; shift 2 ;;
    --outcome=*) outcome="${1#--outcome=}"; shift ;;
    --verify-command) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--verify-command needs a command"; verify="$2"; shift 2 ;;
    --note) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--note needs a file"; note="$2"; shift 2 ;;
    --check) check=1; shift ;;
    --pushed) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--pushed needs the commits a push publishes (\"\" for none)"; pushed="$2"; pushed_given=1; shift 2 ;;
    --pushed=*) pushed="${1#--pushed=}"; pushed_given=1; shift ;;
    --help|-h) cat <<H
usage: majordomus finish --outcome <completed|partial|blocked|no_match|failed> [--verify-command "<cmd>"] [--note <file>]
       majordomus finish --check [--pushed "<commits>"]
  evaluates every line of the finish contract, prints pass/fail for each, refuses (10) if any fails
  --verify-command  the project's own verification; its command, exit code, duration and the
                    tree it ran over are recorded, and a tree that changed under it is not a pass.
                    Its output is kept in .ai/local/state/verify/ (the newest 20 runs); finish
                    names the log, and a run that failed prints the log's last lines.
                    A command that cannot verify anything (true, :, exit 0, only echo) is refused
  --note            a completion note (required sections as a handover); otherwise the newest handover for this task is used
  --check           evaluate the current task against scope and state without writing; exit 0 when no task is active.
                    With no task active, or the task finished, the tree a push publishes is compared with
                    the tree this branch's last finished task verified, at verification.pushed_tree_unverified
  --pushed          with --check: the commits the push publishes for this branch, space-separated; "" is none.
                    Absent, MAJORDOMUS_PUSHED when it is set (a hook's way to say it), else HEAD
H
      return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "finish: unknown option $1" ;;
  esac; done
  [ "$pushed_given" = 0 ] || [ "$check" = 1 ] || mj_die "$MJ_EX_USAGE" "finish: --pushed is a question of --check"
  # A hook says what it pushes without changing the line doctor verifies: MAJORDOMUS_PUSHED,
  # set (even empty), is --pushed; the flag wins when both are given.
  if [ "$pushed_given" = 0 ] && [ -n "${MAJORDOMUS_PUSHED+set}" ]; then
    pushed="$MAJORDOMUS_PUSHED"; pushed_given=1
  fi
  mj_require_installed
  mj_load_policy || mj_die "$MJ_EX_CONTRACT" "policy does not parse (run: majordomus doctor)"
  if ! mj_load_current; then
    [ "$check" = 1 ] && { mj_info finish "-" "no active task; nothing to enforce"
      mj_finish_pushed_tree "$pushed_given" "$pushed"; return 0; }
    mj_die "$MJ_EX_MISSING" "no active task ($(mj_rel "$MJ_STATE_DIR")/current.yaml); run: majordomus start"
  fi
  local id profile; id="$(mj_cur id)"; profile="$(mj_cur profile)"
  # another checkout's record: report it, enforce nothing, and never write to it
  if mj_task_is_foreign; then
    mj_info finish "$id" "belongs to $(mj_cur worktree), not this checkout; nothing enforced here" "cat $(mj_rel "$MJ_STATE_DIR")/current.yaml"
    [ "$check" = 1 ] && return 0
    mj_die "$MJ_EX_REFUSED" "task $id belongs to $(mj_cur worktree); finish it there"
  fi
  mj_load_profile "$profile" || mj_die "$MJ_EX_MISSING" "task references profile '$profile' which has no file"
  case "$(mj_cur outcome)" in
    active) ;;
    *) [ "$check" = 1 ] && { mj_info finish "$id" "already $(mj_cur outcome)"
         mj_finish_pushed_tree "$pushed_given" "$pushed"; return 0; }
       mj_die "$MJ_EX_REFUSED" "task $id is already $(mj_cur outcome); run majordomus start for new work" ;;
  esac

  if [ "$check" = 1 ]; then
    mj_run_task_checks
    [ "$MJ_JSON" = 1 ] || printf 'finish --check: %s failing\n' "$MJ_FAILS"
    [ "$MJ_FAILS" = 0 ] && exit "$MJ_EX_OK" || exit "$MJ_EX_CONTRACT"
  fi
  case "$outcome" in completed|partial|blocked|no_match|failed) ;;
    "") mj_die "$MJ_EX_USAGE" "finish: --outcome is required (completed|partial|blocked|no_match|failed)" ;;
    *) mj_die "$MJ_EX_USAGE" "finish: unknown outcome '$outcome'" ;; esac
  # An outcome is the record that says whether work is done, so it is the caller's task's or
  # it is refused by name (ADR 0164; lib/evidence.sh). `--check` above asks and writes
  # nothing, so it judges the checkout's task as it always has.
  local again="finish --outcome $outcome"
  [ -n "$verify" ] && again="$again --verify-command \"$verify\""
  [ -n "$note" ] && again="$again --note $note"
  mj_task_attribution_or_refuse "$again"
  local sid="$MJ_RECORD_SESSION"

  # The note is read once, here, and every later reader takes the copy. `--note` may be a pipe,
  # /dev/stdin or a process substitution: the doctrine's read used to drain it, and the record's
  # `cp` then failed (macOS refuses to fcopyfile /dev/stdin) after the outcome was written, so
  # the task stood completed with an empty note and no task.finished line. A note that cannot
  # be read is left as given, and the note doctrine refuses it as before (a recorded refusal).
  if [ -n "$note" ] && [ -r "$note" ] && [ ! -d "$note" ]; then
    local staged="$MJ_STATE_DIR/completed/$id.md.pending"
    mkdir -p "$MJ_STATE_DIR/completed" && cat "$note" > "$staged" && note="$staged"
  fi
  MJ_FINISH_OUTCOME="$outcome"; MJ_FINISH_VERIFY="$verify"; MJ_FINISH_NOTE="$note"
  MJ_FINISH_VEXIT=""; MJ_FINISH_VSECS=""; MJ_FINISH_VTREE=""
  MJ_FINISH_VLOG=""; MJ_FINISH_VLOG_BYTES=""; MJ_FINISH_VLOG_LINES=""
  # A scope that `start` could not claim — no server answered then — is claimed now, before
  # the contract is judged (I2289): a server that came up since is all the task was missing.
  if ! grep -q '^mesh_claim: ' "$MJ_CUR" 2>/dev/null && mj_mesh_declared_enabled; then
    mj_mesh_task_claim "$id" "$(mj_ylist "$MJ_CUR_FLAT" scope | tr '\n' ' ')" "$(mj_cur task)" "$(mj_cur issue)"
    mj_load_current || true
  fi
  mj_doctrine_dispatch finish

  # The policy may name a requirement the registry does not define. That is a
  # configuration error, not a passing contract, so it is reported and it refuses.
  local r
  for r in $(mj_ylist "$MJ_POL_FLAT" verification.finish_requires); do
    mj_doctrine_for_policy_key "$r" >/dev/null || mj_fail contract "$r" "verification.finish_requires names '$r', which no doctrine defines" "majordomus doctrine list"
  done

  local unmet="$MJ_FAILS" contract="" e refused=""
  for e in $MJ_DOCTRINE_RESULTS; do
    contract="$contract\"${e%%:*}\":\"${e#*:}\","
    [ "${e#*:}" = fail ] && refused="$refused ${e%%:*}"
  done
  contract="{${contract%,}}"
  if [ "$unmet" -gt 0 ]; then
    # A refusal is a record. Until it was one, a task refused four times before it passed
    # left the same ledger as a task that passed first try, so the one claim this command
    # exists to make falsifiable — "done" — left no trace of every time it was false. The
    # doctrines that refused are named, because a count nobody can attribute is not evidence.
    # `finish --check` returned above and writes nothing: a check is a question, not a claim.
    local d refused_json=""
    for d in $refused; do refused_json="$refused_json\"$d\","; done
    local fields="\"task_id\":\"$id\",\"outcome\":\"$outcome\",\"unmet\":$unmet"
    fields="$fields,\"refused\":[${refused_json%,}],\"contract\":$contract"
    # A refusal whose verification ran carries the run, as task.finished does: which command,
    # its exit, its seconds and where its output is (I3123).
    [ -n "$MJ_FINISH_VEXIT" ] && fields="$fields,\"verify\":$(mj_finish_verify_json "$verify")"
    mj_ledger_append task.refused "$fields" "$sid"
    if [ "$MJ_JSON" != 1 ]; then
      printf 'finish: refused, %s unmet\n' "$unmet"
      # one doctrine per line: the list used to be joined with its own separators deleted.
      # $refused is a space-separated list of doctrine ids, split here on purpose.
      # shellcheck disable=SC2086
      [ -n "$refused" ] && { printf 'blocking doctrines:\n'; printf '%s\n' $refused | sed 's/^/- /'; }
      mj_finish_verify_report
    fi
    exit "$MJ_EX_CONTRACT"
  fi

  # the note is in place before the outcome says so: nothing records completion it cannot keep
  # (the staged copy is moved; a note that could not be staged is copied, never moved away)
  if [ -n "$note" ]; then
    local kept="$MJ_STATE_DIR/completed/$id.md"
    if [ "$note" = "$kept.pending" ]; then mv "$note" "$kept"
    else mkdir -p "$MJ_STATE_DIR/completed" && cat "$note" > "$kept"; fi \
      || mj_die "$MJ_EX_INTERNAL" "finish: the note could not be recorded; task $id stays active"
  fi
  local now; now="$(mj_now)"
  sed -e "s/^outcome: .*/outcome: $outcome/" -e "s/^checkpoint_at: .*/checkpoint_at: $now/" "$MJ_CUR" > "$MJ_CUR.mj-tmp" && mv "$MJ_CUR.mj-tmp" "$MJ_CUR"
  local vj=null; [ -n "$MJ_FINISH_VEXIT" ] && vj="$(mj_finish_verify_json "$verify")"
  # This task's checkpoints, not every one in the store: a checkpoint another episode wrote
  # beside this task names no task (ADR 0164), and one of an earlier task names its own.
  local cps=0
  cps="$(find "$MJ_STATE_DIR/checkpoints" -name '*.md' -exec grep -l "^task_id: $id$" {} + \
    2>/dev/null | wc -l | tr -d ' ')"
  local fields="\"task_id\":\"$id\",\"outcome\":\"$outcome\",\"contract\":$contract"
  mj_ledger_append task.finished "$fields,\"verify\":$vj,\"checkpoints\":$cps" "$sid"
  mj_mesh_task_release "$id"
  # a profile that asks for a tracked record is told every record the task wrote (I4824)
  if [ "$MJ_JSON" != 1 ] && mj_task_tracked_record_required; then
    mj_finish_records_report "$id"
  fi
  [ "$MJ_JSON" = 1 ] || { mj_finish_verify_report; printf 'finish: %s %s\n' "$id" "$outcome"; }
}

# mj_finish_pushed_tree <given> <commits>
#
# Is what a push publishes for this branch the tree this branch last verified (I4610)? A
# finish records the tree its verification proved (`verify.tree`, case 572), and until this
# was asked nothing read it back at the moment it matters: once the task was finished, the
# pre-push `finish --check` returned at "already completed" or "no active task", and an
# integrator who had verified one tree would have pushed a different HEAD without a word.
#
# The subject is each commit of <commits> when <given> is 1 (the hook says what it pushes,
# and "" is nothing of this branch), otherwise HEAD. The record is the branch's last
# task.finished line in this checkout's ledger: a task finished on another branch verified
# another branch's tree, and one that recorded no tree (no verification ran, or a partial
# outcome) proved nothing to compare with. A merge of the trunk after the verification
# changes the tree legitimately, which is why the default level is warning and the remedy
# names both ways out. verification.pushed_tree_unverified decides: off, info, warning
# (absent) or error, which refuses the push (exit 10). Reads the record; never re-verifies.
mj_finish_pushed_tree() {
  local given="$1" commits="$2" level branch line task vtree vcmd c tree
  # the skeleton declares the key; a policy older than it reads as the schema says absent is
  case "$(mj_pol verification.pushed_tree_unverified)" in
    off) return 0 ;; info) level=INFO ;; error) level=FAIL ;; *) level=WARN ;;
  esac
  branch="$(mj_git_branch)"; [ "$branch" = DETACHED ] && return 0
  [ -f "$MJ_STATE_DIR/ledger.jsonl" ] || return 0
  line="$(grep -F '"event":"task.finished"' "$MJ_STATE_DIR/ledger.jsonl" 2>/dev/null \
    | grep -F "\"branch\":\"$(mj_json_esc "$branch")\"," | tail -n 1)"
  [ -n "$line" ] || return 0
  vtree="$(printf '%s' "$line" | sed -n 's/.*"tree":"\([0-9a-f]\{40,64\}\)".*/\1/p')"
  [ -n "$vtree" ] || return 0
  task="$(printf '%s' "$line" | sed -n 's/.*"task_id":"\([^"]*\)".*/\1/p')"
  vcmd="$(printf '%s' "$line" | sed -n 's/.*"verify":{"command":"\(.*\)","exit":[0-9]*,.*/\1/p' \
    | sed -e 's/\\"/"/g' -e 's/\\\\/\\/g')"
  [ "$given" = 1 ] || commits=HEAD
  # $commits is a space-separated list of commit names, split here on purpose
  # shellcheck disable=SC2086
  for c in $commits; do
    tree="$(mj_git rev-parse -q --verify "$c^{tree}" 2>/dev/null)" || tree=""
    [ -n "$tree" ] || continue
    [ "$tree" = "$vtree" ] && continue
    mj_finding "$level" pushed-tree "${task:--}" \
      "commit $(mj_git rev-parse --short=12 "$c" 2>/dev/null || printf '%s' "$c") publishes tree $tree, but $branch's last finished task verified tree $vtree${vcmd:+ (\"$vcmd\")}: what is pushed is not what was verified. Re-run the verification over this tree (majordomus start, then finish --verify-command${vcmd:+ \"$vcmd\"}), or say why not where the push is reviewed (a merge of the trunk that CI judges, say)" \
      "git diff --stat $vtree $tree"
  done
  [ "$MJ_FAILS" = 0 ] || exit "$MJ_EX_CONTRACT"
}

# the doctrine index whose policy_key is <key>, or failure
mj_doctrine_for_policy_key() {
  local i=0
  mj_doctrine_load
  while [ -n "$(mj_doc "$i" id)" ]; do [ "$(mj_doc "$i" policy_key)" = "$1" ] && { printf '%s' "$i"; return 0; }; i=$((i+1)); done
  return 1
}
# is the doctrine currently executing selected by this repository's policy?
# A doctrine with no policy_key is not selectable and always applies.
mj_finish_selected() {
  local i key
  i="$(mj_doc_index "$MJ_DOCTRINE_ID")" || return 0
  key="$(mj_doc "$i" policy_key)"; [ -n "$key" ] || return 0
  local r; for r in $(mj_ylist "$MJ_POL_FLAT" verification.finish_requires); do [ "$r" = "$key" ] && return 0; done
  return 1
}

# ---------------------------------------------------------------- finish-only validators
# Is <cmd> a verification command that cannot verify anything? The rule is that a completed
# outcome is verified, not described, and `--verify-command true` satisfied it: the suite
# asserted so, and the ledger recorded `verify:{command:"true",exit:0}` as the proof. A command
# whose every part is a no-op builtin (true, :, exit 0, return 0) or only prints (echo,
# printf) exits 0 whatever the state of the work, so it is refused before it runs. This does
# not judge whether a real command is the right one — only that it is a command at all.
# Separators ; && || and newlines split the parts; a comment-only or empty part is a no-op.
mj_verify_is_vacuous() {
  local part
  printf '%s\n' "$1" | awk '{ gsub(/&&|\|\||;/, "\n"); print }' | {
    while IFS= read -r part || [ -n "$part" ]; do
      part="$(printf '%s' "$part" | sed -e 's/^[[:space:](){}]*//' -e 's/[[:space:](){}]*$//')"
      case "$part" in
        ''|'#'*|true|:|/bin/true|/usr/bin/true|exit|'exit 0'|return|'return 0') ;;
        echo|'echo '*|printf|'printf '*) ;;
        *) exit 1 ;;
      esac
    done
    exit 0
  }
}

mj_validate_verification() {
  local id; id="$(mj_cur id)"
  mj_finish_selected || { mj_doctrine_skip verification "$id" "not in verification.finish_requires"; MJ_DOCTRINE_SKIPPED=1; return 0; }
  if [ "$MJ_FINISH_OUTCOME" != completed ]; then
    mj_doctrine_skip verification "$id" "skipped for outcome $MJ_FINISH_OUTCOME"; MJ_DOCTRINE_SKIPPED=1; return 0; fi
  local need; need="$(mj_pro verification.verify_command_required)"
  [ "$need" = if_files_changed ] && { [ "$MJ_TOUCHED_IN" -gt 0 ] && need=true || need=false; }
  if [ "$need" != true ]; then
    mj_doctrine_skip verification "$id" "not required by profile $(mj_cur profile)"; MJ_DOCTRINE_SKIPPED=1; return 0; fi
  if [ -z "$MJ_FINISH_VERIFY" ]; then
    mj_doctrine_fail verification "$id" "profile $(mj_cur profile) requires --verify-command" "majordomus finish --outcome completed --verify-command \"<cmd>\""; return 0; fi
  if mj_verify_is_vacuous "$MJ_FINISH_VERIFY"; then
    mj_doctrine_fail verification "$id" "\"$MJ_FINISH_VERIFY\" cannot verify anything: it is only a no-op or a print, so its exit 0 proves nothing (majordomus.verification-integrity)" "majordomus finish --outcome completed --verify-command \"<a test or check of this project, e.g. make test>\""; return 0; fi
  # The tree is read on both sides of the run. An exit code alone says that some command
  # once exited zero; it does not say over what, and a checkout with more than one worker
  # in it — a second agent, a person saving a file, a watcher regenerating an artefact —
  # moves under a long verification routinely. A run whose subject changed proved nothing
  # about the tree it started on and nothing about the tree it left, so it is not a pass,
  # and the tree that a run did prove is recorded with it.
  local t0 t1 vexit before after; before="$(mj_worktree_tree_id)"; t0="$(date +%s)"
  # What the command printed is kept (I3123). It went to /dev/null, so a refusal said
  # `<cmd> — exit 1, 412s` and the worker refused had nothing to read; integrators wrapped the
  # verify in `bash -c 'set -o pipefail; <cmd> 2>&1 | tee <log>'` to get it back. The log is
  # under state/, which git ignores, so writing it does not move the tree judged here.
  # A log is named <UTC stamp>--<task>--<attempt>.log: the stamp first, so that the name order
  # is the age order; the attempt so that two runs in one second do not share a log.
  local vdir="$MJ_STATE_DIR/verify" vout=/dev/null n=1
  if mkdir -p "$vdir" 2>/dev/null; then
    while [ -n "$(find "$vdir" -maxdepth 1 -name "*--$id--$n.log" 2>/dev/null)" ]; do n=$((n+1)); done
    MJ_FINISH_VLOG="$vdir/$(date -u +%Y%m%dT%H%M%SZ)--$id--$n.log"; vout="$MJ_FINISH_VLOG"
  fi
  # The verify command is the project's own verification, run as a worker would run it. The
  # outcome this finish claims is its own state: a `check` the command runs that saw it would
  # judge obligations and gates as a completed finish and refuse, so it is not exported there.
  if ( cd "$MJ_ROOT" && unset MJ_FINISH_OUTCOME && sh -c "$MJ_FINISH_VERIFY" ) > "$vout" 2>&1; then vexit=0; else vexit=$?; fi
  t1="$(date +%s)"; after="$(mj_worktree_tree_id)"
  MJ_FINISH_VEXIT="$vexit"; MJ_FINISH_VSECS=$((t1-t0)); MJ_FINISH_VTREE="$after"
  if [ -n "$MJ_FINISH_VLOG" ] && [ -f "$MJ_FINISH_VLOG" ]; then
    MJ_FINISH_VLOG_BYTES="$(wc -c < "$MJ_FINISH_VLOG" | tr -d ' ')"
    MJ_FINISH_VLOG_LINES="$(awk 'END { print NR }' "$MJ_FINISH_VLOG")"
    mj_finish_verify_prune "$vdir" "$MJ_FINISH_VLOGS_KEPT"
  else MJ_FINISH_VLOG=""; fi
  if [ "$vexit" != 0 ]; then
    MJ_FINISH_VTREE=""   # a failed run proved no tree
    mj_doctrine_fail verification "$id" "$MJ_FINISH_VERIFY — exit $vexit, ${MJ_FINISH_VSECS}s" "$MJ_FINISH_VERIFY"; return 0; fi
  if [ -n "$before" ] && [ -n "$after" ] && [ "$before" != "$after" ]; then
    MJ_FINISH_VTREE=""
    mj_doctrine_fail verification "$id" \
      "$MJ_FINISH_VERIFY — exit 0, ${MJ_FINISH_VSECS}s, but the tree changed while it ran (${before:0:12} → ${after:0:12}); the run describes neither state" \
      "git status --porcelain; $MJ_FINISH_VERIFY"; return 0; fi
  mj_doctrine_ok verification "$id" "$MJ_FINISH_VERIFY — exit 0, ${MJ_FINISH_VSECS}s${after:+, tree ${after:0:12}}"
  return 0
}

# The verify object of a ledger line: command, exit, seconds, the tree a passing run proved,
# and where its output is. The output itself never enters the ledger — the ledger is the
# record every reader replays, and a verify prints whatever the project prints — only the
# log's repository-relative path, its size and its line count.
mj_finish_verify_json() {
  local j
  j="{\"command\":\"$(mj_json_esc "$1")\",\"exit\":$MJ_FINISH_VEXIT"
  j="$j,\"seconds\":$MJ_FINISH_VSECS"
  [ -n "$MJ_FINISH_VTREE" ] && j="$j,\"tree\":\"$MJ_FINISH_VTREE\""
  if [ -n "$MJ_FINISH_VLOG" ]; then
    j="$j,\"log\":\"$(mj_json_esc "$(mj_rel "$MJ_FINISH_VLOG")")\""
    j="$j,\"log_bytes\":${MJ_FINISH_VLOG_BYTES:-0},\"log_lines\":${MJ_FINISH_VLOG_LINES:-0}"
  fi
  printf '%s}' "$j"
}

# Where the verification's output is, said once after the contract: a run that failed shows
# its last lines, so the worker refused reads why without opening anything, and any other run
# names its log. The contract lines themselves are unchanged — they are what a recorded run
# (README.md, the challenge) quotes — so the log is named on a line of its own.
mj_finish_verify_report() {
  [ -n "$MJ_FINISH_VLOG" ] && [ -f "$MJ_FINISH_VLOG" ] || return 0
  local lines="${MJ_FINISH_VLOG_LINES:-0}" shown="$MJ_FINISH_VLOG_TAIL"
  if [ "${MJ_FINISH_VEXIT:-0}" = 0 ] || [ "$lines" = 0 ]; then
    printf 'verify output: %s, %s line(s)\n' "$(mj_rel "$MJ_FINISH_VLOG")" "$lines"; return 0
  fi
  [ "$lines" -lt "$shown" ] && shown="$lines"
  printf 'verify output, last %s of %s line(s) of %s:\n' \
    "$shown" "$lines" "$(mj_rel "$MJ_FINISH_VLOG")"
  tail -n "$shown" "$MJ_FINISH_VLOG" | sed 's/^/  /'
}

# mj_finish_verify_prune <dir> <keep>: remove all but the newest <keep> logs. A log's name
# begins with its UTC stamp, so the name order is the age order.
mj_finish_verify_prune() {
  local n
  n="$(find "$1" -maxdepth 1 -type f -name '*.log' | wc -l | tr -d ' ')"
  [ "$n" -gt "$2" ] || return 0
  find "$1" -maxdepth 1 -type f -name '*.log' | LC_ALL=C sort | head -n "$((n - $2))" \
    | while IFS= read -r f; do rm -f "$f"; done
}

mj_validate_note() {
  local id nf="" need_sec miss; id="$(mj_cur id)"
  mj_finish_selected || { mj_doctrine_skip note "$id" "not in verification.finish_requires"; MJ_DOCTRINE_SKIPPED=1; return 0; }
  case "$MJ_FINISH_OUTCOME" in
    completed) need_sec="$(mj_ylist "$MJ_POL_FLAT" handover.required_sections | tr '\n' '|')" ;;
    partial|blocked) need_sec="Next Action|" ;;
    *) need_sec="Reason|" ;;
  esac
  if [ -n "$MJ_FINISH_NOTE" ]; then nf="$MJ_FINISH_NOTE"
  else nf="$(grep -l "^task_id: $id$" "$MJ_STATE_DIR"/handovers/*.md 2>/dev/null | LC_ALL=C sort | tail -n1)"; fi
  if [ -z "$nf" ] || [ ! -f "$nf" ]; then
    mj_doctrine_fail note "$id" "no --note file and no handover for this task" "majordomus handover < note.md"; return 0; fi
  miss="$(mj_check_sections "$nf" "$need_sec")"
  if [ -z "$miss" ]; then mj_doctrine_ok note "$id" "$(basename "$nf")"
  else mj_doctrine_fail note "$id" "$(basename "$nf") lacks section(s): $miss" "grep -n '^# ' $nf"; fi
  return 0
}

# The tracked records this task wrote, one "<kind><TAB><path>" per line, sorted (I4824): an
# intent directly under the project section's intents/, an ADR directly under the adrs section
# (its README is the section's index, not a record). Attributed as the scope is, by the files
# touched since the task's head (mj_git_touched), and kept to the record sections
# (mj_is_record_path). git status names a wholly new directory once, as `dir/` (a fresh
# install has no intents/), so such an entry is expanded to the files under it; a path that
# no longer exists was deleted, and a deletion is no record.
mj_task_tracked_records() {
  local f proj adrs
  proj="$(mj_rel "$MJ_PROJECT_DIR")"; adrs="$(mj_rel "$MJ_ADRS_DIR")"
  mj_git_touched "$(mj_cur head)" | while IFS= read -r f; do
    case "$f" in
      */) mj_git ls-files --others --exclude-standard -- "$f" ;;
      *) printf '%s\n' "$f" ;;
    esac
  done | while IFS= read -r f; do
    [ -f "$MJ_ROOT/$f" ] && mj_is_record_path "$f" || continue
    case "$f" in
      "$proj"/intents/*/*) ;;
      "$proj"/intents/*.yaml) printf 'intent\t%s\n' "$f" ;;
      "$adrs"/README.md | "$adrs"/*/*) ;;
      "$adrs"/*.md) printf 'adr\t%s\n' "$f" ;;
    esac
  done | LC_ALL=C sort -u
}
# The text of every question task <id> opened, one per line, from its question.opened events.
# The ledger and the question store are checkout-local, so a question is never the record.
mj_task_questions_opened() {
  local led="$MJ_STATE_DIR/ledger.jsonl"
  [ -f "$led" ] || return 0
  awk -v id="$1" "$MJ_LEDGER_FIELD_AWK"'
    mjfield($0, "event") == "question.opened" && mjfield($0, "task_id") == id {
      print mjfield($0, "question") }' "$led"
}
# The title of every decision task <id> recorded, oldest first, by its `Task:` line.
mj_task_decisions() {
  local f="$MJ_STATE_DIR/decisions.md"
  [ -f "$f" ] || return 0
  mj_decision_entries "$f" "$1" | sed -n 's/^## [^ ]* — //p' | sed '1!G;h;$!d'
}

# verification.tracked_record_required (I4824): a completed, partial or blocked finish needs a
# record the task wrote that travels with the repository. A decision and a question live under
# .ai/local and travel with nothing, so neither satisfies it; an open question is what lets a
# task with its record close partial instead of completed, never a record of its own.
mj_tracked_record_judge() {
  local id="$1" profile="$2" recs n nq msg head adrs
  recs="$(mj_task_tracked_records)"
  if [ -n "$recs" ]; then
    n="$(printf '%s\n' "$recs" | grep -c .)"
    mj_doctrine_ok record "$id" "$n tracked record(s) this task wrote: $(printf '%s\n' "$recs" \
      | cut -f2 | paste -sd, - | sed 's/,/, /g')"
    return 0
  fi
  head="$(mj_cur head)"; adrs="$(mj_rel "$MJ_ADRS_DIR")"
  msg="profile $profile requires a tracked record this task wrote — an intent under"
  msg="$msg $(mj_rel "$MJ_PROJECT_DIR")/intents/ or an ADR under $adrs/ — and none is among"
  msg="$msg the files touched since ${head:0:12}"
  nq="$(mj_task_questions_opened "$id" | grep -c . || true)"
  [ "${nq:-0}" -gt 0 ] \
    && msg="$msg; its $nq question(s) are checkout-local and count toward partial only: carry each into the record"
  mj_doctrine_fail record "$id" "$msg" \
    "majordomus intent propose --title \"<one line>\" --statement \"<what must become true>\" (or write $adrs/<nnnn>-<slug>.md with its alternatives), then majordomus finish --outcome $MJ_FINISH_OUTCOME"
  return 0
}

# Every record task <id> wrote, after a finish whose profile asks for a tracked record: the
# tracked ones by path, then the checkout-local ones by their text, each saying how it travels.
mj_finish_records_report() {
  local id="$1" kind path t
  while IFS="$(printf '\t')" read -r kind path; do
    [ -n "$kind" ] && printf 'record %-8s %s\n' "$kind" "$path"
  done <<< "$(mj_task_tracked_records)"
  while IFS= read -r t; do
    [ -n "$t" ] && printf 'record %-8s %s (checkout-local; majordomus continuity publish carries it)\n' decision "$t"
  done <<< "$(mj_task_decisions "$id")"
  while IFS= read -r t; do
    [ -n "$t" ] && printf 'record %-8s %s (checkout-local)\n' question "$t"
  done <<< "$(mj_task_questions_opened "$id")"
  return 0
}

mj_validate_profile_requirements() {
  local id profile any=0; id="$(mj_cur id)"; profile="$(mj_cur profile)"
  # the tracked record is asked of every outcome that says where the work went; no_match and
  # failed say it went nowhere, and are not judged
  if mj_task_tracked_record_required; then
    case "$MJ_FINISH_OUTCOME" in
      completed|partial|blocked) any=1; mj_tracked_record_judge "$id" "$profile" ;;
    esac
  fi
  # the regression test and the decision record are asked of completed only
  if [ "$MJ_FINISH_OUTCOME" != completed ]; then
    [ "$any" = 1 ] && return 0
    mj_doctrine_skip regression "$id" "profile requirements apply to completed only"; MJ_DOCTRINE_SKIPPED=1; return 0; fi
  if [ "$(mj_pro verification.regression_test_required)" = true ]; then
    any=1
    if mj_git_touched "$(mj_cur head)" | grep -qiE '(^|/)(test|tests|spec|specs)(/|_|\.|$)|_test\.|\.test\.|_spec\.|\.spec\.'; then
      mj_doctrine_ok regression "$id" "a test path was touched"
    else mj_doctrine_fail regression "$id" "profile $profile requires a regression test; no test path among touched files" "git diff --name-only $(mj_cur head) HEAD; git status --porcelain"; fi
  fi
  if [ "$(mj_pro verification.decision_record_required)" = true ]; then
    any=1
    if grep -q "^Task: $id" "$MJ_STATE_DIR/decisions.md" 2>/dev/null; then mj_doctrine_ok decisions "$id" "decision record present"
    else mj_doctrine_fail decisions "$id" "profile $profile requires an entry 'Task: $id' in decisions.md" "grep -n 'Task:' $(mj_rel "$MJ_STATE_DIR")/decisions.md"; fi
  fi
  [ "$any" = 0 ] && { mj_doctrine_skip regression "$id" "profile $profile adds no requirement beyond the shared contract"; MJ_DOCTRINE_SKIPPED=1; }
  return 0
}

# Whatever stops short of completed must leave the next worker something to act on.
# note_present already requires the section; this requires that a task claiming to be
# handed over actually has a handover record. Advisory: the note's Next Action is a
# real continuation record, just a weaker one than a handover.
mj_validate_continuity() {
  local id; id="$(mj_cur id)"
  case "$MJ_FINISH_OUTCOME" in
    partial|blocked) ;;
    *) mj_doctrine_skip continuity "$id" "applies to partial and blocked"; MJ_DOCTRINE_SKIPPED=1; return 0 ;;
  esac
  if mj_resolve_latest "$MJ_STATE_DIR/handovers" "$id"; then
    mj_doctrine_ok continuity "$id" "handover $(basename "$MJ_RES_PATH") carries the next action"
  else
    mj_doctrine_fail continuity "$id" "no handover for this task; the note's Next Action is the only continuation record" "majordomus handover < note.md"
  fi
  return 0
}
