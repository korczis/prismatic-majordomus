#!/usr/bin/env bash
# shellcheck disable=SC2034  # MJ_DOCTRINE_SKIPPED is read by the dispatcher in doctrine.sh
# gates — the validation gates a task's change set must pass, recorded and enforced.
#
# `evidence --covers` records that an *obligation* was discharged; this records that a
# *gate* reported. The two are different promises: an obligation is what a worker owes, a
# gate is what the validation pipeline says about the tree. Until this file the second had
# no bearing on whether a task could be finished — a task could be completed with
# `rust-check` red, because a gate was a property of a pull request and not of a task.
#
# Three things live here and nothing else:
#
#   1. a reader of the CI model, `.ai/repo/ci/gates.yaml`, for the two questions recording
#      needs: does this gate exist, and which files is a run of it evidence over;
#   2. the recording itself, as a `task.gate` ledger line carrying the hash of those files,
#      so that changing one of them makes the run stale rather than merely old;
#   3. the finish/check validator, which asks the Rust executable for the judgement rather
#      than making one of its own.
#
# The judgement is deliberately not here. `gates.completion` in the Rust executable decides
# what each gate's status is, and every surface — this validator, the HTTP API, MCP, the
# Cockpit — reads that one execution. A judgement with two implementations is how `check`
# and a gate come to disagree about whether the same work is finished, which is the failure
# ADR 38 names; the obligation half accepted a second implementation and said so, and this
# half does not.
#
# What *is* here that the Rust also derives is `mj_gate_inputs`: which pathspecs a gate's
# evidence is taken over. It has to be, because recording happens where the ledger is
# written and the ledger has one writer. The two derivations are proved equal by the
# cheapest possible check — a run recorded here reads back as `pass` and not as `stale` —
# which `test/cases/131_completion_gates.sh` asserts.

MJ_GATE_FLAT=""

# The CI model, flattened once per process. Absent is not an error: a repository with no CI
# model is one whose gates cannot be known, which every reader reports as `unknown`.
mj_gate_model_load() {
  [ -n "$MJ_GATE_FLAT" ] && [ -f "$MJ_GATE_FLAT" ] && return 0
  local model="$MJ_ROOT/.ai/repo/ci/gates.yaml"
  [ -f "$model" ] || return 1
  MJ_GATE_FLAT="$(mktemp "${TMPDIR:-/tmp}/mj.gates.XXXXXX")"
  mj_yaml_flatten "$model" > "$MJ_GATE_FLAT" 2>/dev/null || {
    rm -f "$MJ_GATE_FLAT"; MJ_GATE_FLAT=""; return 1; }
  [ "$(mj_yget "$MJ_GATE_FLAT" version)" = 1 ] || {
    rm -f "$MJ_GATE_FLAT"; MJ_GATE_FLAT=""; return 1; }
  return 0
}

# every gate the model declares, one per line
mj_gate_ids() { sed -n 's/^gates\.[0-9]*\.id=//p' "$MJ_GATE_FLAT"; }
mj_gate_known() { mj_gate_ids | grep -Fxq "$1"; }
# the index of a gate, or failure
mj_gate_index() {
  awk -F= -v want="$1" '/^gates\.[0-9]+\.id=/ {
      v = $0; sub(/^[^=]*=/, "", v)
      if (v == want) { split($1, k, "."); print k[2]; found = 1; exit } }
    END { exit found ? 0 : 1 }' "$MJ_GATE_FLAT"
}
mj_gate_field() {
  local i; i="$(mj_gate_index "$1")" || return 1
  mj_yget "$MJ_GATE_FLAT" "gates.$i.$2"
}

# mj_gate_inputs <gate> — the pathspecs a run of this gate is evidence over.
#
# Derived from the model, by the model's own rules and no table of its own:
#
#   - a gate the model marks `always: true` is selected by every plan, so any change can
#     invalidate its evidence: its inputs are everything. Saying otherwise would make a
#     run of `shell-lint` survive an edit to a shell script it lints;
#   - otherwise, the union of the paths of every class that names the gate, plus every
#     class whose gates are the word `full` — such a class selects every gate, so its
#     paths belong to every gate's inputs.
#
# This is `Model::inputs_of` in apps/majordomus-cli/src/gates/model.rs, and the two are
# proved equal end to end by case 131: a hash taken here that disagreed with the hash
# recomputed there would make every recorded run read back `stale` at once.
mj_gate_inputs() {
  local gate="$1"
  [ "$(mj_gate_field "$gate" always)" = true ] && { printf '*\n'; return 0; }
  awk -F= -v gate="$gate" '
    /^classes\.[0-9]+\.gates=/       { split($1, k, "."); if ($2 == "full") full[k[2]] = 1 }
    /^classes\.[0-9]+\.gates\.[0-9]+=/ { split($1, k, "."); if ($2 == gate) names[k[2]] = 1 }
    /^classes\.[0-9]+\.paths\.[0-9]+=/ { split($1, k, "."); p[k[2]] = p[k[2]] "\n" $2 }
    END { for (c in p) if ((c in names) || (c in full)) print substr(p[c], 2) }
  ' "$MJ_GATE_FLAT" | sed '/^$/d' | LC_ALL=C sort -u
}

