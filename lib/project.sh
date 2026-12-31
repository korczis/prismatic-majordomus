#!/usr/bin/env bash
# shellcheck disable=SC2034  # MJ_PJ_* are read by plan.sh, doctor.sh and the site generator
# project.sh — the canonical project model: milestones, issues, and the graph between them.
#
# This file loads the canonical data and hands it to lib/project.awk, which derives every
# status, wave and finding. Nothing here decides what READY means; nothing downstream of
# here does either. The CLI (lib/plan.sh), the site generator (scripts/generate-site-data)
# and the GitHub adapter (scripts/github-sync) all call mj_project_load and read the same
# model, so a surface cannot disagree with the tool about what is ready.
#
# Canonical layout, all of it authored by hand and none of it generated:
#   .ai/repo/project/project.yaml            the repository this model belongs to
#   .ai/repo/project/milestones/<ID>.yaml    one executable outcome specification
#   .ai/repo/project/issues/<ID>.yaml        one bounded execution contract
#
# Status is never stored. An issue records what happened to it — started_at, verified_at,
# completed_at, evidence — and the status is computed from those facts and from the state
# of its dependencies. There is no status field to contradict the graph.

# Sourcing is idempotent: lib/plan.sh sources this file, and so does the GitHub adapter,
# which then sources lib/plan.sh. Re-initialising here would discard an already loaded model.
: "${MJ_PJ:=}"          # temp workspace: raw.tsv, model.tsv, flat/
: "${MJ_PJ_LOADED:=0}"

mj_project_dir() { printf '%s' "$MJ_PROJECT_DIR"; }
mj_project_present() { [ -f "$MJ_PROJECT_DIR/project.yaml" ]; }

