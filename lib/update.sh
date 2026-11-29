#!/usr/bin/env bash
# sourced by doctor as well, for the renderer; guard against re-sourcing
[ -n "${MJ_LIB_update:-}" ] && return 0 || MJ_LIB_update=1
# update — regenerate provider projections from policy. Deterministic. Refuses to clobber hand edits.
#
# Every target it writes is self-describing: a file-mode target starts with a stamp naming
# the policy hash and the hash of the content under it, and a region-mode target carries
# both in its begin marker. doctor and watch compare a target with its own stamp, so a hand
# edit is detected on a fresh clone with nothing else tracked, and there is no fingerprint
# file that could disagree with the targets it describes.
#
# The one input outside the repository is the fleet pack (lib/fleet.sh), and only when one
# exists: update then refreshes it as `rules vendor update` does. Without a pack nothing
# outside the repository is read beyond the resolver's own lookup, and the tree update
# leaves is byte for byte the one it left before the pack existed.
# shellcheck source=fleet.sh
. "$MJ_LIB_DIR/fleet.sh"
mj_cmd_update() {
  local dry=0 force=0 diff_target=""
  while [ $# -gt 0 ]; do case "$1" in
    --dry-run) dry=1; shift ;; --force) force=1; shift ;;
    --diff) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--diff needs a target"; diff_target="$2"; shift 2 ;;
    --help|-h) cat <<H
