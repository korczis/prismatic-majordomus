# majordomus-covers: workspace
# majordomus-negative: workspace
# A read-only workspace survey lists every repository under a directory (I4803). On 2026-11-25
# the state of 22 repositories of one adopter workspace was assembled by a hand-written loop,
# which missed that another session held an active task in one of them; that repository was
# fanned out to an agent anyway. `majordomus workspace survey <dir>` reads every repository
# directly under a directory: its layer state, its primary checkout, its linked worktrees,
# every active task with the session that opened it, and whether origin answers, and names the
# next step. It writes nothing: every fixture's status and index read the same afterwards.
. "$ROOT/test/lib.sh"
unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID MJ_SESSION_KEY GIT_SSH_COMMAND
MAJORDOMUS_RUNTIME=off; export MAJORDOMUS_RUNTIME
command -v python3 >/dev/null || { echo "    python3 is required to validate the JSON"; exit 1; }

WS="$T/ws"; mkdir -p "$WS"; WSP="$(cd "$WS" && pwd -P)"
repo() { # name [branch]: a repository with one commit on main, or on the branch named
  mkdir -p "$WS/$1"
  ( cd "$WS/$1" && git init -q -b "${2:-main}" . && git config user.email t@example.com \
    && git config user.name Test && echo x > README && git add README && git commit -qm base ) || exit 1
}
layer() { ( cd "$1" && "$MJ" init "${@:2}" >/dev/null 2>&1 && "$MJ" update >/dev/null 2>&1 ); }

# tracked: the layer is committed on the trunk, and origin is a bare repository that answers
repo tracked; layer "$WS/tracked"
( cd "$WS/tracked" && git add -A && git commit -qm layer ) || exit 1
git init -q --bare "$T/origin.git"
( cd "$WS/tracked" && git remote add origin "$T/origin.git" && git push -q origin main && git remote set-head origin main ) || exit 1
# personal: a layer covered by info/exclude
repo personal; ( cd "$WS/personal" && "$MJ" init --personal >/dev/null 2>&1 ) || exit 1
# untracked: a layer on disk that nothing tracks or covers
repo untracked dev; layer "$WS/untracked"
# dirty: no layer, two files nobody committed, and an origin that refuses the probe
repo dirty; echo y > "$WS/dirty/a"; echo z > "$WS/dirty/b"
( cd "$WS/dirty" && git remote add origin "$T/no-such-origin.git" ) || exit 1
# busy: a supervised repository whose linked worktree holds another session's active task
repo busy; layer "$WS/busy"
( cd "$WS/busy" && git add -A && git commit -qm layer && git worktree add -q "$WS/busy-wt/feat" -b feat ) || exit 1
(
  cd "$WS/busy-wt/feat" || exit 1
  "$MJ" session start --provider-session worker-4803 --worker worker-b >/dev/null 2>&1 || exit 1
  MAJORDOMUS_PROVIDER_SESSION=worker-4803 "$MJ" start "another session's work" --scope lib >/dev/null 2>&1
) || { echo "    the busy fixture's task did not start"; exit 1; }
SID="$(sed -n 's/^session_id: //p' "$WS/busy-wt/feat/.ai/local/state/sessions-open/worker-4803.yaml")"
TID="$(sed -n 's/^id: //p' "$WS/busy-wt/feat/.ai/local/state/current.yaml")"
[ -n "$SID" ] && [ -n "$TID" ] || { echo "    the busy fixture has no session or task id"; exit 1; }
# branch: the layer is committed on a branch only, and the primary checkout is on the trunk
repo branch; ( cd "$WS/branch" && git checkout -q -b adopt ) || exit 1; layer "$WS/branch"
( cd "$WS/branch" && git add -A && git commit -qm layer && git checkout -q main && rm -rf .ai ) || exit 1
# not repositories: a plain folder, and the worktree parent busy-wt/ (read with busy)
mkdir -p "$WS/notes"

snapshot() { # every fixture's status and index, read without refreshing anything
  local d
  for d in tracked personal untracked dirty busy busy-wt/feat branch; do
    printf '== %s\n' "$d"
    GIT_OPTIONAL_LOCKS=0 git -C "$WS/$d" status --porcelain --untracked-files=all
    cksum < "$(git -C "$WS/$d" rev-parse --git-dir)/index"
  done
}
snapshot > "$T/before"

