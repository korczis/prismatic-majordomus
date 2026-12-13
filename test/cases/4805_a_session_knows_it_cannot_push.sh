# majordomus-covers: doctor start finish
# majordomus-negative: finish
# A session knows when it cannot push to origin (I4805). On 2026-11-25, 12 of 22 repositories
# of one adopter workspace lived on a forge whose SSH key the sessions could not use; that was
# found only when a push failed, after the work had been planned around a pull request, and a
# trunk with five unpushed commits was reported as integrated. doctor and start now probe
# origin, bounded and non-interactively, and say when it is out of reach; finish then names the
# work as local commits the owner pushes, never as delivered.
. "$ROOT/test/lib.sh"
unset GIT_SSH_COMMAND MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID MJ_SESSION_KEY
MAJORDOMUS_RUNTIME=off; export MAJORDOMUS_RUNTIME
# the probe's answers are kept in the temporary directory: this case's own, never another's
TMPDIR="$T/tmp"; mkdir -p "$TMPDIR"; export TMPDIR

fixture() { # dir: an installed repository with one commit on main
  mkdir -p "$1" && cd "$1" || exit 1
  git init -q -b main . && git config user.email t@example.com && git config user.name Test
  "$MJ" init >/dev/null && "$MJ" update >/dev/null
  mkdir -p lib && echo a > lib/a && git add -A && git commit -qm base
}
note() { printf '# Objective\no\n# Current State\nc\n# Next Action\nn\n' | "$MJ" handover >/dev/null; }