# mj_gate_inputs_hash <gate> — the hash of the tracked files those pathspecs select, in
# git's order, through the one implementation in common.sh.
#
# `set -f` in both subshells, for the reason mj_obligation_inputs_hash documents at length:
# the specs are word-split on purpose and unquoted word-splitting also globs, and a bash
# that expanded `**` before git saw it would be hashing a different set of files than the
# one the pathspec names. Disabling globbing hands git the literal patterns, which it
# matches itself, correctly, at every depth.
mj_gate_inputs_hash() {
  local specs files
  specs="$(mj_gate_inputs "$1" | tr '\n' ' ')"
  [ -n "$specs" ] || { printf ''; return 0; }
  # shellcheck disable=SC2086
  files="$(set -f; cd "$MJ_ROOT" && git ls-files -- $specs 2>/dev/null)"
  [ -n "$files" ] || { printf ''; return 0; }
  # shellcheck disable=SC2086
  ( set -f; cd "$MJ_ROOT" && mj_inputs_hash $files )
}

# ---------------------------------------------------------------- running the gates
# mj_gate_run <all> — run the gates of the CI model and record each as `evidence --gate`
# would (I4268). Without <all>, the gates the executable's plan requires for the active
# task's change set (`gates.completion`, the judge `check` and `finish` read); with it, every
# gate the model declares. Each gate's `runs` command is run from the repository root; a gate
# with no `runs` is named and skipped. Exit 10 when any gate exits non-zero.
mj_gate_run() {
  local all="$1" ids="" id cmd code failed=0 bin share
  mj_gate_model_load || mj_die "$MJ_EX_MISSING" \
    "this repository declares no CI model at .ai/repo/ci/gates.yaml, so there is no gate to run"
  mj_load_current || mj_die "$MJ_EX_MISSING" \
    "no active task ($(mj_rel "$MJ_STATE_DIR")/current.yaml); a gate run is evidence for a task: run majordomus start"
  if [ "$all" = 1 ]; then
    ids="$(mj_gate_ids)"
  else
    # shellcheck source=rust_bin.sh
    . "$MJ_LIB_DIR/rust_bin.sh"
    bin="$(mj_rust_resolve "$MJ_HOME" '' 2>/dev/null)" || bin=""
    command -v jq >/dev/null 2>&1 && [ -x "$bin" ] || mj_die "$MJ_EX_MISSING" \
      "the plan of required gates needs the executable and jq; run every gate with --all"
    share="$(mj_rust_share "$MJ_ROOT")"
    [ -n "$share" ] || { [ -f "$MJ_BIN_DIR/../share/kinds.yaml" ] && share="$MJ_BIN_DIR/../share"; }
    ids="$( [ -z "$share" ] || export MAJORDOMUS_SHARE="$share"
            "$bin" run gates.completion --input '{}' --quiet --format json --repo "$MJ_ROOT" 2>/dev/null \
              | jq -r '.output.gates[]? | select(.required) | .id' 2>/dev/null )"
    [ -n "$ids" ] || { printf 'gates: the change set requires no gate\n'; return 0; }
  fi
  for id in $ids; do
    cmd="$(mj_gate_field "$id" runs)"
    if [ -z "$cmd" ]; then printf '%-24s skipped  (the model names no command for it)\n' "$id"; continue; fi
    code=0; ( cd "$MJ_ROOT" && bash -c "$cmd" ) >/dev/null 2>&1 || code=$?
    mj_gate_record "$id" "$code" "$cmd" "" 0 >/dev/null
    printf '%-24s exit %-3s %s\n' "$id" "$code" "$cmd"
    [ "$code" = 0 ] || failed=1
  done
  [ "$failed" = 0 ] || return "$MJ_EX_CONTRACT"
}