usage: majordomus update [--dry-run] [--diff <target>] [--force]
  regenerates every projections[].target from the policy and the provider templates
  mode: file    the whole target is generated (the default); its first line is a stamp
                naming the policy hash and the hash of the content below it
  mode: region  only the text between the majordomus:begin and majordomus:end markers is
                generated and the begin marker carries the two hashes; the rest of the
                target is left byte for byte alone, and an absent region is appended once
  --dry-run   print what would change, write nothing
  --diff T    show the diff between the current file T and its regenerated form
  --force     overwrite a target whose content matches neither its own stamp nor the new output
  fleet       when a fleet pack exists (\$MAJORDOMUS_FLEET_PACK, else \$XDG_CONFIG_HOME/majordomus/fleet,
              else ~/.config/majordomus/fleet) and applies here, its listed files are refreshed
              as \`rules vendor update\` does, after the projections; with no pack, update reads
              nothing else and writes exactly what it wrote before packs existed
  shipped     first, every profile and skill the tool ships (share/skeleton/profiles,
              share/skeleton/ai/repo/skills/<id>/SKILL.md) is added where the layer has no file
              of that name, refreshed where the layer's copy is still the one it wrote, and
              stamped in rules/vendor/shipped/MANIFEST; any other file of that name is kept and
              named, and a stamped file removed later is not added again until its row goes
  skills      last, one pointer per workflow skill of the layer for each provider the
              projections name (.claude/skills/<id>/SKILL.md for claude-code,
              .agents/skills/<id>/SKILL.md for the others), through the executable's
              \`generate skills\`; a hand-written file of the same name is kept and named;
              --dry-run lists the pointers of the skills already in the layer, and a skill
              the shipped step would add gets its pointers on the real run; without the
              executable it says what it skipped, and a failure is named with its reason
H
      return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "update: unknown option $1" ;;
  esac; done
  mj_require_installed
  mj_load_policy || mj_die "$MJ_EX_CONTRACT" "policy does not parse (run: majordomus doctor)"
  [ "$dry" = 1 ] || mj_ensure_layout

  local tmp; tmp="$(mktemp -d "${TMPDIR:-/tmp}/mj.up.XXXXXX")"
  # The profiles and skills the tool ships are planned first and written last. The policy is
  # hashed over the profiles the layer will hold once the plan is delivered, staged here, so
  # every projection is stamped with them; nothing shipped is written until every projection
  # has passed and the personal guard has run, so a refused update leaves none behind. The
  # projections read no skill, so the staged profiles are all the hash needs. A stamp that is
  # not wholly ours plans nothing and is named.
  local ship=1 profiles_dir="$MJ_PROFILES_DIR"
  if mj_shipped_plan "$tmp/ship"; then
    [ -n "$diff_target" ] || mj_shipped_report "$tmp/ship" "$([ "$dry" = 1 ] && printf dry || printf update)"
  else ship=0; [ -n "$diff_target" ] || mj_shipped_foreign; fi
  mj_shipped_stage "$tmp/ship" "$tmp/profiles"; MJ_PROFILES_DIR="$tmp/profiles"
  # policy hash: policy + profiles, in that order, concatenated
  mj_policy_cat > "$tmp/policy.cat"
  local psha; psha="$(mj_sha256 "$tmp/policy.cat")"
  mj_build_fragments "$tmp"

  # render every target first; write only if all pass
  local i=0 tgt prov tpl body gen out mode rc budget plan="" refuse=0
  budget="$(mj_pol context.always_loaded_budget_lines)"
  while [ -n "$(mj_pol "projections.$i.target")" ]; do
    tgt="$(mj_pol "projections.$i.target")"; prov="$(mj_pol "projections.$i.provider")"
    # A target is a path inside the repository. `../x` or `/x` would be written outside it
    # by the `$MJ_ROOT/$tgt` below; refuse it while planning, before anything is written
    # (I2871, found by I1101's survey).
    if ! mj_norm_path "$tgt" >/dev/null; then
      mj_fail projection "$tgt" "is not a path inside the repository (no .. and not absolute); nothing written" "grep -n 'target:' $MJ_POLICY_FILE"
      rm -rf "$tmp"; exit "$MJ_EX_CONTRACT"
    fi
    mode="$(mj_projection_mode "$i")"
    case "$mode" in file|region) ;;
      *) rm -rf "$tmp"; mj_die "$MJ_EX_CONTRACT" "projection $tgt: unknown mode '$mode' (file | region)" ;;
    esac
    tpl="$(mj_provider_template "$prov")" || { rm -rf "$tmp"; mj_die "$MJ_EX_MISSING" "no template for provider '$prov' ($(mj_rel "$MJ_PROVIDERS_DIR")/$prov.tmpl, or one shipped in $MJ_PROVIDERS_DEFAULT_DIR/)"; }
    # body is the rendered content the stamp covers; gen is the generated content this
    # projection owns (the stamp plus the body in file mode, the body alone in region
    # mode); out is the whole file that would be written
    body="$tmp/body.$i"; gen="$tmp/gen.$i"; out="$tmp/out.$i"
    mj_render "$tpl" "$tmp" "$psha" > "$body"
    local new_c; new_c="$(mj_sha256 "$body")"
    if [ "$mode" = region ]; then gen="$body"
    else { mj_stamp_line "$psha" "$new_c"; cat "$body"; } > "$gen"; out="$gen"; fi

    # the budget measures what Majordomus generates, which for a region is the region
    # and not the host document it was appended to
    if [ "$(mj_pol "projections.$i.always_loaded")" = true ]; then
      if [ "$(mj_lines "$gen")" -gt "$budget" ]; then
        mj_fail budget "$tgt" "would be $(mj_lines "$gen") lines, budget $budget; nothing written" "majordomus update --dry-run"
        rm -rf "$tmp"; exit "$MJ_EX_CONTRACT"
      fi
    fi

    # A target the project tracks is refused here, while planning: before the hand-edit
    # protection below can advise --force for a file that is somebody else's (ADR 0145).
    mj_personal_refuse_tracked "$tgt"

    # what is on disk: the content this projection owns, and the hash its own stamp claims
    local have_c="" want_c="" present=0 cur="$tmp/cur.$i"
    : > "$cur"
    if [ "$mode" = region ]; then
      if [ -f "$MJ_ROOT/$tgt" ]; then
        rc=0; mj_region_extract "$MJ_ROOT/$tgt" > "$cur" 2>/dev/null || rc=$?
        case "$rc" in
          0) present=1; have_c="$(mj_sha256 "$cur")"; want_c="$(mj_stamp_read "$MJ_ROOT/$tgt" region | cut -d' ' -f2)" ;;
          1) ;;   # no region yet; update appends one
          *) mj_finding REFUSE projection "$tgt" "region markers are malformed (unclosed, out of order, or repeated); nothing written" "grep -n 'majordomus:begin\|majordomus:end' $tgt"
             refuse=1; i=$((i+1)); continue ;;
        esac
      fi
      mj_region_splice "$MJ_ROOT/$tgt" "$body" "${psha:0:12} ${new_c:0:16}" > "$out"
    elif [ -f "$MJ_ROOT/$tgt" ]; then
      present=1; mj_owned_content "$MJ_ROOT/$tgt" file > "$cur"; have_c="$(mj_sha256 "$cur")"
      want_c="$(mj_stamp_read "$MJ_ROOT/$tgt" file | cut -d' ' -f2)"
    fi

    if [ -n "$diff_target" ] && [ "$diff_target" = "$tgt" ]; then
      if [ "$mode" = region ]; then diff -u "$cur" "$body" 2>/dev/null || true
      else diff -u "$MJ_ROOT/$tgt" "$out" 2>/dev/null || true; fi
      rm -rf "$tmp"; return 0
    fi

    # hand-edit protection, on the content this projection owns: content that matches its
    # own stamp was generated and may be replaced; content that does not was edited by
    # somebody, and is never replaced without --force
    if [ "$present" = 0 ]; then plan="$plan create:$tgt"
    elif [ -f "$MJ_ROOT/$tgt" ] && [ "$(mj_sha256 "$MJ_ROOT/$tgt")" = "$(mj_sha256 "$out")" ]; then plan="$plan unchanged:$tgt"
    elif [ -n "$want_c" ] && [ "${have_c:0:16}" = "${want_c:0:16}" ]; then plan="$plan update:$tgt"
    elif [ "$force" = 1 ]; then plan="$plan update:$tgt"
    elif [ -z "$want_c" ]; then
      mj_finding REFUSE projection "$tgt" "carries no generation stamp; it was not written by update (hand-written?); use --diff $tgt, then --force" "majordomus update --diff $tgt"
      refuse=1
    else
      mj_finding REFUSE projection "$tgt" "current content matches neither its own stamp nor the new output (hand-edited?); use --diff $tgt, then --force" "majordomus update --diff $tgt"
      refuse=1
    fi
    i=$((i+1))
  done
  [ -n "$diff_target" ] && { rm -rf "$tmp"; mj_die "$MJ_EX_USAGE" "--diff: '$diff_target' is not a projection target"; }
  [ "$refuse" = 1 ] && { rm -rf "$tmp"; exit "$MJ_EX_REFUSED"; }
  [ "$i" = 0 ] && { rm -rf "$tmp"; mj_die "$MJ_EX_CONTRACT" "policy declares no projections"; }

  local p
  for p in $plan; do printf '%s %s\n' "${p%%:*}" "${p#*:}"; done
  [ "$dry" = 1 ] && mj_update_skill_pointers check
  if [ "$dry" = 1 ]; then rm -rf "$tmp"; return 0; fi
  MJ_PROFILES_DIR="$profiles_dir"

  # Under a personal layer every target is covered before any is written, and a target the
  # project tracks refuses the whole update: half of it written is worse than none (ADR 0145).
  i=0
  while [ -n "$(mj_pol "projections.$i.target")" ]; do
    mj_personal_guard "$(mj_pol "projections.$i.target")"
    i=$((i+1))
  done
  # the shipped files, now that nothing can refuse the update: all of them with their stamp,
  # or none (a failure ends the command before a projection is written)
  [ "$ship" = 0 ] || mj_shipped_commit "$tmp/ship" update
  # write atomically, every target
  i=0
  while [ -n "$(mj_pol "projections.$i.target")" ]; do
    tgt="$(mj_pol "projections.$i.target")"; mode="$(mj_projection_mode "$i")"
    out="$tmp/out.$i"; [ "$mode" = region ] || out="$tmp/gen.$i"
    mkdir -p "$(dirname "$MJ_ROOT/$tgt")"
    cp "$out" "$MJ_ROOT/$tgt.mj-tmp" && mv "$MJ_ROOT/$tgt.mj-tmp" "$MJ_ROOT/$tgt"
    i=$((i+1))
  done
  mkdir -p "$MJ_STATE_DIR"
  # Converge the prompt archive's mode while we are here. `update` is the command that brings
  # a repository up to what this version of the tool expects, and the archive was created
  # 0755 by every version before this one — a directory whose file names are the openings of
  # the prompts, readable by every account on the machine. Repairing it here means an
  # existing repository is fixed by the command it already runs, rather than by reading a
  # finding and retyping a chmod.
  [ -d "$MJ_AI_LOCAL_DIR/prompts" ] && chmod 700 "$MJ_AI_LOCAL_DIR/prompts" 2>/dev/null
  mj_ledger_append projections.updated "\"policy_sha256\":\"$psha\",\"targets\":$i"
  rm -rf "$tmp"
  printf 'generated %s target(s) from policy %s; each carries its own stamp\n' "$i" "${psha:0:12}"
  # the fleet pack, only where one exists: a refusal leaves the installed copy as it was
  local frc=0
  mj_fleet_present && { mj_fleet_install update || frc=$?; }
  [ "$frc" = 0 ] || exit "$frc"
  mj_update_skill_pointers
}

# The workflow-skill pointers (I4823): one per workflow skill of the layer in the directory of
# each provider the policy's projections name, .claude/skills for Claude Code and
# .agents/skills for the others, so that /<skill> is reached by its name. The executable plans
# and writes them (`generate skills`), with the projection `generate editors` commits, read
# from the work tree because a skill just seeded is not tracked yet; a hand-written file of
# the same name is kept and named, and a second run writes nothing. It never fails update:
# without the executable, or under a personal layer, it says what it skipped, and any other
# exit is a `failed` line with the executable's own reason.
# mj_update_skill_pointers [check] — check prints what would be written and writes nothing.
mj_update_skill_pointers() {
  local check="${1:-}" bin share rc=0 out err what why
  if mj_personal_active; then
    printf "skip workflow-skill pointers: this layer is personal, and .claude/skills and .agents/skills are the project's (ADR 0145)\n"
    return 0
  fi
  # shellcheck source=rust_bin.sh
  . "$MJ_LIB_DIR/rust_bin.sh"
  bin="$(mj_rust_bin "$MJ_HOME")"
  if [ ! -x "$bin" ]; then
    printf 'skip workflow-skill pointers: the executable is not here (%s), so no /<skill> is projected into .claude/skills or .agents/skills; install the release or set MAJORDOMUS_BIN, then run majordomus update\n' "$bin"
    return 0
  fi
  # the tool's own share, not the layer's: an adopter carries no kinds.yaml of its own
  share="$(mj_rust_share "$MJ_HOME")"
  err="$(mktemp "${TMPDIR:-/tmp}/mj.sp.XXXXXX")"
  out="$( ( [ -z "$share" ] || export MAJORDOMUS_SHARE="$share"
    "$bin" generate skills --discovery filesystem --repo "$MJ_ROOT" ${check:+--check} ) 2>"$err" )" || rc=$?
  [ -z "$out" ] || printf '%s\n' "$out"
  # 10 is also what an invalid policy, manifest or schema exits with: under check it is the
  # answer "something would be written" only when a line above says what
  if [ "$rc" = 10 ] && [ -n "$check" ] && printf '%s\n' "$out" | grep -qE '^(create|update) '; then rc=0; fi
  if [ "$rc" != 0 ]; then
    # check writes nothing; a failed write may have written some of the pointers it named
    if [ -n "$check" ]; then what='nothing written'
    else what='some of the pointers named above may not have been written'; fi
    printf 'failed workflow-skill pointers: majordomus-cli generate skills exited %s; %s; run majordomus update again once the reason below is fixed\n' "$rc" "$what"
    # the reason, without the executable's progress log (lines that open with a timestamp)
    why="$(grep -vE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T' "$err" || true)"
    [ -n "$why" ] || why="$(tail -n 1 "$err")"
    [ -z "$why" ] || printf '%s\n' "$why" | sed 's/^/  /'
  fi
  rm -f "$err"
  return 0
}

# builds multi-line fragment files in $1: PROFILE_TABLE, FINISH_CONTRACT, REQUIRED_SECTIONS.
# A template may include one as a line of its own, {{PROFILE_TABLE}}; the shipped
# bootstraps include none, because a generated instruction file carries no rule of its own.
mj_build_fragments() {
  local d="$1" pf n
  {
    printf '| profile | capability | effort | verbosity | checkpoint | verification |\n|---|---|---|---|---|---|\n'
    for pf in "$MJ_PROFILES_DIR"/*.yaml; do
      n="$(basename "$pf" .yaml)"; mj_load_profile "$n" || continue
      local v=""; [ "$(mj_pro verification.verify_command_required)" = true ] && v="verify command"
      [ "$(mj_pro verification.verify_command_required)" = if_files_changed ] && v="verify command if files changed"
      [ "$(mj_pro verification.regression_test_required)" = true ] && v="$v, regression test"
      [ "$(mj_pro verification.decision_record_required)" = true ] && v="$v, decision record"
      [ "$(mj_pro verification.tracked_record_required)" = true ] && v="$v, tracked record (intent or ADR)"
      printf '| `%s` | %s | %s | %s | %s | %s |\n' "$n" "$(mj_pro capability)" "$(mj_pro effort)" "$(mj_pro verbosity)" "$(mj_pro checkpoint_interval)" "${v#, }"
    done
  } > "$d/PROFILE_TABLE"
  {
    local r
    for r in $(mj_ylist "$MJ_POL_FLAT" verification.finish_requires); do
      case "$r" in
        scope_respected)  printf -- '- **scope respected** — touched files are within the claimed paths\n' ;;
        verification_ran) printf -- '- **verification ran** — `--verify-command` exited 0 and was recorded\n' ;;
        state_updated)    printf -- '- **state updated** — the task record is at or behind HEAD, not diverged\n' ;;
        no_open_blockers) printf -- '- **no open blockers** — no unresolved entry for this task in open-questions.md\n' ;;
        note_present)     printf -- '- **note present** — a handover or completion note with the required sections exists\n' ;;
        *)                printf -- '- **%s**\n' "$r" ;;
      esac
    done
  } > "$d/FINISH_CONTRACT"
  mj_ylist "$MJ_POL_FLAT" handover.required_sections | sed 's/^/`# /; s/$/`/' | paste -sd, - | sed 's/,/, /g' > "$d/REQUIRED_SECTIONS"
}
# the policy values a template or body may name inline
mj_render_tokens() {
  sed -e "s|{{CHECKPOINT_DEFAULT}}|$(mj_pol profiles.checkpoint_interval_default)|g" \
      -e "s|{{DEFAULT_PROFILE}}|$(mj_pol profiles.default)|g" "$1"
}
# replace lines that are exactly {{TOKEN}} with the file $d/TOKEN; inline {{REQUIRED_SECTIONS}} too
mj_expand_blocks() {
  local d="$1"
  awk -v d="$d" '
    { line=$0
      if (match(line,/^\{\{[A-Z_]+\}\}$/)) { tok=substr(line,3,length(line)-4); f=d "/" tok
        if ((getline first < f) >= 0) { print first; while ((getline l < f) > 0) print l; close(f); next } }
      while (match(line,/\{\{REQUIRED_SECTIONS\}\}/)) { f=d "/REQUIRED_SECTIONS"; getline r < f; close(f)
        line=substr(line,1,RSTART-1) r substr(line,RSTART+RLENGTH) }
      print line }'
}
mj_render() { # template, fragment dir, policy sha
  mj_render_tokens "$1" | sed -e "s|{{POLICY_SHA}}|${3:0:12}|g" | mj_expand_blocks "$2"
}
# What update would render for PROVIDER now — the body a stamp covers — by update's own
# path: the same template lookup, the same fragments, the same policy hash, the same
# renderer. For a reader that must know what update would write without writing it.
# mj_render_current PROVIDER -> stdout; 1 when the provider has no template
mj_render_current() {
  local tpl tmp psha
  tpl="$(mj_provider_template "$1")" || return 1
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/mj.rc.XXXXXX")"
  mj_policy_cat > "$tmp/policy.cat"; psha="$(mj_sha256 "$tmp/policy.cat")"
  mj_build_fragments "$tmp"
  mj_render "$tpl" "$tmp" "$psha"
  rm -rf "$tmp"
}

