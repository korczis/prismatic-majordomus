# majordomus-timeout: 300
# SSH between the mesh's machines is declared under .ai/repo/mesh/ssh and put in force in a
# home's ~/.ssh by `majordomus mesh ssh apply`, from the trunk alone (I5130, rule
# project.mesh-ssh-access-is-declared-once).
#
# On 2026-12-10 the owner's mesh monitor showed `host key unknown` and `key refused` for two
# live machines, because each machine's ~/.ssh was edited by hand. What this case holds,
# against a repository and a home under the case's directory, so nothing of the machine is
# touched:
#
#   1. a repository that declares nothing manages nothing: `mesh ssh` exits 0 and names
#      `mesh ssh enrol`;
#   2. a committed key and node plan four files of the home as missing (exit 10); `apply`
#      writes them, keeping the home's own lines; a second `mesh ssh` finds them current, and
#      so does a tools/call to majordomus_mesh_ssh over MCP;
#   3. a key in the working tree only is pending and not applied;
#   4. a committed host file that does not parse is refused and named (exit 10).
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share"
export XDG_STATE_HOME="$T/state"
command -v ssh-keygen >/dev/null || skip "no ssh-keygen; the crate's unit tests hold this case"

R="$T/repo"
H="$T/home"
mkdir -p "$R" "$H/.ssh"
(
  cd "$R" || exit 1
  git init -q -b master .
  git config user.email t@example.com
  git config user.name t
  "$MJ" init >/dev/null
  git add -A && git commit -qm base
) || { echo "    the fixture repository could not be made"; exit 1; }
mssh() { ( cd "$R" && "$RB" mesh ssh "$@" ); }

# ---------------------------------------------------------------- 1. nothing declared
rc=0; mssh --root "$H" > "$T/none.txt" 2>&1 || rc=$?
[ "$rc" = 0 ] || { echo "    an undeclared repository exited $rc"; cat "$T/none.txt"; exit 1; }
grep -q "declares no SSH access" "$T/none.txt" && grep -q "mesh ssh enrol" "$T/none.txt" \
  || { echo "    an undeclared repository did not say so:"; cat "$T/none.txt"; exit 1; }

# ---------------------------------------------------------------- 2. declared, applied
ssh-keygen -q -t ed25519 -N '' -C op -f "$T/op" >/dev/null
ssh-keygen -q -t ed25519 -N '' -C host -f "$T/host" >/dev/null
mkdir -p "$R/.ai/repo/mesh/ssh/keys" "$R/.ai/repo/mesh/ssh/hosts"
cp "$T/op.pub" "$R/.ai/repo/mesh/ssh/keys/op.pub"
cat > "$R/.ai/repo/mesh/ssh/hosts/node-a.yaml" <<EOF
schema: mesh-ssh-host/v1
name: node-a
aliases: [a]
address: "100.64.0.7"
addresses: ["192.168.9.7"]
user: me
host_keys:
  - "$(cut -d' ' -f1,2 "$T/host.pub")"
EOF
git -C "$R" add -A && git -C "$R" commit -qm "declare ssh access"
printf 'ssh-ed25519 AAAAmine own\n' > "$H/.ssh/authorized_keys"
printf 'Host *\n    User x\n' > "$H/.ssh/config"

rc=0; mssh --root "$H" --format json > "$T/plan.json" 2> "$T/plan.err" || rc=$?
[ "$rc" = 10 ] || { echo "    the plan over an unapplied home exited $rc, expected 10"; cat "$T/plan.err"; exit 1; }
jq -e '.declared and (.keys | length == 1) and (.hosts | length == 1)
       and ([.files[].state] == ["drifted", "missing", "missing", "drifted"])' "$T/plan.json" >/dev/null \
  || { echo "    the plan is not what the trunk implies:"; cat "$T/plan.json"; exit 1; }

mssh apply --root "$H" > "$T/apply.txt" 2>&1 || { echo "    apply failed"; cat "$T/apply.txt"; exit 1; }
grep -q "^ssh-ed25519 AAAAmine own$" "$H/.ssh/authorized_keys" \
  || { echo "    apply lost the home's own key"; cat "$H/.ssh/authorized_keys"; exit 1; }
grep -q "majordomus-mesh:op$" "$H/.ssh/authorized_keys" \
  || { echo "    the declared key is not authorized"; cat "$H/.ssh/authorized_keys"; exit 1; }
grep -q "^node-a,a,100.64.0.7,192.168.9.7 ssh-ed25519 " "$H/.ssh/known_hosts" \
  || { echo "    the node's host key is not known"; cat "$H/.ssh/known_hosts"; exit 1; }
head -3 "$H/.ssh/config" | grep -q "^Include config.d/majordomus-mesh$" \
  || { echo "    the Include is not at the top of config"; cat "$H/.ssh/config"; exit 1; }
tail -2 "$H/.ssh/config" | grep -q "User x" || { echo "    apply lost the home's own config"; exit 1; }
grep -q "^Host node-a a$" "$H/.ssh/config.d/majordomus-mesh" \
  || { echo "    the node has no Host block"; cat "$H/.ssh/config.d/majordomus-mesh"; exit 1; }
mssh --root "$H" > "$T/again.txt" 2>&1 || { echo "    a second plan is not current"; cat "$T/again.txt"; exit 1; }

# The same answer over MCP: a client sends majordomus_mesh_ssh a tools/call and reads it typed.
{ printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"case5075","version":"0"}}}\n'
  printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
  printf '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"majordomus_mesh_ssh","arguments":{"root":"%s"}}}\n' "$H"
} | "$RB" mcp --standalone --repo "$R" 2> "$T/mcp.err" | sed -n 2p > "$T/mcp.json"
jq -e '.result.structuredContent | .ok and .declared and ([.files[].state] | all(. == "current"))' \
  "$T/mcp.json" >/dev/null \
  || { echo "    majordomus_mesh_ssh over MCP did not answer current:"; head -c 800 "$T/mcp.json"; echo
       sed 's/^/    | /' "$T/mcp.err" | head -5; exit 1; }

# ---------------------------------------------------------------- 3. the working tree is pending
ssh-keygen -q -t ed25519 -N '' -C new -f "$T/new" >/dev/null
cp "$T/new.pub" "$R/.ai/repo/mesh/ssh/keys/new.pub"
mssh apply --root "$H" > "$T/pending.txt" 2>&1 || true
grep -q "pending     .ai/repo/mesh/ssh/keys/new.pub: added here, not on the trunk" "$T/pending.txt" \
  || { echo "    an uncommitted key is not pending:"; cat "$T/pending.txt"; exit 1; }
! grep -q "majordomus-mesh:new" "$H/.ssh/authorized_keys" \
  || { echo "    an uncommitted key was applied"; exit 1; }
rm "$R/.ai/repo/mesh/ssh/keys/new.pub"

# ---------------------------------------------------------------- 4. a broken file is refused
printf 'schema: nope\n' > "$R/.ai/repo/mesh/ssh/hosts/broken.yaml"
git -C "$R" add -A && git -C "$R" commit -qm "a broken host"
rc=0; mssh --root "$H" > "$T/broken.txt" 2>&1 || rc=$?
[ "$rc" = 10 ] || { echo "    a broken host file exited $rc, expected 10"; cat "$T/broken.txt"; exit 1; }
grep -q "refused     .ai/repo/mesh/ssh/hosts/broken.yaml" "$T/broken.txt" \
  || { echo "    the broken file is not named:"; cat "$T/broken.txt"; exit 1; }
echo "    ok: nothing declared, applied from the trunk, pending, refused"
