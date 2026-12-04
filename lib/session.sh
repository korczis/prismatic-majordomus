#!/usr/bin/env bash
# sourced by several commands; guard against re-sourcing
[ -n "${MJ_LIB_session:-}" ] && return 0 || MJ_LIB_session=1
# session — one execution episode of one worker.
#
# A task is a unit of work and can outlive the worker doing it. A session is the worker's
# sitting: it opens, it may cross several tasks, and it closes. Neither contains the other,
# which is why they are two records rather than one field.
#
# An open session lives in state/sessions-open/<provider session>.yaml and holds only what is
# true at the open. Nothing appends to it while it is open — not checkpoint, not decision,
# not plan. What the episode produced is derived from the ledger when it closes, because the
# ledger already holds those facts and a second mutable account of them is the thing this
# record exists to avoid being.
#
# One episode per provider session, not one per checkout: two windows of the same provider
# open on one worktree are two workers, and folding them into one record stamps one worker's
# ledger lines with the other's id and lets either one's end event close both. state/
# session-current.yaml is the pointer to the episode of this checkout, and lib/common.sh —
# `mj_session_here_file` — is where the whole resolution is written down.

# shellcheck source=project.sh
. "$MJ_LIB_DIR/project.sh"
# the bounded working context this episode freezes when it opens
# shellcheck source=session_context.sh
. "$MJ_LIB_DIR/session_context.sh"
# which of a dirty tree's files are the episode's work product rather than the tool's exhaust
# shellcheck source=changed.sh
. "$MJ_LIB_DIR/changed.sh"

# This process's open episode: the one MJ_SESSION_KEY names, else the one the provider
# session in the environment names when it is open here, else the one the pointer names.
mj_session_file() { mj_session_here_file; }
mj_session_dir()  { printf '%s' "$MJ_STATE_DIR/sessions"; }