# ---------------------------------------------------------------- the text rows
expect_exit 0 "$MJ" workspace survey "$WS"
block() { awk -v r="$1" '$0 == r { f = 1; print; next } /^[^ ]/ { f = 0 } f' "$OUT"; }
OUT="$T/out"; printf '%s\n' "$LAST_OUT" > "$OUT"
want() { # repository, text
  block "$1" | grep -qF -- "$2" || { echo "    $1: expected '$2'"; block "$1" | sed 's/^/    | /'; exit 1; }
}
want tracked "layer: tracked on the trunk"
want tracked "origin: reachable"
want tracked "next: supervised"
want tracked "trunk: origin/main, origin $T/origin.git"
want untracked "trunk: dev, no remote"
want dirty "trunk: main, origin $T/no-such-origin.git"
want personal "layer: personal (covered by info/exclude)"
want personal "majordomus init --shared"
want untracked "layer: present but untracked"
want dirty "layer: absent"
want dirty "2 uncommitted file(s)"
want dirty "origin: unreachable ("
want dirty "no-such-origin.git"
want dirty "majordomus init on a branch in a worktree of its own"
want dirty "a push from here is the owner's"
want busy "1 linked worktree(s)"
want busy "task: $TID ('another session's work') active in $WSP/busy-wt/feat, opened by session $SID"
want busy "next: busy"
want branch "layer: tracked only on a branch (adopt)"
grep -qF "workspace $WSP: 6 repositories" "$OUT" \
  || { echo "    the survey does not count six repositories"; cat "$OUT" | sed 's/^/    | /'; exit 1; }
for r in notes busy-wt feat; do
  grep -qx "$r" "$OUT" && { echo "    $r is not a repository of its own, yet has a row"; exit 1; }
done

# ---------------------------------------------------------------- nothing was written
snapshot > "$T/after"
cmp -s "$T/before" "$T/after" || { echo "    the survey changed a fixture"; diff "$T/before" "$T/after" | sed 's/^/    | /'; exit 1; }

# ---------------------------------------------------------------- the JSON rows, against the schema
"$MJ" workspace survey "$WS" --json > "$T/survey.json" || { echo "    --json failed"; exit 1; }
python3 - "$ROOT/share/schemas/majordomus/workspace-survey/workspace-survey.v1.schema.json" "$T/survey.json" "$TID" "$SID" <<'PY' || exit 1
import json, sys
schema = json.load(open(sys.argv[1])); doc = json.load(open(sys.argv[2])); tid, sid = sys.argv[3], sys.argv[4]
TYPES = {"object": dict, "array": list, "string": str, "integer": int, "null": type(None)}
def check(s, v, at):
    if "const" in s and v != s["const"]: raise SystemExit(f"    {at}: {v!r} is not {s['const']!r}")
    if "enum" in s and v not in s["enum"]: raise SystemExit(f"    {at}: {v!r} not in {s['enum']}")
    if "type" in s:
        ts = s["type"] if isinstance(s["type"], list) else [s["type"]]
        if not any(isinstance(v, TYPES[t]) and not (t == "integer" and isinstance(v, bool)) for t in ts):
            raise SystemExit(f"    {at}: {v!r} is not {ts}")
    if isinstance(v, dict):
        for k in s.get("required", []):
            if k not in v: raise SystemExit(f"    {at}: required key {k} is missing")
        props = s.get("properties", {})
        for k, x in v.items():
            if k not in props:
                if s.get("additionalProperties") is False: raise SystemExit(f"    {at}: unknown key {k}")
            else: check(props[k], x, f"{at}.{k}")
    if isinstance(v, list) and "items" in s:
        for i, x in enumerate(v): check(s["items"], x, f"{at}[{i}]")
    if "minimum" in s and v < s["minimum"]: raise SystemExit(f"    {at}: {v} below {s['minimum']}")
check(schema, doc, "$")
rows = {r["name"]: r for r in doc["repositories"]}
want = {"tracked": "trunk", "personal": "personal", "untracked": "untracked", "dirty": "absent", "busy": "trunk", "branch": "branch"}
for name, state in want.items():
    if rows[name]["layer"]["state"] != state: raise SystemExit(f"    {name}: layer {rows[name]['layer']['state']}, expected {state}")
if doc["count"] != 6 or len(rows) != 6: raise SystemExit(f"    expected six rows, got {sorted(rows)}")
if rows["dirty"]["origin"]["state"] != "unreachable" or not rows["dirty"]["origin"]["reason"]:
    raise SystemExit(f"    dirty: origin {rows['dirty']['origin']}, expected unreachable with a reason")
if rows["tracked"]["origin"] != {"state": "reachable", "reason": None}: raise SystemExit(f"    tracked: origin {rows['tracked']['origin']}")
if rows["personal"]["origin"]["state"] != "none": raise SystemExit("    personal: an absent origin is not 'none'")
t = rows["busy"]["tasks"]
if len(t) != 1 or t[0]["id"] != tid or t[0]["session"] != sid or not t[0]["worktree"].endswith("/busy-wt/feat"):
    raise SystemExit(f"    busy: tasks {t}, expected {tid} of session {sid}")
