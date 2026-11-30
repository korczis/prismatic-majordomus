# majordomus-covers: update
# majordomus-negative: update doctor watch
# claims: document-regions
# A document region is a projection (I4263): any Markdown file may hold named regions, each
# written by a generator the policy names (plan-status here), and `majordomus update`
# regenerates them. Everything outside a region is the author's. A region edited by hand is
# drift to doctor and watch, update refuses to overwrite it without --force, and once the plan
# moves, the region follows.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
"$MJ" init >/dev/null
git add .gitignore >/dev/null 2>&1; git commit -qm "ignore local ai state" >/dev/null 2>&1 || true
pj_init
pj_milestone M000
pj_issue I0001 M000
expect_exit 0 "$MJ" plan validate
# doctor judges far more than the regions; what is asked of it here is what it says of them
doctor() { LAST_OUT="$("$MJ" doctor 2>&1)" || true; }
commit() { git add -A >/dev/null 2>&1; git commit -qm "$1" >/dev/null 2>&1 || true; }

# a README the repository wrote, with a place for the plan's status
cat > README.md <<'MD'
# A project

Hand-written introduction. Nothing here is generated. Agents read AGENTS.md.

## Where the work stands

MD
cat >> .ai/repo/policy.yaml <<'YAML'

documents:
  regions:
    - target: README.md
      region: plan
      generator: plan-status
YAML
commit "a plan and a README with a place for its status"
doctor
expect_grep "FAIL +projection +README.md — region 'plan' is absent"

# --- markers placed as the documentation seeds them (an all-zero hash over an empty body) are
#     a region not generated yet: absent to doctor, written by update, never "hand-edited"
cat >> README.md <<'MD'
<!-- majordomus:begin region=plan generator=plan-status content=0000000000000000 (generated; edit the policy, then run majordomus update) -->
<!-- majordomus:end region=plan -->

## After the plan

Written after the region, and kept where it is.
MD
commit "the README places the region's markers"
doctor
expect_grep "FAIL +projection +README.md — region 'plan' is absent"

# --- update writes the region, after the author's text, and leaves that text alone
expect_exit 0 "$MJ" update
expect_grep 'generated the document regions the policy declares'
expect_grep '^<!-- majordomus:begin region=plan generator=plan-status content=[0-9a-f]{16} ' README.md
expect_grep '^<!-- majordomus:end region=plan -->$' README.md
expect_grep 'Hand-written introduction' README.md
expect_grep '^\*\*Active milestone:\*\* \[.*\]\(\.ai/repo/project/milestones/M000\.yaml\) \(`M000`\)' README.md
expect_grep '^\| milestones \| count \|$' README.md
# the region took the place of the seeded markers: the text after them is still after them
[ "$(grep -n '^<!-- majordomus:end region=plan -->$' README.md | cut -d: -f1)" -lt "$(grep -n '^## After the plan$' README.md | cut -d: -f1)" ] \
  || { echo "    the region was not written where its markers were placed"; exit 1; }
doctor
expect_grep "OK +projection +README.md — region 'plan' matches its stamp"
expect_exit 0 "$MJ" watch
expect_grep "region 'plan' matches its stamp"

# deterministic: a second update changes nothing
before="$(sha256_of_file README.md)"
expect_exit 0 "$MJ" update --dry-run
expect_grep '^unchanged document regions$'
expect_exit 0 "$MJ" update
[ "$(sha256_of_file README.md)" = "$before" ] || { echo "    update was not idempotent"; exit 1; }

# --- prose outside the region is the author's business, not drift
printf '\n## Added later\n\nKept.\n' >> README.md
expect_exit 0 "$MJ" watch
expect_exit 0 "$MJ" update
expect_grep 'Added later' README.md

# --- the plan moves, and the region follows it
pj_milestone M001
commit "a second milestone"
expect_exit 0 "$MJ" update --dry-run
expect_grep '^update document regions$'
expect_exit 0 "$MJ" update
expect_grep '^\| PLANNED \| \[[0-9]+\]' README.md