# ---------------------------------------------------------------- gates that run at a stage
# A gate the CI model marks `stage: [pre-commit, pre-push]` is run by the hook of that stage
# whenever the change touches its inputs (I5241). Without this a gate was something only CI
# ran: `finish --check` read recorded runs, and a gate nobody ran stayed "never reported" on
# every push. The two hook lines every adopter already carries are where it runs, so no
# adopter edits a hook to get it: the commit hook's `doctor` (MAJORDOMUS_DOCTOR_CONTEXT=commit)
# runs the pre-commit gates over the staged paths, and the push hook's `finish --check` runs
# the pre-push gates over the commits the push publishes.
#
# Which gates a change selects is the model's own rule and no table of this one: a gate's
# inputs are `mj_gate_inputs` (the pathspecs of its classes, or everything for an `always`
# gate), matched by git itself against the staged paths or the pushed commits, the same
# pathspecs the evidence hash is taken over. Each verdict is recorded as `evidence --gate`
# records it when this checkout has an active task of its own, so `finish --check` reads a
# real run; without one the gate still runs and still refuses, and says it recorded nothing.
#
# A stage gate declares `budget_seconds`, the time a hook may spend on it. A run over it is
# reported with its elapsed time and is never killed: the verdict is the exit status, and a
# budget is a measurement for the person who owns the gate, not a second verdict.

MJ_GATE_STAGES="pre-commit pre-push"

# the gates that declare <stage>, one per line, in the model's order
mj_gate_stage_ids() {
  awk -F= -v want="$1" '
    /^gates\.[0-9]+\.id=/ { split($1, k, "."); id[k[2]] = substr($0, index($0, "=") + 1); n = (k[2] + 1 > n) ? k[2] + 1 : n }
    /^gates\.[0-9]+\.stage\.[0-9]+=/ { split($1, k, "."); if ($2 == want) on[k[2]] = 1 }
    END { for (i = 0; i < n; i++) if (i in on) print id[i] }
  ' "$MJ_GATE_FLAT"
}

# mj_gate_stage_problems — what is wrong with the model's stage declarations, one line each:
# a stage that is neither pre-commit nor pre-push, a stage written as a word instead of a
# list, a stage gate with no command, and a stage gate whose budget is absent or not a
# positive number of seconds. The executable's reader refuses the first two as well
# (src/gates/model.rs, `GateStage`).
mj_gate_stage_problems() {
  local i id word budget
  sed -n 's/^gates\.\([0-9]*\)\.id=.*/\1/p' "$MJ_GATE_FLAT" | while IFS= read -r i; do
    id="$(mj_yget "$MJ_GATE_FLAT" "gates.$i.id")"
    word="$(mj_yget "$MJ_GATE_FLAT" "gates.$i.stage")"
    [ -z "$word" ] || [ "$word" = '[]' ] || { printf 'gate %s: stage is a list of hooks ([pre-commit, pre-push]), not the word %s\n' "$id" "$word"; continue; }
    mj_ylist "$MJ_GATE_FLAT" "gates.$i.stage" | while IFS= read -r word; do
      case " $MJ_GATE_STAGES " in *" $word "*) ;;
        *) printf 'gate %s: stage %s is not a hook that runs gates (%s)\n' "$id" "$word" "$MJ_GATE_STAGES" ;; esac
    done
    [ -n "$(mj_ylist "$MJ_GATE_FLAT" "gates.$i.stage")" ] || continue
    [ -n "$(mj_yget "$MJ_GATE_FLAT" "gates.$i.runs")" ] \
      || printf 'gate %s runs at a stage and declares no command (runs)\n' "$id"
    budget="$(mj_yget "$MJ_GATE_FLAT" "gates.$i.budget_seconds")"
    case "$budget" in
      '') printf 'gate %s runs at a stage and declares no budget_seconds, the time a hook may spend on it\n' "$id" ;;
      0|*[!0-9]*) printf 'gate %s: budget_seconds is a positive number of seconds, not %s\n' "$id" "$budget" ;;
    esac
  done
}