# Every episode open in this checkout, as "<key>|<path>", in name order.
mj_session_open_list() {
  local d f
  d="$(mj_session_open_dir)"
  [ -d "$d" ] || return 0
  for f in "$d"/*.yaml; do
    [ -f "$f" ] || continue
    printf '%s|%s\n' "$(basename "$f" .yaml)" "$f"
  done
  return 0
}

# A close that names no episode of its own — no --provider-session, no MJ_SESSION_KEY, no
# provider session in the environment that is open here — resolves through the pointer. With
# one episode open that is the episode; with more, the pointer names the one opened last,
# and closing it is the guess ADR 0164 forbids (decision 2): another worker's episode ended
# and published under a hand-run command. It is refused, naming every key it could mean.
mj_session_close_unambiguous() {
  local outcome="$1" line f w sid n=0 keys="" key=""
  [ -z "${MJ_SESSION_KEY:-}" ] || return 0
  [ "$(mj_session_file)" = "$(mj_session_pointer)" ] || return 0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    f="${line#*|}"
    w="$(sed -n 's/^worktree: //p' "$f" | head -n 1)"
    [ -n "$w" ] && [ "$w" != "$MJ_ROOT" ] && continue
    sid="$(sed -n 's/^session_id: //p' "$f" | head -n 1)"
    n=$((n + 1)); key="${line%%|*}"
    keys="$keys${keys:+, }$sid ($key)"
  done <<EOF
$(mj_session_open_list)
EOF
  [ "$n" -gt 1 ] || return 0
  local again="session close"
  [ "$outcome" = closed ] || again="$again --outcome $outcome"
  mj_die "$MJ_EX_REFUSED" \
    "session close: refused by adr-0164 (a record names the session that wrote it):" \
    "$n episodes are open in this checkout — $keys — and this caller names none of them," \
    "so the one the pointer names would be a guess. Name yours:" \
    "majordomus $again --provider-session <key>, or MJ_SESSION_KEY=<key> majordomus $again" \
    "(e.g. --provider-session $key)"
}

# The key of the episode this close resolved, read off the pointer's link when it came
# through the pointer; nothing when the pointer is a copy, which names no key.
mj_session_close_key() {
  local f
  if [ -n "${MJ_SESSION_KEY:-}" ]; then printf '%s' "$MJ_SESSION_KEY"; return 0; fi
  f="$(mj_session_file)"
  if [ "$f" = "$(mj_session_pointer)" ]; then
    [ -L "$f" ] || return 0
    f="$(readlink "$f")"
  fi
  basename "$f" .yaml
}

# The episodes open here that are not the one being reported. Two windows on one checkout
# is now a supported state rather than a collision, so it is a state the tool says out loud:
# a worker that cannot see the other episode cannot know that the pointer it resolved
# through is a guess between two.
mj_session_others_lines() {
  local mine="$1" line key f sid n=0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    key="${line%%|*}"; f="${line#*|}"
    sid="$(sed -n 's/^session_id: //p' "$f" | head -n 1)"
    [ -n "$sid" ] && [ "$sid" != "$mine" ] || continue
    [ "$n" = 0 ] && printf 'Also open:  '
    [ "$n" = 0 ] || printf '            '
    printf '%s (%s)\n' "$sid" "$key"
    n=$((n + 1))
  done <<EOF
$(mj_session_open_list)
EOF
  return 0
}
mj_session_others_json() {
  local mine="$1" line key f sid first=1
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    key="${line%%|*}"; f="${line#*|}"
    sid="$(sed -n 's/^session_id: //p' "$f" | head -n 1)"
    [ -n "$sid" ] && [ "$sid" != "$mine" ] || continue
    [ "$first" = 1 ] || printf ','
    first=0
    printf '{"session_id":"%s","key":"%s"}' "$(mj_json_esc "$sid")" "$(mj_json_esc "$key")"
  done <<EOF
$(mj_session_open_list)
EOF
  return 0
}

# Aim the pointer at one episode. Relative, so a state directory that is copied or moved
# still resolves; a symlink and not a copy, because two accounts of one open episode is the
# drift the session record exists to avoid. A filesystem that cannot make one gets a copy
# and a warning, because losing the episode would be the worse failure.
#
# Every write goes to a private name and is moved onto the pointer, and the reason is a
# measured corruption rather than tidiness. This used to `rm -f` the pointer and then create
# it, which is two operations with a window between them:
#
#   worker A   rm -f pointer                                 ln -s -> sessions-open/a.yaml
#   worker B                rm -f pointer   ln -s ... FAILS (A got there first)
#   worker B                                                 cp b.yaml pointer
#
# and that last `cp` follows the symlink A has just created, so B's episode record is
# written *over A's episode file*. Measured on 2026-09-11 against master: ten concurrent
# `session start`s in one checkout left ten open episodes carrying seven to nine distinct
# session ids, reproducibly, every round. The episodes that lost their identity went on
# stamping ledger lines with the winner's id, and a close of either key would publish one
# record claiming to be both — which is the exact fault `111_session_per_provider` was
# written to end, arriving through the pointer instead of through the store.
#
# `mv` is rename(2): it replaces the pointer atomically, it never follows the destination,
# and there is no moment in which the pointer does not exist. The temp name carries the pid
# so two workers never contend for it.
mj_session_point_at() {
  local target="$1" p tmp
  p="$(mj_session_pointer)"
  tmp="$p.mj-aim.$$"
  rm -f "$tmp"
  if ln -s "sessions-open/$(basename "$target")" "$tmp" 2>/dev/null && mv -f "$tmp" "$p" 2>/dev/null; then
    return 0
  fi
  rm -f "$tmp"
  # No symlinks on this filesystem. The copy goes to the private name too and is moved into
  # place for the same reason: a copy written straight onto the pointer is the write that
  # followed somebody else's link.
  cp "$target" "$tmp" 2>/dev/null && mv -f "$tmp" "$p" 2>/dev/null || { rm -f "$tmp"; return 0; }
  mj_err "warning: $(mj_rel "$p") is a copy, not a link; this filesystem has no symlinks"
  return 0
}
# Where a closed record is written and read from: the layer's tracked sessions section when
# the manifest names one, and the checkout-local store when it does not. A closed episode is
# a shared object of the layer (ADR 0014); the open one never is.
mj_session_store() {
  if [ -n "${MJ_SESSIONS_DIR:-}" ]; then printf '%s' "$MJ_SESSIONS_DIR"; else mj_session_dir; fi
}
# The section exists the moment a record needs it, and it carries its contract from the
# distribution: a directory of the layer without one is a finding (ADR 0011), and the
# episode that created it did not cause that.
mj_session_store_ready() {
  local dir; dir="$(mj_session_store)"
  mkdir -p "$dir"
  [ -n "${MJ_SESSIONS_DIR:-}" ] || return 0
  [ -f "$dir/README.md" ] && return 0
  [ -f "$MJ_SKELETON_DIR/ai/repo/sessions/README.md" ] || return 0
  cp "$MJ_SKELETON_DIR/ai/repo/sessions/README.md" "$dir/README.md"
}
# Where a close writes its record, which is not always where records are read from: on the
# trunk a tracked section would leave the trunk dirty with a file only a pull request may
# bring, so the record waits in the outbox instead (ADR 0091, amendment of 2026-10-15). A
# layer without a sessions section writes to the checkout-local store as before.
mj_session_outbox_dir() { printf '%s/sessions' "$(mj_outbox_dir)"; }
mj_session_write_store() {
  if [ -n "${MJ_SESSIONS_DIR:-}" ] && mj_on_trunk; then mj_session_outbox_dir; else mj_session_store; fi
}
# The write store exists the moment a record needs it; the tracked section also gets its
# contract (mj_session_store_ready), the outbox needs none.
mj_session_write_store_ready() {
  if [ "$1" = "$(mj_session_store)" ]; then mj_session_store_ready; else mkdir -p "$1"; fi
}
# The record of one episode, wherever a close wrote it: the store or the outbox. The
# exclusion is mj_publish_record's staging name, see the close below.
mj_session_find_record() {
  local sid="$1" d
  for d in "$(mj_session_store)" "$(mj_session_outbox_dir)"; do
    [ -d "$d" ] || continue
    grep -rl --exclude='.tmp.*' "^session_id: $sid\$" "$d" 2>/dev/null | head -n 1
  done | head -n 1
}
# The session_id of an outbox file that is a session record — session/v1 front matter that
# names one — and nothing for any other file. The drain, the carry and doctor ask the same
# question of the same files, so it is answered in one place.
mj_session_outbox_record_sid() {
  local f="$1" sid
  sid="$(awk 'NR == 1 && !/^---[ \t]*$/ { exit } NR > 1 && /^---[ \t]*$/ { exit }
              /^session_id: / { sub(/^session_id: /, ""); print; exit }' "$f" 2>/dev/null)"
  [ -n "$sid" ] || return 0
  grep -q '^schema: session/v1$' "$f" 2>/dev/null || return 0
  printf '%s' "$sid"
}
# The other half of the outbox (ADR 0091, amendment of 2026-10-15, slice 2): an episode
# boundary off the trunk moves what a trunk episode staged into the tracked sections, where
# this branch's pull request carries it to the trunk. Each file moves unchanged under its
# own name, so a record still names the session that wrote it and the branch it closed on,
# never the episode that carried it.
#
# Exactly once, by identity: a session record the section already holds (by session_id) and
# a candidate whose id is already decided there (promoted or superseded) are retired from the
# outbox, not written again; a candidate still a candidate goes through derive's own atomic
# write, which says `unchanged` for the same bytes. A file that is not a record is named on
# stderr and left where it is: moving it would put an invalid file into a tracked section,
# and removing it would drop whatever it was. Every line goes to stderr, because a close's
# stdout is the path of its record. Nothing to carry says nothing.
mj_session_outbox_drain() {
  mj_on_trunk && return 0
  local sbox cbox f sid store dest kept=0
  sbox="$(mj_session_outbox_dir)"; cbox="$(mj_outbox_dir)/candidates"
  [ -d "$sbox" ] || [ -d "$cbox" ] || return 0
  mj_lock_take "$MJ_STATE_DIR/locks/outbox-drain" || true
  store="$(mj_session_store)"
  for f in "$sbox"/*.md; do
    [ -f "$f" ] || continue
    sid="$(mj_session_outbox_record_sid "$f")"
    if [ -z "$sid" ]; then
      mj_err "outbox: $(mj_rel "$f") is not a session record (no session/v1 front matter with a session_id); left in the outbox"
      kept=$((kept + 1)); continue
    fi
    if grep -rlq --exclude='.tmp.*' "^session_id: $sid\$" "$store" 2>/dev/null; then
      rm -f "$f"; mj_err "outbox: $sid is already tracked; the staged copy is retired"; continue
    fi
    mj_session_store_ready
    dest="$store/$(basename "$f")"
    if [ -e "$dest" ]; then
      mj_err "outbox: $(mj_rel "$dest") exists and is another episode's; $(mj_rel "$f") is left in the outbox"
      kept=$((kept + 1)); continue
    fi
    if cp "$f" "$dest" 2>/dev/null; then
      rm -f "$f"; mj_err "outbox: carried $(mj_rel "$dest")"
    else
      rm -f "$dest"; mj_err "outbox: could not write $(mj_rel "$dest"); $(mj_rel "$f") is left in the outbox"
      kept=$((kept + 1))
    fi
  done
  if [ -d "$cbox" ]; then
    # shellcheck source=knowledge.sh
    . "$MJ_LIB_DIR/knowledge.sh"
    local cdir id st verb
    cdir="$(mj_knowledge_candidates_dir)"
    for f in "$cbox"/*.md; do
      [ -f "$f" ] || continue
      id="$(basename "$f" .md)"
      if ! sed -n '1p' "$f" | grep -q '^---[ \t]*$' || ! grep -q '^schema: knowledge/v1$' "$f" \
          || ! grep -qx "id: $id" "$f"; then
        mj_err "outbox: $(mj_rel "$f") is not a knowledge record (no knowledge/v1 front matter whose id is its file name); left in the outbox"
        kept=$((kept + 1)); continue
      fi
      st=""; [ -f "$cdir/$id.md" ] && st="$(mj_knowledge_record_status "$cdir/$id.md")"
      if [ -n "$st" ] && [ "$st" != candidate ]; then
        rm -f "$f"; mj_err "outbox: $id is already decided ($st); the staged copy is retired"; continue
      fi
      mj_knowledge_candidates_ready || { mj_err "outbox: cannot create $(mj_rel "$cdir")/"; kept=$((kept + 1)); continue; }
      if verb="$(mj_knowledge_write_record "$cdir" "$id" "$f")"; then
        rm -f "$f"
        case "$verb" in
          unchanged) mj_err "outbox: $id is already tracked; the staged copy is retired" ;;
          *) mj_err "outbox: carried $(mj_rel "$cdir")/$id.md" ;;
        esac
      else
        mj_err "outbox: could not write $(mj_rel "$cdir")/$id.md; $(mj_rel "$f") is left in the outbox"
        kept=$((kept + 1))
      fi
    done
  fi
  mj_lock_release
  [ "$kept" = 0 ] || mj_err "outbox: $kept file(s) stay in $(mj_rel "$(mj_outbox_dir)")/ (run: majordomus doctor)"
  return 0
}

# ---------------------------------------------------------------- the record reaches a reader
# A record nobody committed reaches nobody. Every surface that reads session records — the
# site's /sessions/ pages, the Rust index, the registry, `session list` in another clone —
# reads the *tracked* tree, so a record left in the working tree is written, validated,
# counted healthy, and invisible everywhere a reader would look. Two routes take it there,
# chosen by where the close happened (mj_session_record_publish): off the trunk the record is
# committed onto the branch it closed on, and that branch's pull request carries it; on the
# trunk, which changes only through pull requests, the outbox is carried to a branch of its
# own and a pull request of its own (mj_session_outbox_carry).
#
# The commit is called by the end hook and by a hand `session close` alike, so a record does
# not depend on which of the two ended the episode. The carry is not: it pushes, a push runs
# the repository's pre-push, and in this repository that takes minutes, which no end hook and
# no person closing a window should wait on. So on the trunk a close only says where the
# record waits, and `majordomus recover outbox` (or `recover all`) carries it when asked. Neither may make a failure the last thing
# that happens to somebody closing a window: every path returns 0 and reports on stderr,
# because a close's stdout is the path of its record.

# A git operation the worker has left half-done, named by the file git keeps for it, or
# nothing. A commit made while one is in progress lands inside it: a record committed during
# a merge becomes part of whatever the worker resolves, one committed during a rebase or a
# multi-commit cherry-pick (the sequencer) is replayed or dropped with the commits around it,
# and one committed during a bisect moves the commit being judged.
mj_session_git_midway() {
  local p g
  for p in MERGE_HEAD CHERRY_PICK_HEAD REVERT_HEAD BISECT_LOG sequencer rebase-merge rebase-apply; do
    g="$(mj_git rev-parse --git-path "$p" 2>/dev/null)" || continue
    case "$g" in /*) ;; *) g="$MJ_ROOT/$g" ;; esac
    if [ -e "$g" ]; then printf '%s' "$p"; return 0; fi
  done
  return 0
}

# Off the trunk: commit one record onto the branch it closed on.
#
# It must not run the commit hooks. `.githooks/pre-commit` runs `doctor`, the worktree guard
# and the pages freshness check — together far longer than a provider allows an end hook,
# which would kill the commit halfway. So the commit is made with plumbing: a tree composed
# from HEAD plus this one path in a temporary index, a commit object on top of HEAD, and a
# compare-and-swap of the ref. No hook has anything to run, because no porcelain runs.
#
# It must not commit anything else. Composing the tree from HEAD rather than from the index
# means whatever the worker had staged stays staged and uncommitted — the record is the only
# path in the commit, always, whatever state the tree was in when the window closed.
#
# It never writes the trunk (a close there leaves the record in the outbox, and this refuses
# on its own as well), never commits onto a detached HEAD, where the commit would belong to no
# branch and be lost at the next checkout, never into a merge, cherry-pick, revert, bisect or
# rebase in progress, and adds no commit whose tree is its parent's: a second close of an
# episode whose record is already committed has nothing to add. The label names the caller in every line it prints.
mj_session_commit_record() {
  local abs="$1" label="${2:-session}" rel idx tree parent new msg midway
  case "$abs" in ''|/*) ;; *) abs="$MJ_ROOT/$abs" ;; esac
  [ -n "$abs" ] && [ -f "$abs" ] || return 0
  [ "$(mj_pol session.commit_record_on_end)" != false ] || return 0
  # A personal layer's record is one person's: committing it would put a file of the layer
  # on a branch other people share (ADR 0145). It stays where it was written.
  mj_personal_active && return 0
  mj_on_trunk && return 0
  mj_git symbolic-ref -q HEAD >/dev/null 2>&1 || return 0   # detached: no branch to hold it
  rel="$(mj_rel "$abs")"
  case "$rel" in /*) return 0 ;; esac          # outside the repository: not ours to commit
  midway="$(mj_session_git_midway)"
  if [ -n "$midway" ]; then
    mj_err "$label: the record is not committed while a ${midway} is in progress; it stays in the working tree for the worker to commit"
    return 0
  fi

  # The publisher writes records 0600; a committed file in this repository is 0644, and the
  # mode is part of the tree, so a record committed as 0600 would differ from the same
  # record written by anybody else.
  chmod 644 "$abs" 2>/dev/null || true

  parent="$(mj_git rev-parse HEAD 2>/dev/null)" || return 0
  [ -n "$parent" ] || return 0

  # The real index gets the path too, so that after the ref moves the index still matches
  # HEAD for it. Without this the record is in HEAD and not in the index, and `git status`
  # reports the record this function just published as a staged deletion.
  mj_git add -- "$rel" 2>/dev/null || return 0

  idx="$(mktemp "${TMPDIR:-/tmp}/mj.cidx.XXXXXX")"; rm -f "$idx"
  GIT_INDEX_FILE="$idx" mj_git read-tree "$parent" 2>/dev/null || { rm -f "$idx"; return 0; }
  GIT_INDEX_FILE="$idx" mj_git add -- "$rel" 2>/dev/null || { rm -f "$idx"; return 0; }
  tree="$(GIT_INDEX_FILE="$idx" mj_git write-tree 2>/dev/null)" || { rm -f "$idx"; return 0; }
  rm -f "$idx"
  [ -n "$tree" ] || return 0
  [ "$tree" != "$(mj_git rev-parse -q --verify "$parent^{tree}" 2>/dev/null || true)" ] || return 0

  msg="chore(session): record $(basename "$abs" .md)

The episode's own record, committed by the lifecycle that wrote it: a record left in
the working tree reaches no surface that reads session records.
"
  new="$(printf '%s' "$msg" | mj_git commit-tree "$tree" -p "$parent" 2>/dev/null)" || return 0
  [ -n "$new" ] || return 0
  mj_git update-ref -m "session record" HEAD "$new" "$parent" 2>/dev/null || return 0
  mj_err "$label: record committed as ${new:0:7}"

  mj_session_push_record "$new" "$label"
  return 0
}

# A git or gh call that talks to a remote, run so that it can never stop to ask: no terminal
# prompt for a password and no ssh prompt for a passphrase or a host key. A lifecycle step that
# blocks on a prompt nobody sees hangs until something kills it.
mj_session_net() {
  GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="${GIT_SSH_COMMAND:-ssh} -o BatchMode=yes" "$@"
}

# Publishing the commit. A branch whose commits reach no remote is invisible to every other
# worker and one disk away from being lost, and an episode record is precisely the thing
# another worker reads. But a push is the one step here that can affect somebody else, so it
# is the most conservative one available: only the current branch, only when the remote is
# strictly behind it, never forced, never a hook, and never a failure that surfaces.
mj_session_push_record() {
  local new="$1" label="${2:-session}" branch remote upstream
  [ "$(mj_pol session.push_record_on_end)" != false ] || return 0
  mj_personal_active && return 0               # nothing of a personal layer is pushed
  branch="$(mj_git branch --show-current 2>/dev/null)" || return 0
  [ -n "$branch" ] || return 0                 # detached: nothing to publish onto
  remote="$(mj_git config "branch.$branch.remote" 2>/dev/null)" || remote=""
  [ -n "$remote" ] || remote=origin
  mj_session_net mj_git ls-remote --exit-code --heads "$remote" "$branch" >/dev/null 2>&1 || return 0
  mj_session_net mj_git fetch -q "$remote" "$branch" 2>/dev/null || return 0
  upstream="$(mj_git rev-parse "$remote/$branch" 2>/dev/null)" || return 0
  # Only a fast-forward, decided here rather than left to the remote: a push that the remote
  # rejects prints a wall of text at somebody who is closing a window, and a push that the
  # remote *accepts* after a local merge would publish work this function never looked at.
  mj_git merge-base --is-ancestor "$upstream" "$new" 2>/dev/null || {
    mj_err "$label: the record is committed but $remote/$branch has moved; it will go out with the next push"
    return 0; }
  # The push runs through `.githooks/pre-push` like any other, deliberately. That hook asks
  # `majordomus finish --check` — whether the task may be published — and for most of a
  # task's life the answer is no. So this push often will not go out, and that is the
  # correct outcome rather than a limitation to engineer around: the record is already
  # committed, it is already on the branch, and it travels with the worker's next push.
  # Bypassing the hook to publish a record sooner would mean this path, alone in the tool,
  # decides that a repository's own push contract does not apply to it.
  if mj_session_net mj_git push -q --no-follow-tags "$remote" "HEAD:refs/heads/$branch" 2>/dev/null; then
    mj_err "$label: record pushed to $remote/$branch"
  else
    mj_err "$label: the record is committed; the push contract did not admit it now, so it goes out with the next push"
  fi
  return 0
}

# The branch that carries this checkout's trunk outbox: one per checkout, so two clones on
# the same trunk never push onto each other's branch, and stable, so every close refreshes
# the same pull request instead of opening another.
mj_session_records_branch() { printf 'chore/session-records-%s' "$(mj_worktree_id)"; }

# What a carry did, for a caller that reports it (recover): records a push delivered to the
# branch (or, under --check, would deliver) and outbox copies it retired (or would retire).
MJ_OUTBOX_CARRIED=0; MJ_OUTBOX_RETIRED=0

# On the trunk: carry the outbox to master by the route the trunk allows, a pull request. Only
# `recover outbox` and `recover all` call this; no lifecycle step does (see above).
#
# The outbox was drained only by a later episode boundary off the trunk in the same clone, and
# a primary checkout lives on the trunk, so its outbox never emptied: on 2026-12-02 no tracked
# record in this repository was newer than 2026-11-05. This carries it from where it is.
#
# The branch is built by plumbing and never by checking anything out: the parent is the
# remote records branch while it is still unmerged, else the trunk's tip; the tree is the
# parent's plus each outbox record the parent does not hold by session_id, composed in a
# temporary index; the commit is pushed to the branch with a plain push, so only a fast-
# forward or a creation is accepted and a refusal changes nothing. HEAD, the index, the
# working tree and every local branch are left exactly as they were, which is what lets this
# run on the trunk at all. Each record goes unchanged, under its own name and as 0644, so it
# is the same object a branch episode's drain would have committed.
#
# An outbox copy is retired only once HEAD's tracked section holds its session_id, that is
# once the pull request has landed and the trunk has been pulled — never because a push
# succeeded: a branch nobody merges is not the trunk, and the copy is the record's only local
# trace until it is. A file of the same identity sitting untracked in the working tree is not
# that: it can still be deleted or never committed. Doctor fails when a copy has waited past
# the stale threshold on no remote ref.
#
# The derived data (site/data/generated/sessions.json, site/content/sessions/) is not
# regenerated here: deriving inside a close is far too slow for an end hook, and the landing
# seat derives the pull request before it lands it.
#
# --check writes nothing and asks no remote and no forge: it reads the remote-tracking refs
# the last fetch left and says what a carry would do.
mj_session_outbox_carry() {
  local check=0
  [ "${1:-}" = --check ] && check=1
  MJ_OUTBOX_CARRIED=0; MJ_OUTBOX_RETIRED=0
  [ -n "${MJ_SESSIONS_DIR:-}" ] || return 0     # no tracked section: nothing to carry to
  local sbox store rel
  sbox="$(mj_session_outbox_dir)"; store="$(mj_session_store)"; rel="$(mj_rel "$store")"
  [ -d "$sbox" ] || return 0
  case "$rel" in /*) return 0 ;; esac
  [ -n "${MJ_POL_FLAT:-}" ] || mj_load_policy 2>/dev/null || true
  local f sid n=0
  for f in "$sbox"/*.md; do [ -f "$f" ] && n=$((n + 1)); done
  [ "$n" -gt 0 ] || return 0
  if [ "$(mj_pol session.commit_record_on_end)" = false ] || [ "$(mj_pol session.push_record_on_end)" = false ]; then
    mj_err "outbox: session.commit_record_on_end or push_record_on_end is false, so nothing carries the $n staged record(s); they stay in $(mj_rel "$sbox")/"
    return 0
  fi
  mj_personal_active && return 0               # nothing of a personal layer is pushed
  # One carry at a time per checkout: two racing would each build a commit on the same parent,
  # and the second push would be refused as a non-fast-forward. A check writes nothing, so it
  # takes no lock and cannot hold one up.
  if [ "$check" = 1 ]; then
    mj_session_outbox_carry_run "$check" "$sbox" "$store" "$rel"
    return 0
  fi
  local lock="$MJ_STATE_DIR/locks/outbox-carry"
  if ! mj_session_carry_lock "$lock"; then
    mj_err "outbox: another carry holds $(mj_rel "$lock") (process ${MJ_CARRY_HOLDER:-unknown}); this one refuses rather than race it, and the $n staged record(s) wait for it"
    return 0
  fi
  mj_session_outbox_carry_run "$check" "$sbox" "$store" "$rel"
  mj_session_carry_unlock "$lock"
  return 0
}

# The carry's lock, held by a process id and not by an age. `mj_lock_take` calls a lock older
# than MJ_LOCK_STALE (60 s by default) abandoned and takes it, and a carry's push runs the
# repository's pre-push, which can take minutes: an age-judged lock would be broken while the
# push it guards is still running. So the holder writes its pid into the lock, and the lock is
# abandoned only once that process is gone, asked with `ps`, which also answers for a process
# of another user where `kill -0` is refused. A carry that finds the lock held refuses at once
# and never waits behind a push. A lock with no pid is a holder between its mkdir and its
# write; it is abandoned only past MJ_LOCK_STALE, which no live holder takes to write one line.
MJ_CARRY_HOLDER=""
mj_session_carry_lock() {
  local lock="$1" pid age
  mkdir -p "$(dirname "$lock")" 2>/dev/null || true
  if ! mkdir "$lock" 2>/dev/null; then
    pid="$(cat "$lock/pid" 2>/dev/null || true)"
    if [ -n "$pid" ]; then
      if ps -p "$pid" >/dev/null 2>&1; then MJ_CARRY_HOLDER="$pid"; return 1; fi
    else
      age="$(mj_file_age_secs "$lock")"
      if [ -z "$age" ] || [ "$age" -le "${MJ_LOCK_STALE:-60}" ]; then MJ_CARRY_HOLDER="starting"; return 1; fi
    fi
    rm -f "$lock/pid"; rmdir "$lock" 2>/dev/null || true
    if ! mkdir "$lock" 2>/dev/null; then MJ_CARRY_HOLDER="another process"; return 1; fi
  fi
  printf '%s\n' "$$" > "$lock/pid"
  return 0
}
mj_session_carry_unlock() { rm -f "$1/pid"; rmdir "$1" 2>/dev/null || true; }
mj_session_outbox_carry_run() {
  local check="$1" sbox="$2" store="$3" rel="$4" f sid n
  local waits; waits="the outbox keeps them (run: majordomus recover outbox)"
  local list tracked; list="$(mktemp "${TMPDIR:-/tmp}/mj.ocl.XXXXXX")"
  tracked="$(mktemp "${TMPDIR:-/tmp}/mj.oct.XXXXXX")"
  mj_git grep -h -e '^session_id: ' HEAD -- "$rel" 2>/dev/null | sed 's/^session_id: //' > "$tracked" || true
  for f in "$sbox"/*.md; do
    [ -f "$f" ] || continue
    sid="$(mj_session_outbox_record_sid "$f")"
    [ -n "$sid" ] || continue                  # the drain and doctor name a file that is not a record
    if grep -qxF -- "$sid" "$tracked"; then
      MJ_OUTBOX_RETIRED=$((MJ_OUTBOX_RETIRED + 1))
      if [ "$check" = 1 ]; then
        mj_err "outbox: $sid is tracked in this checkout; its staged copy would be retired"
      else
        rm -f "$f"; mj_err "outbox: $sid is already tracked; the staged copy is retired"
      fi
      continue
    fi
    printf '%s\t%s\n' "$sid" "$f" >> "$list"
  done
  rm -f "$tracked"
  n="$(grep -c . "$list" 2>/dev/null || true)"
  if [ "${n:-0}" = 0 ]; then rm -f "$list"; return 0; fi

  local tref remote trunk branch
  tref="$(mj_git_trunk_ref)"
  if [ -z "$tref" ]; then
    mj_err "outbox: no remote default branch is known here (git remote set-head <remote> --auto), so nothing carries the $n staged record(s); $waits"
    rm -f "$list"; return 0
  fi
  tref="${tref#refs/remotes/}"; remote="${tref%%/*}"; trunk="${tref#*/}"
  branch="$(mj_session_records_branch)"

  if [ "$check" = 0 ]; then
    local rc=0
    if ! mj_session_net mj_git fetch -q "$remote" "+refs/heads/$trunk:refs/remotes/$remote/$trunk" 2>/dev/null; then
      mj_err "outbox: $remote/$trunk could not be fetched; $waits"
      rm -f "$list"; return 0
    fi
    mj_session_net mj_git ls-remote --exit-code --heads "$remote" "refs/heads/$branch" >/dev/null 2>&1 || rc=$?
    case "$rc" in
      0) mj_session_net mj_git fetch -q "$remote" "+refs/heads/$branch:refs/remotes/$remote/$branch" 2>/dev/null || rc=1 ;;
      2) mj_git update-ref -d "refs/remotes/$remote/$branch" 2>/dev/null || true ;;
    esac
    if [ "$rc" != 0 ] && [ "$rc" != 2 ]; then
      mj_err "outbox: $remote/$branch could not be read; $waits"
      rm -f "$list"; return 0
    fi
  fi

  local ttip tip parent open=0
  ttip="$(mj_git rev-parse -q --verify "refs/remotes/$remote/$trunk^{commit}" 2>/dev/null)" || ttip=""
  if [ -z "$ttip" ]; then
    mj_err "outbox: $remote/$trunk is not known here; $waits"
    rm -f "$list"; return 0
  fi
  tip="$(mj_git rev-parse -q --verify "refs/remotes/$remote/$branch^{commit}" 2>/dev/null)" || tip=""
  # A records branch the trunk already contains has landed; the next carry starts again from
  # the trunk, which is still a fast-forward of that branch, so the same branch name serves.
  if [ -n "$tip" ] && ! mj_git merge-base --is-ancestor "$tip" "$ttip" 2>/dev/null; then
    parent="$tip"; open=1
  else
    parent="$ttip"
  fi

  # What the parent already holds, by identity, in one pass over its tree.
  local have new_list base
  have="$(mktemp "${TMPDIR:-/tmp}/mj.och.XXXXXX")"; new_list="$(mktemp "${TMPDIR:-/tmp}/mj.ocn.XXXXXX")"
  mj_git grep -h -e '^session_id: ' "$parent" -- "$rel" 2>/dev/null | sed 's/^session_id: //' > "$have" || true
  while IFS="$(printf '\t')" read -r sid f; do
    [ -n "$sid" ] || continue
    grep -qxF -- "$sid" "$have" && continue
    base="$(basename "$f")"
    if mj_git cat-file -e "$parent:$rel/$base" 2>/dev/null; then
      mj_err "outbox: $rel/$base on $remote is another episode's; $(mj_rel "$f") is left in the outbox"
      continue
    fi
    printf '%s\t%s\n' "$sid" "$f" >> "$new_list"
  done < "$list"
  rm -f "$list" "$have"
  n="$(grep -c . "$new_list" 2>/dev/null || true)"; n="${n:-0}"

  if [ "$check" = 1 ]; then
    # shellcheck disable=SC2034  # read by lib/recover.sh, which reports what a check would do
    MJ_OUTBOX_CARRIED="$n"
    if [ "$n" -gt 0 ]; then
      mj_err "outbox: would carry $n record(s) to $remote/$branch on ${parent:0:7} and open or refresh its pull request against $trunk"
    elif [ "$open" = 1 ]; then
      mj_err "outbox: every staged record is on $remote/$branch already; its pull request against $trunk would be refreshed"
    else
      mj_err "outbox: every staged record is on $remote/$trunk already; each copy is retired once this checkout holds it (git pull --ff-only)"
    fi
    rm -f "$new_list"; return 0
  fi

  if [ "$n" -gt 0 ]; then
    local idx tree new blob msg sids
    idx="$(mktemp "${TMPDIR:-/tmp}/mj.ocidx.XXXXXX")"; rm -f "$idx"
    sids="$(cut -f1 "$new_list" | sed 's/^/- /')"
    if ! GIT_INDEX_FILE="$idx" mj_git read-tree "$parent" 2>/dev/null; then
      mj_err "outbox: could not read $remote/$trunk's tree; $waits"
      rm -f "$idx" "$new_list"; return 0
    fi
    local unstaged=""
    while IFS="$(printf '\t')" read -r sid f; do
      [ -n "$sid" ] || continue
      blob="$(mj_git hash-object -w -- "$f" 2>/dev/null)" || blob=""
      if [ -z "$blob" ] || ! GIT_INDEX_FILE="$idx" mj_git update-index --add \
          --cacheinfo "100644,$blob,$rel/$(basename "$f")" 2>/dev/null; then
        unstaged="$f"; break
      fi
    done < "$new_list"
    if [ -n "$unstaged" ]; then
      mj_err "outbox: could not stage $(mj_rel "$unstaged"); $waits"
      rm -f "$idx" "$new_list"; return 0
    fi
    # The section carries its contract wherever it is created (mj_session_store_ready); a
    # trunk without the section yet gets it from the distribution in the same commit.
    if ! mj_git cat-file -e "$parent:$rel/README.md" 2>/dev/null \
        && [ -f "$MJ_SKELETON_DIR/ai/repo/sessions/README.md" ]; then
      blob="$(mj_git hash-object -w -- "$MJ_SKELETON_DIR/ai/repo/sessions/README.md" 2>/dev/null)" || blob=""
      [ -z "$blob" ] || GIT_INDEX_FILE="$idx" mj_git update-index --add \
        --cacheinfo "100644,$blob,$rel/README.md" 2>/dev/null || true
    fi
    tree="$(GIT_INDEX_FILE="$idx" mj_git write-tree 2>/dev/null)" || tree=""
    rm -f "$idx"
    msg="chore(session): the records of $n episode(s) closed on the trunk

