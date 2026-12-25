#!/usr/bin/env bash
# shellcheck disable=SC2034  # MJ_DOCTRINE_SKIPPED is read by the dispatcher in doctrine.sh
# plan — the milestone and issue model: validate it, read it, and move an issue through it.
#
# Every subcommand reads the model lib/project.sh builds and lib/project.awk derives.
# None of them computes a status, a wave or a ready set of its own; that is the whole
# point of having one engine. The four writing subcommands (start, verify, evidence,
# done) write one lifecycle marker each into the issue's own file and nothing else.

# shellcheck source=project.sh
. "$MJ_LIB_DIR/project.sh"

mj_plan_usage() {
  cat <<'H'
usage: majordomus plan <subcommand> [options]

READ
  validate             schemas, references, the DAG, and status consistency   (read-only)
  status               milestone progress and the next executable issue       (read-only)
  list                 one line per issue: id, status, wave, milestone, title (read-only)
  show <id>            the full record of one milestone or issue              (read-only)
  roadmap              milestones in derived order, with now and next         (read-only)
  rgraph               the milestone dependency graph as Mermaid                (read-only)
  ready                issues whose dependencies are all satisfied            (read-only)
  blocked              issues waiting on a dependency, and on which one       (read-only)
  waves                topological execution waves, derived from the graph    (read-only)
  graph                the dependency DAG as Mermaid                          (read-only)
  next                 the one issue a worker should take now                 (read-only)
  body <id>            the provider-neutral projection body for one record    (read-only)
  delivery [<id>]      how far each issue's work has travelled: none, branch, pr_open,
                       merged, released, deployed, each with what proved it; answered
                       by the executable (plan.delivery), --at <rev> for a commit (read-only)
  drift [<id>]         where the stamps contradict the delivered work: merged_not_recorded,
                       active_without_work, done_without_trace, each with its proof;
                       answered by the executable (plan.drift); --gate head|trunk judges
                       it against .ai/repo/ci/plan.yaml's window (read-only)
  ids                  every record id of the tree by the one id grammar, with its kind
                       and whether it has the shape; --named-by --title <t> --branch <b>
                       answers which ids a text names; answered by the executable
                       (plan.ids) (read-only)

WRITE (one lifecycle marker each, into the issue's own file)
  start <id>           record that execution began
  verify <id>          record that implementation is complete, evidence pending
  evidence <id>        attach one piece of evidence to an issue or a milestone
  done <id>            record completion; refuses while required evidence is missing

options:
  --json               machine-readable output (read-only subcommands)
  --milestone <id>     restrict list, ready, blocked, waves and graph to one milestone
  --covers <token>     evidence: which evidence_required entry this satisfies
  --type <kind>        evidence: test | build | ci | artifact | manual
  --command <cmd>      evidence: the command that produced it
  --result <text>      evidence: what it showed
  --artifact <ref>     evidence: a path, URL or hash
  --commit <rev>       evidence: record this commit instead of HEAD, by its full name;
                       refused (15) unless the trunk's remote-tracking branch reaches it,
                       and when the clone cannot judge (shallow, or no refs/remotes/<remote>/HEAD)

exit codes: 0 ok · 2 usage · 10 the model is invalid or a transition is refused
            12 no canonical project model in this repository · 15 refused
H
}

mj_cmd_plan() {
  local sub="" m="" covers="" etype="" ecmd="" eres="" eart="" ecommit="" enamed=0 ids=""
  [ $# -ge 1 ] || { mj_plan_usage; exit "$MJ_EX_USAGE"; }
  case "$1" in
    --help|-h|help) mj_plan_usage; return 0 ;;
    # Inferred from git, the forge cache and the published release pointer, which is the
    # executable's work (ADR 0166): no awk derivation of it exists to disagree with. Handed
    # over with its arguments unchanged, and with the global options this launcher took.
    delivery|drift|ids)
      sub="$1"; shift
      local -a fwd=()
      [ -z "${MJ_REPO:-}" ] || fwd+=(--repo "$MJ_REPO")
      [ "${MJ_JSON:-0}" != 1 ] || fwd+=(--format json)
      exec "$MJ_BIN_DIR/majordomus-cli" plan "$sub" "${fwd[@]+"${fwd[@]}"}" "$@" ;;
    validate|status|list|show|ready|blocked|waves|graph|next|body|start|verify|evidence|roadmap|rgraph|done) sub="$1"; shift ;;
    *) mj_die "$MJ_EX_USAGE" "plan: unknown subcommand '$1' (see: majordomus plan --help)" ;;
  esac
  while [ $# -gt 0 ]; do case "$1" in
    --help|-h) mj_plan_usage; return 0 ;;
    --milestone) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--milestone needs an id"; m="$2"; shift 2 ;;
    --milestone=*) m="${1#--milestone=}"; shift ;;
    --covers)   [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--covers needs a token"; covers="$2"; shift 2 ;;
    --type)     [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--type needs a kind"; etype="$2"; shift 2 ;;
    --command)  [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--command needs a command"; ecmd="$2"; shift 2 ;;
    --result)   [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--result needs text"; eres="$2"; shift 2 ;;
    --artifact) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--artifact needs a reference"; eart="$2"; shift 2 ;;
    --commit)   [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--commit needs a revision"; ecommit="$2"; enamed=1; shift 2 ;;
    --commit=*) ecommit="${1#--commit=}"; enamed=1; shift ;;
    -*) mj_die "$MJ_EX_USAGE" "plan: unknown option $1" ;;
    *) ids="$ids $1"; shift ;;
  esac; done

  mj_require_installed
  local rc=0; mj_project_load || rc=$?
  case "$rc" in
    1) mj_die "$MJ_EX_MISSING" "no canonical project model here ($(mj_rel "$MJ_PROJECT_DIR")/project.yaml)" ;;
    2) mj_die "$MJ_EX_CONTRACT" "the canonical project model does not parse; see the errors above" ;;
  esac
  ids="${ids# }"

  case "$sub" in
    validate) mj_plan_validate ;;
    status)   mj_plan_status "$m" ;;
    list)     mj_plan_list "$m" ;;
    show)     mj_plan_show "$ids" ;;
    ready)    mj_plan_state_list READY "$m" ;;
    blocked)  mj_plan_state_list BLOCKED "$m" ;;
    waves)    mj_plan_waves "$m" ;;
    graph)    mj_project_mermaid "$m" ;;
    roadmap)  mj_plan_roadmap ;;
    rgraph)   mj_project_roadmap_mermaid ;;
    next)     mj_plan_next "$m" ;;
    body)     mj_plan_body "$ids" ;;
    start)    mj_plan_transition "$ids" start ;;
    verify)   mj_plan_transition "$ids" verify ;;
    done)     mj_plan_transition "$ids" "done" ;;
    evidence) mj_plan_evidence "$ids" "$covers" "$etype" "$ecmd" "$eres" "$eart" "$enamed" "$ecommit" ;;
  esac
}