# ---------------------------------------------------------------- the shipped copies
# A profile or skill the tool ships (share/skeleton/profiles/*.yaml and
# share/skeleton/ai/repo/skills/<id>/SKILL.md) reaches every layer (I4820, the owner's answer
# of 2026-11-28): init seeds it, and update adds one only where the layer has no file of that
# name, refreshes a copy whose bytes are still the ones it wrote, and keeps every other file of
# that name, saying so: a file with no row is the layer's own even when its bytes are the
# tool's, and is never stamped. Each file written is a row of the stamp rules/vendor/shipped/MANIFEST,
# the fleet stamp's shape (lib/fleet.sh) with a provenance of its own:
#   # ai-shipped-stamp/v1
#   <sha256> TAB <repository-relative path> TAB profile|skill TAB <source under share/skeleton>
# A row is the memory of a delivery: a stamped file removed afterwards is not added again until
# its row is deleted, and a stamped skill whose bytes match its row is proved by the tool
# (apps/majordomus-cli/src/skill, standing `shipped`). A row is data, never a path to trust:
# one that names anything but the place its kind is delivered to is ignored.
MJ_SHIPPED_STAMP_FORMAT="ai-shipped-stamp/v1"
mj_shipped_stamp() { printf '%s/vendor/shipped/MANIFEST' "$MJ_RULES_DIR"; }