# mj_gate_stage_touched <stage> <commits> <gate> — does the change touch the gate's inputs?
# pre-commit reads the index; pre-push reads each pushed commit against its first parent
# (the root commit against the empty tree). git matches the pathspecs, with globbing off in
# this shell for the reason mj_gate_inputs_hash gives.
mj_gate_stage_touched() {
  local stage="$1" commits="$2" specs
  specs="$(mj_gate_inputs "$3" | tr '\n' ' ')"
  [ -n "$specs" ] || return 1
  if [ "$stage" = pre-commit ]; then
    # shellcheck disable=SC2086
    [ -n "$(set -f; cd "$MJ_ROOT" && git diff --cached --name-only -- $specs 2>/dev/null | head -n 1)" ]
  else
    [ -n "$commits" ] || return 1
    # shellcheck disable=SC2086
    [ -n "$(set -f; cd "$MJ_ROOT" && printf '%s\n' $commits \
            | git diff-tree --stdin -r --root --name-only --no-commit-id -- $specs 2>/dev/null | head -n 1)" ]
  fi
}

# mj_gate_stage_commits <given> <pushed> — the commits a push publishes: the ones the hook
# named (MAJORDOMUS_PUSHED or --pushed, "" for none), else every commit of HEAD no remote
# branch holds yet.
mj_gate_stage_commits() {
  if [ "$1" = 1 ]; then printf '%s' "$2"; return 0; fi
  ( cd "$MJ_ROOT" && git rev-list HEAD --not --remotes 2>/dev/null | tr '\n' ' ' )
}

# mj_gate_stage_run <stage> [<commits>] — run every gate of <stage> the change touches and
# report each as a finding (OK, FAIL, and WARN for a budget overrun), so the caller's exit
# carries the verdict. Silent when the repository declares no model or no gate at <stage>.
mj_gate_stage_run() {
  local stage="$1" commits="${2:-}" ids id cmd budget code t0 secs log recorded rec_note
  [ -f "$MJ_ROOT/.ai/repo/ci/gates.yaml" ] || return 0
  mj_gate_model_load || {
    mj_warn stage-gate "$stage" "the CI model at .ai/repo/ci/gates.yaml is not readable, so no gate of this stage can be run" ".ai/repo/ci/gates.yaml"
    return 0; }
  ids="$(mj_gate_stage_ids "$stage")"
  [ -n "$ids" ] || return 0
  # recorded only under this checkout's own active task, as `evidence --gate` would be
  recorded=0
  if mj_load_current 2>/dev/null && [ "$(mj_cur outcome)" = active ] && ! mj_task_is_foreign; then recorded=1; fi
  for id in $ids; do
    if ! mj_gate_stage_touched "$stage" "$commits" "$id"; then
      mj_info stage-gate "$id" "$stage: the change touches none of its inputs" "majordomus evidence --run-gates --stage $stage"
      continue
    fi
    cmd="$(mj_gate_field "$id" runs)"
    if [ -z "$cmd" ]; then
      mj_fail stage-gate "$id" "$stage: the CI model runs it at this stage and declares no command" ".ai/repo/ci/gates.yaml"
      continue
    fi
    budget="$(mj_gate_field "$id" budget_seconds)"
    log="$(mktemp "${TMPDIR:-/tmp}/mj.stage.XXXXXX")"
    t0="$(mj_ms)"; code=0
    ( cd "$MJ_ROOT" && bash -c "$cmd" ) >"$log" 2>&1 </dev/null || code=$?
    secs=$(( ($(mj_ms) - t0 + 999) / 1000 ))
    rec_note="not recorded: no active task of this checkout"
    if [ "$recorded" = 1 ]; then
      if ( mj_gate_record "$id" "$code" "$cmd" "" 0 ) >/dev/null 2>&1; then rec_note="recorded as gate evidence"
      else rec_note="not recorded: evidence --gate refused it"; fi
    fi
    if [ "$code" = 0 ]; then
      mj_ok stage-gate "$id" "$stage: passed in ${secs}s; $rec_note"
    else
      mj_fail stage-gate "$id" "$stage: exit $code after ${secs}s; $rec_note" "$cmd"
      [ "$MJ_JSON" = 1 ] || tail -n 20 "$log" | sed 's/^/    | /' >&2
    fi
    case "$budget" in ''|0|*[!0-9]*) ;;
      *) [ "$secs" -le "$budget" ] || mj_warn stage-gate "$id" \
           "$stage: took ${secs}s, over its budget of ${budget}s (budget_seconds); the verdict stands, the budget is the gate owner's to meet or raise" ".ai/repo/ci/gates.yaml" ;;
    esac
    rm -f "$log"
  done
}