# ---------------------------------------------------------------- roadmap
# The roadmap is a projection over the milestone graph, in derived order. Nothing here is
# authored: the sequence comes from the dependency ranks, the status from the issues and the
# gate, and "now" and "next" from the first unblocked milestones in that sequence, and the
# release each one shipped in from the release records (mj_pj_m_released_in), never typed.
mj_plan_roadmap() {
  local id st ver ttl now="" nxt="" blk
  if [ "$MJ_JSON" = 1 ]; then
    # only a DONE milestone can have been released, so only those ask git anything
    for id in $(awk -F'\t' '$1 == "M" && $3 == "DONE" { print $2 }' "$MJ_PJ/model.tsv"); do
      printf '%s\t%s\n' "$id" "$(mj_pj_m_released_in "$id")"
    done > "$MJ_PJ/released.tsv"
    awk -F'\t' '
      function esc(x) { gsub(/\\/, "\\\\", x); gsub(/"/, "\\\"", x); return x }
      function lst(x,   n, a, i, o) {
        if (x == "") return "[]"
        n = split(x, a, ","); o = ""
        for (i = 1; i <= n; i++) o = o (i > 1 ? "," : "") "\"" esc(a[i]) "\""
        return "[" o "]"
      }
      # total and required are the denominators; everything else is a status the engine
      # declared, kept under by_status so a reader can loop the statuses without having to
      # know which keys are not one.
      function counts(x,   n, a, i, kv, o, t, r) {
        n = split(x, a, ","); o = ""
        for (i = 1; i <= n; i++) {
          split(a[i], kv, "=")
          if (kv[1] == "total") { t = kv[2] + 0; continue }
          if (kv[1] == "required") { r = kv[2] + 0; continue }
          o = o (o == "" ? "" : ",") "\"" kv[1] "\":" (kv[2] + 0)
        }
        return "{\"total\":" t ",\"required\":" r ",\"by_status\":{" o "}}"
      }
      FILENAME ~ /released\.tsv$/ { rel[$1] = $2; next }
      $1 == "M" { r[++n] = $10 + 0 "\t" $4 + 0 "\t" $0 }
      END {
        for (i = 1; i < n; i++) for (j = i + 1; j <= n; j++) {
          split(r[i], x, "\t"); split(r[j], y, "\t")
          if (x[1] > y[1] || (x[1] == y[1] && x[2] > y[2])) { t = r[i]; r[i] = r[j]; r[j] = t }
        }
        printf "{\"schema\":1,\"milestones\":["
        for (i = 1; i <= n; i++) {
          sub(/^[^\t]*\t[^\t]*\t/, "", r[i]); split(r[i], f, "\t")
          printf "%s{\"id\":\"%s\",\"released_in\":\"%s\",\"title\":\"%s\",\"status\":\"%s\",\"rank\":%d,\"order\":%d,\"issues\":%s,\"depends_on\":%s,\"blocked_by\":%s,\"dependents\":%s,\"claims\":%s}", \
            (i > 1 ? "," : ""), esc(f[2]), esc((f[2] in rel) ? rel[f[2]] : "unreleased"), esc(f[6]), esc(f[3]), f[10], f[4], \
            counts(f[8]), lst(f[11]), lst(f[12]), lst(f[13]), lst(f[14])
        }
        printf "]}\n"
      }' "$MJ_PJ/released.tsv" "$MJ_PJ/model.tsv"
    return 0
  fi
  printf 'RELEASED    STATUS      MILESTONE                     TITLE\n'
  for id in $(mj_pj_roadmap); do
    st="$(mj_pj_m_status "$id")"; ver="$(mj_pj_m_released_in "$id")"; ttl="$(mj_pj_m_title "$id")"
    [ "$ver" = unreleased ] && ver="-"
    printf '%-11s %-11s %-29s %s\n' "$ver" "$st" "$id" "$ttl"
  done
  for id in $(mj_pj_roadmap); do
    st="$(mj_pj_m_status "$id")"
    case "$st" in DONE|CANCELLED|SUPERSEDED) continue ;; esac
    if [ -z "$(mj_pj_m_blocked "$id")" ] && [ -z "$now" ]; then now="$id"; continue; fi
    [ -z "$nxt" ] && nxt="$id"
  done
  printf '\n'
  [ -n "$now" ] && printf 'now:  %s — %s\n' "$now" "$(mj_pj_m_title "$now")"
  if [ -n "$nxt" ]; then
    blk="$(mj_pj_m_blocked "$nxt")"
    printf 'next: %s — %s%s\n' "$nxt" "$(mj_pj_m_title "$nxt")" \
      "$([ -n "$blk" ] && printf ' (blocked by %s)' "$blk")"
  fi
  return 0
}

