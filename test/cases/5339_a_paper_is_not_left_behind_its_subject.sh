# majordomus-covers: none
# project.a-paper-meets-the-reading-bar (I5176): a change that touches a path a paper's
# front-matter `related:` names, and not the paper, is refused by .ai/repo/papers/freshness.mjs
# (exit 10); the same change with the paper updated passes; a `Paper-unaffected: <id>: <why>`
# trailer excuses it and is listed; a base that cannot be read answers 12, never a pass.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"
mkdir -p .ai/repo/papers/demo .ai/repo/adrs docs
cp "$ROOT/.ai/repo/papers/freshness.mjs" .ai/repo/papers/freshness.mjs
printf -- '---\nid: demo\ntitle: Demo\nrelated:\n  - adr:0001-a-decision\n  - doc:docs/EDGE.md\n---\n# Demo\n' > .ai/repo/papers/demo.md
echo one > .ai/repo/adrs/0001-a-decision.md; echo one > docs/EDGE.md; echo x > docs/OTHER.md
git add -A && git commit -qm base && git update-ref refs/remotes/origin/master HEAD
base="$(git rev-parse --abbrev-ref HEAD)"
F=".ai/repo/papers/freshness.mjs"

git checkout -qb change
echo two > docs/OTHER.md && git commit -qam "unrelated"
expect_exit 0 node "$F"

echo two > .ai/repo/adrs/0001-a-decision.md && git commit -qam "change the decision"
expect_exit 10 node "$F"
expect_grep 'refused  demo: this change touches .ai/repo/adrs/0001-a-decision.md'

echo '## more' >> .ai/repo/papers/demo.md && git commit -qam "the paper follows"
expect_exit 0 node "$F"

git checkout -q "$base" && git checkout -qb excused
echo three > docs/EDGE.md && git commit -qm "typo in EDGE.md" -m "Paper-unaffected: demo: a typo, nothing the paper says" docs/EDGE.md
expect_exit 0 node "$F"
expect_grep 'excused  demo: docs/EDGE.md'

# a received review records what was said on its date and watches nothing
printf -- '---\nid: rev\nstatus: received\nrelated:\n  - doc:docs/OTHER.md\n---\n' > .ai/repo/papers/rev.md
git add -A && git commit -qm "a review"
echo four > docs/OTHER.md && git commit -qam "other moves"
expect_exit 0 node "$F"

expect_exit 12 node "$F" --base refs/no/such/base