# what the tool ships, one `<kind> TAB <source under the skeleton> TAB <destination>` per file
mj_shipped_sources() {
  local f id
  for f in "$MJ_SKELETON_DIR"/profiles/*.yaml; do
    [ -f "$f" ] && printf 'profile\tprofiles/%s\t%s/%s\n' "${f##*/}" "$(mj_rel "$MJ_PROFILES_DIR")" "${f##*/}"
  done
  for f in "$MJ_SKELETON_DIR"/ai/repo/skills/*/SKILL.md; do
    [ -f "$f" ] || continue
    id="${f%/SKILL.md}"; id="${id##*/}"
    printf 'skill\tai/repo/skills/%s/SKILL.md\t%s/%s/SKILL.md\n' "$id" "$(mj_rel "$MJ_SKILLS_DIR")" "$id"
  done
  return 0
}

# mj_shipped_rows OUT — the stamp's rows, `<sha> TAB <path> TAB <kind> TAB <source>`, into OUT;
# 0 when the stamp is absent or wholly one this version writes, 1 with the reason in
# MJ_SHIPPED_FOREIGN when it exists and is anything else. Wholly ours: a regular file whose
# first line is the format line and every other line a comment, blank, or a row of the form
# the delivery writes (a profile delivered as <profiles>/<name>.yaml from profiles/<name>.yaml,
# a skill as <skills>/<id>/SKILL.md from ai/repo/skills/<id>/SKILL.md, never a fleet- id),
# no path twice, and nothing but printable ASCII and tabs (what the delivery writes; a byte
# beyond is foreign to both readers, which also keeps them from disagreeing over an encoding).
# A trailing CR is dropped from every line first, as the executable's reader drops it, so the
# two read one stamp alike. A stamp read as empty would let the
# first delivery rewrite it, wiping every row and re-adding what the layer removed: anything
# not wholly ours is never read as empty.
MJ_SHIPPED_FOREIGN=""
mj_shipped_rows() {
  local out="$1" stamp; stamp="$(mj_shipped_stamp)"
  MJ_SHIPPED_FOREIGN=""; : > "$out"
  [ -e "$stamp" ] || [ -L "$stamp" ] || return 0
  if [ -L "$stamp" ] || [ ! -f "$stamp" ]; then MJ_SHIPPED_FOREIGN="it is not a regular file"; return 1; fi
  # through the environment, not -v: a path is data, and awk expands escapes in a -v value
  MJ_SHIPPED_FOREIGN="$(o="$out" f="# $MJ_SHIPPED_STAMP_FORMAT" p="$(mj_rel "$MJ_PROFILES_DIR")" s="$(mj_rel "$MJ_SKILLS_DIR")" \
    LC_ALL=C awk -F'\t' '
    { sub(/\r$/, "") }
    NR == 1 { if ($0 != ENVIRON["f"]) { print "its first line is not \"" ENVIRON["f"] "\""; bad = 1; exit } next }
    /[^\t -~]/ { print "line " NR " holds a byte that is not printable ASCII"; bad = 1; exit }
    /^#/ || $0 == "" { next }
    NF == 4 && length($1) == 64 && $1 !~ /[^0-9a-f]/ \
      && (($3 == "profile" && $4 ~ /^profiles\/[a-z0-9][a-z0-9_-]*\.yaml$/ && $2 == ENVIRON["p"] "/" substr($4, 10)) \
       || ($3 == "skill" && $4 ~ /^ai\/repo\/skills\/[a-z][a-z0-9-]*\/SKILL\.md$/ && $4 !~ /^ai\/repo\/skills\/fleet-/ \
           && $2 == ENVIRON["s"] "/" substr($4, 16))) {
      if (seen[$2]++) { print "line " NR " names " $2 " a second time"; bad = 1; exit }
      print > (ENVIRON["o"]); next
    }
    { print "line " NR " is not a row this version writes"; bad = 1; exit }
    END { if (!bad && NR == 0) print "it is empty" }' "$stamp")"
  [ -z "$MJ_SHIPPED_FOREIGN" ] && return 0
  : > "$out"; return 1
}