# ---------------------------------------------------------------- unreachable: doctor, start, finish
(
  fixture "$T/unreachable"
  git remote add origin "$T/no-such-origin.git"
  "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  grep -qE "INFO +clone +origin .*origin: unreachable from this session \(fatal: .*no-such-origin.git" "$T/doctor.out" \
    || { echo "    doctor does not say origin is unreachable"; grep -i origin "$T/doctor.out" | sed 's/^/    | /'; exit 1; }

  # the commit hook's doctor reads this session's last answer and asks no network
  ls "$TMPDIR/majordomus-origin-probe/"* >/dev/null 2>&1 || { echo "    the probe kept no answer"; exit 1; }
  MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor > "$T/doctor-commit.out" 2>&1 || true
  grep -qF 'origin: unreachable from this session' "$T/doctor-commit.out" \
    || { echo "    the commit hook's doctor does not read the kept answer"; exit 1; }
  # and the kept answer is what is read: forget it, and the commit hook's doctor says nothing
  rm -rf "$TMPDIR/majordomus-origin-probe"
  MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor > "$T/doctor-commit.out" 2>&1 || true
  grep -qF 'origin: unreachable' "$T/doctor-commit.out" \
    && { echo "    the commit hook's doctor probed origin itself"; exit 1; }
  # a kept answer that is not one of the two states is not believed
  "$MJ" doctor >/dev/null 2>&1 || true
  for f in "$TMPDIR/majordomus-origin-probe/"*; do printf 'garbage\n\n' > "$f"; done
  MAJORDOMUS_DOCTOR_CONTEXT=commit "$MJ" doctor > "$T/doctor-commit.out" 2>&1 || true
  grep -qF 'origin: unreachable' "$T/doctor-commit.out" \
    && { echo "    a garbled kept answer was believed"; exit 1; }

  expect_exit 0 "$MJ" start "local work" --scope lib
  expect_grep 'INFO +push .*origin: unreachable from this session \(fatal: .*\); plan local commits: the push will be the owner'"'"'s'
  echo b >> lib/a && git add lib/a && git commit -qm "the work"
  note
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai"
  expect_grep "finish: t-[0-9a-f-]+ completed"
  expect_grep "delivery: local commits, not pushed: 2 ahead of origin/main; the push is the owner's \\(origin unreachable from this session: fatal: "
  # an upstream, when the branch has one, is what the count is named against
  git update-ref refs/remotes/origin/trunk HEAD~1
  git config branch.main.remote origin; git config branch.main.merge refs/heads/trunk
  expect_exit 0 "$MJ" start "more local work" --scope lib
  echo c >> lib/a && git add lib/a && git commit -qm "more work"
  note
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai"
  expect_grep "delivery: local commits, not pushed: 2 ahead of origin/trunk;"
) || exit 1

# ---------------------------------------------------------------- reachable, and no origin: nothing said
(
  fixture "$T/reachable"
  git init -q --bare "$T/origin.git"
  git remote add origin "$T/origin.git" && git push -q origin main
  "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  grep -qF 'origin: unreachable' "$T/doctor.out" && { echo "    a reachable origin is reported unreachable"; exit 1; }
  expect_exit 0 "$MJ" start "pushed work" --scope lib
  expect_no_grep 'origin: unreachable'
  echo b >> lib/a && git add lib/a && git commit -qm "the work"
  note
  expect_exit 0 "$MJ" finish --outcome completed --verify-command "test -d .ai"
  expect_no_grep 'delivery: local commits'
) || exit 1
(
  fixture "$T/no-origin"
  "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  if grep -qF 'origin: unreachable' "$T/doctor.out"; then
    echo "    a repository with no origin is reported unreachable"; exit 1
  fi
) || exit 1

# ---------------------------------------------------------------- bounded and non-interactive
(
  fixture "$T/slow"
  git config protocol.ext.allow always && git remote add origin 'ext::sh -c sleep% 30'
  # the transport sleeps 30 s and then fails otherwise; this reason exists only when the
  # bound ended the probe (doctor's own duration is the machine's, so it is not asserted)
  MAJORDOMUS_PROBE_SECONDS=2 "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  grep -qF 'origin: unreachable from this session (no answer within 2s)' "$T/doctor.out" \
    || { echo "    a silent origin is not reported within the bound"; grep -i origin "$T/doctor.out" | sed 's/^/    | /'; exit 1; }
) || exit 1
(
  fixture "$T/prompt"
  cat > "$T/fake-ssh" <<'SH'
#!/bin/sh
printf 'args: %s\nprompt: %s\n' "$*" "${GIT_TERMINAL_PROMPT:-unset}" >> "$FAKE_SSH_LOG"
echo "Permission denied (publickey)." >&2
exit 255
SH
  chmod +x "$T/fake-ssh"
  git config core.sshCommand "$T/fake-ssh" && git remote add origin 'ssh://git@example.invalid/x.git'
  FAKE_SSH_LOG="$T/ssh.log" "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  grep -qF 'origin: unreachable from this session (' "$T/doctor.out" || { echo "    the ssh origin is not reported"; exit 1; }
  grep -qF 'Permission denied (publickey)' "$T/doctor.out" || { echo "    the reason is not the probe's"; exit 1; }
  grep -q 'BatchMode=yes' "$T/ssh.log" || { echo "    ssh was not asked in batch mode"; sed 's/^/    | /' "$T/ssh.log"; exit 1; }
  grep -q '^prompt: 0$' "$T/ssh.log" || { echo "    the probe allowed a terminal prompt"; sed 's/^/    | /' "$T/ssh.log"; exit 1; }
  # a malformed bound is the default, never a probe without one
  : > "$T/ssh.log"; rm -rf "$TMPDIR/majordomus-origin-probe"
  FAKE_SSH_LOG="$T/ssh.log" MAJORDOMUS_PROBE_SECONDS=soon "$MJ" doctor > "$T/doctor.out" 2>&1 || true
  grep -q 'ConnectTimeout=15' "$T/ssh.log" || { echo "    a malformed bound was not replaced by 15"; exit 1; }
) || exit 1

# ---------------------------------------------------------------- negative control
# With the probe answering "reachable" whatever origin does, finish says nothing about local
# commits: the line above is the probe's, and without it unpushed work reads as delivered.
TOOL="$T/tool"; mkdir -p "$TOOL"; cp -R "$ROOT/bin" "$ROOT/lib" "$ROOT/share" "$TOOL/"
[ -d "$ROOT/docs/generated" ] && mkdir -p "$TOOL/docs" && cp -R "$ROOT/docs/generated" "$TOOL/docs/"
awk '/^mj_origin_probe\(\) \{/ { print "mj_origin_probe() { MJ_ORIGIN_STATE=reachable; MJ_ORIGIN_REASON=; }"; print "mj_origin_probe_unused() {"; next } { print }' \
  "$ROOT/lib/common.sh" > "$TOOL/lib/common.sh"
(
  fixture "$T/mutant"
  git remote add origin "$T/no-such-origin.git"
  "$TOOL/bin/majordomus" start "local work" --scope lib >/dev/null 2>&1 || exit 1
  echo b >> lib/a && git add lib/a && git commit -qm "the work"
  printf '# Objective\no\n# Current State\nc\n# Next Action\nn\n' | "$TOOL/bin/majordomus" handover >/dev/null
  expect_exit 0 "$TOOL/bin/majordomus" finish --outcome completed --verify-command "test -d .ai"
  expect_no_grep 'local commits, not pushed'
) || exit 1
exit 0