Carried from the checkout-local outbox by the lifecycle: on the trunk a closed
episode's record waits there, and only a pull request may bring it to $trunk.

$sids
"
    new=""
    [ -z "$tree" ] || new="$(printf '%s' "$msg" | mj_git commit-tree "$tree" -p "$parent" 2>/dev/null)" || new=""
    if [ -z "$new" ]; then
      mj_err "outbox: could not compose the records commit; $waits"
      rm -f "$new_list"; return 0
    fi
    local out
    if ! out="$(mj_session_net mj_git push -q --no-follow-tags "$remote" "$new:refs/heads/$branch" 2>&1)"; then
      mj_err "outbox: $remote refused $branch ($(printf '%s\n' "$out" | grep -v '^ *$' | tail -n 1)); the $n record(s) are not carried and $waits"
      rm -f "$new_list"; return 0
    fi
    # shellcheck disable=SC2034  # read by lib/recover.sh, which reports what a carry did
    MJ_OUTBOX_CARRIED="$n"
    mj_err "outbox: carried $n record(s) to $remote/$branch as ${new:0:7}"
    tip="$new"; open=1
  fi
  rm -f "$new_list"

  if [ "$open" = 1 ]; then
    # The pull request lists every record the branch adds to the trunk, not only this run's.
    local p ids=""
    while IFS= read -r p; do
      [ -n "$p" ] || continue
      sid="$(mj_git show "$tip:$p" 2>/dev/null | sed -n 's/^session_id: //p' | head -n 1)" || sid=""
      [ -z "$sid" ] || ids="$ids $sid"
    done <<EOF
$(mj_git diff --name-only --diff-filter=A "$ttip" "$tip" -- "$rel" 2>/dev/null || true)
EOF
    # shellcheck disable=SC2086  # the ids are one word each, split on purpose
    mj_session_records_pr "$remote" "$trunk" "$branch" $ids
  elif [ "$n" = 0 ]; then
    mj_err "outbox: every staged record is on $remote/$trunk already; each copy is retired once this checkout holds it (git pull --ff-only)"
  fi
  return 0
}

# Open the records branch's pull request, or say it is already open. The forge is reached
# only through `gh`, and a machine without it, or without a login, gets the one command that
# opens it instead of a failure: the branch is pushed either way, and the pull request is a
# step a person can take. MJ_GH_BIN names another executable, which is how a test reaches a
# stub instead of a real forge.
mj_session_records_pr() {
  local remote="$1" trunk="$2" branch="$3"; shift 3
  local gh="${MJ_GH_BIN:-gh}" n=$# num body title out sid repo
  # The forge repository, named rather than left to gh's own guess between remotes: the owner
  # and name of the remote's configured URL when it is GitHub's, nothing otherwise.
  repo="$(mj_session_github_repo "$remote")"
  local open_it="gh pr create${repo:+ --repo $repo} --base $trunk --head $branch"
  if ! command -v "$gh" >/dev/null 2>&1 \
      || ! (cd "$MJ_ROOT" && GH_PROMPT_DISABLED=1 mj_session_net "$gh" auth status) >/dev/null 2>&1; then
    mj_err "outbox: pushed to $remote/$branch; open the pull request: $open_it"
    return 0
  fi
  if ! num="$(cd "$MJ_ROOT" && GH_PROMPT_DISABLED=1 mj_session_net "$gh" pr list ${repo:+--repo "$repo"} --head "$branch" --base "$trunk" \
      --state open --json number --jq '.[0].number // empty' 2>/dev/null)"; then
    mj_err "outbox: pushed to $remote/$branch; the forge could not be asked for its pull request: $open_it"
    return 0
  fi
  if [ -n "$num" ]; then
    mj_err "outbox: refreshed #$num, which carries $n record(s) from $remote/$branch to $trunk"
    return 0
  fi
  title="chore(session): the records of episodes closed on $trunk"
  body="$(mktemp "${TMPDIR:-/tmp}/mj.ocpr.XXXXXX")"
  # shellcheck disable=SC2016  # the backticks are Markdown, not a substitution
  {
    printf 'The records of %s episode(s) closed on `%s` in one checkout, carried from its outbox.\n\n' "$n" "$trunk"
    for sid in "$@"; do printf -- '- `%s`\n' "$sid"; done
    printf '\nEach record is unchanged and under its own name in `%s/`. A later close in\n' \
      "$(mj_rel "$(mj_session_store)")"
    printf 'the same checkout adds its record to this branch, so this pull request is refreshed in place.\n\n'
    printf 'The derived data (`site/data/generated/sessions.json`, `site/content/sessions/`) is not\n'
    printf 'regenerated here: the landing seat derives this pull request before it lands it, so its own\n'
    printf 'CI is red on core-check until then.\n'
  } > "$body"
  if out="$(cd "$MJ_ROOT" && GH_PROMPT_DISABLED=1 mj_session_net "$gh" pr create ${repo:+--repo "$repo"} --base "$trunk" --head "$branch" \
      --title "$title" --body-file "$body" 2>&1)"; then
    mj_err "outbox: opened $(printf '%s\n' "$out" | tail -n 1)"
  else
    mj_err "outbox: pushed to $remote/$branch; gh did not open the pull request ($(printf '%s\n' "$out" | tail -n 1)): $open_it"
  fi
  rm -f "$body"
  return 0
}