# ---------------------------------------------------------------- validate
mj_plan_validate() {
  local unk line lvl code subj msg fails=0
  unk="$(mj_project_unknown_keys || true)"
  if [ -n "$unk" ]; then
    printf '%s\n' "$unk" | while read -r rec keys; do
      # a typed milestone version is the one unknown key with a known replacement
      case " $keys " in
        *" version "*) mj_pj_is_milestone "$rec" \
          && keys="$keys (a milestone's release is inferred as released_in from the release records, never typed; ADR 0166)" ;;
      esac
      mj_fail schema "$rec" "unknown keys: $keys" "majordomus plan validate"
    done
    fails=1
  fi
  # The id grammar is declared once (I2901): the executable lists every record file with
  # its kind and whether its id has the shape, and an issue without it is refused here by
  # name. No pattern is spelled in this file; an unreadable answer is a failure, never a pass.
  local ids rec_id
  if ids="$("$MJ_BIN_DIR/majordomus-cli" plan ids --repo "$MJ_ROOT" 2>/dev/null)"; then
    while IFS= read -r rec_id; do
      [ -n "$rec_id" ] || continue
      mj_fail id_grammar "$rec_id" "the id is not a capital letter followed by three or more digits (the issue schema's id pattern; majordomus plan ids lists every id)" "majordomus plan ids"
      fails=1
    done <<EOF
$(printf '%s\n' "$ids" | awk -F'\t' '$2 == "issue" && $3 == "unshaped" { print $1 }')
EOF
  else
    mj_fail id_grammar "$(mj_rel "$MJ_PROJECT_DIR")" "the record ids could not be read (majordomus plan ids failed), so the id grammar was not checked" "majordomus plan ids"
    fails=1
  fi
  mj_pj_findings | while IFS="$MJ_TAB" read -r _ lvl code subj msg; do
    case "$lvl" in
      FAIL) mj_fail "$code" "$subj" "$msg" "majordomus plan show $subj" ;;
      *)    mj_warn "$code" "$subj" "$msg" "majordomus plan show $subj" ;;
    esac
  done
  local nf nw ni nm
  nf="$(mj_pj_fail_count)"; nw="$(mj_pj_warn_count)"
  ni="$(mj_pj_issue_ids | wc -l | tr -d ' ')"; nm="$(mj_pj_milestone_ids | wc -l | tr -d ' ')"
  if [ "$MJ_JSON" = 1 ]; then
    printf '{"milestones":%s,"issues":%s,"failures":%s,"warnings":%s,"schema_errors":%s}\n' \
      "$nm" "$ni" "$nf" "$nw" "$fails"
  else
    printf 'plan validate: %s milestone(s), %s issue(s), %s failure(s), %s warning(s)\n' "$nm" "$ni" "$nf" "$nw"
  fi
  { [ "$nf" = 0 ] && [ "$fails" = 0 ]; } || exit "$MJ_EX_CONTRACT"
}

# ---------------------------------------------------------------- status
mj_plan_status() {
  local only="${1:-}" id row active nxt cj
  active="$(mj_pj_active)"
  if [ "$MJ_JSON" = 1 ]; then
    # the vocabulary travels with the counts: a reader of this output never has to know
    # which statuses exist, and a status added to the engine appears here by existing
    printf '{"active_milestone":"%s","next_ready":"%s","statuses":[%s],"milestones":[' \
      "$active" "$(mj_pj_next_ready "$active")" \
      "$(mj_pj_statuses issue | tr ' ' '\n' | awk '{ printf "%s\"%s\"", (NR > 1 ? "," : ""), $0 }')"
    local first=1
    mj_pj_milestone_ids | while read -r id; do
      [ -n "$only" ] && [ "$id" != "$only" ] && continue
      [ "$first" = 1 ] || printf ','; first=0
      # counts are emitted as the engine keyed them: total, required, then one entry per
      # declared status. Nothing here names a status, so a new one appears by existing.
      # The substitution is assigned before it is printed: bash 3.2 brace-expands a
      # `$(...)` used as a word when the program inside carries `{a,b}`, and this awk
      # template does; an assignment is never brace-expanded.
      cj="$(mj_pj_m_counts "$id" | awk -F, '
           function emit(x,   kv) { split(x, kv, "="); return "\"" kv[1] "\":" (kv[2] + 0) }
           { t = ""; r = ""; o = ""
             for (i = 1; i <= NF; i++) {
               split($i, kv, "=")
               if (kv[1] == "total") { t = kv[2] + 0 } else if (kv[1] == "required") { r = kv[2] + 0 }
               else o = o (o == "" ? "" : ",") emit($i) }
             printf "{\"total\":%d,\"required\":%d,\"by_status\":{%s}}", t, r, o }')"
      printf '{"id":"%s","status":"%s","title":"%s","counts":%s}' \
        "$id" "$(mj_pj_m_status "$id")" "$(mj_json_esc "$(mj_pj_m_title "$id")")" "$cj"
    done
    printf ']}\n'
    return 0
  fi
  printf '%-6s %-8s %-5s %s\n' ID STATUS DONE TITLE
  mj_pj_milestone_ids | while read -r id; do
    [ -n "$only" ] && [ "$id" != "$only" ] && continue
    printf '%-6s %-8s %2s/%-2s %s\n' "$id" "$(mj_pj_m_status "$id")" \
      "$(mj_pj_m_count "$id" DONE)" "$(mj_pj_m_count "$id" required)" "$(mj_pj_m_title "$id")"
  done
  printf '\nactive milestone: %s\n' "${active:-none}"
  nxt="$(mj_pj_next_ready "$active")"
  if [ -n "$nxt" ]; then printf 'next ready issue: %s — %s\n' "$nxt" "$(mj_pj_i_title "$nxt")"
  else printf 'next ready issue: none — run: majordomus plan blocked\n'; fi
}

