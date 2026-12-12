# majordomus-timeout: 300
# majordomus-covers: start check
# `check` claims the running task's scope whenever a server can be reached, and when it cannot
# its refusal names what it met and the act that cures it (I5165). Until this case the claim
# asked only the executable of the tool's own tree: a tool checkout on PATH with no build of its
# own (how every other repository reaches the tool) claimed nothing, silently, and the mesh
# doctrine said "no shared server answered" to a worker whose server was running, naming a
# repair, `serve ensure` then `check`, whose first step that checkout refused. Now:
#   1. with the runtime off, check refuses naming MAJORDOMUS_RUNTIME=off and how to undo it;
#   2. with no executable at all, it refuses naming the missing executable and the build or
#      install that cures it, never a server that did not answer;
#   3. with no executable of the tool's generation but an installed release of another one,
#      check brings the checkout's server up itself and claims through that release, saying so;
#   4. with the tree's own executable and no server, plain `check` is the whole repair.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "jq absent"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"
unset MAJORDOMUS_RUNTIME MAJORDOMUS_BIN_COMMIT

R="$T/repo"
stop_server() { "$RB" serve stop --repo "$R" >/dev/null 2>&1 || true; }
trap stop_server EXIT

mkdir -p "$R"
cd "$R" || exit 1
git init -q .
git config user.email t@example.com
git config user.name t
"$MJ" init >/dev/null
"$MJ" update >/dev/null
mkdir -p lib && echo a > lib/a
mkdir -p .ai/repo/mesh
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
printf 'cooperation:\n  heartbeat_seconds: 1\n  expiry_seconds: 30\n  repository: case-5207\n' >> .ai/repo/mesh/majordomus.yaml
git add -A && git commit -qm "base, mesh enabled"
mkdir -p "$T/state" "$T/bin" "$T/empty-target" "$T/versions/9.9.9/bin"
printf '#!/bin/sh\necho "gh: not here in this case" >&2\nexit 4\n' > "$T/bin/gh"
chmod +x "$T/bin/gh"
export PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state"
printf '# Objective\nx\n\n# Current State\ny\n\n# Next Action\nz\n' > "$T/note.md"
CUR=.ai/local/state/current.yaml

# An installed release of another generation: a stand-in that hands its words to $RB, with no
# RELEASE.json, so the resolver cannot call it of the tool tree's generation. A heredoc, so that
# the stub's own `exit 0` is not read as this case leaving early (case 413).
REL="$T/versions/9.9.9/bin/majordomus"
cat > "$REL" <<STUB
#!/bin/sh
[ "\$1" = --version ] && { echo "majordomus 9.9.9"; exit 0; }
exec "$RB" "\$@"
STUB
chmod +x "$REL"
# The tool's own tree with no executable: an empty build directory, so no sibling worktree is
# asked either (a shared target directory names one executable for all of them).
no_build() { env -u MAJORDOMUS_BIN CARGO_TARGET_DIR="$T/empty-target" "$@"; }
unclaimed_task() {
  MAJORDOMUS_RUNTIME=off "$MJ" start "$1" --scope lib >"$T/start.out" 2>&1 \
    || { echo "    start failed with the runtime off"; cat "$T/start.out"; exit 1; }
  grep -q '^mesh_claim: ' "$CUR" && { echo "    a claim was recorded with the runtime off"; exit 1; }
  [ -s .ai/local/state/mcp/server.json ] && { echo "    a server came up with the runtime off"; exit 1; }
  return 0
}

# ---------------------------------------------------------------- 1. runtime off: named, with its undo
unclaimed_task "Runtime off"
MAJORDOMUS_RUNTIME=off "$MJ" check >"$T/check1" 2>&1 && { echo "    check passed an unclaimed task"; cat "$T/check1"; exit 1; }
grep -q '^FAIL mesh .*never claimed on it: MAJORDOMUS_RUNTIME=off, so check brought no server up.*\[reproduce: unset MAJORDOMUS_RUNTIME' "$T/check1" \
  || { echo "    check does not name the switched-off runtime and its undo"; grep mesh "$T/check1"; exit 1; }
expect_exit 0 "$MJ" finish --outcome partial --note "$T/note.md"

# ---------------------------------------------------------------- 2. no executable at all: named, never a server
unclaimed_task "No executable"
no_build env MAJORDOMUS_INSTALLED_BIN="$T/no-installed-release" "$MJ" check >"$T/check2" 2>&1 \
  && { echo "    check passed with no executable"; cat "$T/check2"; exit 1; }
grep -q '^FAIL mesh .*never claimed on it: there is no majordomus executable to ask a server with' "$T/check2" \
  || { echo "    check does not say there is no executable"; grep mesh "$T/check2"; exit 1; }
grep -q '^FAIL mesh .*\[reproduce: just build in .*, or install a release' "$T/check2" \
  || { echo    "    check does not name the build or install that cures it"; grep mesh "$T/check2"; exit 1; }
grep -q '^FAIL mesh .*no shared server answered' "$T/check2" \
  && { echo "    check blames a server for a missing executable"; grep mesh "$T/check2"; exit 1; }
expect_exit 0 "$MJ" finish --outcome partial --note "$T/note.md"

# ---------------------------------------------------------------- 3. only a release of another generation: check claims through it
unclaimed_task "Another generation"
no_build env MAJORDOMUS_INSTALLED_BIN="$REL" "$MJ" check >"$T/check3" 2>"$T/check3.err" || true
grep -q '^mesh_claim: ' "$CUR" \
  || { echo "    check did not claim through the installed release"; cat "$T/check3" "$T/check3.err" "$CUR"; exit 1; }
grep -q '^OK   mesh .*claimed on the mesh' "$T/check3" \
  || { echo "    check did not pass the mesh line after claiming"; cat "$T/check3"; exit 1; }
grep -q "^INFO mesh .*asked through the installed release $REL" "$T/check3" \
  || { echo "    check did not say which executable asked"; grep mesh "$T/check3"; exit 1; }
grep -q 'check: ready .*(started by this call)' "$T/check3.err" \
  || { echo "    check did not say it brought the server up"; cat "$T/check3.err"; exit 1; }
expect_exit 0 "$MJ" finish --outcome partial --note "$T/note.md"
"$RB" serve stop --repo "$R" >"$T/stop3" 2>&1 || { echo "    the server check started did not stop"; cat "$T/stop3"; exit 1; }

# ---------------------------------------------------------------- 4. the tree's executable, no server: check alone is the repair
unclaimed_task "One command"
"$MJ" finish --check >"$T/fc4" 2>&1 && { echo "    finish --check passed an unclaimed task"; cat "$T/fc4"; exit 1; }
grep -q '^FAIL mesh .*never claimed on it.*\[reproduce: majordomus check (it brings this checkout' "$T/fc4" \
  || { echo "    finish --check does not name check as the repair"; grep mesh "$T/fc4"; exit 1; }
"$MJ" check >"$T/check4" 2>&1 || true
grep -q '^mesh_claim: ' "$CUR" \
  || { echo "    check did not bring a server up and claim"; cat "$T/check4" "$CUR"; exit 1; }
"$MJ" finish --check >"$T/fc5" 2>&1 || true
grep -q '^OK   mesh .*claimed on the mesh' "$T/fc5" \
  || { echo "    finish --check did not pass the mesh line after check"; grep mesh "$T/fc5"; exit 1; }
expect_exit 0 "$MJ" finish --outcome partial --note "$T/note.md"
exit 0