# mj_gate_stage_doctor — doctor's reading of the stage declarations: each problem is a
# failure, and a model whose stages are sound says how many gates run at each hook.
mj_gate_stage_doctor() {
  [ -f "$MJ_ROOT/.ai/repo/ci/gates.yaml" ] && mj_gate_model_load || return 0
  local problems s n summary=""
  problems="$(mj_gate_stage_problems)"
  if [ -n "$problems" ]; then
    # read in this shell, not a pipe's: a failure counted in a subshell is never counted
    while IFS= read -r s; do
      mj_fail stage-gate ".ai/repo/ci/gates.yaml" "$s" "docs/CI.md#gates-that-run-at-a-stage"
    done <<< "$problems"
    return 0
  fi
  for s in $MJ_GATE_STAGES; do
    n="$(mj_gate_stage_ids "$s" | sed '/^$/d' | wc -l | tr -d ' ')"
    [ "$n" = 0 ] || summary="$summary $s=$n"
  done
  [ -z "$summary" ] || mj_ok stage-gate ".ai/repo/ci/gates.yaml" "gates run by the hooks:$summary"
}

# ---------------------------------------------------------------- recording a run
# Called from `evidence --gate`. The option shape is `evidence`'s because a gate run is
# evidence: the verb a worker reaches for is the same, and adding a second command for the
# same act would be a second place to look.
mj_gate_record() {
  local gate="$1" exit_code="$2" command="$3" result="$4" json="$5"
  mj_gate_model_load || mj_die "$MJ_EX_MISSING" \
    "this repository declares no CI model at .ai/repo/ci/gates.yaml, so no gate can be recorded"
  mj_gate_known "$gate" || mj_die "$MJ_EX_USAGE" \
    "no gate '$gate' in .ai/repo/ci/gates.yaml; it declares: $(mj_gate_ids | tr '\n' ' ')"
  case "$exit_code" in
    ''|*[!0-9]*) mj_die "$MJ_EX_USAGE" "--exit takes the gate's exit status as a number, not '$exit_code'" ;;
  esac
  mj_load_current || mj_die "$MJ_EX_MISSING" \
    "no active task ($(mj_rel "$MJ_STATE_DIR")/current.yaml); run: majordomus start"
  local task ih extra again="evidence --gate $gate --exit $exit_code"
  # A gate verdict is filed under the caller's task and never under the one another open
  # episode opened (ADR 0164); the check and its refusal are evidence's, which sourced this.
  [ -n "$command" ] && again="$again --command \"$command\""
  mj_task_attribution_or_refuse "$again"
  task="$(mj_cur id)"
  ih="$(mj_gate_inputs_hash "$gate")"
  extra="\"task\":\"$task\",\"gate\":\"$gate\",\"exit\":$exit_code,\"inputs_hash\":\"$ih\""
  [ -n "$command" ] && extra="$extra,\"command\":\"$(mj_json_esc "$command")\""
  [ -n "$result" ] && extra="$extra,\"result\":\"$(mj_json_esc "$result")\""
  mj_ledger_append task.gate "$extra" "$MJ_RECORD_SESSION"
  if [ "$json" = 1 ]; then
    printf '{"task":"%s","gate":"%s","exit":%s,"inputs_hash":"%s"}\n' "$task" "$gate" "$exit_code" "$ih"
  else
    printf 'evidence: gate %s reported exit %s for %s%s\n' "$gate" "$exit_code" "$task" \
      "$([ -n "$ih" ] && printf ' (inputs %s)' "$(printf '%s' "$ih" | cut -c1-12)")"
    [ "$exit_code" = 0 ] || printf \
      '          note: a failing gate refuses the outcome completed until it reports again\n'
  fi
}