# mj_shipped_plan OUT — one `<verdict> TAB <kind> TAB <source> TAB <destination> TAB <sha of
# the source>` per shipped file, and the stamp's rows in OUT.rows; 1, with nothing planned,
# when the stamp is not wholly ours (MJ_SHIPPED_FOREIGN says why). The verdicts: add (no
# file, no row), removed (a row, no file), current (the row's bytes, which are the tool's),
# refresh (the row's bytes, and the tool ships others), edited (a row, other bytes), own (no
# row, whatever its bytes; a symlink at the destination or as its directory, dangling or not;
# a file that cannot be read): the layer's own, which nothing here writes through, over or
# into, and never stamps
mj_shipped_plan() {
  local out="$1" kind src dst new have row v
  : > "$out"
  mj_shipped_rows "$out.rows" || return 1
  while IFS=$'\t' read -r kind src dst; do
    new="$(mj_sha256_hex "$MJ_SKELETON_DIR/$src" 2>/dev/null)"
    [ -n "$new" ] || mj_die "$MJ_EX_INTERNAL" "shipped: cannot read $MJ_SKELETON_DIR/$src, which this distribution ships; nothing shipped was written"
    row="$(d="$dst" awk -F'\t' '$2 == ENVIRON["d"] { print $1; exit }' "$out.rows")"
    if [ -L "$MJ_ROOT/$dst" ] || [ -L "$(dirname "$MJ_ROOT/$dst")" ]; then v=own
    elif [ ! -e "$MJ_ROOT/$dst" ]; then v=add; [ -z "$row" ] || v=removed
    else
      have="$(mj_sha256_hex "$MJ_ROOT/$dst" 2>/dev/null)"
      if [ -z "$have" ]; then v=own
      elif [ -n "$row" ]; then
        if [ "$have" != "$row" ]; then v=edited; elif [ "$have" = "$new" ]; then v=current; else v=refresh; fi
      else v=own; fi
    fi
    printf '%s\t%s\t%s\t%s\t%s\n' "$v" "$kind" "$src" "$dst" "$new" >> "$out"
  done < <(mj_shipped_sources)
}