# ---------------------------------------------------------------- list / states
mj_plan_list() {
  local only="${1:-}" id row
  if [ "$MJ_JSON" = 1 ]; then mj_plan_issues_json "$only"; return 0; fi
  printf '%-7s %-9s %-4s %-6s %s\n' ID STATUS WAVE MSTONE TITLE
  mj_pj_issue_ids | while read -r id; do
    row="$(mj_pj_row I "$id")"
    [ -n "$only" ] && [ "$(printf '%s' "$row" | cut -f3)" != "$only" ] && continue
    printf '%-7s %-9s %-4s %-6s %s\n' "$id" "$(printf '%s' "$row" | cut -f4)" \
      "$(printf '%s' "$row" | cut -f5)" "$(printf '%s' "$row" | cut -f3)" "$(printf '%s' "$row" | cut -f9)"
  done
}
mj_plan_issues_json() {
  local only="${1:-}" first=1 id row
  printf '{"issues":['
  mj_pj_issue_ids | while read -r id; do
    row="$(mj_pj_row I "$id")"
    [ -n "$only" ] && [ "$(printf '%s' "$row" | cut -f3)" != "$only" ] && continue
    [ "$first" = 1 ] || printf ','; first=0
    printf '{"id":"%s","milestone":"%s","status":"%s","wave":%s,"priority":"%s","title":"%s","depends_on":"%s","blocked_by":"%s"}' \
      "$id" "$(printf '%s' "$row" | cut -f3)" "$(printf '%s' "$row" | cut -f4)" "$(printf '%s' "$row" | cut -f5)" \
      "$(printf '%s' "$row" | cut -f6)" "$(mj_json_esc "$(printf '%s' "$row" | cut -f9)")" \
      "$(printf '%s' "$row" | cut -f11)" "$(printf '%s' "$row" | cut -f12)"
  done
  printf ']}\n'
}
mj_plan_state_list() {
  local want="$1" only="${2:-}" id n=0
  for id in $(mj_pj_in_state "$want" "$only"); do
    n=$((n + 1))
    if [ "$want" = BLOCKED ]; then
      printf '%-7s %-4s %s\n    waiting on: %s\n' "$id" "w$(mj_pj_i_wave "$id")" "$(mj_pj_i_title "$id")" "$(mj_pj_i_blocked "$id")"
    else
      printf '%-7s %-4s %s\n    scope: %s\n' "$id" "w$(mj_pj_i_wave "$id")" "$(mj_pj_i_title "$id")" "$(mj_pj_i_scope "$id")"
    fi
  done
  [ "$n" = 0 ] && printf 'no %s issue%s\n' "$(printf '%s' "$want" | tr 'A-Z' 'a-z')" "${only:+ in $only}"
  return 0
}

# ---------------------------------------------------------------- waves
# Two issues share a wave when the graph allows them to run at the same time. That is a
# necessary condition, not a sufficient one: overlapping scope serialises them, and the
# overlap is reported here rather than left for two workers to discover in a conflict.
mj_plan_waves() {
  local only="${1:-}" w line id st keep
  mj_pj_rows W | while IFS="$MJ_TAB" read -r _ w line; do
    keep=""
    for id in $line; do
      [ -n "$only" ] && [ "$(mj_pj_col I "$id" 3)" != "$only" ] && continue
      keep="$keep $id"
    done
    [ -n "$keep" ] || continue
    printf 'Wave %s\n' "$w"
    for id in $keep; do
      st="$(mj_pj_i_status "$id")"
      printf '  %-7s %-9s %s\n' "$id" "$st" "$(mj_pj_i_title "$id")"
    done
  done
  local conflicts
  conflicts="$(mj_pj_findings | awk -F'\t' '$3=="scope_conflict"')"
  if [ -n "$conflicts" ]; then
    printf '\nserialised by scope overlap:\n'
    printf '%s\n' "$conflicts" | while IFS="$MJ_TAB" read -r _ _ _ subj msg; do
      printf '  %s %s\n' "$subj" "$msg"
    done
  fi
}

mj_plan_next() {
  local nxt; nxt="$(mj_pj_next_ready "${1:-$(mj_pj_active)}")"
  [ -n "$nxt" ] || { printf 'no ready issue; run: majordomus plan blocked\n'; return 0; }
  if [ "$MJ_JSON" = 1 ]; then
    printf '{"id":"%s","title":"%s","milestone":"%s","wave":%s}\n' "$nxt" \
      "$(mj_json_esc "$(mj_pj_i_title "$nxt")")" "$(mj_pj_col I "$nxt" 3)" "$(mj_pj_i_wave "$nxt")"
    return 0
  fi
  printf '%s — %s\n' "$nxt" "$(mj_pj_i_title "$nxt")"
  printf 'objective: %s\n' "$(mj_pj_get "$nxt" objective)"
  printf 'scope:     %s\n' "$(mj_pj_i_scope "$nxt")"
  printf 'profile:   %s\n' "$(mj_pj_get "$nxt" profile)"
  printf '\nnext: majordomus plan start %s\n' "$nxt"
}

# ---------------------------------------------------------------- show
mj_plan_show() {
  local id="$1" f
  [ -n "$id" ] || mj_die "$MJ_EX_USAGE" "plan show needs an id (see: majordomus plan list)"
  f="$(mj_pj_flat "$id")"
  [ -f "$f" ] || mj_die "$MJ_EX_MISSING" "no milestone or issue '$id'"
  mj_plan_body "$id"
}

# ---------------------------------------------------------------- projection body
# One provider-neutral Markdown rendering of a record. The GitHub adapter posts this,
# the site renders the same fields, `plan show` prints it. There is no second copy.
mj_plan_body() {
  local id="$1" f k
  [ -n "$id" ] || mj_die "$MJ_EX_USAGE" "plan body needs an id"
  f="$(mj_pj_flat "$id")"
  [ -f "$f" ] || mj_die "$MJ_EX_MISSING" "no milestone or issue '$id'"
  if mj_pj_is_milestone "$id"; then mj_plan_body_milestone "$id"; else mj_plan_body_issue "$id"; fi
}