# --- an edit inside the region is drift, and update will not overwrite it silently
awk '/^\| milestones \| count \|$/ { print "| EDITED | by hand |" } { print }' README.md > r.tmp && mv r.tmp README.md
expect_exit 11 "$MJ" watch
expect_grep "DRIFT projection +README.md — region 'plan' differs from its stamp"
doctor
expect_grep "FAIL +projection +README.md — region 'plan' differs from its stamp \(hand-edited\?\)"
expect_exit 15 "$MJ" update
expect_grep "REFUSE projection +README.md"
expect_grep 'EDITED' README.md
expect_exit 0 "$MJ" update --force
expect_no_grep 'EDITED' README.md
expect_grep 'Hand-written introduction' README.md

# --- malformed markers are refused, never guessed at
sed '/^<!-- majordomus:end region=plan -->$/d' README.md > r.tmp && mv r.tmp README.md
doctor
expect_grep "the markers of region 'plan' are malformed"
expect_exit 11 "$MJ" watch
expect_grep "DRIFT projection +README.md — the markers of region 'plan' are malformed"
expect_exit 15 "$MJ" update
expect_grep "REFUSE projection +README.md"

# --- a fenced example of the markers is not a region: the real one is appended after it
printf '# Docs\n\n```markdown\n<!-- majordomus:begin region=plan generator=plan-status content=0000000000000000 (x) -->\n<!-- majordomus:end region=plan -->\n```\n' > DOCS.md
cat >> .ai/repo/policy.yaml <<'YAML'
    - target: DOCS.md
      region: plan
      generator: plan-status
YAML
printf '# A project\n\nAgents read AGENTS.md.\n' > README.md
commit "a document that shows the markers as an example"
expect_exit 0 "$MJ" update
[ "$(grep -c '^<!-- majordomus:begin region=plan ' DOCS.md)" = 2 ] \
  || { echo "    the fenced example was taken for the region"; cat DOCS.md; exit 1; }
expect_grep '^```$' DOCS.md
expect_exit 0 "$MJ" watch

# --- a declared document that is not there is reported as missing by doctor and watch
cat >> .ai/repo/policy.yaml <<'YAML'
    - target: STATUS.md
      region: plan
      generator: plan-status
YAML
commit "a document declared before it is written"
doctor
expect_grep "FAIL +projection +STATUS.md — missing; it holds region 'plan'"
expect_exit 11 "$MJ" watch
expect_grep "STATUS.md — missing; it holds region 'plan'"
expect_exit 0 "$MJ" update
expect_grep '^<!-- majordomus:end region=plan -->$' STATUS.md

# --- a region the executable cannot write fails update with the executable's reason
cat >> .ai/repo/policy.yaml <<'YAML'
    - target: STATUS.md
      region: other
      generator: no-such-generator
YAML
commit "a region naming a generator nobody wrote"
expect_exit 13 "$MJ" update
expect_grep "generator 'no-such-generator'"
expect_grep 'the document regions could not be generated'

# --- under a personal layer, a document the project tracks is not this person's to write
P="$T/personal"; mkdir -p "$P"
git -C "$P" init -q . && printf '# Shared\n' > "$P/README.md"
git -C "$P" -c user.name=case -c user.email=case@example.invalid add README.md
git -C "$P" -c user.name=case -c user.email=case@example.invalid commit -qm first
( cd "$P" && "$MJ" init --personal >/dev/null )
printf '\ndocuments:\n  regions:\n    - target: README.md\n      region: plan\n      generator: plan-status\n' >> "$P/.ai/repo/policy.yaml"
LAST_OUT="$(cd "$P" && "$MJ" update 2>&1)" && { echo "    a tracked document was written under a personal layer"; exit 1; }
expect_grep "README.md is tracked, so it is the project's"
[ "$(cat "$P/README.md")" = "# Shared" ] || { echo "    the project's README was changed"; exit 1; }
exit 0