# The owner/name of a remote whose configured URL is GitHub's, or nothing. The URL is the one
# written in the configuration, before any `url.<base>.insteadOf` rewrite, because that is the
# name the forge knows the repository by.
mj_session_github_repo() {
  local url path
  url="$(mj_git config --get "remote.$1.url" 2>/dev/null || true)"
  case "$url" in
    git@github.com:*)            path="${url#git@github.com:}" ;;
    ssh://git@github.com/*)      path="${url#ssh://git@github.com/}" ;;
    https://github.com/*)        path="${url#https://github.com/}" ;;
    *) return 0 ;;
  esac
  path="${path%/}"; path="${path%.git}"
  case "$path" in */*/*|/*|*/|'') return 0 ;; */*) printf '%s' "$path" ;; esac
  return 0
}

# Where a closed record goes next, by where it was closed. Off the trunk it is committed onto
# the branch. On the trunk it stays in the outbox and the close says so: carrying it means a
# push through the repository's pre-push, which is not a step a close may wait on.
mj_session_record_publish() {
  if ! mj_on_trunk; then mj_session_commit_record "$1" "$2"; return 0; fi
  [ -n "${MJ_SESSIONS_DIR:-}" ] || return 0
  mj_err "$2: the record waits in the outbox (run: majordomus recover outbox)"
  return 0
}
# One line naming the work, for a listing: the task's title when the episode had a task.
mj_session_title() {
  local task="$1" sid="$2"
  if [ "$task" != none ] && mj_load_current && [ -n "$(mj_cur title)" ]; then
    printf '%s' "$(mj_cur title)"
  else
    printf 'Session %s on %s' "$sid" "$(mj_git_branch)"
  fi
}

# Load the open session into MJ_SES_FLAT. 0 loaded · 1 none · 2 does not parse.
mj_load_session() {
  local f; f="$(mj_session_file)"
  [ -f "$f" ] || return 1
  rm -f "${MJ_SES_FLAT:-}" 2>/dev/null || true
  MJ_SES_FLAT="$(mktemp "${TMPDIR:-/tmp}/mj.ses.XXXXXX")"
  mj_yaml_flatten "$f" > "$MJ_SES_FLAT" 2>/dev/null || return 2
  # the record's shape, from the schema by way of its generated allow-list. A key the
  # schema does not declare is a record written by something else or by an older version,
  # and reading it as if it were ours is how a field silently means nothing. It is a
  # warning and not a refusal: this is local state, and a session record nobody can parse
  # must not stop the command a person actually ran.
  mj_allow_warn session "$MJ_SES_FLAT" "$MJ_ALLOW_DIR/session.txt" "$(mj_rel "$f")"
  return 0
}
mj_ses() { [ -n "${MJ_SES_FLAT:-}" ] || return 0; mj_yget "$MJ_SES_FLAT" "$1"; }

# An open record whose worktree is not this one belongs to another checkout. state/ is
# tracked, so such a record travels here on a branch; it is reported and never treated as
# this checkout's open session, exactly as a foreign task record is.
mj_session_is_foreign() {
  local w; w="$(mj_ses worktree)"
  [ -n "$w" ] || return 1
  [ "$w" = "$MJ_ROOT" ] && return 1
  return 0
}

mj_cmd_session() {
  local sub="${1:-status}"
  case "$sub" in
    --help|-h|help) mj_session_usage; return 0 ;;
    start|status|close|list|show|latest|context|archive) shift || true ;;
    *) mj_die "$MJ_EX_USAGE" "session: unknown subcommand '$sub' (see: majordomus session --help)" ;;
  esac
  mj_require_installed
  case "$sub" in
    start)  mj_session_start "$@" ;;
    status) mj_session_status "$@" ;;
    # A close a person runs publishes its record (mj_session_record_publish) as the end hook's
    # does; the hook runs the close in a subshell and publishes after it, so the close itself
    # publishes only when this dispatcher asked it to.
    close)  MJ_SESSION_PUBLISH=1; mj_session_close "$@" ;;
    list)   mj_session_list "$@" ;;
    show)   mj_session_show "$@" ;;
    latest) mj_session_latest "$@" ;;
    context) mj_session_context_cmd "$@" ;;
    archive) mj_session_archive "$@" ;;
  esac
}

mj_session_usage() {
  cat <<H
usage: majordomus session <subcommand> [options]

  start [--owner <who>] [--worker <id>]   open an execution episode in this worktree
  status [--json]                         the open session, or absence          (read-only)
  close [--outcome closed|interrupted]    close it into an immutable record; summary on stdin
         [--provider-session <id>]        close the episode that provider session opened
  list [--all] [--json]                   closed episodes, newest first            (read-only)
  show <session-id> [--json]              one closed record, whole                 (read-only)
  latest [--path] [--json]                the newest that resolves here            (read-only)
  context [<session-id>] [--path]         the working context of an episode, now   (read-only)
  archive [--dry-run]                     move the oldest records over the cap into archive/

  One open session per provider session, not one per worktree: a second window of the same
  provider gets an episode of its own, and start refuses (15) only while YOUR episode is
  open. --provider-session names it; without one, it is the provider session this process
  runs inside (MAJORDOMUS_PROVIDER_SESSION, then each provider's own variable), and only
  where none is observable the hand-opened episode, of which there is at most one.
  state/session-current.yaml points at the episode of this checkout.
  A session is not a task: it claims no paths, gates no acceptance, and is optional.

  close derives what the episode produced from the ledger. Nothing writes into an open
  session while it is open, so no other command pays for it and there is no second
  mutable account of events the ledger already holds.

  start freezes the context the builder resolved into .ai/local/session-contexts/, and
  close appends what the close knows to the same document. That store is local: it names
  this machine and it is a snapshot of a projection, so neither half of it is shared.

  context composes the live answer instead of reading that file: the episode's identity,
  git now against git at the open, and what the episode has recorded since — its
  checkpoints, decisions and questions, taken from the ledger lines stamped with its own
  session id. It is derived on every read and cached nowhere, so it cannot be stale.
  --path prints the opening snapshot's path instead, which is what this printed before.

  archive moves the oldest closed records beyond session.retention_max_files into the
  section's archive/ directory, and it is the only thing that does: nothing archives in the
  background. It never deletes, it refuses (15) when the policy's session.archive is not
  true, and it refuses before moving anything when a record of the same name is already
  archived. --dry-run names what would move and moves nothing. An archived record leaves
  list, show, the index and the site; it stays in the tree, and git still has it.

  A provider hook opens and closes the episode where one is wired (majordomus capture
  install). --if-open and --if-none are what make that safe to run on every event: a
  provider that fires twice, resumes or compacts must not open a second episode, and an
  end event with nothing open is not a failure.
H
}

# ---------------------------------------------------------------- start
mj_session_start() {
  local owner="${USER:-unknown}" worker="" if_open=refuse provider="" psession=""
  while [ $# -gt 0 ]; do case "$1" in
    --owner) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--owner needs a value"; owner="$2"; shift 2 ;;
    --owner=*) owner="${1#--owner=}"; shift ;;
    --worker) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--worker needs a value"; worker="$2"; shift 2 ;;
    --worker=*) worker="${1#--worker=}"; shift ;;
    # What an already-open episode means — for THIS provider session, which is the whole
    # point. A person opening one by hand is told that one is open, because that is a
    # mistake worth stopping. A provider hook is not making that mistake: its start event
    # fires again on a resume and on a compaction, and the honest answer to "your episode
    # is already open" is to keep it. A *different* provider session is neither case: it is
    # another worker, and it gets an episode of its own.
    --if-open) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--if-open needs a value"; if_open="$2"; shift 2 ;;
    --if-open=*) if_open="${1#--if-open=}"; shift ;;
    # Who delivered the event. Only something running inside a provider's own hook can
    # name it, which is what makes opened_by: hook a fact rather than a claim; and the
    # provider's own session identity is what ties this episode to the prompt archive,
    # whose records carry the same string.
    --provider) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--provider needs a value"; provider="$2"; shift 2 ;;
    --provider=*) provider="${1#--provider=}"; shift ;;
    --provider-session) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--provider-session needs a value"; psession="$2"; shift 2 ;;
    --provider-session=*) psession="${1#--provider-session=}"; shift ;;
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session start: unknown option $1" ;;
  esac; done
  case "$if_open" in refuse|keep) ;;
    *) mj_die "$MJ_EX_USAGE" "session start: --if-open must be refuse or keep" ;;
  esac
  # The episode this open is about, from here to the end of the command: the one the
  # provider session names, or the hand-opened one. Everything below — the already-open
  # test, the file written, the ledger stamp — resolves through it.
  [ -n "$psession" ] && MJ_SESSION_KEY="$psession"
  # Who opened it, kept apart from whose it is: only a provider's hook names --provider, and
  # an episode a person opens from inside a provider's process is still opened by hand.
  local opened_by=hand; [ -n "$provider" ] && opened_by=hook
  # Opened by hand from inside a provider's process, the episode is that provider session's,
  # resolved as the shell writers that later stamp a record resolve it (mj_open_session_id).
  # Keyed as `hand` instead, it was an episode no later `knowledge observe` or decision of the
  # same process could find, which refused them all. The record then carries the session it
  # is keyed by, and the provider whose variable named it, because every reader that asks
  # whose an episode is joins on those two fields (lifecycle.episodes, brief, ADR 0075).
  if [ -z "${MJ_SESSION_KEY:-}" ]; then
    MJ_SESSION_KEY="$(mj_provider_session_env)"
    if [ -n "$MJ_SESSION_KEY" ]; then
      psession="$MJ_SESSION_KEY"
      # mj_provider_session_env sources the adapter table inside the command substitution
      # above, so this shell has not got it yet.
      # shellcheck source=capture.sh
      [ -n "${MJ_LIB_capture:-}" ] || . "$MJ_LIB_DIR/capture.sh"
      [ -n "$provider" ] || provider="$(mj_provider_of_session_env)"
    fi
  fi

  local rc=0; mj_load_session || rc=$?
  case "$rc" in
    0) if mj_session_is_foreign; then
         mj_warn session "$(mj_ses session_id)" "the open record here belongs to $(mj_ses worktree); replacing it in this working copy only" "cat $(mj_rel "$MJ_STATE_DIR")/session-current.yaml"
       elif [ "$if_open" = keep ]; then
         printf 'session %s already open here since %s; kept\n' "$(mj_ses session_id)" "$(mj_ses started_at)"
         return 0
       else
         mj_die "$MJ_EX_REFUSED" "session $(mj_ses session_id) is open here since $(mj_ses started_at); run majordomus session close first"
       fi ;;
    2) mj_die "$MJ_EX_CONTRACT" "$(mj_rel "$(mj_session_file)") does not parse; move it aside or repair it (run: majordomus doctor)" ;;
  esac

  # Where this episode lives: the file named by the provider session that is opening it, or
  # `hand.yaml` when nobody named one. Not `mj_session_file`, which answers the reading
  # question — "which open episode is this process's" — and falls through to the pointer.
  # An episode is written where its own name puts it, and the pointer is then aimed at it.
  local id now f tmp
  id="s-$(mj_now_compact | tr -d 'TZ')-$(mj_rand16 | cut -c1-4)"
  now="$(mj_now)"; f="$(mj_session_key_file "${MJ_SESSION_KEY:-}")"; tmp="$f.mj-tmp"
  mkdir -p "$MJ_STATE_DIR" "$(mj_session_open_dir)"
  {
    printf 'session_id: %s\nstarted_at: %s\nowner: "%s"\n' "$id" "$now" "$(printf '%s' "$owner" | sed 's/"/\\"/g')"
    # Absent stays absent. A worker identity nobody supplied is not inferred, because an
    # inferred one is indistinguishable from a recorded one the moment it is written down.
    [ -n "$worker" ] && printf 'worker: "%s"\n' "$(printf '%s' "$worker" | sed 's/"/\\"/g')"
    # Who the episode belongs to. Only something running inside a provider's own hook can
    # supply these, and until now they reached the working context and stopped there — so
    # `continuity.state` declared a provider it could never report. The record that decides
    # which episode is whose is the record that has to carry the identity it decides by.
    [ -n "$provider" ] && printf 'provider: "%s"\n' "$(printf '%s' "$provider" | sed 's/"/\\"/g')"
    [ -n "$psession" ] && printf 'provider_session: "%s"\n' "$(printf '%s' "$psession" | sed 's/"/\\"/g')"
    printf '# computed from git; never authored\nrepository_id: %s\nworktree: %s\nbranch: %s\nstart_head: %s\nstart_working_tree: %s\n' \
      "$(mj_git_repo_id)" "$MJ_ROOT" "$(mj_git_branch)" "$(mj_git_head)" "$(mj_git_dirty)"
  } > "$tmp"
  chmod 600 "$tmp" 2>/dev/null || true
  # Inside the pointer's lock, with every close's teardown: a close that had decided to remove
  # the pointer would otherwise remove the one this open has just aimed at its own episode.
  mj_lock_take "$MJ_STATE_DIR/locks/session-pointer" || true
  mv "$tmp" "$f"
  mj_session_point_at "$f"
  mj_lock_release
  # The provider rides on the ledger line too: the open file is removed at close and the ledger
  # outlives it, so without this an episode's provider was forgotten the moment the episode
  # ended, and intent realization could no longer say who carried the work (ADR 0075).
  mj_ledger_append session.started "\"owner\":\"$(mj_json_esc "$owner")\"${worker:+,\"worker\":\"$(mj_json_esc "$worker")\"}${provider:+,\"provider\":\"$(mj_json_esc "$provider")\"}${psession:+,\"provider_session\":\"$(mj_json_esc "$psession")\"}"

  # The working context is written after the episode exists, and its failure never costs
  # one: a session whose context could not be frozen is still a session, and the store
  # says so in its own log rather than through this command's exit code.
  local ctx; ctx="$(mj_session_context_open "$id" "$opened_by" "$provider" "$psession" "$worker")"

  printf 'session %s opened at %s (head %s)\n' "$id" "$now" "$(mj_git_head | cut -c1-7)"
  [ -n "$ctx" ] && printf 'working context: %s\n' "$ctx"
  printf 'next: majordomus plan next; majordomus context; majordomus session close when the episode ends\n'
}

# ---------------------------------------------------------------- status
mj_session_status() {
  local a; for a in "$@"; do case "$a" in
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session status: unknown option $a" ;;
  esac; done

  local rc=0; mj_load_session || rc=$?
  if [ "$rc" = 2 ]; then
    if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"open":null,"error":"%s does not parse"}\n' "$(mj_json_esc "$(mj_rel "$(mj_session_file)")")"
    else mj_fail session "$(mj_rel "$(mj_session_file)")" "does not parse" "cat $(mj_rel "$(mj_session_file)")"; fi
    exit "$MJ_EX_CONTRACT"
  fi
  if [ "$rc" = 1 ]; then
    # Absence is an answer, not a failure — the same rule the handover resolver follows.
    if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"open":null,"others":[%s]}\n' "$(mj_session_others_json "")"
    else
      printf 'No open session in this worktree.\n'
      mj_session_others_lines ""
      printf 'next: majordomus session start\n'
    fi
    return 0
  fi

  local id started label age
  id="$(mj_ses session_id)"; started="$(mj_ses started_at)"
  label="$(mj_git_label "$(mj_ses start_head)" "$(mj_ses branch)")"
  age="$(mj_age_human "$(mj_age_minutes "$started" || true)")"
  if [ "$MJ_JSON" = 1 ]; then
    printf '{"schema":1,"open":{"session_id":"%s","started_at":"%s","owner":"%s","worker":"%s","provider":"%s","provider_session":"%s","worktree":"%s","branch":"%s","start_head":"%s","start_working_tree":"%s","foreign":%s,"label":"%s"},"others":[%s]}\n' \
      "$id" "$started" "$(mj_json_esc "$(mj_ses owner)")" "$(mj_json_esc "$(mj_ses worker)")" \
      "$(mj_json_esc "$(mj_ses provider)")" "$(mj_json_esc "$(mj_ses provider_session)")" \
      "$(mj_json_esc "$(mj_ses worktree)")" "$(mj_json_esc "$(mj_ses branch)")" \
      "$(mj_ses start_head)" "$(mj_ses start_working_tree)" \
      "$(mj_session_is_foreign && printf true || printf false)" "$label" \
      "$(mj_session_others_json "$id")"
    return 0
  fi
  printf 'Session:    %s\n' "$id"
  printf 'Opened:     %s (%s)\n' "$started" "$age"
  printf 'Owner:      %s\n' "$(mj_ses owner)"
  [ -n "$(mj_ses worker)" ] && printf 'Worker:     %s\n' "$(mj_ses worker)"
  # Whose episode this is. An episode with no provider was opened by hand and says nothing
  # here, because a blank line claiming a provider is worse than no line.
  [ -n "$(mj_ses provider)" ] && printf 'Provider:   %s%s\n' "$(mj_ses provider)" \
    "$([ -n "$(mj_ses provider_session)" ] && printf ' (session %s)' "$(mj_ses provider_session)")"
  printf 'Branch:     %s\n' "$(mj_ses branch)"
  printf 'Start head: %s (%s)\n' "$(mj_ses start_head | cut -c1-7)" "$label"
  mj_session_others_lines "$id"
  if mj_session_is_foreign; then
    mj_info session "$id" "belongs to $(mj_ses worktree), not this checkout; nothing here is about it" "cat $(mj_rel "$MJ_STATE_DIR")/session-current.yaml"
  fi
  case "$label" in
    diverged|different_context)
      printf 'WARNING     the commit this session opened at is not in this history; trust git, not this record\n' ;;
  esac
}

# ---------------------------------------------------------------- close
# The whole point of the session object is here. Everything the episode produced is
# derived from the ledger at this moment; nothing accumulated it while the session was
# open. The ledger is append-only, written only by Majordomus, ordered by the order the
# commands ran, and already validated by ledger_integrity, which is what makes it a safe
# thing to derive from. Having every command additionally append to a session file would
# put a write on the hot path of commands that today append one line, and would create a
# second mutable account of facts the ledger already holds.
mj_session_close() {
  local outcome=closed if_none=refuse
  while [ $# -gt 0 ]; do case "$1" in
    --outcome) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--outcome needs a value"; outcome="$2"; shift 2 ;;
    --outcome=*) outcome="${1#--outcome=}"; shift ;;
    # What no open episode means. To a person it is a mistake — they meant to close
    # something. To a provider's end event it is the normal case: the episode was closed by
    # hand, or none was ever opened, and refusing there would put a failure in front of
    # somebody leaving the room.
    --if-none) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--if-none needs a value"; if_none="$2"; shift 2 ;;
    --if-none=*) if_none="${1#--if-none=}"; shift ;;
    # Which episode. A provider's end event names its own and closes that or nothing; it
    # never falls through to the pointer, which in a checkout with two windows open would
    # be the other worker's episode.
    --provider-session) [ $# -ge 2 ] || mj_die "$MJ_EX_USAGE" "--provider-session needs a value"; MJ_SESSION_KEY="$2"; shift 2 ;;
    --provider-session=*) MJ_SESSION_KEY="${1#--provider-session=}"; shift ;;
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session close: unknown option $1" ;;
  esac; done
  case "$if_none" in refuse|ignore) ;;
    *) mj_die "$MJ_EX_USAGE" "session close: --if-none must be refuse or ignore" ;;
  esac
  # Two values, both self-reported and neither verified — the record says so. `closed` is a
  # worker ending an episode deliberately; `interrupted` tells the next reader that the
  # episode was cut short and its records may be incomplete, which is the one thing about
  # an ended session that changes what somebody does next.
  case "$outcome" in closed|interrupted) ;;
    *) mj_die "$MJ_EX_USAGE" "session close: --outcome must be closed or interrupted" ;;
  esac

  # A close that names no episode reaches one through the pointer, and with several open here
  # the pointer names whichever was opened last: closing it would end, and publish, another
  # worker's episode. That is the guess ADR 0164 forbids, so it is refused, with the keys.
  mj_session_close_unambiguous "$outcome"

  local rc=0; mj_load_session || rc=$?
  case "$rc" in
    1) [ "$if_none" = ignore ] && return 0
       mj_die "$MJ_EX_MISSING" "no open session in this worktree (run: majordomus session start)" ;;
    2) mj_die "$MJ_EX_CONTRACT" "$(mj_rel "$(mj_session_file)") does not parse; move it aside or repair it (run: majordomus doctor)" ;;
  esac
  mj_session_is_foreign && mj_die "$MJ_EX_REFUSED" \
    "the open record here belongs to $(mj_ses worktree); close it there, not in this checkout"

  local sid started closed_at task profile owner
  sid="$(mj_ses session_id)"; started="$(mj_ses started_at)"; closed_at="$(mj_now)"
  owner="$(mj_ses owner)"
  # The record relates the active task only when it is this episode's to carry (ADR 0164),
  # resolved through mj_record_attribution as this episode: by its own key, which a close
  # that came through the pointer reads off the link it followed.
  MJ_SESSION_KEY="$(mj_session_close_key)" mj_record_attribution
  task="${MJ_RECORD_TASK:-none}"; profile="${MJ_RECORD_PROFILE:-none}"

  # The optional authored summary. Identity fields are refused in it for the same reason
  # they are refused in a checkpoint: a body that forges a commit hash looks checkable.
  local body; body="$(mktemp "${TMPDIR:-/tmp}/mj.sb.XXXXXX")"
  if [ ! -t 0 ]; then cat > "$body"; fi
  if [ -s "$body" ] && mj_reject_identity "$body"; then
    rm -f "$body"
    mj_die "$MJ_EX_CONTRACT" "session close: the summary must not contain identity fields; they are computed"
  fi

  local win rec final
  win="$(mktemp "${TMPDIR:-/tmp}/mj.sw.XXXXXX")"
  mj_session_window "$sid" > "$win"
  rec="$(mktemp "${TMPDIR:-/tmp}/mj.sr.XXXXXX")"
  {
    # created_at, head and working_tree describe the close, so the record reads back
    # through the same resolver and the same divergence label as a handover; start_head
    # and start_working_tree describe the open.
    # A shared record carries what the repository can prove and nothing about this machine:
    # the absolute worktree path is a fact about a disk, and the person who ran it is not
    # the repository's business (ADR 0014). Both stay in the ledger, which is local.
    printf -- '---\nschema: session/v1\nkind: session\ncreated_at: %s\ntask_id: %s\nprofile: %s\n' \
      "$closed_at" "$task" "$profile"
    printf 'repository_id: %s\nworktree_id: %s\nbranch: %s\nhead: %s\nworking_tree: %s\nchanged_files:\n' \
      "$(mj_repository_id)" "$(mj_worktree_id)" "$(mj_git_branch)" "$(mj_git_head)" "$(mj_git_dirty)"
    # Classified, not copied. The record at 20260910T103933Z--s-20260909152316-024f named
    # 122 changed files, among them the whole of site/data/generated/, its own three sibling
    # records and its own site projection — a record claiming itself as its own work
    # product. lib/changed.sh filters against the declarations that already say what is
    # derived; what remains is what the episode actually wrote.
    mj_changed_files_block
    printf 'session_id: %s\nstarted_at: %s\nclosed_at: %s\noutcome: %s\n' "$sid" "$started" "$closed_at" "$outcome"
    printf 'title: "%s"\n' "$(printf '%s' "$(mj_session_title "$task" "$sid")" | sed 's/"/\\"/g')"
    [ -n "$(mj_ses worker)" ] && printf 'worker: "%s"\n' "$(printf '%s' "$(mj_ses worker)" | sed 's/"/\\"/g')"
    printf 'start_head: %s\nstart_working_tree: %s\n' "$(mj_ses start_head)" "$(mj_ses start_working_tree)"
    mj_session_commits "$(mj_ses start_head)"
    mj_session_refs "$win"
    printf -- '---\n'
  } > "$rec"
  # A record with no body is a receipt, not a record: it names ninety-four commits and says
  # nothing about any of them. The authored summary stays optional — nothing should refuse
  # to close an episode over prose — but its absence now composes one instead of leaving the
  # body blank, from this episode's own checkpoints and decisions and from what git and the
  # ledger can prove. The lifecycle closes with `< /dev/null`, so before this every
  # automatically closed record had an empty body, which was every record.
  if [ ! -s "$body" ]; then
    # shellcheck source=derive.sh
    . "$MJ_LIB_DIR/derive.sh"
    mj_derive_session_body "$win" "$outcome" > "$body" 2>/dev/null || : > "$body"
  fi
  if [ -s "$body" ]; then printf '\n' >> "$rec"; cat "$body" >> "$rec"; fi
  rm -f "$body"

  # On the trunk the record goes to the outbox, not the tracked section (ADR 0091 amendment).
  local wstore; wstore="$(mj_session_write_store)"
  mj_session_write_store_ready "$wstore"
  # One episode, one record. `mj_publish_record` gives each file a unique name, which makes
  # a second close of the same episode a second *file* rather than a collision — so nothing
  # here ever refused it, and the identity contract this section declares was enforced only
  # by the validator, which reads a tree somebody has already committed. Nobody commits a
  # record that would turn the section red, so four records of one episode simply sat
  # untracked: closed at 21:41 and then again at 10:39:02, 10:39:18 and 10:39:31, thirteen
  # and fifteen seconds apart, because a provider's end event can fire more than once.
  #
  # The record is immutable by contract, so the first one written is the record and a later
  # close of the same episode adds nothing a reader could use. It is not an error either —
  # the second end event is the provider's normal behaviour, not a worker's mistake — so
  # this keeps what exists, says so, and still tears down the open record below.
  #
  # Under a lock, because the guard is a check followed by a write and those are not one
  # operation. Two end events arriving together both grepped an empty store, both published,
  # and one episode had two canonical records: measured on 2026-09-11 against master, two
  # concurrent closes of one episode produced two records in two of three trials. The lock
  # is per episode and lives in the local half, which is the scope of the thing it protects:
  # an episode belongs to one checkout, and two checkouts closing must never wait on each
  # other. `mj_lock_take` never refuses — a bounded wait that expires proceeds with the
  # grep alone, which is where this was before, so the worst case is what master already had.
  local existing
  mj_lock_take "$MJ_STATE_DIR/locks/session-close.$sid" || true
  # --exclude: mj_publish_record stages into `.tmp.XXXXXX` inside the store before it hard-
  # links the final name, and a process that dies between the two leaves that file behind
  # (which is what `majordomus recover orphans` is for). Without this, a close would name a
  # temp file as the episode's record — the ledger event, the context close and this
  # command's own output would all point at a path that is about to be removed.
  # Both places a close may have written it: a record staged in the outbox is this
  # episode's record as much as a tracked one.
  existing="$(mj_session_find_record "$sid" || true)"
  if [ -n "$existing" ]; then
    # The episode's record is the one that already exists, and every reader downstream —
    # the ledger event, the context close, this command's own output — must name it, not
    # the file that was not written.
    final="$existing"
    rm -f "$rec" "$win"
    printf 'session: %s already has a record at %s; this close adds none\n' \
      "$sid" "$(mj_rel "$existing")" >&2
  else
    final="$(mj_publish_record "$wstore" "$sid" "$rec")" \
      || { rm -f "$rec" "$win"; mj_lock_release; mj_die "$MJ_EX_INTERNAL" "could not create a unique session file"; }
    rm -f "$rec" "$win"
  fi
  # The record exists; everything after this is teardown, and holding the lock across it
  # would serialise two closes that are no longer racing for the same thing.
  mj_lock_release

  # Off the trunk, this boundary also carries what a trunk episode staged (ADR 0091,
  # amendment of 2026-10-15): after this episode's own record, so the two never share a lock.
  mj_session_outbox_drain

  # What the episode learned, derived on the single path every close takes (ADR 0091):
  # after its record, so that the episode's own record exists before anything names it,
  # and before session.closed, so that the knowledge.derived line of an episode precedes
  # its close in ledger order and the stopped-writer check compares episode ids rather
  # than clocks. Best effort, on purpose: a derivation that fails is said on stderr and
  # reported by the adapter as the typed event, and the episode still closes.
  [ -n "${MJ_POL_FLAT:-}" ] || mj_load_policy 2>/dev/null || true
  if [ "$(mj_pol session.knowledge_on_end)" != false ]; then
    # shellcheck source=knowledge.sh
    . "$MJ_LIB_DIR/knowledge.sh"
    local kout
    if kout="$( (mj_cmd_knowledge derive --episode "$sid") 2>&1 )"; then
      mj_err "session close: knowledge derived: $(printf '%s\n' "$kout" | tail -n 1)"
    else
      mj_err "session close: the knowledge was not derived: $(printf '%s\n' "$kout" | tail -n 1)"
    fi
  else
    mj_err "session close: session.knowledge_on_end is false, so no knowledge is derived"
  fi

  # Appended before the open record is removed, so the closing event carries this
  # session's stamp like every other event of the episode.
  mj_ledger_append session.closed \
    "\"outcome\":\"$outcome\",\"session_path\":\"$(mj_json_esc "${final#"$MJ_ROOT/"}")\"" \
    "$sid"

  # This episode's own file goes, and the pointer goes with it only when it named this
  # episode: closing one window must leave the other window's episode exactly where it was.
  # The two paths can be the same file — a record written before this store existed, or one
  # a person put at the pointer by hand — so both are removed and neither is required.
  #
  # One lock over the whole teardown, per checkout and not per episode, because the pointer is
  # the checkout's and every close aims it. Without it, ten different episodes closing together
  # left a pointer aiming at nothing (1 in 3 runs of 221, measured on 2026-09-13):
  #
  #   close A   list open -> only B is left                           ln -s -> B
  #   close B               rm B's file   pointer names nothing: fine
  #
  # A's listing and A's aim are two operations, and B's removal fell between them, after B had
  # already looked at the pointer. Inside the lock a close sees the store either before another
  # close's removal or after it, never in between. `mj_lock_take` never refuses: a bounded wait
  # that expires proceeds without the guarantee, which is where this was before.
  local here ptr repoint=0 line
  mj_lock_take "$MJ_STATE_DIR/locks/session-pointer" || true
  here="$(mj_session_file)"; ptr="$(mj_session_pointer)"
  if [ -f "$ptr" ] && [ "$(sed -n 's/^session_id: //p' "$ptr" | head -n 1)" = "$sid" ]; then repoint=1; fi
  # By identity and not by the path this process resolved through: a keyless close resolves
  # through the pointer, and removing the pointer would leave the episode itself in the
  # store, open for ever and refusing every later open of the same key.
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    [ "$(sed -n 's/^session_id: //p' "${line#*|}" | head -n 1)" = "$sid" ] && rm -f "${line#*|}"
  done <<EOF
$(mj_session_open_list)
EOF
  rm -f "$here"
  [ "$repoint" = 1 ] && rm -f "$ptr"
  # A pointer left aiming at nothing is the same fact as no pointer, and it is this close
  # that made it one; it is removed here rather than left for a reader to trip over.
  if [ -L "$ptr" ] && [ ! -e "$ptr" ]; then rm -f "$ptr"; repoint=1; fi
  # A pointer this close freed is aimed at the one episode still open here, when there is
  # exactly one. A person whose hand-opened episode outlives a provider's must not be told
  # there is none; with two still open there is nothing to choose between them, and a guess
  # would be worse than the absence `session status` reports instead.
  if [ "$repoint" = 1 ]; then
    local rest n
    rest="$(mj_session_open_list)"
    n="$(printf '%s' "$rest" | grep -c . 2>/dev/null || true)"
    [ "$n" = 1 ] && mj_session_point_at "${rest#*|}"
  fi
  mj_lock_release
  # The working context of the episode learns how it ended. It is appended to, never
  # rewritten, so nothing the worker typed into it between the two events is lost.
  mj_session_context_close "$sid" "$outcome" "${final#"$MJ_ROOT/"}" >/dev/null
  # The record reaches master by the route the branch allows, and says so on stderr only:
  # stdout is the path of the record and nothing else.
  [ "${MJ_SESSION_PUBLISH:-0}" != 1 ] || mj_session_record_publish "$final" "session close"
  printf '%s\n' "${final#"$MJ_ROOT/"}"
}

# The ledger lines belonging to this episode: the ones this session stamped, in ledger
# order.
#
# Selection is by the session id the writer stamped on each line, not by a time range. The
# first real run of this code proved why. The ledger is one file per repository; a window
# of "everything after this session opened" collected another worker's tasks, checkpoints
# and handovers, because two sessions were writing to one repository at once and nothing
# in a timestamp can tell them apart. Which episode wrote an event is a fact the machine
# knows at write time, so it is recorded then rather than guessed at afterwards.
#
# A line carrying no session id belongs to no episode. That is the correct answer, not a
# gap: sessions are optional, and work done outside one is attributed to nobody rather
# than to whoever happened to have a session open nearby.
#
# Ledger order is preserved, which is what makes two events inside one second need no
# tiebreak: the file is append-only and written in the order the commands ran.
mj_session_window() {
  local sid="$1" led
  led="$MJ_STATE_DIR/ledger.jsonl"
  [ -f "$led" ] || return 0
  # A line with no `session` belongs to no episode, so it is skipped rather than compared:
  # mjfield answers "" for an absent key as well as for an empty one, and a caller that
  # ever passed an empty id would otherwise collect every unattributed line in the file.
  awk -v s="$sid" "$MJ_LEDGER_FIELD_AWK"'
    { v = mjfield($0, "session"); if (v != "" && v == s) print }' "$led"
}

# Commits between the opening commit and this one, shortest form. When the opening commit
# is not an ancestor of the current one — a rebase during the episode — the list would be
# computed across a history that no longer connects, so the single entry `diverged` is
# recorded instead. That is the vocabulary a record's read-time label already uses.
mj_session_commits() {
  local base="$1" tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/mj.sc.XXXXXX")"
  : > "$tmp"
  if [ -n "$base" ] && [ "$base" != NONE ]; then
    if mj_git merge-base --is-ancestor "$base" HEAD 2>/dev/null; then
      mj_git rev-list --reverse "$base..HEAD" 2>/dev/null | cut -c1-7 > "$tmp"
    else
      printf 'diverged\n' > "$tmp"
    fi
  fi
  # An episode that committed nothing writes an empty list, not a bare key. Absent and
  # empty are different facts everywhere else in this record and they are here too.
  mj_session_emit_list commits "$tmp"
  rm -f "$tmp"
  return 0
}

# The reference lists, derived from the window. Each kind is referenced by the identity it
# actually has; nothing invents one. Decisions and questions are referenced by their text
# because their stores have no id field, and that weakness is recorded in SCHEMAS.md rather
# than hidden — an edited decision title becomes a dangling reference that validation
# reports.
mj_session_refs() {
  local win="$1" tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/mj.sf.XXXXXX")"

  mj_session_field "$win" 'task.started|task.checkpoint|task.handed_over|task.finished' task_id > "$tmp"
  mj_session_emit_list tasks "$tmp"

  mj_session_field "$win" 'plan_start|plan_verify|plan_done|plan_evidence' issue > "$tmp"
  mj_session_emit_list issues "$tmp"
  mj_session_milestones_of "$tmp"

  mj_session_field "$win" 'task.checkpoint' checkpoint_path > "$tmp"
  mj_session_emit_list checkpoints "$tmp"

  mj_session_field "$win" 'task.handed_over' handover_path > "$tmp"
  mj_session_emit_list handovers "$tmp"

  mj_session_field "$win" 'decision.recorded' decision > "$tmp"
  mj_session_emit_list decisions "$tmp"

  mj_session_field "$win" 'question.opened|question.resolved' question > "$tmp"
  mj_session_emit_list questions "$tmp"

  awk "$MJ_LEDGER_FIELD_AWK"'
      mjfield($0, "event") == "plan_evidence" {
        i = mjfield($0, "issue"); c = mjfield($0, "covers")
        if (i != "" && c != "" && !((i ":" c) in seen)) { seen[i ":" c] = 1; print i ":" c } }' "$win" > "$tmp"
  mj_session_emit_list evidence "$tmp"

  # What `finish` judged, both ways (I4950). A refusal and an acceptance are the two facts an
  # auditor asks of an episode: "done" was claimed and the contract said no, naming the
  # doctrines; "done" was claimed and accepted, with the verification that ran, its exit and
  # the tree it ran over. Until these were here the tracked record named the task and nothing
  # it was judged by, so the evidence never left the checkout whose ledger held it.
  mj_session_judgements "$win" task.refused > "$tmp"
  mj_session_emit_list refusals "$tmp"
  mj_session_judgements "$win" task.finished > "$tmp"
  mj_session_emit_list finishes "$tmp"

  rm -f "$tmp"
}

# One line per refused or accepted finish in the window, in ledger order and not
# de-duplicated: each line is an event, and a task refused twice was refused twice.
#
#   refused:  t-…: claimed completed, 1 unmet, refused by majordomus.verification-integrity
#   accepted: t-…: completed, verified by `bash test/run.sh 61` (exit 0, tree 4b825dc642cb)
#             t-…: partial, no verification
#
# The verification command is the worker's text, so it is the one value here that can name
# the machine: the checkout's own root becomes a relative path (`<root>/lib/a` is `lib/a`,
# `cd <root>` is `cd .`) and the home directory is written `~`, because a shared record names
# no absolute path (ADR 0014). A path is replaced only where it stands as a whole path, so a
# home of `/home/al` leaves `/home/alice` alone and a home of `/` is not a home at all.
# The paths reach awk through the environment, joined by a byte no path holds, because
# `awk -v` would read a backslash in them as an escape.
mj_session_judgements() {
  local win="$1" ev="$2" phys logical=""
  # The root as the worker may have typed it: the path this process resolved, its physical
  # form, and the logical one the shell showed (/var and /private/var are one directory).
  phys="$(cd "$MJ_ROOT" 2>/dev/null && pwd -P)" || phys="$MJ_ROOT"
  [ "$(pwd -P 2>/dev/null)" = "$phys" ] && logical="$PWD"
  MJ_SCRUB_ROOTS="$(printf '%s\034%s\034%s' "$MJ_ROOT" "$phys" "$logical")" \
  MJ_SCRUB_HOME="${HOME:-}" \
  awk -v ev="$ev" '
    # a byte that can continue a path: a match next to one is part of a longer path
    function pathch(c) { return c ~ /[A-Za-z0-9._~+@%-]/ || c == "/" }
    # Replace every whole-path occurrence of p in s. p followed by "/" loses itself and the
    # slash (as_sub), and standing alone becomes as_whole; inside a longer name it stays.
    function repl(s, p, as_sub, as_whole,   out, i, pre, nxt) {
      out = ""
      while ((i = index(s, p)) > 0) {
        pre = (i > 1) ? substr(s, i - 1, 1) : substr(out, length(out), 1)
        nxt = substr(s, i + length(p), 1)
        if (pathch(pre)) { out = out substr(s, 1, i - 1 + length(p)); s = substr(s, i + length(p)); continue }
        if (nxt == "/") { out = out substr(s, 1, i - 1) as_sub; s = substr(s, i + length(p) + 1) }
        else if (!pathch(nxt)) { out = out substr(s, 1, i - 1) as_whole; s = substr(s, i + length(p)) }
        else { out = out substr(s, 1, i - 1 + length(p)); s = substr(s, i + length(p)) }
      }
      return out s
    }
    BEGIN {
      n = split(ENVIRON["MJ_SCRUB_ROOTS"], cand, "\034"); nroots = 0
      for (k = 1; k <= n; k++) {
        p = cand[k]; sub(/\/+$/, "", p)
        if (p == "" || (p in seenroot)) continue
        seenroot[p] = 1; roots[++nroots] = p
      }
      # longest first, so /private/var/x is taken whole before /var/x can take part of it
      for (a = 1; a <= nroots; a++) for (b = a + 1; b <= nroots; b++)
        if (length(roots[b]) > length(roots[a])) { t = roots[a]; roots[a] = roots[b]; roots[b] = t }
      home = ENVIRON["MJ_SCRUB_HOME"]; sub(/\/+$/, "", home)
    }
    function jstr(s, key,   i, j, n, c, r) {
      i = index(s, "\"" key "\":\""); if (!i) return ""
      s = substr(s, i + length(key) + 4); n = length(s); r = ""
      for (j = 1; j <= n; j++) {
        c = substr(s, j, 1)
        if (c == "\\") { j++; c = substr(s, j, 1); if (c == "n" || c == "t" || c == "r") c = " "; r = r c; continue }
        if (c == "\"") break
        r = r c
      }
      return r
    }
    function jnum(s, key,   i) {
      i = index(s, "\"" key "\":"); if (!i) return ""
      s = substr(s, i + length(key) + 3); sub(/[,}\]].*/, "", s); return s
    }
    function scrub(s,   k) {
      for (k = 1; k <= nroots; k++) s = repl(s, roots[k], "", ".")
      if (home != "") s = repl(s, home, "~/", "~")
      return s
    }
    index($0, "\"event\":\"" ev "\"") {
      t = jstr($0, "task_id"); o = jstr($0, "outcome")
      if (t == "") next
      v = ""; i = index($0, "\"verify\":{")
      if (i) {
        vs = substr($0, i + 9)
        tree = jstr(vs, "tree")
        v = "verified by `" scrub(jstr(vs, "command")) "` (exit " jnum(vs, "exit") (tree == "" ? "" : ", tree " substr(tree, 1, 12)) ")"
      }
      if (ev == "task.refused") {
        r = ""; i = index($0, "\"refused\":[")
        if (i) { r = substr($0, i + 11); sub(/\].*/, "", r); gsub(/"/, "", r); gsub(/,/, " ", r) }
        print t ": claimed " o ", " jnum($0, "unmet") " unmet" (r == "" ? "" : ", refused by " r) (v == "" ? "" : ", " v)
      } else {
        print t ": " o ", " (v == "" ? "no verification" : v)
      }
    }' "$win"
}