mj_plan_sec() { # heading, flat key (scalar)
  local v; v="$(mj_pj_get "$2" "$3")"
  [ -n "$v" ] || return 0
  printf '## %s\n\n%s\n\n' "$1" "$v"
}
mj_plan_seclist() { # heading, id, list key, bullet prefix, item suffix
  local v line; v="$(mj_pj_list "$2" "$3")"
  [ -n "$v" ] || return 0
  printf '## %s\n\n' "$1"
  printf '%s\n' "$v" | while IFS= read -r line; do printf '%s%s%s\n' "${4:-- }" "$line" "${5:-}"; done
  printf '\n'
}

mj_plan_body_issue() {
  local id="$1" st dep d
  st="$(mj_pj_i_status "$id")"
  printf '# %s — %s\n\n' "$id" "$(mj_pj_i_title "$id")"
  printf '| field | value |\n|---|---|\n'
  printf '| status | **%s** (derived) |\n' "$st"
  printf '| milestone | %s |\n' "$(mj_pj_col I "$id" 3)"
  printf '| wave | %s |\n' "$(mj_pj_i_wave "$id")"
  printf '| priority | %s |\n' "$(mj_pj_get "$id" priority)"
  printf '| profile | %s |\n' "$(mj_pj_get "$id" profile)"
  printf '| parallel safe | %s |\n' "$(mj_pj_col I "$id" 8)"
  printf '| canonical | `%s/issues/%s.yaml` |\n\n' "$(mj_rel "$MJ_PROJECT_DIR")" "$id"
  mj_plan_sec Objective "$id" objective
  mj_plan_sec Why "$id" why
  mj_plan_sec 'Current State' "$id" current_state
  mj_plan_sec 'Desired State' "$id" desired_state
  # what the issue answers to outside the layer, as written: a body without traces is
  # byte-identical to one rendered before the field existed, so no projection drifts
  mj_plan_seclist Traces "$id" traces
  mj_plan_seclist Scope "$id" scope '- `' '`'
  mj_plan_seclist 'Out of Scope' "$id" non_scope
  printf '## Dependencies\n\n'
  dep="$(mj_pj_i_deps "$id")"
  if [ -z "$dep" ]; then
    # A root of the issue graph can still wait: on its milestone, which waits on the
    # milestones it depends on (I4266). Say so rather than call a BLOCKED issue a root.
    local ms mwait
    ms="$(mj_pj_col I "$id" 3)"; mwait="$(mj_pj_col M "$ms" 12)"
    if [ "$st" = BLOCKED ] && [ -n "$mwait" ]; then
      printf 'None in the issue graph. It waits on its milestone %s, which waits on %s.\n\n' "$ms" "$(printf '%s' "$mwait" | sed 's/,/, /g')"
    else
      printf 'None. This issue is a root of the graph.\n\n'
    fi
  else
    for d in $(printf '%s' "$dep" | tr ',' ' '); do
      printf -- '- %s %s — %s\n' "$d" "$(mj_pj_i_status "$d")" "$(mj_pj_i_title "$d")"
    done
    printf '\n'
  fi
  mj_plan_seclist 'Acceptance Criteria' "$id" acceptance_criteria '- [ ] '
  mj_plan_seclist Validation "$id" validation '- `' '`'
  mj_plan_seclist 'Evidence Required' "$id" evidence_required
  mj_plan_evidence_table "$id"
  printf '## Execution Notes\n\nRisk: %s\n\nThis body is generated from the canonical record by `majordomus plan body %s`.\nEdit the YAML, not this text.\n\n' \
    "$(mj_pj_get "$id" risk)" "$id"
  printf '## Completion Report\n\n%s\n' "$(mj_pj_get "$id" completion || true)"
}

mj_plan_body_milestone() {
  local id="$1" row i due
  row="$(mj_pj_row M "$id")"
  printf '# %s — %s\n\n' "$id" "$(mj_pj_m_title "$id")"
  printf '| field | value |\n|---|---|\n'
  printf '| status | **%s** (derived) |\n' "$(printf '%s' "$row" | cut -f3)"
  # Field 8 is the milestone's counts as key=value pairs (total, required, one per status);
  # 11 the milestones it depends on, 12 those it waits on (I4266: read by name, not position).
  local counts kv
  counts="$(printf '%s' "$row" | cut -f8)"
  kv() { printf '%s' "$counts" | tr ',' '\n' | sed -n "s/^$1=//p" | head -n 1; }
  printf '| issues | %s done of %s |\n' "$(kv DONE)" "$(kv total)"
  printf '| ready / blocked / active / verify | %s / %s / %s / %s |\n' \
    "$(kv READY)" "$(kv BLOCKED)" "$(kv ACTIVE)" "$(kv VERIFY)"
  [ -z "$(printf '%s' "$row" | cut -f11)" ] || printf '| depends on | %s |\n' "$(printf '%s' "$row" | cut -f11 | sed 's/,/, /g')"
  [ -z "$(printf '%s' "$row" | cut -f12)" ] || printf '| waits on | %s |\n' "$(printf '%s' "$row" | cut -f12 | sed 's/,/, /g')"
  # a declared date is shown, never read: the status above is derived from evidence alone
  due="$(mj_pj_get "$id" due_on 2>/dev/null || true)"
  [ -z "$due" ] || printf '| due | %s (declared) |\n' "$due"
  printf '| canonical | `%s/milestones/%s.yaml` |\n\n' "$(mj_rel "$MJ_PROJECT_DIR")" "$id"
  mj_plan_sec Problem "$id" problem
  mj_plan_sec Outcome "$id" outcome
  mj_plan_sec 'Current State' "$id" current_state
  mj_plan_sec 'Desired State' "$id" desired_state
  mj_plan_seclist Scope "$id" scope
  mj_plan_seclist 'Out of Scope' "$id" non_scope
  mj_plan_seclist 'Acceptance Criteria' "$id" acceptance_criteria '- [ ] '
  mj_plan_seclist Validation "$id" validation '- `' '`'
  mj_plan_seclist 'Evidence Required' "$id" evidence_required
  mj_plan_seclist Risks "$id" risks
  mj_plan_evidence_table "$id"
  printf '## Issue DAG\n\n'
  printf '| issue | status | wave | depends on | title |\n|---|---|---|---|---|\n'
  for i in $(mj_pj_of_milestone "$id"); do
    printf '| %s | %s | %s | %s | %s |\n' "$i" "$(mj_pj_i_status "$i")" "$(mj_pj_i_wave "$i")" \
      "$(mj_pj_i_deps "$i" | sed 's/,/, /g')" "$(mj_pj_i_title "$i")"
  done
  printf '\n```mermaid\n%s```\n' "$(mj_project_mermaid "$id")"
}

