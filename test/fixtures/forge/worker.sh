#!/bin/sh
# The fixture worker adapter (I4881): what a test names in MAJORDOMUS_WORKER_ADAPTER, or hands
# a placement as a path, in place of any provider. It speaks the provider's `stream-json`
# usage seam (share/providers.yaml, claude-code's worker block) and never reaches a network.
#
# Run in the issue's worktree with the prompt as its last argument, it:
#   - writes one system line and one assistant message carrying 120 tokens of usage;
#   - says what forge credential it can see in its environment, on purpose, so that a test
#     proves the run hands it none (only the push is given one);
#   - writes implemented.txt with the prompt's first line and commits it on the branch;
#   - ends with a result message carrying the run's total usage and cost.
# A prompt that asks it to "spend beyond its bound" makes it report usage forever instead,
# which only the run's token bound stops.
set -eu
for prompt in "$@"; do :; done
prompt="${prompt:-}"

case "$prompt" in
  *"spend beyond its bound"*)
    while :; do
      echo '{"type":"assistant","message":{"usage":{"input_tokens":60,"output_tokens":40}}}'
      sleep 0.05
    done
    ;;
esac

echo '{"type":"system","subtype":"init","model":"fixture"}'
echo '{"type":"assistant","message":{"usage":{"input_tokens":100,"output_tokens":20}}}'
echo "the worker sees GH_TOKEN=${GH_TOKEN:-unset} and MAJORDOMUS_FORGE_TOKEN=${MAJORDOMUS_FORGE_TOKEN:-unset}"
printf '%s\n' "$prompt" | head -n 1 > implemented.txt
git add implemented.txt
git -c user.name=fixture -c user.email=fixture@example.invalid -c commit.gpgsign=false \
  commit -q --no-verify -m "fixture: implemented"
echo '{"type":"result","subtype":"success","total_cost_usd":0.02,"usage":{"input_tokens":100,"output_tokens":20}}'
