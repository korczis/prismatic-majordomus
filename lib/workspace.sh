#!/usr/bin/env bash
# workspace — a directory of repositories, read before any work fans out across it (I4803).
#
# `majordomus workspace survey <dir>` answers, for every git repository directly under a
# directory, what a coordinator needs before sending a worker there: how the repository is
# supervised (its layer state), what its primary checkout holds, how many linked worktrees it
# has, which Majordomus task is active in any of them and whose it is, and whether this
# session can reach its origin. Each row names the step that moves the repository on.
#
# It writes nothing, runs no hook and starts no server. Git is asked with optional locks off,
# so not even the index of a checkout is refreshed; the one network call is the origin probe,
# bounded and non-interactive, and `--no-probe` leaves it out.
#
# On 2026-11-25 the state of 22 repositories of one adopter workspace was assembled by a shell
# loop written for the occasion, which missed an active task of another session in one of
# them; that repository was fanned out to an agent anyway. The task lookup below is the part
# that run lacked.

mj_workspace_usage() {
  cat <<'USAGE'
usage: majordomus workspace survey <dir> [--json] [--no-probe]

  Every git repository directly under <dir>, one row each: its layer state (tracked on the
  trunk, tracked only on a branch, personal under info/exclude, present but untracked,
  absent), its trunk and origin, the primary checkout's branch and uncommitted files, its
  linked worktrees, every active Majordomus task in any of its checkouts with the session
  that opened it, whether this session can reach origin, and the next step.

  A linked worktree, and a <repo>-wt/ directory of them, is read with its primary checkout,
  never as a repository of its own. Read-only: nothing is written, no hook runs.

  --json      the rows as majordomus.workspace-survey/v1
  --no-probe  do not ask any origin; every origin reads `unprobed`

  The origin probe is `git ls-remote --exit-code origin HEAD` with GIT_TERMINAL_PROMPT=0 and
  ssh BatchMode, bounded by MAJORDOMUS_PROBE_SECONDS (default 15) per repository.
USAGE
}

mj_cmd_workspace() {
  local sub="${1:-}"
  case "$sub" in
    survey) shift; mj_workspace_survey "$@" ;;
    -h|--help|help) mj_workspace_usage ;;
    "") mj_workspace_usage >&2; exit "$MJ_EX_USAGE" ;;
    *) mj_err "workspace: unknown subcommand '$sub'"; mj_workspace_usage >&2; exit "$MJ_EX_USAGE" ;;
  esac
}

# ---------------------------------------------------------------- reading one repository
# Git, asked so that it writes nothing: no optional lock, so `status` does not refresh the
# index of a checkout someone else is working in.
mj_ws_git() { local d="$1"; shift; GIT_OPTIONAL_LOCKS=0 git -C "$d" "$@"; }

# The trunk: what origin/HEAD names, else a local main or master, else the checked-out branch.
mj_ws_trunk() {
  local d="$1" t
  t="$(mj_ws_git "$d" symbolic-ref -q --short refs/remotes/origin/HEAD 2>/dev/null || true)"
  if [ -n "$t" ]; then printf '%s' "$t"; return 0; fi
  for t in main master; do
    if mj_ws_git "$d" show-ref -q --verify "refs/heads/$t"; then printf '%s' "$t"; return 0; fi
  done
  mj_ws_git "$d" symbolic-ref -q --short HEAD 2>/dev/null || true
}