mj_plan_evidence_table() {
  local id="$1" i=0 c
  c="$(mj_pj_get "$id" evidence.0.covers)"
  [ -n "$c" ] || return 0
  printf '## Evidence\n\n| covers | type | command | result |\n|---|---|---|---|\n'
  while [ -n "$(mj_pj_get "$id" "evidence.$i.covers")" ]; do
    printf '| %s | %s | `%s` | %s |\n' "$(mj_pj_get "$id" "evidence.$i.covers")" \
      "$(mj_pj_get "$id" "evidence.$i.type")" "$(mj_pj_get "$id" "evidence.$i.command")" \
      "$(mj_pj_get "$id" "evidence.$i.result")"
    i=$((i + 1))
  done
  printf '\n'
}

# ---------------------------------------------------------------- transitions
# A transition writes one stamp and its seal. It refuses when the graph says the move is
# illegal, so an issue cannot be started before its dependencies or completed without its
# evidence or without having been started. The guards and the bytes written are those of
# plan::check and plan::transition in apps/majordomus-cli/src/plan.rs, held equal by
# test/cases/133_plan_transition.sh and 582_the_done_guard_holds_in_both_engines.sh; `done`
# is not mirrored at all, it is plan.transition's (mj_plan_done).
mj_plan_transition() {
  local id="$1" what="$2" st bb f now
  [ -n "$id" ] || mj_die "$MJ_EX_USAGE" "plan $what needs an issue id"
  f="$MJ_PROJECT_DIR/issues/$id.yaml"
  [ -f "$f" ] || mj_die "$MJ_EX_MISSING" "no issue '$id'"
  st="$(mj_pj_i_status "$id")"; bb="$(mj_pj_i_blocked "$id")"
  now="$(mj_now)"
  case "$what" in
    start)
      [ "$st" = READY ] || mj_die "$MJ_EX_REFUSED" "$id is $st, not READY${bb:+ (waiting on $bb)}"
      # Where the policy requires binding, a transition is held to it as a task is (ADR
      # 0111): an issue whose binding is refused does not become ACTIVE through this door
      # either. The question and the sentence are plan::check's, asked of the same capability.
      # shellcheck source=intent_binding.sh
      . "$MJ_LIB_DIR/intent_binding.sh"
      mj_load_policy 2>/dev/null || true
      if [ "$(mj_binding_mode)" = required ]; then
        if mj_binding_ask "$id" "" "" "" ""; then
          [ "$MJ_BIND_STANDING" != refused ] || mj_die "$MJ_EX_REFUSED" "$id may not start: $(mj_binding_get '.refusal')"
        else
          mj_die "$MJ_EX_REFUSED" "$id may not start: $MJ_BIND_WHY; the binding is unknown, and unknown is never a pass (run: $MJ_BIND_FIX)"
        fi
      fi
      mj_plan_stamp "$id" started_at started_event plan_start "$now"
      printf 'plan: %s ACTIVE\n' "$id" ;;
    verify)
      case "$st" in ACTIVE|VERIFY) ;; *) mj_die "$MJ_EX_REFUSED" "$id is $st; only an ACTIVE issue can move to VERIFY" ;; esac
      mj_plan_stamp "$id" verified_at verified_event plan_verify "$now"
      printf 'plan: %s VERIFY\n' "$id" ;;
    done)
      # Decided and written by plan.transition, never here (I1504, ADR 0040).
      mj_plan_done "$id" ;;
  esac
  mj_project_unload
  mj_project_load >/dev/null 2>&1 || true
  local nxt; nxt="$(mj_pj_next_ready)"
  printf 'next ready issue: %s\n' "${nxt:-none}"
}