# Values of one JSON field on the window's lines whose event matches a pattern, in ledger
# order, de-duplicated by first appearance. First appearance rather than sorted order: the
# sequence a worker moved through is itself information, and sorting throws it away.
mj_session_field() {
  local win="$1" events="$2" key="$3"
  awk -v ev="$events" -v k="$key" "$MJ_LEDGER_FIELD_AWK"'
    { e = mjfield($0, "event")
      if (e !~ "^(" ev ")$") next
      v = mjfield($0, k)
      if (v != "" && !(v in seen)) { seen[v] = 1; print v } }' "$win"
}

# A YAML list, or an explicit empty one. An absent key and an empty list are different
# facts, and a reader should not have to guess which one it is looking at.
mj_session_emit_list() {
  local name="$1" src="$2" v
  if [ ! -s "$src" ]; then printf '%s: []\n' "$name"; return 0; fi
  printf '%s:\n' "$name"
  while IFS= read -r v; do
    [ -n "$v" ] || continue
    printf -- '  - "%s"\n' "$(printf '%s' "$v" | sed 's/\\/\\\\/g; s/"/\\"/g')"
  done < "$src"
}

# The milestones of the issues this episode touched, from the canonical model. Nothing is
# inferred from the shape of an id: the mapping is the one the project model already
# derives, so a session cannot disagree with `plan` about which milestone an issue is in.
mj_session_milestones_of() {
  local src="$1" id m tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/mj.sm.XXXXXX")"
  : > "$tmp"
  if [ -s "$src" ] && mj_project_load 2>/dev/null; then
    while IFS= read -r id; do
      [ -n "$id" ] || continue
      m="$(mj_pj_col I "$id" 3 2>/dev/null)"
      [ -n "$m" ] && printf '%s\n' "$m"
    done < "$src" | awk '!seen[$0]++' > "$tmp"
  fi
  mj_session_emit_list milestones "$tmp"
  rm -f "$tmp"
}