# The layer state, as "<state>\t<branch>": trunk, branch (with the first branch that tracks
# it), personal, untracked or absent. A tracked layer is read from git objects, so a layer
# committed on a branch the primary checkout is not on is still found.
mj_ws_layer() {
  local d="$1" trunk="$2" ref src
  if [ -n "$trunk" ] && mj_ws_git "$d" cat-file -e "$trunk:.ai/manifest.yaml" 2>/dev/null; then
    printf 'trunk\t'; return 0
  fi
  while IFS= read -r ref; do
    [ -n "$ref" ] || continue
    if mj_ws_git "$d" cat-file -e "$ref:.ai/manifest.yaml" 2>/dev/null; then
      printf 'branch\t%s' "$ref"; return 0
    fi
  done <<REFS
$(mj_ws_git "$d" for-each-ref --count=500 --format='%(refname:short)' refs/heads refs/remotes 2>/dev/null || true)
REFS
  if [ -f "$d/.ai/manifest.yaml" ]; then
    src="$(mj_ws_git "$d" check-ignore -v --no-index .ai/manifest.yaml 2>/dev/null || true)"
    case "$src" in
      *info/exclude:*) printf 'personal\t'; return 0 ;;
    esac
    printf 'untracked\t'; return 0
  fi
  printf 'absent\t'
}

# Every active task of a checkout, as "<id>\t<task>\t<worktree>\t<session>" lines. The
# session is the one task.started names in that checkout's ledger, empty when the ledger
# names none or more than one (as mj_task_opening_session reads it).
mj_ws_tasks() {
  local w cur id task session
  while IFS= read -r w; do
    [ -n "$w" ] || continue
    cur="$w/.ai/local/state/current.yaml"
    [ -f "$cur" ] || continue
    id="$(sed -n 's/^id: *//p' "$cur" | head -n 1)"; id="${id%\"}"; id="${id#\"}"
    [ -n "$id" ] || continue
    task="$(sed -n 's/^task: *//p' "$cur" | head -n 1)"; task="${task%\"}"; task="${task#\"}"
    session=""
    if [ -f "$w/.ai/local/state/ledger.jsonl" ]; then
      session="$(awk -v id="$id" "$MJ_LEDGER_FIELD_AWK"'
        mjfield($0, "event") == "task.started" && mjfield($0, "task_id") == id {
          n++; s = mjfield($0, "session") }
        END { if (n == 1 && s != "") print s }' "$w/.ai/local/state/ledger.jsonl")"
    fi
    printf '%s\t%s\t%s\t%s\n' "$id" "$task" "$w" "$session"
  done
}

# Whether this session can reach origin, without asking anybody anything: "reachable",
# "unreachable\t<reason>", "none" (no origin) or "unprobed". Non-interactive (no terminal
# prompt, ssh in batch mode, keeping whatever ssh command the repository configures, so no
# other key is tried) and bounded; `--exit-code` answering 2 means the remote has no HEAD,
# which is still a remote that answered.
mj_ws_probe() {
  local d="$1" probe="$2" bound="${MAJORDOMUS_PROBE_SECONDS:-15}" err pid ticks=0 rc=0 ssh reason
  mj_ws_git "$d" remote get-url origin >/dev/null 2>&1 || { printf 'none'; return 0; }
  [ "$probe" = 1 ] || { printf 'unprobed'; return 0; }
  case "$bound" in ''|*[!0-9]*) bound=15 ;; esac
  ssh="${GIT_SSH_COMMAND:-$(mj_ws_git "$d" config core.sshCommand 2>/dev/null || echo ssh)}"
  err="$(mktemp "${TMPDIR:-/tmp}/mj.ws.XXXXXX")"
  ( cd "$d" && GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="$ssh -o BatchMode=yes -o ConnectTimeout=$bound" \
      exec git ls-remote --exit-code origin HEAD ) </dev/null >/dev/null 2>"$err" &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$ticks" -ge $((bound * 10)) ]; then
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      rm -f "$err"
      printf 'unreachable\tno answer within %ss' "$bound"; return 0
    fi
    sleep 0.1; ticks=$((ticks + 1))
  done
  wait "$pid" || rc=$?
  reason="$(awk 'NF { print substr($0, 1, 200); exit }' "$err")"
  rm -f "$err"
  case "$rc" in
    0|2) printf 'reachable' ;;
    *) printf 'unreachable\t%s' "${reason:-git ls-remote exited $rc}" ;;
  esac
}