# mj_plan_done <issue>
# `done` is one capability, plan.transition (I1504, ADR 0040): its guard decides, it writes the
# stamp, the seal and `updated_at`, and it appends plan_done. The MCP tool, the HTTP route, the
# OpenAPI operation and the Cockpit's runner are projections of the same declaration, and this
# is one more caller of it, as lib/recover.sh is of recover.orphans. What stays here is the
# command line's contract: a refusal for missing evidence exits 10 and names each token still
# owed — the capability's sentence counts them, its hint is how that refusal is told apart — and
# every other refusal exits 15 with the capability's own sentence. The executable is the one
# every command of this tree runs, from mj_rust_resolve (ADR 0224, I5050): the tree's own when
# current, else the installed release of the tree's generation or a sibling worktree's build,
# said on stderr; when none answers, exit 12 after the resolver's reason.
mj_plan_done() {
  local id="$1" bin share out rc=0 code msg need missing=""
  # shellcheck source=rust_bin.sh
  # shellcheck disable=SC1091
  . "$MJ_LIB_DIR/rust_bin.sh"
  bin="$(mj_rust_resolve "$MJ_HOME" 'plan done: ')" || mj_die "$MJ_EX_MISSING" \
    "plan done: the runtime that moves an issue is not built (no executable answers for this tree, as said above), and nothing here moves $id a second time"
  command -v jq >/dev/null 2>&1 || mj_die "$MJ_EX_CONTRACT" \
    "plan done: jq is not installed, so the runtime's answer cannot be read here (brew install jq)"
  # the repository's own distribution when it has one, else the tool's (as lib/recover.sh does)
  share="$(mj_rust_share "$MJ_ROOT")"
  [ -n "$share" ] || { [ -f "$MJ_BIN_DIR/../share/kinds.yaml" ] && share="$MJ_BIN_DIR/../share"; }
  # --discovery filesystem: this command reads the records in the work tree, committed or not,
  # and so must the capability it asks; by default the index holds only what git tracks, and an
  # issue written and not yet added would be "no issue" here while `plan start` had moved it.
  out="$( [ -z "$share" ] || export MAJORDOMUS_SHARE="$share"
          "$bin" run plan.transition --input "$(jq -cn --arg i "$id" '{issue: $i, transition: "done"}')" \
            --discovery filesystem --quiet --format json --repo "$MJ_ROOT" 2>/dev/null )" || rc=$?
  if [ "$rc" = 0 ] && printf '%s' "$out" | jq -e '.output.to' >/dev/null 2>&1; then
    printf 'plan: %s %s\n' "$id" "$(printf '%s' "$out" | jq -r '.output.to')"
    return 0
  fi
  # An answer that is not JSON is no answer: jq's failure on it must not end this command
  # under `set -e` with jq's exit status and no word said (case 582, the `broken` arm).
  code="$(printf '%s' "$out" | jq -r '.error.code // empty' 2>/dev/null || true)"
  msg="$(printf '%s' "$out" | jq -r '.error.message // empty' 2>/dev/null || true)"
  case "$code" in
    refused)
      case "$msg" in
        *"(run: majordomus plan evidence "*)
          for need in $(mj_pj_list "$id" evidence_required); do
            mj_plan_has_evidence "$id" "$need" || missing="$missing $need"
          done
          [ -n "$missing" ] || mj_die "$MJ_EX_CONTRACT" "$msg"
          mj_die "$MJ_EX_CONTRACT" "$id has no evidence for:$missing (run: majordomus plan evidence $id --covers <token> ...)" ;;
        *) mj_die "$MJ_EX_REFUSED" "$msg" ;;
      esac ;;
    not_found) mj_die "$MJ_EX_MISSING" "no issue '$id'" ;;
    *) mj_die "$MJ_EX_CONTRACT" "plan done: the runtime could not move $id (exit $rc${msg:+: $msg}); this command wrote nothing" ;;
  esac
}

# mj_ledger_append-writes: plan_start plan_verify plan_done
#
# The line above is read by test/cases/33_event_registry.sh, which holds every declared event
# to something that writes it. This helper appends the event its caller names, so the name is
# a variable at the one call site and a literal at two; plan_done is appended by plan.transition
# on this command's behalf (mj_plan_done). The declaration is how a scan that reads source
# rather than runs it can still see which events reach the ledger from `majordomus plan`.
#
# mj_plan_stamp <issue> <stamp-field> <seal-field> <event> <now>
# The stamp, the seal that proves it, `updated_at`, then the event — the order plan::transition
# writes them in. The seal is `seal()` of plan.rs: the SHA-256 of the event, the issue and the
# stamp. It is what a clone carries of the event, because the ledger never leaves this checkout
# (ADR 0097); `plan validate` refuses a stamp without it.
mj_plan_stamp() {
  local id="$1" field="$2" sealf="$3" ev="$4" now="$5" seal
  seal="$(printf 'majordomus.plan-event/v1\n%s\n%s\n%s\n' "$ev" "$id" "$now" | mj_sha256 /dev/stdin)"
  [ -n "$seal" ] || mj_die "$MJ_EX_INTERNAL" "could not seal $field of $id; nothing was written"
  mj_pj_set_field "$id" "$field" "$now"
  mj_pj_set_field "$id" "$sealf" "sha256:$seal"
  mj_pj_set_field "$id" updated_at "$now"
  mj_ledger_append "$ev" "\"issue\":\"$id\""
}

mj_plan_has_evidence() {
  local id="$1" want="$2" i=0 c
  while :; do
    c="$(mj_pj_get "$id" "evidence.$i.covers")"
    [ -n "$c" ] || return 1
    [ "$c" = "$want" ] && return 0
    i=$((i + 1))
  done
}

# mj_plan_evidence_line <flag> <value> — refuse a value the record cannot hold (I5047).
# An evidence value is one line of text. The layer's YAML subset (MJ_FLATTEN_AWK in
# lib/common.sh and src/metadata/yaml.rs) has no multi-line scalar and refuses a tab on any
# line, so a newline, a carriage return, a tab or any other control character written into
# the record makes the whole project model unreadable, and every later plan command with it.
# Refused with the flag named and before anything is written; normalising instead would
# record a command or a result that is not the one that ran.
mj_plan_evidence_line() {
  local flag="$1" v="$2" what
  case "$v" in
    *$'\n'*) what="a newline" ;;
    *$'\r'*) what="a carriage return" ;;
    *$'\t'*) what="a tab" ;;
    *) [ "$(printf '%s' "$v" | LC_ALL=C tr -d '\001-\037\177')" = "$v" ] && return 0
       what="a control character" ;;
  esac
  mj_die "$MJ_EX_USAGE" "plan evidence $flag carries $what; evidence is one line of text," \
    "and the record cannot hold it (nothing was written)"
}

# mj_plan_evidence_scalar <value> — the value as a scalar both readers of the YAML subset
# give back byte for byte (I5047). Neither reader unescapes a double-quoted scalar: the text
# between the quotes is the value, so `\"` read back as two characters and a backslash was
# kept as written only by luck. Single quotes have exactly one escape in both, a doubled
# quote. A value with neither `"` nor `\` keeps its double quotes, the form every existing
# entry has; any other value is single-quoted with each `'` doubled.
mj_plan_evidence_scalar() {
  local v="$1" q="'"
  case "$v" in
    *'"'* | *\\*) printf "'%s'" "${v//$q/$q$q}" ;;
    *) printf '"%s"' "$v" ;;
  esac
}