# ---------------------------------------------------------------- reading back
# Three read-only views over the closed records. All of them print the record's divergence
# label, and none of them invents a fourth vocabulary for staleness: `exact`, `advanced`,
# `diverged` and `different_context` already mean something everywhere else in this tool.
#
# Ordering is by the recorded timestamp, with the record's own file name breaking a tie
# inside one second. Filesystem modification time is never read: it does not survive a clone
# and it is not the time the record asserts.
#
# The tie-break is the record's name and nothing else, because this order is published. It
# decides site/data/generated/sessions.json and the `weight` of every page under
# site/content/sessions/, both of which are committed and both of which `--check` compares
# byte for byte — so every input to it must be a fact about the tracked tree.
#
# It used to be mj_record_rank: the line number of the record's file name inside
# .ai/local/state/ledger.jsonl. That file is gitignored, machine-local and rotated under a
# retention cap, so the published order of the six records this repository holds that share
# a created_at second was decided by a number no clone can reproduce. CI stayed green by
# luck — a runner's ledger names none of them, every rank came back 000000, and the tie fell
# through to the path, which is the order that happens to be committed. The first developer
# to commit generated output from a machine whose ledger did name them would have moved
# those records and turned the check red for everyone.
#
# The name is the identity: the writer composes it from the closing timestamp, the session
# id, the branch, the head and a content hash, it is unique within the section by
# construction, and it is the same on every clone. It is also exactly what the clean
# checkout was already ordering by — every record in this section shares one directory, so
# ordering on the name is ordering on the path — which is why nothing committed moves.

