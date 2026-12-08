# majordomus-covers: doctor capture
# majordomus-negative: doctor
# A policy that asks for a handover at session end needs a hook that fires at session end.
#
# The lifecycle doctrine (cases 132, 132b) judges a writer by its output: episodes opening
# while the records they should produce do not move. A repository whose provider was never
# wired opens no episode at all, so the activity count stays at zero and doctor said
# "too few to judge" for ever. Measured on 2026-12-07: 15 of 22 supervised repositories on
# one machine had `session.handover_on_end: true`, no SessionEnd hook and an empty session
# ledger, and doctor reported OK in every one. The missing hook is now a finding with
# `majordomus capture install` as its remedy: WARN by default, so that a fresh adoption stays
# clean (case 3340, I2941), and FAIL under `session.end_hook_required: true`.
. "$ROOT/test/lib.sh"

unset MAJORDOMUS_PROVIDER_SESSION CLAUDE_CODE_SESSION_ID

"$MJ" init >/dev/null; "$MJ" update >/dev/null
git add -A >/dev/null 2>&1; git commit -qm "layer" >/dev/null 2>&1 || true
POL=.ai/repo/policy.yaml
set_session_key() {   # set_session_key <key> <value>: replace or add it under session:
  if grep -qE "^[[:space:]]+$1:" "$POL"; then
    sed -i.bak "s/^\([[:space:]]*$1:\).*/\1 $2/" "$POL"
  else
    sed -i.bak "s/^\([[:space:]]*\)handover_on_end:\(.*\)$/&\\
\1$1: $2/" "$POL"
  fi
  rm -f "$POL.bak"
  grep -qE "^[[:space:]]+$1: $2\$" "$POL" || { echo "    could not set session.$1 in the fixture policy"; exit 1; }
}
lifecycle() { grep -E 'lifecycle' "$1" | sed 's/^/    | /'; }

# unwired, default policy: the absence is said, and it does not block a fresh adoption
[ ! -f .claude/settings.json ] || { echo "    the fixture already carries a provider configuration"; exit 1; }
"$MJ" doctor > "$T/warn.out" 2>&1 || true
grep -qE 'WARN +lifecycle +end-hook — session\.handover_on_end asks for a handover at every session end, and no provider configuration here \(\.claude/settings\.json\) names a session end hook, so none is ever written; session\.end_hook_required: true makes this a failure' "$T/warn.out" || {
  echo "    the missing end hook was not reported as a warning"; lifecycle "$T/warn.out"; exit 1; }
grep -qF '[reproduce: majordomus capture install]' "$T/warn.out" || {
  echo "    the finding does not name its remedy"; lifecycle "$T/warn.out"; exit 1; }
if grep -qE 'FAIL +lifecycle +end-hook' "$T/warn.out"; then
  echo "    a policy that does not require the hook was failed for its absence"; lifecycle "$T/warn.out"; exit 1
fi

# unwired, required: the same absence fails
set_session_key end_hook_required true
"$MJ" doctor > "$T/unwired.out" 2>&1 && { echo "    doctor passed a checkout that can never write its handover"; exit 1; }
grep -qE 'FAIL +lifecycle +end-hook — session\.handover_on_end asks for a handover at every session end, and no provider configuration here \(\.claude/settings\.json\) names a session end hook' "$T/unwired.out" || {
  echo "    the required end hook's absence was not a failure"; lifecycle "$T/unwired.out"; exit 1; }

# a configuration that names the end event but not the shim this tool wrote is still unwired
mkdir -p .claude
printf '{"hooks":{"SessionEnd":[{"hooks":[{"type":"command","command":"true"}]}]}}\n' > .claude/settings.json
"$MJ" doctor > "$T/foreign.out" 2>&1 || true
grep -qE 'FAIL +lifecycle +end-hook' "$T/foreign.out" || {
  echo "    a SessionEnd hook that runs something else was taken for the handover writer"
  lifecycle "$T/foreign.out"; exit 1; }
rm -f .claude/settings.json

# wired: capture install writes the end hook, and the finding is gone
"$MJ" capture install >/dev/null
"$MJ" doctor > "$T/wired.out" 2>&1 || true
if grep -qE '(FAIL|WARN) +lifecycle +end-hook' "$T/wired.out"; then
  echo "    the finding outlived capture install"; lifecycle "$T/wired.out"; exit 1
fi
grep -qE 'OK   lifecycle +end-hook — .*session end hook of claude-code via \.claude/settings\.json' "$T/wired.out" || {
  echo "    the wired end hook was not reported as the handover's writer"; lifecycle "$T/wired.out"; exit 1; }

# a policy that asks for no handover at session end owes no hook, required or not
rm -f .claude/settings.json
set_session_key handover_on_end false
"$MJ" doctor > "$T/off.out" 2>&1 || true
if grep -qE '(FAIL|WARN) +lifecycle +end-hook' "$T/off.out"; then
  echo "    a policy with handover_on_end: false was still told it owes an end hook"; lifecycle "$T/off.out"; exit 1
fi
grep -qE 'OK   lifecycle +end-hook — session\.handover_on_end is false' "$T/off.out" || {
  echo "    the switched-off policy was not reported as such"; lifecycle "$T/off.out"; exit 1; }