# mj_shipped_report PLAN MODE — what a plan keeps and, for MODE dry, what update would write
mj_shipped_report() {
  local v kind src dst new
  while IFS=$'\t' read -r v kind src dst new; do
    case "$v" in
      add|refresh) [ "$2" != dry ] || printf 'shipped: would %s %s\n' "$v" "$dst" ;;
      own) printf 'shipped: kept %s (the layer'"'"'s own)\n' "$dst" ;;
      edited) printf 'shipped: kept %s (edited since it was added)\n' "$dst" ;;
      removed) printf 'shipped: %s was removed after it was added; delete its row in %s to take it again\n' \
        "$dst" "$(mj_rel "$(mj_shipped_stamp)")" ;;
    esac
  done < "$1"
}

# mj_shipped_stage PLAN STAGE — the profiles the layer will hold once PLAN is delivered, in
# STAGE: what update hashes the policy over before anything is written, so that a refused
# update writes no shipped file and the projections are stamped with the profiles the real
# delivery then lands (test/cases/4790 holds the two equal)
mj_shipped_stage() {
  local v kind src dst new
  mkdir -p "$2"; cp "$MJ_PROFILES_DIR"/*.yaml "$2/" 2>/dev/null || true
  while IFS=$'\t' read -r v kind src dst new; do
    case "$v:$kind" in add:profile|refresh:profile) cp "$MJ_SKELETON_DIR/$src" "$2/${dst##*/}" ;; esac
  done < "$1"
}