# One sort key per record: "<created_at>|<record name>|<path>", newest first.
mj_session_keys() {
  local dir f fm flat created
  dir="$(mj_session_store)"
  [ -d "$dir" ] || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] || continue
    mj_is_context_doc "$f" && continue          # the section's own contract is not a record
    fm="$(mktemp "${TMPDIR:-/tmp}/mj.slf.XXXXXX")"; flat="$(mktemp "${TMPDIR:-/tmp}/mj.slg.XXXXXX")"
    if mj_record_front "$f" > "$fm" 2>/dev/null && mj_yaml_flatten "$fm" > "$flat" 2>/dev/null; then
      created="$(mj_yget "$flat" created_at)"
      if [ -n "$created" ]; then printf '%s|%s|%s\n' "$created" "${f##*/}" "$f"
      else mj_err "warning: skipped ${f#"$MJ_ROOT/"}: no created_at"; fi
    else
      mj_err "warning: skipped ${f#"$MJ_ROOT/"}: malformed record"
    fi
    rm -f "$fm" "$flat"
  done | LC_ALL=C sort -r
}

# Read one record's front matter into MJ_SREC_* .
# 0 read · 1 does not parse · 2 parsed, but carries a schema version this executable does not read.
MJ_SREC_ID=""; MJ_SREC_CREATED=""; MJ_SREC_STARTED=""; MJ_SREC_OUTCOME=""
MJ_SREC_HEAD=""; MJ_SREC_BRANCH=""; MJ_SREC_WORKER=""; MJ_SREC_REPO=""; MJ_SREC_SCHEMA=""
# The one version of the shared session record this executable reads. Declared once, here,
# because `doctor` and this reader disagreeing about it is how a store comes to be reported
# healthy by one surface and refused by the other.
MJ_SESSION_SCHEMA="session/v1"
# What a record said about its version, for a message: the value, or the fact that there was
# none. `${x:+a}${x:-b}` does not express this — when x is set the second expansion is x, not
# b — and the first draft of these messages read "schema 'session/v2'session/v2".
mj_session_schema_said() {
  if [ -n "${1:-}" ]; then printf "schema '%s'" "$1"; else printf 'no schema'; fi
}
mj_session_read() {
  local f="$1" fm flat rc=0
  fm="$(mktemp "${TMPDIR:-/tmp}/mj.srf.XXXXXX")"; flat="$(mktemp "${TMPDIR:-/tmp}/mj.srg.XXXXXX")"
  MJ_SREC_SCHEMA=""
  if mj_record_front "$f" > "$fm" 2>/dev/null && mj_yaml_flatten "$fm" > "$flat" 2>/dev/null; then
    MJ_SREC_SCHEMA="$(mj_yget "$flat" schema)"
    MJ_SREC_ID="$(mj_yget "$flat" session_id)"; MJ_SREC_CREATED="$(mj_yget "$flat" created_at)"
    MJ_SREC_STARTED="$(mj_yget "$flat" started_at)"; MJ_SREC_OUTCOME="$(mj_yget "$flat" outcome)"
    MJ_SREC_HEAD="$(mj_yget "$flat" head)"; MJ_SREC_BRANCH="$(mj_yget "$flat" branch)"
    MJ_SREC_WORKER="$(mj_yget "$flat" worker)"
    MJ_SREC_REPO="$(mj_yget "$flat" repository_id)"
    # A version this executable does not read is not a record it may report. It parsed, so
    # `rc=1` would be a lie and a silent `continue` in the caller would be worse than either:
    # a record written by a newer Majordomus was listed here as an ordinary closed episode,
    # with its outcome and its branch, and nothing anywhere said that the fields had been
    # read under a contract that no longer describes them. A silent accept of an unknown
    # version is the same defect as a silent skip, pointing the other way.
    # An absent version is refused for the same reason and not a softer one. The contract
    # `doctor` enforces has `schema` as a field every record carries, so a record without it
    # is not an older record this reader is being generous to — it is a record whose contract
    # nobody stated, and reading its fields as though they were this version's is the guess
    # the rest of this file exists not to make.
    [ "$MJ_SREC_SCHEMA" = "$MJ_SESSION_SCHEMA" ] || rc=2
  else rc=1; fi
  rm -f "$fm" "$flat"
  return $rc
}

mj_session_list() {
  local a scope_all=0
  for a in "$@"; do case "$a" in
    --all) scope_all=1 ;;
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session list: unknown option $a" ;;
  esac; done

  local key f n=0 first=1 label mine rc skipped=0
  # A shared record names the repository by its remote, a local one by its git directory:
  # this is the same repository under either name (ADR 0014).
  mine="$(mj_repository_id)"
  [ "$MJ_JSON" = 1 ] && printf '{"schema":1,"sessions":['
  for key in $(mj_session_keys); do
    f="${key#*|}"; f="${f#*|}"
    rc=0; mj_session_read "$f" || rc=$?
    case "$rc" in
      1) continue ;;
      # Said out loud, on stderr, and skipped. Not on stdout: every caller of `--json`
      # redirects that into a file, and a diagnostic written there is a diagnostic nobody
      # sees inside a document nobody can parse.
      2) mj_err "warning: skipped ${f#"$MJ_ROOT/"}: $(mj_session_schema_said "$MJ_SREC_SCHEMA"), and this executable reads $MJ_SESSION_SCHEMA (run: majordomus doctor)"
         skipped=$((skipped + 1)); continue ;;
    esac
    # Same rule as every other record: this repository, this worktree and branch, then this
    # branch. --all lifts it and says so, because a record from elsewhere is worth seeing
    # when you asked for everything and is never worth being handed silently.
    if [ "$scope_all" = 0 ]; then
      # a record written before the remote's credentials were dropped is still this repository's
      [ "$(mj_url_public "$MJ_SREC_REPO")" = "$mine" ] || [ "$MJ_SREC_REPO" = "$(mj_git_repo_id)" ] || continue
      [ "$MJ_SREC_BRANCH" = "$(mj_git_branch)" ] || continue
    fi
    label="$(mj_git_label "$MJ_SREC_HEAD" "$MJ_SREC_BRANCH")"
    if [ "$MJ_JSON" = 1 ]; then
      [ "$first" = 1 ] || printf ','; first=0
      printf '{"session_id":"%s","closed_at":"%s","started_at":"%s","outcome":"%s","branch":"%s","label":"%s","path":"%s"}' \
        "$MJ_SREC_ID" "$MJ_SREC_CREATED" "$MJ_SREC_STARTED" "$MJ_SREC_OUTCOME" \
        "$(mj_json_esc "$MJ_SREC_BRANCH")" "$label" "$(mj_json_esc "${f#"$MJ_ROOT/"}")"
    else
      printf '%s  %-24s %-12s %-18s %s\n' "$MJ_SREC_CREATED" "$MJ_SREC_ID" "$MJ_SREC_OUTCOME" "$label" "${f#"$MJ_ROOT/"}"
    fi
    n=$((n + 1))
  done
  if [ "$MJ_JSON" = 1 ]; then printf ']}\n'; return 0; fi
  [ "$n" = 0 ] && printf 'No closed sessions for this worktree and branch.\n'
  # An empty listing that is empty because every record was refused is a different answer
  # from an empty listing, and a reader who is not told cannot tell them apart.
  [ "$skipped" -gt 0 ] && printf '%s record(s) were skipped: this executable reads %s (run: majordomus doctor)\n' "$skipped" "$MJ_SESSION_SCHEMA"
  return 0
}

mj_session_latest() {
  local path_only=0 a
  for a in "$@"; do case "$a" in
    --path) path_only=1 ;;
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session latest: unknown option $a" ;;
  esac; done
  # The shared resolver, not a second rule: same repository, same worktree, same branch,
  # then same branch, then nothing. A record from an unrelated worktree is never offered,
  # because borrowed context cannot be recognised as wrong until it has been acted on.
  if ! mj_resolve_latest "$(mj_session_store)" ""; then
    if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"latest":null}\n'
    else printf 'No closed session for this worktree and branch.\n'; fi
    return 0
  fi
  [ "$path_only" = 1 ] && { printf '%s\n' "${MJ_RES_PATH#"$MJ_ROOT/"}"; return 0; }
  mj_session_show_file "$MJ_RES_PATH" "$MJ_RES_MATCH"
}

# ---------------------------------------------------------------- context
# The working context of an episode: what is true for it now.
#
# This used to print a path and nothing else, and the path it printed was to a document
# written once, when the episode opened, and never updated. Both halves of that were wrong
# in the same way. A command that answers "what is my working context" with a filename has
# not answered it; and a file written at open is the context the worker had *before it did
# anything*, which is the least useful moment to freeze.
#
# So the snapshot stays a snapshot — it is genuine evidence of what the worker was told, and
# `--path` still names it — and this composes the live answer on every read: the episode's
# identity, git now against git at the open, and everything the episode has recorded since,
# read back out of its own ledger window. Nothing caches it, so nothing can serve a stale
# one.
#
# Printing it is within the layer's contract and the old caution was a misreading of it.
# `.ai/README.md` forbids loading `local/` *implicitly*; it names the context builder,
# "when a worker asks it", as one of the two routes by which local state legitimately
# reaches a model. This is a worker asking. What it prints is bounded to repository facts
# and the worker's own records — never the prompt archive, never a transcript — which is the
# same boundary the start-event briefing already crosses.
mj_session_context_cmd() {
  local sid="" a path_only=0
  for a in "$@"; do case "$a" in
    --help|-h) mj_session_usage; return 0 ;;
    # The old behaviour, kept by name rather than by default: a caller that wants the file
    # on disk wants the opening snapshot, and should have to say so.
    --path) path_only=1 ;;
    -*) mj_die "$MJ_EX_USAGE" "session context: unknown option $a" ;;
    *) [ -n "$sid" ] && mj_die "$MJ_EX_USAGE" "session context: one session id at a time"; sid="$a" ;;
  esac; done

  if [ -z "$sid" ]; then
    local rc=0; mj_load_session || rc=$?
    [ "$rc" = 2 ] && mj_die "$MJ_EX_CONTRACT" "$(mj_rel "$(mj_session_file)") does not parse; move it aside or repair it (run: majordomus doctor)"
    if [ "$rc" = 1 ]; then
      if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"session_id":null,"context":null}\n'
      else printf 'No open session in this worktree.\nnext: majordomus session start\n'; fi
      return 0
    fi
    sid="$(mj_ses session_id)"
  fi

  local out; out="$(mj_session_context_path "$sid")"

  # An episode this checkout has never heard of is a missing answer, not a composed one.
  # Without this the renderer happily composes a document for any string at all — git and
  # the clock always answer — and a typo comes back as a confident heading over facts that
  # belong to no episode. Known means: it is the open one, or it left a snapshot, or it
  # wrote a line into the ledger.
  if [ -z "$out" ] && [ "$sid" != "$(mj_ses session_id 2>/dev/null)" ] \
     && [ -z "$(mj_session_window "$sid" 2>/dev/null | head -n 1)" ]; then
    if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"session_id":"%s","snapshot":null,"context":null}\n' "$sid"
    else printf 'No episode %s in this checkout: it has no working context, no opening snapshot and no ledger line.\nnext: majordomus session list\n' "$sid"; fi
    return "$MJ_EX_MISSING"
  fi

  # The snapshot's age in the vocabulary `session show` already uses for a closed record:
  # `exact`, `advanced`, `diverged`, `different_context`, or `unknown` for a snapshot that
  # cannot be compared. It rides in the JSON of both forms, so a caller reading the composed
  # context and a caller reading `--path` are told the same thing; the composed text says it
  # in its own `## Repository now` section. An episode with no snapshot has nothing to label.
  local fresh label rhead since
  fresh="$(mj_session_context_freshness "$sid")" || fresh="unknown	NONE	0"
  label="${fresh%%	*}"; fresh="${fresh#*	}"
  rhead="${fresh%%	*}"; since="${fresh#*	}"

  # --path is about the snapshot, so an absent snapshot is still the missing answer it
  # always was. The composed context is not: it derives from the episode and from git, and
  # an episode whose snapshot failed to be written still has a working context.
  if [ "$path_only" = 1 ]; then
    if [ -z "$out" ]; then
      if [ "$MJ_JSON" = 1 ]; then printf '{"schema":1,"session_id":"%s","context":null}\n' "$sid"
      else printf 'No opening snapshot for %s under %s.\n' "$sid" "$(mj_rel "$(mj_session_context_dir)")"; fi
      return "$MJ_EX_MISSING"
    fi
    if [ "$MJ_JSON" = 1 ]; then
      printf '{"schema":1,"session_id":"%s","context":"%s","label":"%s","recorded_head":"%s","commits_since":%s}\n' \
        "$sid" "$(mj_json_esc "${out#"$MJ_ROOT/"}")" "$label" "$rhead" "$since"
    else
      printf '%s\n' "${out#"$MJ_ROOT/"}"
    fi
    return 0
  fi

  if [ "$MJ_JSON" = 1 ]; then
    printf '{"schema":1,"session_id":"%s","snapshot":%s,"context":"%s","label":"%s","recorded_head":"%s","commits_since":%s}\n' "$sid" \
      "$([ -n "$out" ] && printf '"%s"' "$(mj_json_esc "${out#"$MJ_ROOT/"}")" || printf null)" \
      "$(mj_session_context_render "$sid" | mj_json_esc_lines)" "$label" "$rhead" "$since"
  else
    mj_session_context_render "$sid"
  fi
}