# ---------------------------------------------------------------- the validator
# Dispatched by check and finish through project.completion-is-gated.
#
# It asks the executable and does not judge. `run gates.completion` executes the capability
# in this process — no server, no network — and answers the same document the HTTP route,
# the MCP tool and the Cockpit read, which is the whole point: a worker cannot get a
# different verdict by asking a different surface.
#
# What it refuses, and what it only names:
#
#   known failing, stale, blocked   refuses the outcome completed (mj_gate_verdict)
#   unknown                         refuses the outcome completed (mj_gate_unknown)
#   never reported (queued)         named as a debt, refuses nothing
#   no CI model declared at all     nothing to plan, refuses nothing
#   no active task                  nothing to judge, refuses nothing
#
# Unknown is every way the verdict can fail to arrive once a model is declared: the model
# does not parse, the reader is not built, jq is missing, the executable exits non-zero or
# answers nothing, or it answers something this validator cannot read. Each of those used to
# be a skip, and a skip is what `finish` counts as not-a-failure — so a checkout that could
# not judge a single gate finished `completed` exactly like one where every gate passed. The
# message said "unknown, never a pass" and the behaviour was a pass. Completed is a claim
# that the verdict is known; a verdict that could not be read cannot back it.
#
# Never reported stays a named debt and not a refusal. It is a verdict the executable did
# reach — `queued`, distinct from pass — about a gate nobody ran yet, and
# project.never-reported-is-not-green asks that it be recorded and pursued as absence, never
# spoken of as passing; it does not ask for a refusal, and a repository where recording is
# new would otherwise refuse every finish. A repository that declares no CI model at all has
# no gate to be unknown about.
#
# And no outcome other than `completed` is refused, unknown included: a task reporting itself
# blocked is being honest, and refusing that teaches a worker to claim completed instead —
# the rule `mj_obl_verdict` already applies to obligations, applied here for the same reason.
# "completed" is asked of the dispatcher as well as of the outcome: MJ_FINISH_OUTCOME is
# exported, so a `check` run beneath a finish (a --verify-command that runs the suite)
# inherits it, and check reports — it never accepts or refuses an outcome.
mj_gate_claims_completed() {
  [ "${MJ_DOCTRINE_CMD:-}" = finish ] && [ "${MJ_FINISH_OUTCOME:-}" = completed ]
}
mj_gate_verdict() {
  if mj_gate_claims_completed; then mj_doctrine_fail gate "$1" "$2" "$3"
  else mj_doctrine_skip gate "$1" "$2 (not refused: the outcome is not completed)"; fi
}

# mj_gate_unknown <subject> <message> [remediation]
# A verdict that could not be reached: refused for completed, named and skipped otherwise.
mj_gate_unknown() {
  if mj_gate_claims_completed; then
    mj_doctrine_fail gate "$1" "$2; completed needs a verdict that was read" "${3:-}"
  else
    mj_doctrine_skip gate "$1" "$2 (not refused: the outcome is not completed)" "${3:-}"
    MJ_DOCTRINE_SKIPPED=1
  fi
}