# The step that moves a repository on, from what the row found. Another session's task comes
# first: nothing should be started beside it unasked.
mj_ws_next() { # layer branch dirty origin ntasks
  local layer="$1" lbranch="$2" dirty="$3" origin="$4" ntasks="$5" step
  if [ "$ntasks" -gt 0 ]; then
    printf 'busy: leave it to the session that holds the task, or ask it first (majordomus peers)'
    return 0
  fi
  case "$layer" in
    trunk) step="supervised: new work starts in a worktree of its own (majordomus worktree create <branch>)" ;;
    branch) step="land the branch that carries the layer ($lbranch) on the trunk" ;;
    personal) step="majordomus init --shared, to hand the personal layer to the team" ;;
    untracked) step="commit .ai/ on a branch (majordomus init --extend adds what it lacks), or majordomus init --personal to cover it" ;;
    *) if [ "$dirty" -gt 0 ]; then
         step="majordomus init on a branch in a worktree of its own: the primary checkout holds $dirty uncommitted file(s)"
       else
         step="majordomus init"
       fi ;;
  esac
  case "$origin" in
    unreachable*) step="$step; a push from here is the owner's (origin unreachable from this session)" ;;
  esac
  printf '%s' "$step"
}

mj_ws_layer_text() {
  case "$1" in
    trunk) printf 'tracked on the trunk' ;;
    branch) printf 'tracked only on a branch (%s)' "$2" ;;
    personal) printf 'personal (covered by info/exclude)' ;;
    untracked) printf 'present but untracked' ;;
    *) printf 'absent' ;;
  esac
}