if any(rows[n]["tasks"] for n in rows if n != "busy"): raise SystemExit("    a free repository has a task")
if rows["branch"]["layer"]["branch"] != "adopt": raise SystemExit(f"    branch: {rows['branch']['layer']}")
PY

# ---------------------------------------------------------------- --no-probe asks no origin
"$MJ" workspace survey "$WS" --no-probe > "$OUT" 2>&1 || { echo "    --no-probe failed"; exit 1; }
want tracked "origin: unprobed"
want dirty "origin: unprobed"

# ---------------------------------------------------------------- the probe is bounded and non-interactive
# An origin whose transport never answers ends within the bound; an ssh origin is asked in
# batch mode with no terminal prompt, through the ssh command the repository configures.
repo slow
( cd "$WS/slow" && git config protocol.ext.allow always && git remote add origin 'ext::sh -c sleep% 30' ) || exit 1
# the transport sleeps 30 s and then fails otherwise: this reason exists only when the bound
# ended the probe (the survey's own duration is the machine's, so it is not asserted)
MAJORDOMUS_PROBE_SECONDS=2 "$MJ" workspace survey "$WS" > "$OUT" 2>&1 || { echo "    the bounded survey failed"; exit 1; }
want slow "origin: unreachable (no answer within 2s)"
rm -rf "$WS/slow"

repo prompt
cat > "$T/fake-ssh" <<'SH'
#!/bin/sh
printf 'args: %s\nprompt: %s\n' "$*" "${GIT_TERMINAL_PROMPT:-unset}" >> "$FAKE_SSH_LOG"
echo "Permission denied (publickey)." >&2
exit 255
SH
chmod +x "$T/fake-ssh"
( cd "$WS/prompt" && git config core.sshCommand "$T/fake-ssh" && git remote add origin 'ssh://git@example.invalid/x.git' ) || exit 1
FAKE_SSH_LOG="$T/ssh.log" "$MJ" workspace survey "$WS" > "$OUT" 2>&1 || { echo "    the ssh survey failed"; exit 1; }
want prompt "origin: unreachable ("
want prompt "Permission denied (publickey)"
grep -q 'BatchMode=yes' "$T/ssh.log" || { echo "    ssh was not asked in batch mode"; sed 's/^/    | /' "$T/ssh.log"; exit 1; }
grep -q '^prompt: 0$' "$T/ssh.log" || { echo "    the probe ran with a terminal prompt allowed"; sed 's/^/    | /' "$T/ssh.log"; exit 1; }
rm -rf "$WS/prompt"

# ---------------------------------------------------------------- usage
expect_exit 2 "$MJ" workspace survey
expect_grep 'name the directory to survey'
expect_exit 2 "$MJ" workspace survey "$WS" --bogus
expect_grep 'unknown option --bogus'
expect_exit 2 "$MJ" workspace survey "$WS" "$WS"
expect_grep 'one directory only'
expect_exit 12 "$MJ" workspace survey "$T/no-such-dir"
expect_grep 'is not a directory'
expect_exit 2 "$MJ" workspace
expect_exit 2 "$MJ" workspace frobnicate
expect_grep "unknown subcommand 'frobnicate'"
expect_exit 0 "$MJ" workspace --help
expect_grep 'usage: majordomus workspace survey'
expect_exit 0 "$MJ" workspace survey --help
expect_grep 'MAJORDOMUS_PROBE_SECONDS'

# ---------------------------------------------------------------- negative control
# The same survey with the task lookup removed reports the busy repository free: the row
# above is the lookup's, not an accident of the fixture.
TOOL="$T/tool"; mkdir -p "$TOOL"; cp -R "$ROOT/bin" "$ROOT/lib" "$ROOT/share" "$TOOL/"
[ -d "$ROOT/docs/generated" ] && mkdir -p "$TOOL/docs" && cp -R "$ROOT/docs/generated" "$TOOL/docs/"
awk '/^mj_ws_tasks\(\) \{/ { print "mj_ws_tasks() { cat >/dev/null; }"; print "mj_ws_tasks_unused() {"; next } { print }' \
  "$ROOT/lib/workspace.sh" > "$TOOL/lib/workspace.sh"
"$TOOL/bin/majordomus" workspace survey "$WS" --no-probe > "$OUT" 2>&1 || { echo "    the mutant did not run"; cat "$OUT"; exit 1; }
block busy | grep -qF "task: $TID" && { echo "    the mutant still reports the task: the control is vacuous"; exit 1; }
block busy | grep -qF "next: supervised" || { echo "    the mutant does not report the busy repository free"; block busy | sed 's/^/    | /'; exit 1; }
exit 0