# Load the canonical model. 0 loaded · 1 no project here · 2 a canonical file does not parse.
# Parse failures are reported on stderr with the file that caused them; nothing is guessed.
mj_project_load() {
  [ "$MJ_PJ_LOADED" = 1 ] && return 0
  mj_project_present || return 1
  local dir raw flat f id rc=0 msg
  dir="$MJ_PROJECT_DIR"
  MJ_PJ="$(mktemp -d "${TMPDIR:-/tmp}/mj.pj.XXXXXX")"
  mkdir -p "$MJ_PJ/flat"
  raw="$MJ_PJ/raw.tsv"; : > "$raw"

  flat="$MJ_PJ/flat/PROJECT"
  mj_yaml_flatten "$dir/project.yaml" > "$flat" 2>/dev/null || { mj_err "project.yaml does not parse"; return 2; }
  awk -F= '{ k=$1; sub(/^[^=]*=/, "", $0); printf "P\t%s\t%s\n", k, $0 }' "$flat" >> "$raw"

  # Every milestone and issue is flattened by one awk process, and one more awk emits the
  # model rows for all of them while checking that each record's id field agrees with its
  # filename. A record that does not parse, or whose id disagrees, is refused by name; two
  # files cannot claim one id because the flat directory is keyed by the filename.
  MJ_PJ_MILESTONES=""; MJ_PJ_ISSUES=""
  # the records in one collation whatever the shell's locale: a glob sorts by the locale,
  # and the row order of the model must not depend on who loaded it
  # (the ids are collated, not the filenames: with the suffix in, `m-x.yaml` sorts before
  # `m.yaml` where the executable's order puts m first)
  # (the ids come from the listing itself and the files are collected in an array: a basename
  # per record forked 1600 processes, and `set -- "$@" ...` copies the whole list each time)
  local files=() flats=()
  for id in $(cd "$dir/milestones" 2>/dev/null && ls -1 2>/dev/null | sed -n 's/\.yaml$//p' | LC_ALL=C sort); do
    f="$dir/milestones/$id.yaml"; [ -f "$f" ] || continue
    files+=("$f"); flats+=("$MJ_PJ/flat/$id"); MJ_PJ_MILESTONES="$MJ_PJ_MILESTONES $id"
  done
  for id in $(cd "$dir/issues" 2>/dev/null && ls -1 2>/dev/null | sed -n 's/\.yaml$//p' | LC_ALL=C sort); do
    f="$dir/issues/$id.yaml"; [ -f "$f" ] || continue
    # one id, one record: the flat directory is keyed by the filename, so a milestone and
    # an issue with one name would otherwise collapse into one flat file silently
    case " $MJ_PJ_MILESTONES " in *" $id "*) mj_err "duplicate id $id ($f)"; rc=2; continue ;; esac
    files+=("$f"); flats+=("$MJ_PJ/flat/$id"); MJ_PJ_ISSUES="$MJ_PJ_ISSUES $id"
  done
  [ ${#files[@]} -gt 0 ] && mj_yaml_flatten_many "$MJ_PJ/flat" "${files[@]}"
  if [ -f "$MJ_PJ/flat/.errors" ]; then
    while IFS="$MJ_TAB" read -r id msg; do mj_err "$dir/$id: does not parse ($msg)"; done < "$MJ_PJ/flat/.errors"
    rc=2
  fi
  awk -v ms=" $MJ_PJ_MILESTONES " 'FNR == 1 {
      if (id != "" && seen != id) { printf "%s\t%s\n", id, seen > "/dev/stderr"; bad = 1 }
      id = FILENAME; sub(/.*\//, "", id); seen = ""; tag = index(ms, " " id " ") ? "M" : "I" }
    $1 == "id" && seen == "" { v = $0; sub(/^[^=]*=/, "", v); seen = v }
    { k = $1; sub(/^[^=]*=/, "", $0); printf "%s\t%s\t%s\t%s\n", tag, id, k, $0 }
    END { if (id != "" && seen != id) { printf "%s\t%s\n", id, seen > "/dev/stderr"; bad = 1 }; exit bad }' \
    FS='=' ${flats[@]+"${flats[@]}"} >> "$raw" 2>"$MJ_PJ/id.err" || rc=2
  if [ -s "$MJ_PJ/id.err" ]; then
    while IFS="$MJ_TAB" read -r id msg; do
      f="$dir/milestones/$id.yaml"; [ -f "$f" ] || f="$dir/issues/$id.yaml"
      mj_err "$f declares id '$msg' but its filename says $id"
    done < "$MJ_PJ/id.err"
  fi
  [ "$rc" = 0 ] || return 2
  mj_pj_seal_rows "$raw" >> "$raw" || return 2
  awk -f "$MJ_LIB_DIR/project.awk" "$raw" > "$MJ_PJ/model.tsv" || return 2
  # every model row becomes a variable once, so the readers below expand it instead of
  # running one awk per row. The records' own fields stay in their flat files: a reader asks
  # for fields of the one record it shows, and turning all 54 000 of them into variables cost
  # every command 12 s and more under macOS's bash 3.2, whose variable table does not grow.
  mj_yassign < <(awk -F'\t' '$1 == "M" || $1 == "I" { id = $2; gsub(/-/, "___", id); gsub(/\./, "__", id)
      printf "pjrow_%s_%s\t%s\n", $1, id, $0 }' "$MJ_PJ/model.tsv")
  MJ_PJ_LOADED=1
  return 0
}
# The seal every stamp of every issue would carry had its transition written it, one row
# per stamp: X <issue> <field> <sha256>. The awk engine compares it with the seal the record
# carries; a stamp whose seal differs was written by something other than the transition and
# moves no status (ADR 0097). The payload is `seal()` in apps/majordomus-cli/src/plan.rs,
# byte for byte, and every payload is hashed by one process rather than one per stamp.
mj_pj_seal_rows() { # <raw.tsv>
  local dir="$MJ_PJ/seal"
  mkdir -p "$dir"
  awk -F'\t' -v dir="$dir" '
    BEGIN { ev["started_at"] = "plan_start"; ev["verified_at"] = "plan_verify"; ev["completed_at"] = "plan_done" }
    $1 == "I" && ($3 in ev) && $4 != "" {
      f = dir "/" $2 "@" $3
      printf "majordomus.plan-event/v1\n%s\n%s\n%s\n", ev[$3], $2, $4 > f
      close(f); print f }' "$1" > "$dir/.list"
  [ -s "$dir/.list" ] || return 0
  tr '\n' '\0' < "$dir/.list" | mj_sha256_many \
    | awk -F'\t' '{ p = $2; sub(/.*\//, "", p); at = index(p, "@")
        printf "X\t%s\t%s\t%s\n", substr(p, 1, at - 1), substr(p, at + 1), $1 }'
}
mj_project_unload() { [ -n "$MJ_PJ" ] && rm -rf "$MJ_PJ"; MJ_PJ=""; MJ_PJ_LOADED=0; }

# ---------------------------------------------------------------- model accessors
# Every one of these reads model.tsv. None recomputes anything.
mj_pj_rows()   { awk -F'\t' -v t="$1" '$1==t' "$MJ_PJ/model.tsv"; }
# a milestone or issue row is a variable after the load; other row types stay in awk
mj_pj_row() {
  case "$1" in
    M|I) local id="${2//-/___}"; id="${id//./__}"; local n="pjrow_$1_$id"; [ -n "${!n:-}" ] && printf '%s\n' "${!n}" ;;
    *) awk -F'\t' -v t="$1" -v i="$2" '$1==t && $2==i' "$MJ_PJ/model.tsv" ;;
  esac
}
# one column of a row. Split by parameter expansion, not by `read -a`: with IFS set to a
# tab, `read` collapses the run of tabs around an empty field and every later column shifts
# left; with IFS set to a non-whitespace byte, bash 3.2's `read -a` does not split at all
# and every column after the first is empty (the macOS runner's bash). Stripping one
# field at a time keeps an empty field in its place on every bash this tool supports.
mj_pj_col() {
  local row n="$3" i=1; row="$(mj_pj_row "$1" "$2")"
  [ -n "$row" ] || return 0
  while [ "$i" -lt "$n" ]; do
    case "$row" in *"$MJ_TAB"*) row="${row#*"$MJ_TAB"}" ;; *) return 0 ;; esac
    i=$((i + 1))
  done
  printf '%s' "${row%%"$MJ_TAB"*}"
}