# ---------------------------------------------------------------- the survey
mj_workspace_survey() {
  local dir="" probe=1 a
  while [ $# -gt 0 ]; do
    case "$1" in
      --json) MJ_JSON=1; shift ;;
      --no-probe) probe=0; shift ;;
      -h|--help) mj_workspace_usage; return 0 ;;
      -*) mj_err "workspace survey: unknown option $1"; mj_workspace_usage >&2; exit "$MJ_EX_USAGE" ;;
      *) [ -z "$dir" ] || { mj_err "workspace survey: one directory only"; exit "$MJ_EX_USAGE"; }
         dir="$1"; shift ;;
    esac
  done
  [ -n "$dir" ] || { mj_err "workspace survey: name the directory to survey"; mj_workspace_usage >&2; exit "$MJ_EX_USAGE"; }
  [ -d "$dir" ] || mj_die "$MJ_EX_MISSING" "workspace survey: $dir is not a directory"
  dir="$(cd "$dir" && pwd -P)"
  # A caller's hook environment must not redirect git into another repository.
  unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_PREFIX

  local rows=0 d name top gd common trunk remote branch dirty wts layer lstate lbranch origin ostate oreason
  local tasks ntasks next first=1 tid ttask twt tsess tjson
  [ "${MJ_JSON:-0}" = 1 ] && printf '{"schema":"majordomus.workspace-survey/v1","directory":"%s","repositories":[' "$(mj_json_esc "$dir")"
  for d in "$dir"/*/; do
    [ -d "$d" ] || continue
    d="${d%/}"; name="$(basename "$d")"
    # only a checkout whose top is this directory: a plain folder inside an enclosing
    # repository is not a repository of its own
    top="$(mj_ws_git "$d" rev-parse --show-toplevel 2>/dev/null || true)"
    [ -n "$top" ] && [ "$(cd "$top" && pwd -P)" = "$(cd "$d" && pwd -P)" ] || continue
    # a linked worktree is read with its primary checkout
    gd="$(cd "$d" && cd "$(mj_ws_git "$d" rev-parse --git-dir)" && pwd -P)"
    common="$(cd "$d" && cd "$(mj_ws_git "$d" rev-parse --git-common-dir)" && pwd -P)"
    [ "$gd" = "$common" ] || continue
    rows=$((rows + 1))
    trunk="$(mj_ws_trunk "$d")"
    remote="$(mj_ws_git "$d" remote get-url origin 2>/dev/null || true)"
    branch="$(mj_ws_git "$d" symbolic-ref -q --short HEAD 2>/dev/null || echo '(detached)')"
    dirty="$(mj_ws_git "$d" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
    wts="$(mj_ws_git "$d" worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p')"
    a="$(printf '%s\n' "$wts" | grep -c . || true)"; a=$((a > 0 ? a - 1 : 0))
    layer="$(mj_ws_layer "$d" "$trunk")"; lstate="${layer%%	*}"; lbranch="${layer#*	}"
    origin="$(mj_ws_probe "$d" "$probe")"; ostate="${origin%%	*}"; oreason=""
    [ "$ostate" = "$origin" ] || oreason="${origin#*	}"
    tasks="$(printf '%s\n' "$wts" | mj_ws_tasks)"
    ntasks="$(printf '%s' "$tasks" | grep -c . || true)"
    next="$(mj_ws_next "$lstate" "$lbranch" "$dirty" "$ostate" "$ntasks")"

    if [ "${MJ_JSON:-0}" = 1 ]; then
      [ "$first" = 1 ] || printf ','; first=0
      tjson=""
      while IFS="	" read -r tid ttask twt tsess; do
        [ -n "$tid" ] || continue
        [ -z "$tjson" ] || tjson="$tjson,"
        tjson="$tjson$(printf '{"id":"%s","task":"%s","worktree":"%s","session":%s}' \
          "$(mj_json_esc "$tid")" "$(mj_json_esc "$ttask")" "$(mj_json_esc "$twt")" \
          "$([ -n "$tsess" ] && printf '"%s"' "$(mj_json_esc "$tsess")" || printf null)")"
      done <<TASKS
$tasks
TASKS
      printf '{"name":"%s","path":"%s","layer":{"state":"%s","branch":%s},"trunk":"%s","remote":%s,' \
        "$(mj_json_esc "$name")" "$(mj_json_esc "$d")" "$lstate" \
        "$([ -n "$lbranch" ] && printf '"%s"' "$(mj_json_esc "$lbranch")" || printf null)" \
        "$(mj_json_esc "$trunk")" "$([ -n "$remote" ] && printf '"%s"' "$(mj_json_esc "$remote")" || printf null)"
      printf '"branch":"%s","dirty":%s,"worktrees":%s,"origin":{"state":"%s","reason":%s},"tasks":[%s],"next":"%s"}' \
        "$(mj_json_esc "$branch")" "$dirty" "$a" "$ostate" \
        "$([ -n "$oreason" ] && printf '"%s"' "$(mj_json_esc "$oreason")" || printf null)" \
        "$tjson" "$(mj_json_esc "$next")"
    else
      printf '%s\n' "$name"
      printf '  layer: %s\n' "$(mj_ws_layer_text "$lstate" "$lbranch")"
      printf '  trunk: %s%s\n' "${trunk:-(none)}" "$([ -n "$remote" ] && printf ', origin %s' "$remote" || printf ', no remote')"
      printf '  primary: branch %s, %s uncommitted file(s), %s linked worktree(s)\n' "$branch" "$dirty" "$a"
      case "$ostate" in
        unreachable) printf '  origin: unreachable (%s)\n' "$oreason" ;;
        *) printf '  origin: %s\n' "$ostate" ;;
      esac
      while IFS="	" read -r tid ttask twt tsess; do
        [ -n "$tid" ] || continue
        printf "  task: %s ('%s') active in %s, opened by %s\n" "$tid" "$ttask" "$twt" \
          "$([ -n "$tsess" ] && printf 'session %s' "$tsess" || printf 'a session the ledger does not name')"
      done <<TASKS
$tasks
TASKS
      printf '  next: %s\n' "$next"
    fi
  done
  if [ "${MJ_JSON:-0}" = 1 ]; then
    printf '],"count":%s}\n' "$rows"
  else
    printf 'workspace %s: %s repositor%s\n' "$dir" "$rows" "$([ "$rows" = 1 ] && printf y || printf ies)"
  fi
}
