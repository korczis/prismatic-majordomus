#!/bin/sh
# The worker adapter the Implement walk and the output-stream test name (I4882): what
# MAJORDOMUS_WORKER_ADAPTER points at in place of any provider. It reaches no network.
#
# Run in the issue's worktree with the prompt as its last argument. Every run:
#   - writes its process id to worker.pid, so that a test can ask whether its process group
#     is gone once the run was cancelled (by that exact id, never by a pattern);
#   - after a second, writes numbered lines a fifth of a second apart, so that a page sees them
#     arrive one by one, one of them on standard error;
#   - says what credential it can see, on purpose, so that a test proves the run scrubs it;
#   - writes one line of 5000 characters, so that a test proves each line is bounded.
# Then, for I0001 (the run the walk cancels), it waits until it is stopped; for any other
# issue it writes the answer into the issue's scope, commits it and exits 0.
set -eu
for prompt in "$@"; do :; done
prompt="${prompt:-}"
issue="$(printf '%s\n' "$prompt" | sed -n '1s/^Implement \([A-Z0-9]*\) .*/\1/p')"

echo "$$" > worker.pid
# a second before the first line, so that whoever follows the run is listening when it writes
sleep 1
for n in 1 2 3; do
  echo "line $n of the work on ${issue:-nothing}"
  sleep 0.2
done
echo "line 4 goes to standard error" >&2
echo "the worker sees GH_TOKEN=${GH_TOKEN:-unset}"
printf 'long:%5000s\n' '' | tr ' ' x
sleep 0.2

if [ "$issue" = I0001 ]; then
  echo "waiting to be cancelled"
  # a child of its own, in the same process group: a stop that takes only the leader leaves it
  sleep 600 &
  wait
  exit 0
fi

mkdir -p "src/$issue"
echo 42 > "src/$issue/answer.txt"
git add "src/$issue/answer.txt"
git -c user.name=fixture -c user.email=fixture@example.invalid -c commit.gpgsign=false \
  commit -q --no-verify -m "fixture: $issue answered"
echo "the answer is written"