mj_validate_completion_gates() {
  local id bin share out rc=0 finishable blocking unverified g

  if ! mj_load_current; then
    mj_doctrine_skip gate "-" "no active task; no change set to plan gates over"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi
  id="$(mj_cur id)"

  # absent is a repository with no gates to be unknown about; present and unreadable is a
  # model whose gates exist and cannot be planned, which is unknown
  if [ ! -f "$MJ_ROOT/.ai/repo/ci/gates.yaml" ]; then
    mj_doctrine_skip gate "$id" "this repository declares no CI model at .ai/repo/ci/gates.yaml; nothing can be planned"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi
  if ! mj_gate_model_load; then
    mj_gate_unknown "$id" "the CI model at .ai/repo/ci/gates.yaml is not readable (it does not parse or is not version 1), so no gate can be planned (unknown, never a pass)" ".ai/repo/ci/gates.yaml"
    return 0
  fi

  # shellcheck source=rust_bin.sh
  . "$MJ_LIB_DIR/rust_bin.sh"
  bin="$(mj_rust_resolve "$MJ_HOME" '' 2>/dev/null)" || bin=""
  if [ ! -x "$bin" ]; then
    mj_gate_unknown "$id" "the gate reader is not built (no executable of this tree's generation answers: ADR 0224), so no gate can be judged here (unknown, never a pass)" "just build"
    return 0
  fi
  if ! command -v jq >/dev/null 2>&1; then
    mj_gate_unknown "$id" "jq is not installed, so the judgement cannot be read here (unknown, never a pass)" "brew install jq"
    return 0
  fi

  # the repository's own distribution when it has one, else the tool's, which is where
  # mj_obligations_load already reads the shipped vocabulary from. A managed repository is
  # not a distribution and carries no share/ of its own.
  share="$(mj_rust_share "$MJ_ROOT")"
  [ -n "$share" ] || { [ -f "$MJ_BIN_DIR/../share/kinds.yaml" ] && share="$MJ_BIN_DIR/../share"; }
  # `run` answers with the execution envelope — the id, the state, the timings — and the
  # capability's own document under `.output`. That envelope is what makes an execution
  # inspectable afterwards, so it is unwrapped here rather than asked for without it.
  # The reader's own exit is kept apart from jq's, so the finding names the status of the
  # executable that failed rather than that of the filter that read its silence.
  out="$( [ -z "$share" ] || export MAJORDOMUS_SHARE="$share"
          "$bin" run gates.completion --input '{}' --quiet --format json --repo "$MJ_ROOT" 2>/dev/null )" || rc=$?
  out="$(printf '%s' "$out" | jq -c '.output // empty' 2>/dev/null)" || out=""
  if [ "$rc" != 0 ] || [ -z "$out" ]; then
    mj_gate_unknown "$id" "the executable could not answer gates.completion (exit $rc), so no gate can be judged here (unknown, never a pass)" "$bin run gates.completion --input '{}' --format json"
    return 0
  fi

  # `has`, not `//`: jq's alternative operator treats `false` as absent, so `.finishable //
  # empty` reads a refusal as an unreadable answer — which would turn every refusal into a
  # skip, silently, in the one place that must not be generous
  finishable="$(printf '%s' "$out" | jq -r 'if has("finishable") then (.finishable | tostring) else empty end' 2>/dev/null)"
  if [ -z "$finishable" ]; then
    mj_gate_unknown "$id" "gates.completion answered something this validator cannot read (unknown, never a pass)" "$bin run gates.completion --input '{}' --format json"
    return 0
  fi
  blocking="$(printf '%s' "$out" | jq -r '(.blocking // [])[]' 2>/dev/null)"
  unverified="$(printf '%s' "$out" | jq -r '(.unverified // [])[]' 2>/dev/null)"

  # what is known to be wrong, one finding per gate, each carrying the gate's own reason
  # and the command that would settle it
  for g in $blocking; do
    mj_gate_verdict "$g" \
      "$(printf '%s' "$out" | jq -r --arg g "$g" '.gates[] | select(.id == $g) | "\(.status): \(.reason)"' 2>/dev/null)" \
      "$(printf '%s' "$out" | jq -r --arg g "$g" '.gates[] | select(.id == $g) | .remediation' 2>/dev/null)"
  done

  # what never reported. Never a pass and never a refusal: a debt, named, with the rule
  # that says why silence is not green.
  if [ -n "$unverified" ]; then
    mj_doctrine_skip gate "$id" \
      "$(printf '%s' "$unverified" | wc -l | tr -d ' ') required gate(s) have never reported: $(printf '%s' "$unverified" | tr '\n' ' ')— never-reported is not green (project.never-reported-is-not-green)" \
      "majordomus evidence --gate <id> --exit <status>"
  fi

  # what the change set implies and the task never promised: reported, never refused here.
  # A declared obligation is `mj_validate_obligations`' to judge; this names the gap between
  # what the paths oblige and what the task said it owes, which nothing else reports.
  local ob
  for ob in $(printf '%s' "$out" | jq -r '(.obligations // [])[] | select(.applicable and (.declared | not)) | .id' 2>/dev/null); do
    mj_doctrine_skip gate "obligation:$ob" \
      "the change implies '$ob' and the task does not declare it: $(printf '%s' "$out" | jq -r --arg o "$ob" '.obligations[] | select(.id == $o) | .reason' 2>/dev/null)" \
      "majordomus start --requires $ob"
  done

  # the done invariant, in one line rather than one a question: what a reader must still
  # settle, each question with the source that would answer it. `check` is read routinely
  # and a block of twenty-odd lines would be scrolled past; the whole set is in the JSON.
  local owing
  owing="$(printf '%s' "$out" | jq -r '[(.questions // [])[] | select(.status != "pass" and .status != "exempt") | "\(.id)=\(.status)"] | join(" ")' 2>/dev/null)"
  [ -z "$owing" ] || mj_doctrine_skip "done" "$id" "the done invariant is not yet answered: $owing" \
    "$bin run gates.completion --input '{}' --format json | jq '.output.questions'"

  if [ -z "$blocking" ] && [ -z "$unverified" ]; then
    mj_doctrine_ok gate "$id" "every gate the change selects has reported over this tree ($(printf '%s' "$out" | jq -r '(.tallies.pass // 0)') passing, $(printf '%s' "$out" | jq -r '(.tallies.exempt // 0)') not applicable)"
  fi
  return 0
}