# mj_shipped_commit PLAN MODE — write what PLAN adds (init) or adds and refreshes (update):
# every file is first copied beside its destination as .mj-tmp and checked to hold the bytes
# the tool ships, then the stamp is staged the same way; only then does each land, and the
# stamp last. A failure before landing removes every staged file; a failure while landing
# puts back what was there. Either way nothing is left without its row, no row names a file
# that was not written, and the command fails, saying what failed.
mj_shipped_commit() {
  local plan="$1" mode="$2" v kind src dst new got stamp rel work made n=0
  stamp="$(mj_shipped_stamp)"; rel="$(mj_rel "$stamp")"
  work="$(mktemp -d "${TMPDIR:-/tmp}/mj.ship.XXXXXX")"
  cp "$plan.rows" "$work/rows"; : > "$work/staged"; : > "$work/landed"
  while IFS=$'\t' read -r v kind src dst new; do
    case "$mode:$v" in init:add|update:add|update:refresh) ;; *) continue ;; esac
    # recorded before anything is written: a copy that fails half way leaves a .mj-tmp, and a
    # skill's directory may be this delivery's own; the way out removes both
    made=""; [ -d "$(dirname "$MJ_ROOT/$dst")" ] || made="$(dirname "$MJ_ROOT/$dst")"
    printf '%s\t%s\t%s\n' "$v" "$dst" "$made" >> "$work/staged"
    if ! { mkdir -p "$(dirname "$MJ_ROOT/$dst")" && cp "$MJ_SKELETON_DIR/$src" "$MJ_ROOT/$dst.mj-tmp"; } 2>/dev/null; then
      mj_shipped_abort "$work" "cannot write $dst"
    fi
    got="$(mj_sha256_hex "$MJ_ROOT/$dst.mj-tmp" 2>/dev/null)"
    [ -n "$got" ] && [ "$got" = "$new" ] || mj_shipped_abort "$work" "the copy written at $dst does not hold the bytes the tool ships"
    d="$dst" awk -F'\t' '$2 != ENVIRON["d"]' "$work/rows" > "$work/rows.next" \
      && printf '%s\t%s\t%s\t%s\n' "$new" "$dst" "$kind" "$src" >> "$work/rows.next" \
      && mv "$work/rows.next" "$work/rows" || mj_shipped_abort "$work" "cannot record $dst"
    n=$((n + 1))
  done < "$plan"
  if [ "$n" = 0 ]; then rm -rf "${work:?}"; return 0; fi
  [ -f "$stamp" ] || [ "$mode" != init ] || MJ_INIT_CREATED="$MJ_INIT_CREATED $rel"
  if ! { mkdir -p "$(dirname "$stamp")" \
         && { printf '# %s\n' "$MJ_SHIPPED_STAMP_FORMAT"
              printf '# written by majordomus init and update for each profile or skill the tool ships that they wrote here\n'
              LC_ALL=C sort -t"$(printf '\t')" -k2,2 "$work/rows"; } > "$stamp.mj-tmp"; } 2>/dev/null; then
    mj_shipped_abort "$work" "cannot write $rel"
  fi
  while IFS=$'\t' read -r v dst made; do
    if [ "$v" = refresh ] && ! mv "$MJ_ROOT/$dst" "$MJ_ROOT/$dst.mj-old"; then mj_shipped_abort "$work" "cannot replace $dst"; fi
    mv "$MJ_ROOT/$dst.mj-tmp" "$MJ_ROOT/$dst" || mj_shipped_abort "$work" "cannot replace $dst"
    printf '%s\t%s\n' "$v" "$dst" >> "$work/landed"
  done < "$work/staged"
  mv "$stamp.mj-tmp" "$stamp" || mj_shipped_abort "$work" "cannot replace $rel"
  while IFS=$'\t' read -r v dst; do
    rm -f "${MJ_ROOT:?}/${dst:?}.mj-old"
    case "$mode:$v" in
      init:*) MJ_INIT_CREATED="$MJ_INIT_CREATED $dst" ;;
      *:add) printf 'shipped: added %s\n' "$dst" ;;
      *) printf 'shipped: refreshed %s\n' "$dst" ;;
    esac
  done < "$work/landed"
  rm -rf "${work:?}"
}
# the way out of mj_shipped_commit: what landed is put back, what was staged removed (with a
# directory the delivery made), and the command fails naming why. Every put-back is attempted
# whatever the one before it did, under errexit too, and one that fails is named: its file is
# left as it is, beside the .mj-old that holds what was there before
mj_shipped_abort() {
  local work="$1" why="$2" v dst made left="" landed=" "
  while IFS=$'\t' read -r v dst; do
    landed="$landed$dst "
    if [ "$v" = refresh ]; then mv -f "$MJ_ROOT/$dst.mj-old" "$MJ_ROOT/$dst" 2>/dev/null || left="$left $dst"
    else rm -f "${MJ_ROOT:?}/${dst:?}" 2>/dev/null || left="$left $dst"; fi
  done < "$work/landed"
  # then every staged file, and the one in flight: moved aside, its new bytes not landed
  while IFS=$'\t' read -r v dst made; do
    rm -f "${MJ_ROOT:?}/${dst:?}.mj-tmp" 2>/dev/null || left="$left $dst.mj-tmp"
    case "$landed" in *" $dst "*) v=landed ;; esac
    if [ "$v" = refresh ] && [ -e "$MJ_ROOT/$dst.mj-old" ]; then
      mv -f "$MJ_ROOT/$dst.mj-old" "$MJ_ROOT/$dst" 2>/dev/null || left="$left $dst"
    fi
    if [ -n "$made" ] && [ -d "$made" ]; then rmdir "$made" 2>/dev/null || left="$left $(mj_rel "$made")/"; fi
  done < "$work/staged"
  rm -f "$(mj_shipped_stamp).mj-tmp" 2>/dev/null || left="$left $(mj_rel "$(mj_shipped_stamp)").mj-tmp"
  rm -rf "${work:?}" 2>/dev/null || true
  [ -z "$left" ] || mj_die "$MJ_EX_INTERNAL" "shipped: $why; could not put back:$left (each beside its .mj-old, if it has one); repair them by hand"
  mj_die "$MJ_EX_INTERNAL" "shipped: $why; nothing shipped was written"
}