# Evidence is appended to the issue's own file. There is no separate ledger of evidence:
# the contract and the proof that it was met live in one record, so neither can be read
# without the other.
mj_plan_evidence() {
  local id="$1" covers="$2" etype="$3" ecmd="$4" eres="$5" eart="$6" named="${7:-0}" rev="${8:-}"
  local f tmp commit source=head
  [ -n "$id" ] || mj_die "$MJ_EX_USAGE" "plan evidence needs an issue or milestone id"
  [ -n "$covers" ] || mj_die "$MJ_EX_USAGE" "plan evidence needs --covers <token>"
  [ -n "$etype" ] || mj_die "$MJ_EX_USAGE" "plan evidence needs --type <test|build|ci|artifact|manual>"
  case "$etype" in test|build|ci|artifact|manual) ;; *) mj_die "$MJ_EX_USAGE" "unknown evidence type '$etype'" ;; esac
  [ -n "$ecmd" ] || [ -n "$eart" ] || mj_die "$MJ_EX_USAGE" "plan evidence needs --command or --artifact; narrative is not evidence"
  # before the token is matched: grep reads a newline in its pattern as two patterns
  mj_plan_evidence_line --covers "$covers"
  mj_plan_evidence_line --command "$ecmd"
  mj_plan_evidence_line --result "$eres"
  mj_plan_evidence_line --artifact "$eart"
  # A milestone is gated on evidence the same way an issue is — it reaches DONE only when
  # its own acceptance is proved, not when its issues run out — so the command writes to
  # either record rather than making milestone acceptance the one thing done by hand.
  f="$MJ_PROJECT_DIR/issues/$id.yaml"
  [ -f "$f" ] || f="$MJ_PROJECT_DIR/milestones/$id.yaml"
  [ -f "$f" ] || mj_die "$MJ_EX_MISSING" "no issue or milestone '$id'"
  mj_pj_list "$id" evidence_required | grep -qx -- "$covers" \
    || mj_die "$MJ_EX_REFUSED" "$id does not require evidence '$covers' (declared: $(mj_pj_list "$id" evidence_required | paste -sd, -))"
  # judged before anything is written: a refused commit leaves the record as it was
  if [ "$named" = 1 ]; then
    mj_plan_evidence_commit "$rev"; commit="$MJ_PLAN_EVIDENCE_COMMIT"; source=named
  else
    commit="$(mj_git_head)"
  fi
  tmp="$(mktemp "${TMPDIR:-/tmp}/mj.ev.XXXXXX")"
  {
    if grep -qE '^evidence:' "$f"; then cat "$f"
    else cat "$f"; printf 'evidence:\n'; fi
    # quoted as the command and the result are: a token holding ": " is no plain YAML scalar
    printf -- '  - covers: %s\n    type: %s\n' "$(mj_plan_evidence_scalar "$covers")" "$etype"
    [ -n "$ecmd" ] && printf '    command: %s\n' "$(mj_plan_evidence_scalar "$ecmd")"
    [ -n "$eres" ] && printf '    result: %s\n' "$(mj_plan_evidence_scalar "$eres")"
    [ -n "$eart" ] && printf '    artifact: %s\n' "$(mj_plan_evidence_scalar "$eart")"
    printf '    commit: %s\n    recorded_at: %s\n' "$commit" "$(mj_now)"
  } > "$tmp"
  cat "$tmp" > "$f"
  rm -f "$tmp"
  mj_pj_set_field "$id" updated_at "$(mj_now)"
  mj_ledger_append plan_evidence "\"issue\":\"$id\",\"covers\":\"$covers\",\"type\":\"$etype\",\"commit\":\"$commit\",\"commit_source\":\"$source\""
  printf 'plan: %s evidence recorded for %s\n' "$id" "$covers"
}

# The commit an evidence entry names when the worker names one (I4410), into
# MJ_PLAN_EVIDENCE_COMMIT. Evidence recorded on a branch would otherwise name the branch's
# HEAD, a commit the trunk may never reach; naming the trunk commit that landed the work is
# what lets any number of records for landed work travel in one pull request. So the
# revision is resolved to its full name and accepted only when the trunk's remote-tracking
# branch reaches it. A clone that cannot judge is refused, never recorded unjudged.
mj_plan_evidence_commit() {
  local rev="$1" sha trunk rc=0 why
  MJ_PLAN_EVIDENCE_COMMIT=""
  sha="$(mj_git rev-parse -q --verify "$rev^{commit}" 2>/dev/null)" \
    || mj_die "$MJ_EX_USAGE" "--commit '$rev' names no commit in this repository"
  trunk="$(mj_git_trunk_ref)"
  [ -n "$trunk" ] || mj_die "$MJ_EX_REFUSED" \
    "--commit $sha cannot be judged: no trunk is known here (no refs/remotes/<remote>/HEAD; run: git remote set-head <remote> --auto); nothing was recorded"
  mj_commit_in_history "$sha" "$trunk" || rc=$?
  case "$rc" in
    0) ;;
    2)
      if [ "$(mj_git rev-parse --is-shallow-repository 2>/dev/null)" = true ]; then
        why="this clone is shallow, so its history cannot show whether $trunk reaches it (run: git fetch --unshallow)"
      else
        why="this clone lacks the commit object"
      fi
      mj_die "$MJ_EX_REFUSED" "--commit $sha cannot be judged: $why; nothing was recorded" ;;
    *)
      mj_die "$MJ_EX_REFUSED" "--commit $sha is not reached by the trunk $trunk: evidence names a commit the trunk holds; name the trunk commit that landed the work" ;;
  esac
  MJ_PLAN_EVIDENCE_COMMIT="$sha"
}