# ---------------------------------------------------------------- the publication validator
# Dispatched by finish through majordomus.publication-currency.
#
# Every other gate in the model measures a tree, which is why the path classes can select
# it: change the file, run the gate. A gate marked `at-finish: true` measures a deployment —
# which commit the public is being served, and whether it is still on the trunk — and no
# change to any file can make that come out differently. So no class names it, a full plan
# is the only thing that ever asked it, and a full plan runs on a push to master, which is
# before the publication it would judge. `finish` is where the question is worth asking.
#
# Run, not recorded. mj_gate_record hashes the files a gate was run over so the run expires
# when they change; that mechanism cannot hold this verdict, because its subject is not in
# the tree. A publication check from ten minutes ago describes a site that may have been
# superseded since, with every file untouched. There is no hash to expire against, so the
# gate is run live at the moment of the claim.
#
# Three outcomes: 0 passes, 10 refuses, and anything else is a verdict that could not be
# reached — no network, no published branch, no hosting API. That third one used to refuse
# nothing, on the argument that a session on a train is not evidence the site is stale. It is
# not evidence the site is current either, and `completed` is a claim that it is: the third
# outcome now refuses completed too, named with its exit and reason so it is never mistaken
# for exit 10. Silence is not red, and it cannot back a green claim. The honest way out is
# the one every other gate has — finish `partial` or `blocked`, which this validator never
# refuses, or finish `completed` from where the publication can be measured.
mj_validate_publication_currency() {
  local id gates g runs out rc

  if ! mj_load_current; then
    mj_doctrine_skip gate "-" "no active task; nothing claims to be finished"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi
  id="$(mj_cur id)"

  mj_finish_selected || {
    mj_doctrine_skip gate "$id" "not in verification.finish_requires"
    MJ_DOCTRINE_SKIPPED=1; return 0; }

  # An outcome other than completed refuses nothing: a task reporting itself blocked is
  # being honest, and refusing that teaches a worker to claim completed instead.
  if [ "${MJ_FINISH_OUTCOME:-}" != completed ]; then
    mj_doctrine_skip gate "$id" "skipped for outcome ${MJ_FINISH_OUTCOME:-none}"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi

  if [ ! -f "$MJ_ROOT/.ai/repo/ci/gates.yaml" ]; then
    mj_doctrine_skip gate "$id" "this repository declares no CI model at .ai/repo/ci/gates.yaml, so it marks no publication gate"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi
  if ! mj_gate_model_load; then
    mj_doctrine_fail gate "$id" "the CI model at .ai/repo/ci/gates.yaml is not readable, so no publication gate can be found (unknown, never a pass); completed needs a verdict that was read" ".ai/repo/ci/gates.yaml"
    return 0
  fi

  # The model says which gates measure a deployment. Nothing is named here: a repository
  # that publishes nothing marks none, and this requirement then has nothing to run.
  gates="$(sed -n 's/^gates\.\([0-9]*\)\.at-finish=true$/\1/p' "$MJ_GATE_FLAT" \
           | while IFS= read -r i; do mj_yget "$MJ_GATE_FLAT" "gates.$i.id"; printf '\n'; done | sed '/^$/d')"
  if [ -z "$gates" ]; then
    mj_doctrine_skip gate "$id" "no gate in this repository's CI model is marked at-finish, so nothing here measures a publication" "grep -n at-finish .ai/repo/ci/gates.yaml"
    MJ_DOCTRINE_SKIPPED=1; return 0
  fi

  for g in $gates; do
    runs="$(mj_gate_field "$g" runs)"
    if [ -z "$runs" ]; then
      mj_doctrine_fail gate "$g" "the CI model marks it at-finish and declares no command to run it" ".ai/repo/ci/gates.yaml"
      continue
    fi
    # `|| rc=$?` and not `&& rc=0 || rc=$?`: the second form assigns from the wrong
    # command when the assignment itself is the one that succeeded, and this exit status
    # is the whole verdict. The gate is executed as a file, so its own shebang applies —
    # `sh -c "<path>"` execs it, it does not interpret it.
    rc=0; out="$( cd "$MJ_ROOT" && sh -c "$runs" 2>&1 )" || rc=$?
    case "$rc" in
      0)  mj_doctrine_ok gate "$g" "$(printf '%s' "$out" | sed -n '$p' | cut -c1-160)" ;;
      10) mj_doctrine_fail gate "$g" \
            "the published site is not a projection of the trunk: $(printf '%s' "$out" | grep -E '^(FAIL|fail)' | head -n 1 | cut -c1-200)" \
            "$runs" ;;
      *)  mj_doctrine_fail gate "$g" \
            "could not be reached (exit $rc), so the publication is unverified and never a pass; completed needs a verdict that was read: $(printf '%s' "$out" | sed -n '$p' | cut -c1-160)" \
            "$runs" ;;
    esac
  done
  return 0
}