# mj_shipped_deliver MODE — init's whole delivery: what is absent is added and stamped; a
# stamp that is not wholly ours is named and nothing is added. init overwrites nothing and
# keeps quiet about what it keeps; what it created goes into MJ_INIT_CREATED.
mj_shipped_deliver() {
  local tmp; tmp="$(mktemp -d "${TMPDIR:-/tmp}/mj.ship.XXXXXX")"
  if mj_shipped_plan "$tmp/plan"; then mj_shipped_commit "$tmp/plan" "$1"
  else mj_shipped_foreign; fi
  rm -rf "${tmp:?}"
  return 0
}
mj_shipped_foreign() {
  printf 'shipped: %s is not a stamp this version wrote (%s); no shipped profile or skill is added or refreshed until it is: repair it, or move it aside to take every shipped file again\n' \
    "$(mj_rel "$(mj_shipped_stamp)")" "$MJ_SHIPPED_FOREIGN" >&2
}

# Bring an installation created by an older version up to the current layout: create the
# directories this version reads, and seed the skeleton prompt assets when the directory
# is absent entirely. Never overwrites a file, never deletes, never touches state records.
mj_ensure_layout() {
  local skel="$MJ_SKELETON_DIR" d
  for d in "$MJ_STATE_DIR/handovers" "$MJ_STATE_DIR/checkpoints" "$MJ_PROMPTS_DIR"; do
    [ -d "$d" ] || { mkdir -p "$d"; printf 'create %s/\n' "$(mj_rel "$d")"; }
  done
  if [ -d "$skel/prompts" ] && [ -z "$(ls -1 "$MJ_PROMPTS_DIR" 2>/dev/null)" ]; then
    cp "$skel"/prompts/*.md "$MJ_PROMPTS_DIR/" 2>/dev/null || true
    printf 'create %s/ (%s asset(s))\n' "$(mj_rel "$MJ_PROMPTS_DIR")" "$(ls -1 "$MJ_PROMPTS_DIR"/*.md 2>/dev/null | wc -l | tr -d ' ')"
  fi
  for d in decisions open-questions; do
    [ -f "$MJ_STATE_DIR/$d.md" ] || { cp "$skel/templates/$d.md" "$MJ_STATE_DIR/$d.md" 2>/dev/null && printf 'create %s/%s.md\n' "$(mj_rel "$MJ_STATE_DIR")" "$d"; }
  done
}