mj_session_show() {
  local want="" a
  for a in "$@"; do case "$a" in
    --help|-h) mj_session_usage; return 0 ;;
    -*) mj_die "$MJ_EX_USAGE" "session show: unknown option $a" ;;
    *) [ -z "$want" ] || mj_die "$MJ_EX_USAGE" "session show: one session id only"; want="$a" ;;
  esac; done
  [ -n "$want" ] || mj_die "$MJ_EX_USAGE" "session show needs a session id (see: majordomus session list)"

  local key f hit="" unreadable="" rc
  for key in $(mj_session_keys); do
    f="${key#*|}"; f="${f#*|}"
    rc=0; mj_session_read "$f" || rc=$?
    # A record this version cannot read is remembered rather than passed over. Skipping it
    # makes `session show <id>` answer "no closed session" about a record that is sitting in
    # the store under exactly that id — which sends the reader to look for a record that is
    # there, instead of telling them the one thing they need to know about it.
    [ "$rc" = 2 ] && { grep -q "^session_id: $want\$" "$f" 2>/dev/null && unreadable="$f"; continue; }
    [ "$rc" = 0 ] || continue
    [ "$MJ_SREC_ID" = "$want" ] || continue
    hit="$f"; break
  done
  [ -n "$hit" ] || [ -z "$unreadable" ] || mj_session_show_file "$unreadable" ""
  [ -n "$hit" ] || mj_die "$MJ_EX_MISSING" "no closed session '$want' (see: majordomus session list)"
  mj_session_read "$hit" >/dev/null 2>&1 || true
  mj_session_show_file "$hit" ""
}

# Print one record whole, headed by the facts a reader needs before believing any of it.
mj_session_show_file() {
  local f="$1" match="$2" label rc=0
  mj_session_read "$f" || rc=$?
  # Two different refusals, and a reader who is told the wrong one looks in the wrong place:
  # a record that does not parse is damaged here, a record carrying a version this executable
  # does not read is intact and was written by something newer.
  [ "$rc" = 2 ] && mj_die "$MJ_EX_CONTRACT" \
    "${f#"$MJ_ROOT/"} carries $(mj_session_schema_said "$MJ_SREC_SCHEMA"), and this executable reads $MJ_SESSION_SCHEMA (run: majordomus doctor)"
  [ "$rc" = 0 ] || mj_die "$MJ_EX_CONTRACT" "session record does not parse: ${f#"$MJ_ROOT/"}"
  label="$(mj_git_label "$MJ_SREC_HEAD" "$MJ_SREC_BRANCH")"
  if [ "$MJ_JSON" = 1 ]; then
    printf '{"schema":1,"session":{"session_id":"%s","started_at":"%s","closed_at":"%s","outcome":"%s","branch":"%s","label":"%s","match":"%s","path":"%s"}}\n' \
      "$MJ_SREC_ID" "$MJ_SREC_STARTED" "$MJ_SREC_CREATED" "$MJ_SREC_OUTCOME" \
      "$(mj_json_esc "$MJ_SREC_BRANCH")" "$label" "$match" "$(mj_json_esc "${f#"$MJ_ROOT/"}")"
    return 0
  fi
  printf 'Session:   %s\n' "$MJ_SREC_ID"
  printf 'Record:    %s\n' "${f#"$MJ_ROOT/"}"
  [ -n "$match" ] && printf 'Match:     %s\n' "$match"
  printf 'Episode:   %s .. %s\n' "$MJ_SREC_STARTED" "$MJ_SREC_CREATED"
  printf 'Outcome:   %s\n' "$MJ_SREC_OUTCOME"
  [ -n "$MJ_SREC_WORKER" ] && printf 'Worker:    %s\n' "$MJ_SREC_WORKER"
  printf 'Git state: %s (closed at %s)\n' "$label" "$(printf '%s' "$MJ_SREC_HEAD" | cut -c1-7)"
  case "$label" in
    diverged|different_context)
      printf 'WARNING    this record describes a history this checkout no longer has; trust git, not it\n' ;;
  esac
  printf -- '---\n'
  mj_record_front "$f" | sed -n '/^session_id:/,$p'
  printf -- '---\n'
  mj_record_body "$f"
}

# ---------------------------------------------------------------- archive
# The names of the section's own records, oldest first. The name opens with the closing
# timestamp and is the same on every clone, which is why it is the order here as it is the
# published order (see mj_session_keys). The section's contract is not a record, and what
# was archived is not the section's any more.
mj_session_record_names() {
  local dir f; dir="$(mj_session_store)"
  [ -d "$dir" ] || return 0
  for f in $(ls -1 "$dir"/*.md 2>/dev/null | LC_ALL=C sort); do
    mj_is_context_doc "$f" && continue
    basename "$f"
  done
}
mj_session_archive_dir() { printf '%s/archive' "$(mj_session_store)"; }

# majordomus session archive [--dry-run]
# The retention the policy asks for, applied when a person asks and at no other time.
# `history --rotate` is the precedent: over the cap, the oldest move aside; nothing is
# deleted; an archive that already holds the name is refused before anything is written.
mj_session_archive() {
  local a dry=0
  for a in "$@"; do case "$a" in
    --dry-run) dry=1 ;;
    --help|-h) mj_session_usage; return 0 ;;
    *) mj_die "$MJ_EX_USAGE" "session archive: unknown option $a" ;;
  esac; done
  mj_load_policy || mj_die "$MJ_EX_CONTRACT" "policy does not parse (run: majordomus doctor)"
  local cap enabled dir dest names have over name moved=0
  cap="$(mj_pol_req session.retention_max_files)" || mj_die "$MJ_EX_CONTRACT" "session archive: no cap to archive against"
  enabled="$(mj_pol session.archive)"
  dir="$(mj_session_store)"; dest="$(mj_session_archive_dir)"
  names="$(mj_session_record_names)"
  have=0; [ -n "$names" ] && have="$(printf '%s\n' "$names" | wc -l | tr -d ' ')"
  if [ "$have" -le "$cap" ]; then
    printf 'nothing to archive: %s record(s), cap %s\n' "$have" "$cap"; return 0
  fi
  over=$((have - cap))
  names="$(printf '%s\n' "$names" | head -n "$over")"
  if [ "$dry" = 1 ]; then
    printf 'would archive %s of %s record(s) to %s/, %s kept:\n' "$over" "$have" "$(mj_rel "$dest")" "$cap"
    printf '%s\n' "$names" | sed 's/^/  /'
    return 0
  fi
  [ "$enabled" = true ] \
    || mj_die "$MJ_EX_REFUSED" "session archive: $have record(s) over cap $cap, and the policy's session.archive is '${enabled:-absent}', not true; nothing moved"
  # Every refusal comes before the first move: a run that archived half and then met a
  # name already there would leave the section in a state no single command describes.
  for name in $names; do
    [ -e "$dest/$name" ] \
      && mj_die "$MJ_EX_REFUSED" "session archive: $(mj_rel "$dest")/$name already exists; nothing moved"
  done
  mkdir -p "$dest" || mj_die "$MJ_EX_INTERNAL" "could not create $(mj_rel "$dest")"
  for name in $names; do
    mv -n "$dir/$name" "$dest/$name" && [ ! -e "$dir/$name" ] && [ -f "$dest/$name" ] \
      || mj_die "$MJ_EX_INTERNAL" "could not move $name to $(mj_rel "$dest")/ ($moved moved before it)"
    moved=$((moved + 1))
  done
  mj_ledger_append session.archived "\"archived\":$moved,\"kept\":$cap,\"archive\":\"$(mj_json_esc "$(mj_rel "$dest")")\""
  printf 'archived: %s record(s) to %s/, %s kept\n' "$moved" "$(mj_rel "$dest")" "$cap"
  printf 'next: git add -A %s && majordomus derive\n' "$(mj_rel "$dir")"
}

# ---------------------------------------------------------------- the doctrine
# majordomus.session-records: a closed episode is a shared object with a closed field set,
# carrying what the repository can prove and nothing about the machine that ran it.
#
# The Rust index refuses an unknown key when it builds; this is the same contract read from
# the shell, so `doctor` answers for the section without a toolchain present.
mj_validate_session_records() {
  local dir f fm flat n=0 bad=0 ids="" id absolute missing missing_n missing_first my_worktree ref
  my_worktree="$(mj_worktree_id)"
  dir="$(mj_session_store)"
  [ -n "${MJ_SESSIONS_DIR:-}" ] || return 0      # a layer with no sessions section owes nothing
  [ -d "$dir" ] || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] || continue
    mj_is_context_doc "$f" && continue           # the section's own contract is not a record
    n=$((n + 1))
    fm="$(mktemp "${TMPDIR:-/tmp}/mj.svf.XXXXXX")"; flat="$(mktemp "${TMPDIR:-/tmp}/mj.svg.XXXXXX")"
    if ! mj_record_front "$f" > "$fm" 2>/dev/null || ! mj_yaml_flatten "$fm" > "$flat" 2>/dev/null; then
      mj_doctrine_fail session "$(basename "$f")" "front matter does not parse" "head -n 20 $(mj_rel "$f")"
      bad=1; rm -f "$fm" "$flat"; continue
    fi
    rm -f "$fm"
    local unknown; unknown="$(mj_yaml_unknown_keys "$flat" "$MJ_ALLOW_DIR/session-record.txt" || true)"
    [ -n "$unknown" ] && {
      mj_doctrine_fail session "$(basename "$f")" "front-matter key(s) the contract does not have: $(printf '%s' "$unknown" | tr '\n' ' ' | sed 's/ $//')" "head -n 20 $(mj_rel "$f")"
      bad=1
    }
    [ "$(mj_yget "$flat" schema)" = "session/v1" ] || {
      mj_doctrine_fail session "$(basename "$f")" "schema is '$(mj_yget "$flat" schema)', and this executable reads session/v1" "head -n 3 $(mj_rel "$f")"
      bad=1
    }
    local key
    for key in kind session_id started_at closed_at outcome; do
      [ -n "$(mj_yget "$flat" "$key")" ] || {
        mj_doctrine_fail session "$(basename "$f")" "lacks $key, which every record carries" "head -n 20 $(mj_rel "$f")"
        bad=1
      }
    done
    case "$(mj_yget "$flat" outcome)" in
      closed|interrupted|"") ;;
      *) mj_doctrine_fail session "$(basename "$f")" "outcome '$(mj_yget "$flat" outcome)' is neither closed nor interrupted" "head -n 20 $(mj_rel "$f")"; bad=1 ;;
    esac
    # A shared record names no absolute path: those are facts about a machine, and the
    # ledger, which is local, is where they belong (ADR 0014).
    absolute="$(awk -F= '$2 ~ /^\// { print $1 }' "$flat" | head -n 3 | tr '\n' ' ')"
    [ -n "$absolute" ] && {
      mj_doctrine_fail session "$(basename "$f")" "carries an absolute path in: ${absolute% }" "grep -n ': /' $(mj_rel "$f")"
      bad=1
    }
    # A record names the checkpoints and handovers its episode wrote, and those live in the
    # checkout-local half of the layer. So "is what it names still there" has an answer
    # only in the working copy that wrote the record: everywhere else the path was never
    # there to be missing. Asked here, of this working copy's own records, a reference that
    # resolves to nothing is reported with both names — as a warning, because the record
    # is immutable and the finding is about what this checkout no longer has.
    if [ "$(mj_yget "$flat" worktree_id)" = "$my_worktree" ]; then
      missing=""; missing_n=0
      for ref in $(awk -F= '$1 ~ /^(checkpoints|handovers)\.[0-9]+$/ { print $2 }' "$flat"); do
        [ -e "$MJ_ROOT/$ref" ] && continue
        missing_n=$((missing_n + 1))
        [ "$missing_n" = 1 ] && missing_first="$ref"
        [ "$missing_n" -le 3 ] && missing="$missing $ref"
      done
      [ "$missing_n" -gt 0 ] && mj_warn session "$(basename "$f")" \
        "names $missing_n record(s) this checkout no longer has:${missing}$( [ "$missing_n" -gt 3 ] && printf ' …' )" \
        "ls $missing_first"
    fi
    id="$(mj_yget "$flat" session_id)"
    case " $ids " in
      *" $id "*) mj_doctrine_fail session "$id" "two records claim this identity" "grep -rln 'session_id: $id' $(mj_rel "$dir")"; bad=1 ;;
      *) ids="$ids $id" ;;
    esac
    rm -f "$flat"
  done
  # A record nobody committed reaches nobody. This section's own contract calls these
  # records "shared with every surface", and every one of those surfaces — the site page,
  # the Rust index, the registry, `session list` in another clone — reads the tracked tree.
  # So an untracked record is written, validated by the loop above, counted in the `ok`
  # line below, and invisible everywhere a reader would actually look for it.
  #
  # The lifecycle writes a record when an episode closes and nothing commits it, so the gap
  # is the default rather than an accident: four of fifteen records here sat untracked,
  # three of them written the same morning, while the section reported itself healthy.
  #
  # A warning and not a failure, for the reason `clone unpushed` is one: the moments between
  # writing a record and staging it are legitimate, and a check that is red every time an
  # episode ends is a check people learn to scroll past. What was missing was not severity —
  # it was any mention at all.
  local orphan="" orphans=0 name
  while read -r name; do
    [ -n "$name" ] || continue
    orphans=$((orphans + 1))
    [ "$orphans" -le 3 ] && orphan="$orphan $name"
  done <<EOF
$(cd "$dir" 2>/dev/null && git ls-files --others --exclude-standard -- '*.md' 2>/dev/null)
EOF
  [ "$orphans" -gt 0 ] && mj_warn session "$(mj_rel "$dir")/" \
    "$orphans record(s) exist here and are committed nowhere, so they reach no surface:${orphan}$( [ "$orphans" -gt 3 ] && printf ' …' )" \
    "git add $(mj_rel "$dir") && majordomus derive"
  [ "$n" -gt 0 ] && [ "$bad" = 0 ] \
    && mj_doctrine_ok session "$(mj_rel "$dir")/" "$n record(s) — every field the contract has, no conversation, no absolute path" "majordomus session list"
  return 0
}