mj_pj_project_name()   { mj_pj_rows P | cut -f2; }
mj_pj_repository()     { mj_pj_rows P | cut -f3; }
mj_pj_default_branch() { mj_pj_rows P | cut -f4; }
mj_pj_active()         { mj_pj_rows P | cut -f5; }

mj_pj_milestone_ids()  { mj_pj_rows M | cut -f2; }
# Is this id a milestone? Answered from the record the loader wrote, never from the shape
# of the id. A milestone id is a stable slug and never a version, so nothing may
# infer a record's kind from how its id is spelled.
mj_pj_is_milestone()   { case " $MJ_PJ_MILESTONES " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
mj_pj_issue_ids()      { mj_pj_rows I | cut -f2; }

# milestone columns: 2 id · 3 status · 4 order · 5 priority · 6 title · 7 slug
#                    8 counts (name=value, comma separated, keyed by the status vocabulary)
#                    9 last accepted issue (DONE milestones only) · 10 rank · 11 depends
#                    12 blocked_by · 13 dependents · 14 claims
mj_pj_m_status()  { mj_pj_col M "$1" 3; }
mj_pj_m_title()   { mj_pj_col M "$1" 6; }
mj_pj_m_counts()  { mj_pj_col M "$1" 8; }
mj_pj_m_last()    { mj_pj_col M "$1" 9; }
mj_pj_m_rank()    { mj_pj_col M "$1" 10; }
mj_pj_m_deps()    { mj_pj_col M "$1" 11; }
mj_pj_m_blocked() { mj_pj_col M "$1" 12; }
mj_pj_m_claims()  { mj_pj_col M "$1" 14; }
# The release that carried a milestone, inferred and never typed (ADR 0166): the first
# release record (.ai/repo/releases/v*.yaml, the tracked statement of a tag), in version
# order, whose `commit:` contains the merge of the milestone's last accepted issue, and
# `unreleased` for a milestone that is not DONE or that no record's commit contains yet. A
# milestone DONE with no issue was finished by its own evidence: the commit that wrote the
# latest recorded_at of that evidence stands in for the merge.
# Records, not tags: derived data must not depend on refs outside the tree, so the answer is
# a function of the commit and changes only when a record lands. Releases before the first
# record (v0.3.1 here) have none, so work finished before it reads as that release, the
# earliest one this layer records. The merge is found through the commit that wrote the
# issue's completed_at stamp (the oldest commit whose diff of the record adds or removes that
# stamp), and failing that through the latest merge whose message names the issue; a release
# commit containing either contains the merge that brought it to the trunk. The executable
# answers the same question the same way: `released_in` in apps/majordomus-cli/src/plan.rs.
mj_pj_m_released_in() {
  local last stamp sha="" tag commit
  [ "$(mj_pj_m_status "$1")" = DONE ] || { printf 'unreleased'; return 0; }
  last="$(mj_pj_m_last "$1")"
  if [ -z "$last" ]; then
    # DONE with no issue: its own evidence finished it, so the commit that wrote the latest
    # recorded_at of that evidence is the one a release has to contain
    stamp="$(sed -n 's/^evidence\.[0-9]*\.recorded_at=//p' "$MJ_PJ/flat/$1" 2>/dev/null \
      | { grep -v '^$' || :; } | LC_ALL=C sort | tail -n 1)"
    [ -n "$stamp" ] && sha="$(mj_git log --format=%H -S"$stamp" -- "$MJ_PROJECT_DIR/milestones/$1.yaml" 2>/dev/null | tail -n 1)"
  else
    stamp="$(sed -n 's/^completed_at=//p' "$MJ_PJ/flat/$last" 2>/dev/null | head -n 1)"
    [ -n "$stamp" ] && sha="$(mj_git log --format=%H -S"$stamp" -- "$MJ_PROJECT_DIR/issues/$last.yaml" 2>/dev/null | tail -n 1)"
    [ -n "$sha" ] || sha="$(mj_git log --merges -1 --format=%H -E \
      --grep="(^|[^A-Za-z0-9])$last([^A-Za-z0-9]|\$)" 2>/dev/null || :)"
  fi
  [ -n "$sha" ] || { printf 'unreleased'; return 0; }
  [ -f "$MJ_PJ/releases.tsv" ] || mj_pj_release_records > "$MJ_PJ/releases.tsv"
  while IFS="$MJ_TAB" read -r tag commit; do
    if mj_git merge-base --is-ancestor "$sha" "$commit" 2>/dev/null; then printf '%s' "$tag"; return 0; fi
  done < "$MJ_PJ/releases.tsv"
  printf 'unreleased'
}
# The release records, "<tag><TAB><commit>" in ascending version order: every
# .ai/repo/releases/*.yaml whose top-level tag is vMAJOR.MINOR.PATCH and which names a commit.
mj_pj_release_records() {
  local f
  set --
  for f in "$MJ_ROOT/.ai/repo/releases/"*.yaml; do [ -f "$f" ] && set -- "$@" "$f"; done
  [ $# -gt 0 ] || return 0
  awk 'function val(x) { sub(/^[a-z_]+:[ \t]*/, "", x); sub(/[ \t]+$/, "", x); gsub(/"/, "", x); return x }
    FNR == 1 { if (t != "" && c != "") print t "\t" c; t = ""; c = "" }
    /^tag:/ { t = val($0) } /^commit:/ { c = val($0) }
    END { if (t != "" && c != "") print t "\t" c }' "$@" \
    | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+'"$MJ_TAB" \
    | sed 's/^v//' | LC_ALL=C sort -t. -k1,1n -k2,2n -k3,3n | sed 's/^/v/' || :
}
# One count out of a milestone's counts field, by name: total, required, or any status the
# vocabulary declares. Nothing outside project.awk decides which counts exist.
mj_pj_m_count()   { mj_pj_m_counts "$1" | tr ',' '\n' | sed -n "s/^$2=//p"; }
# The declared status vocabulary for issues or for milestones, space separated.
mj_pj_statuses()  { mj_pj_rows S | awk -F'\t' -v k="$1" '$2 == k { print $3 }'; }

# milestone ids in roadmap order: rank, then order, then id. This is the roadmap sequence,
# derived from the graph; no list of versions is maintained anywhere.
mj_pj_roadmap() {
  awk -F'\t' '$1=="M" { printf "%s\t%s\t%s\n", $10+0, $4+0, $2 }' "$MJ_PJ/model.tsv" \
    | LC_ALL=C sort -k1,1n -k2,2n -k3,3 | cut -f3
}
# milestone ids in one derived state
mj_pj_m_in_state() { awk -F'\t' -v s="$1" '$1=="M" && $3==s { print $2 }' "$MJ_PJ/model.tsv"; }
# milestone dependency edges, one "from to" per line
mj_pj_m_edges()    { awk -F'\t' '$1=="R" { print $2, $3 }' "$MJ_PJ/model.tsv"; }

# issue columns: 2 id · 3 milestone · 4 status · 5 wave · 6 priority · 7 profile
#                8 parallel_safe · 9 title · 10 slug · 11 deps · 12 blocked_by
#                13 dependents · 14 scope · 15 evidence_have · 16 evidence_need
mj_pj_i_status()  { mj_pj_col I "$1" 4; }
mj_pj_i_wave()    { mj_pj_col I "$1" 5; }
mj_pj_i_title()   { mj_pj_col I "$1" 9; }
mj_pj_i_deps()    { mj_pj_col I "$1" 11; }
mj_pj_i_blocked() { mj_pj_col I "$1" 12; }
mj_pj_i_scope()   { mj_pj_col I "$1" 14; }

# issue ids in a state, in id order; optionally restricted to one milestone
mj_pj_in_state() {
  awk -F'\t' -v s="$1" -v m="${2:-}" '$1=="I" && $4==s && (m=="" || $3==m) { print $2 }' "$MJ_PJ/model.tsv"
}
mj_pj_of_milestone() { awk -F'\t' -v m="$1" '$1=="I" && $3==m { print $2 }' "$MJ_PJ/model.tsv"; }

mj_pj_findings()      { mj_pj_rows V; }
mj_pj_fail_count()    { mj_pj_rows V | awk -F'\t' '$2=="FAIL"' | wc -l | tr -d ' '; }
mj_pj_warn_count()    { mj_pj_rows V | awk -F'\t' '$2=="WARN"' | wc -l | tr -d ' '; }

# flattened canonical record of one milestone or issue, for the fields the model does not carry
mj_pj_flat()  { printf '%s' "$MJ_PJ/flat/$1"; }
# one field, or one list, of one record; an unknown id has none
mj_pj_get()   { local f; f="$(mj_pj_flat "$1")"; [ ! -f "$f" ] || mj_yget "$f" "$2"; }
mj_pj_list()  { local f; f="$(mj_pj_flat "$1")"; [ ! -f "$f" ] || mj_ylist "$f" "$2"; }

# the next issue a worker should take: the lowest-wave READY issue of the active milestone,
# highest priority first, then id. Derived on every call; never stored.
mj_pj_next_ready() {
  local m="${1:-$(mj_pj_active)}" pick
  pick="$(mj_pj_ready_ranked "$m")"
  # The active milestone can have nothing ready while another one does — a milestone waiting
  # on its own acceptance evidence, for instance. Answering "none" then would send a worker
  # away from work that is genuinely executable, so the search widens rather than stops.
  [ -n "$pick" ] || pick="$(mj_pj_ready_ranked "")"
  printf '%s' "$pick"
}
# lowest wave, then priority, then the most unfinished issues unblocked, then id, among the
# READY issues of one milestone ("" = any). "Unblocked" is every unfinished issue that depends
# on the candidate directly or through other unfinished ones, each counted once: column 13 of
# an issue row is its direct dependents. plan.rs Plan::ready_in_order and Plan::unblocks are
# the same order and the same count, and case 99 holds the two engines to one answer. The id
# is compared as order.rs natural_cmp compares it: its letters folded, then its digits as a
# number written out (the count of significant digits, then those digits, never a float, so
# I9999 comes before I10000 at any length), then the spelling with more leading zeros first,
# then the id itself.
mj_pj_ready_ranked() {
  awk -F'\t' -v m="$1" '
    $1 == "I" {
      st[$2] = $4; rd[$2] = $13
      if ($4 == "READY" && ($3 == m || m == "")) {
        n++; cid[n] = $2; cw[n] = $5; p = $6
        cr[n] = (p == "p0" ? 0 : (p == "p1" ? 1 : (p == "p2" ? 2 : 3)))
      }
    }
    function unblocked(id,   seen, q, head, tail, cur, parts, c, k, d, total) {
      split("", seen); total = 0; head = 1; tail = 1; q[1] = id
      while (head <= tail) {
        cur = q[head++]; c = split(rd[cur], parts, ",")
        for (k = 1; k <= c; k++) {
          d = parts[k]
          if (d == "" || (d in seen) || !(d in st) || st[d] == "DONE" || st[d] == "CANCELLED") continue
          seen[d] = 1; total++; q[++tail] = d
        }
      }
      return total
    }
    END {
      for (i = 1; i <= n; i++) {
        pre = cid[i]; sub(/[0-9]+$/, "", pre); run = substr(cid[i], length(pre) + 1)
        sig = run; sub(/^0+/, "", sig)
        printf "%d\t%d\t%06d\t%s\t%d\t=%s\t%d\t%s\n", cw[i], cr[i], 999999 - unblocked(cid[i]),
          tolower(pre), length(sig), sig, length(run), cid[i]
      }
    }
  ' "$MJ_PJ/model.tsv" | LC_ALL=C sort -t "$(printf '\t')" -k1,1n -k2,2n -k3,3n -k4,4 -k5,5n -k6,6 -k7,7nr -k8,8 \
    | head -n 1 | cut -f8
}

# ---------------------------------------------------------------- unknown keys
# Same contract as the policy and profile files: a key nobody reads is an error, not a
# comment. The allowlists live beside the ones for policy and profiles.
mj_project_unknown_keys() {
  # one awk over every flattened record and the three allow-lists: a key is unknown when
  # no pattern of its record kind matches it. The per-file, per-key shape before this
  # ran thousands of processes and was most of plan validate.
  local out
  out="$(awk -v ms=" $MJ_PJ_MILESTONES " -v allow="$MJ_ALLOW_DIR" '
    function load(kind,   f, line) { f = allow "/" kind ".txt"; while ((getline line < f) > 0) if (line != "" && line !~ /^#/) pat[kind, ++np[kind]] = line; close(f) }
    BEGIN { load("project"); load("milestone"); load("issue") }
    FNR == 1 { id = FILENAME; sub(/.*\//, "", id)
      kind = (id == "PROJECT") ? "project" : (index(ms, " " id " ") ? "milestone" : "issue") }
    { key = $0; sub(/=.*/, "", key); ok = 0
      for (i = 1; i <= np[kind]; i++) if (key ~ pat[kind, i]) { ok = 1; break }
      if (!ok) bad[id] = bad[id] " " key }
    END { for (id in bad) print id bad[id] }' "$MJ_PJ"/flat/* | LC_ALL=C sort)"
  [ -n "$out" ] || return 0
  printf '%s\n' "$out"
  return 1
}

# ---------------------------------------------------------------- Mermaid
# The one place a dependency diagram is drawn. Every diagram on the site, in the docs and
# in a GitHub body comes from here, so a hand-drawn DAG cannot drift from the real one.
# The roadmap graph, drawn from the same R records the CLI and the site read. The milestone
# graph and the issue graph are separate diagrams on purpose: one says which outcomes are
# reachable, the other says what a worker may execute inside one of them.
mj_project_roadmap_mermaid() {
  local id st ver
  printf 'flowchart LR\n'
  mj_pj_roadmap | while read -r id; do
    st="$(mj_pj_m_status "$id")"
    ver="$(mj_pj_m_released_in "$id")"; [ "$ver" = unreleased ] && ver=""
    printf '    %s["%s%s<br/>%s"]:::%s\n' \
      "$(printf '%s' "$id" | tr -c 'A-Za-z0-9' '_')" \
      "$([ -n "$ver" ] && printf '%s — ' "$ver")" "$id" \
      "$(mj_pj_m_title "$id" | sed 's/"/\&quot;/g')" \
      "$(printf '%s' "$st" | tr 'A-Z' 'a-z')"
  done
  mj_pj_m_edges | while read -r from to; do
    printf '    %s --> %s\n' \
      "$(printf '%s' "$from" | tr -c 'A-Za-z0-9' '_')" \
      "$(printf '%s' "$to" | tr -c 'A-Za-z0-9' '_')"
  done
  # the one status palette, shared with the issue graph (lib/mermaid.awk)
  awk -v classes_only=1 -f "$MJ_LIB_DIR/mermaid.awk" /dev/null
}

mj_project_mermaid() {
  # one pass over the model: every issue of the milestone (or the plan) as a node, every
  # dependency edge between two such issues, then the class definitions
  awk -F'\t' -v m="${1:-}" -f "$MJ_LIB_DIR/mermaid.awk" "$MJ_PJ/model.tsv"
}

# ---------------------------------------------------------------- issue mutation
# The lifecycle markers are the only writable fields, and each one is written by a named
# transition rather than by hand. Everything else in an issue file is authored prose.
# mj_pj_set_field <issue> <key> <value>   — replaces or appends a top-level scalar
mj_pj_set_field() {
  local id="$1" key="$2" val="$3" f tmp
  f="$MJ_PROJECT_DIR/issues/$id.yaml"
  [ -f "$f" ] || f="$MJ_PROJECT_DIR/milestones/$id.yaml"
  [ -f "$f" ] || return 1
  tmp="$(mktemp "${TMPDIR:-/tmp}/mj.set.XXXXXX")"
  if grep -qE "^$key:" "$f"; then
    awk -v k="$key" -v v="$val" '
      $0 ~ "^" k ":" { print k ": " v; next } { print }' "$f" > "$tmp"
  else
    awk -v k="$key" -v v="$val" '
      /^evidence:/ && !done { print k ": " v; done=1 } { print }
      END { if (!done) print k ": " v }' "$f" > "$tmp"
  fi
  cat "$tmp" > "$f"
  rm -f "$tmp"
}
