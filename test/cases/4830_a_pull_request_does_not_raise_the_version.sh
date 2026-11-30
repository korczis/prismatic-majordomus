# majordomus-covers: none
# Under `release.allocation: landing` a pull request does not raise the version (ADR 0134,
# slice C): the version-surface gate refuses a hand bump instead of demanding one. Through
# the real executable, in a disposable repository with a real history and a real published
# release, as case 112 measures the gate under `off`:
#
#   1 off                                 an additive change is refused with exit 10, as before
#   2 the trunk allocates at landing      a branch that leaves the version alone passes, with
#                                         the note and the number its landing allocates
#   3 a branch that wrote another number  refused as version-raised-by-hand, naming it, the
#                                         trunk's and the allocation; the allocation is carried
#   4 a head that carries a trailer       its number holds, also after master moved on
#   5 a landing policy on the branch only changes nothing; an unreadable trunk policy refuses
#   6 the trunk itself under landing      still refused when it is under-versioned
#   7 the adapter                         exits as the engine does
#   8 release bump under landing          refused on a pull request, nothing written; the
#                                         trunk itself is still raised to the contract
#   9 release bump --allocate             writes only the landing's allocation and prints
#                                         its trailer; refused where the trunk does not allocate
#
# The trunk's policy is read from its commit (`--base`, by default the trunk this repository
# names), never from the branch, so the fixture controls the verdict by what each ref
# commits. Case 112 is the proof that `off` is unchanged; this case is the proof of `landing`.
#
# Skips itself when there is neither cargo nor MAJORDOMUS_BIN, as the other Rust cases do.
. "$ROOT/test/lib.sh"
[ -f "$ROOT/apps/majordomus-cli/Cargo.toml" ] || { echo "    apps/majordomus-cli/Cargo.toml is missing"; exit 1; }
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "    jq is not installed"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

S="$(mktemp -d "${TMPDIR:-/tmp}/mj-4830.XXXXXX")"
trap 'rm -rf "$S"' EXIT

git branch -M master
"$MJ" init >/dev/null
git add -A >/dev/null && git commit -qm install

# ---------------------------------------------------------------- a repository that publishes
awk '/^  deployments: repo\/deployments$/{print; print "  releases: repo/releases"; next} {print}' \
  .ai/manifest.yaml > "$S/manifest.yaml" && mv "$S/manifest.yaml" .ai/manifest.yaml
grep -q '^  releases: repo/releases$' .ai/manifest.yaml || {
  echo "    the manifest did not gain a releases section; the skeleton's shape changed"; exit 1; }

cat >> .ai/repo/knowledge/sources.yaml <<'Y'

  - id: release
    kind: release-record
    discovery: vcs
    pathspec: ':(glob).ai/repo/releases/*.yaml'
    required: false
Y

mkdir -p .ai/repo/releases apps/majordomus-cli bin docs/generated
cat > .ai/repo/releases/README.md <<'Y'
---
schema: context/v1
id: ai.repo.releases
kind: context
title: Published releases
description: One record per published release, written by the release pipeline and read by every projection of the release metadata.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 75
---

# Published releases

One file per release, `v<major>.<minor>.<patch>.yaml`, contract `release/v1`.
Y

version_sites() {  # version_sites VERSION: the manifest and its projection, as case 112's
  cat > apps/majordomus-cli/Cargo.toml <<Y
[package]
name = "fixture"
version = "$1"
edition = "2021"
Y
  mkdir -p share
  printf '# GENERATED FILE — DO NOT EDIT DIRECTLY\nversion=%s\n' "$1" > share/version.txt
}
mkdir -p scripts && cp "$ROOT/scripts/release-version" scripts/release-version

record() {  # record VERSION TAG COMMIT
  cat > ".ai/repo/releases/$2.yaml" <<Y
schema: release/v1
version: "$1"
tag: $2
channel: stable
commit: $3
published_at: "2026-01-01T00:00:00Z"
artifacts:
  - target: macos-aarch64
    name: fixture-$2-aarch64-apple-darwin.tar.gz
    url: https://github.com/example/fixture/releases/download/$2/fixture-$2.tar.gz
    sha256: 1111111111111111111111111111111111111111111111111111111111111111
    size: 1024
Y
}

version_sites 1.1.0
git add -A >/dev/null && git commit -qm "chore(fixture): the releases section, the manifest and its projection"

"$RB" generate registry >/dev/null 2>&1 || { echo "    generate registry failed in the fixture"; exit 1; }
[ -f docs/generated/registry.json ] || { echo "    generate registry wrote no registry"; exit 1; }
cp docs/generated/registry.json "$S/exact.json"
gained="$(jq -r '[.capabilities[] | select((.visibility // "public") == "public") | .id] | sort | .[0]' "$S/exact.json")"

# v1.1.0 published one capability fewer than this executable has: every tree below gained it,
# an additive change, so the contract requires a minor since v1.1.0
jq --arg a "$gained" '.capabilities |= map(select(.id != $a))' "$S/exact.json" > docs/generated/registry.json
git add -A >/dev/null && git commit -qm "chore(release): the surface v1.1.0 published"
record 1.1.0 v1.1.0 "$(git rev-parse HEAD)"
git add -A >/dev/null && git commit -qm "docs(release): the record for v1.1.0"
git tag v1.1.0 HEAD~1

work() {  # work NAME: a change of a branch's own, the gained capability published with it
  echo "$1" > "$1.txt"
  cp "$S/exact.json" docs/generated/registry.json
  git add -A >/dev/null && git commit -qm "feat: $1"
}
plan() {  # plan ARGS...: the canonical plan as JSON in $S/plan.json, whatever the exit
  "$RB" release analyze --format json "$@" > "$S/plan.json" 2>/dev/null || true
}
is() {  # is JQ WANT WHAT
  got="$(jq -r "$1" "$S/plan.json")"
  [ "$got" = "$2" ] || { echo "    $3: $1 is '$got', not '$2'"; cat "$S/plan.json"; exit 1; }
}

# ---------------------------------------------------------------- 1 off
#
# The trunk commits no release block, which is `off`: a branch that gains a capability and
# leaves the version alone owes a minor, and the gate refuses it with exit 10, as case 112's.
git checkout -q -b topic-off master
work off
expect_exit 10 "$RB" release analyze
expect_grep 'BLOCKED'
expect_grep 'majordomus release bump'
plan
is 'has("landing")' false "off carries no landing"
git checkout -q master

# ---------------------------------------------------------------- 2 the trunk allocates at landing
git branch off-trunk master
release_policy() {  # release_policy FLOOR, the block of case 1060
  awk '/^release:/{skip=1; next} skip && /^[^ ]/{skip=0} !skip' .ai/repo/policy.yaml > policy.tmp
  mv policy.tmp .ai/repo/policy.yaml
  cat >> .ai/repo/policy.yaml <<Y

release:
  allocation: landing
  floor: $1
  exempt:
    - id: plan-records
      description: Plan records, which change no product behaviour
      paths: [".ai/repo/project/**"]
Y
}
release_policy minor
git add -A >/dev/null && git commit -qm "chore(release): the trunk allocates the version at landing"
git branch landing-trunk master

git checkout -q -b topic master
work topic
expect_exit 0 "$RB" release analyze --base master
expect_grep 'allocates     1[.]2[.]0 [(]minor from 1[.]1[.]0[)]'
expect_grep 'NOTE    the contract requires a minor release'
expect_grep 'OK    the version is allocated at landing: this change lands as 1[.]2[.]0'
plan --base master
is .status ok "a branch that leaves the version alone"
is .landing.allocated.next_version 1.2.0 "the number its landing allocates"
is .landing.fork_version 1.1.0 "the version where it forked"
is .landing.on_trunk false "a branch is not the trunk"
is '[(.diagnostics // [])[] | select(.id == "version-allocated-at-landing") | .severity] | join(",")' note \
  "the note"
# with no base named, the trunk this repository names is the base
git update-ref refs/remotes/origin/master master
expect_exit 0 "$RB" release analyze
expect_grep 'this change lands as 1[.]2[.]0'
git update-ref -d refs/remotes/origin/master

# ---------------------------------------------------------------- 3 a branch that wrote another number
git checkout -q -b raised topic
version_sites 1.3.0
git add -A >/dev/null && git commit -qm "chore: a number of its own"
expect_exit 10 "$RB" release analyze --base master
expect_grep 'BLOCKED'
expect_grep 'the tree declares 1[.]3[.]0'
expect_grep 'master declares 1[.]1[.]0'
expect_grep 'its landing allocates 1[.]2[.]0'
expect_grep "set apps/majordomus-cli/Cargo.toml's version back to 1[.]1[.]0; the landing raises it to 1[.]2[.]0"
plan --base master
is .status blocked "a hand bump"
is '[(.diagnostics // [])[] | select(.id == "version-raised-by-hand") | .severity] | join(",")' error \
  "version-raised-by-hand"
# the number its landing allocates is no hand bump: it is the landing's
version_sites 1.2.0
git add -A >/dev/null && git commit -qm "chore: the allocated number"
expect_exit 0 "$RB" release analyze --base master

# ---------------------------------------------------------------- 4 a head that carries a trailer
git checkout -q -b allocated topic
version_sites 1.2.0
git add -A >/dev/null
git commit -qm "chore(release): the number its landing allocates" -m "Version-Allocated: 1.2.0 (minor from 1.1.0)"
expect_exit 0 "$RB" release analyze --base master
plan --base master
is '.landing.trailers | join(",")' 1.2.0 "the trailer's number"
# master moves on: another landing took 1.2.0, and this one would now allocate 1.3.0
git checkout -q master
version_sites 1.2.0
echo other > other.txt
git add -A >/dev/null && git commit -qm "feat: another landing" -m "Version-Allocated: 1.2.0 (minor from 1.1.0)"
git checkout -q allocated
expect_exit 0 "$RB" release analyze --base master
plan --base master
is .status ok "a trailer's number after master moved"
is .landing.allocated.next_version 1.3.0 "the allocation from master as it is now"
# the same number written by hand, with no trailer, is a hand bump
git checkout -q -b late topic
version_sites 1.2.0
git add -A >/dev/null && git commit -qm "chore: the number master holds now"
expect_exit 10 "$RB" release analyze --base master
expect_grep 'the tree declares 1[.]2[.]0'

# ---------------------------------------------------------------- 5 a landing policy on the branch only
git checkout -q -b self-landing off-trunk
work self
release_policy minor
git add -A >/dev/null && git commit -qm "chore: a landing policy of the branch's own"
expect_exit 10 "$RB" release analyze --base off-trunk
expect_grep 'majordomus release bump'
plan --base off-trunk
cp "$S/plan.json" "$S/based.json"
plan
cmp -s "$S/based.json" "$S/plan.json" || {
  echo "    a trunk that does not allocate changed the plan:"; diff "$S/based.json" "$S/plan.json"; exit 1; }
is 'has("landing")' false "a branch's own landing policy"
# a trunk whose committed policy cannot be read is refused, never taken as off
git checkout -q -b unreadable landing-trunk
sed 's/allocation: landing/allocation: sideways/' .ai/repo/policy.yaml > policy.tmp && mv policy.tmp .ai/repo/policy.yaml
git add -A >/dev/null && git commit -qm "chore: a policy nobody can read"
git checkout -q self-landing
expect_exit 10 "$RB" release analyze --base unreadable
plan --base unreadable
is '[(.diagnostics // [])[] | select(.id == "landing-unreadable") | .severity] | join(",")' error \
  "an unreadable trunk policy"

# ---------------------------------------------------------------- 6 the trunk itself under landing
#
# landing-trunk declares 1.1.0 and this executable's surface gained a capability since: the
# trunk is no pull request, and it is held to what the contract requires.
git checkout -q landing-trunk
expect_exit 10 "$RB" release analyze --base landing-trunk
expect_grep 'onto          landing-trunk at 1[.]1[.]0, which is this tree'
expect_grep 'majordomus release bump'
plan --base landing-trunk
is .landing.on_trunk true "the trunk"
is '[(.diagnostics // [])[] | select(.id == "version-allocated-at-landing")] | length' 0 "no note on the trunk"

# ---------------------------------------------------------------- 7 the adapter exits as the engine does
for branch in raised~1 topic allocated landing-trunk; do
  git checkout -q "$branch"
  gate=0
  MJ_ROOT="$PWD" MAJORDOMUS_BIN="$RB" "$ROOT/scripts/ci/version-matches-surface" --base master \
    >"$S/gate.txt" 2>&1 || gate=$?
  engine=0
  "$RB" release analyze --base master >/dev/null 2>&1 || engine=$?
  [ "$gate" = "$engine" ] || {
    echo "    on $branch the gate exited $gate and the engine $engine; the adapter has grown an opinion"
    cat "$S/gate.txt"; exit 1; }
done
expect_exit 2 "$ROOT/scripts/ci/version-matches-surface" --base

# ---------------------------------------------------------------- 8 release bump under landing
git checkout -q -b bumped topic
for ask in "" "--level minor" "--exact 1.5.0"; do
  # shellcheck disable=SC2086 # the flags are words on purpose
  expect_exit 10 "$RB" release bump --base master $ask
  expect_grep 'REFUSED under release.allocation: landing a pull request does not raise the version'
  expect_grep 'majordomus release bump --allocate'
  [ "$(scripts/release-version)" = 1.1.0 ] || { echo "    a refused bump ($ask) wrote $(scripts/release-version)"; exit 1; }
done
# the trunk itself is held to the contract, so its writer still raises it
git checkout -q -b trunk-bumped landing-trunk
expect_exit 0 "$RB" release bump --base trunk-bumped
expect_grep '1[.]1[.]0 -> 1[.]2[.]0'
git checkout -q -- . && git checkout -q bumped

# ---------------------------------------------------------------- 9 release bump --allocate
expect_exit 0 "$RB" release bump --base master --allocate --dry-run
expect_grep '1[.]1[.]0 -> 1[.]3[.]0 [(]allocated at landing onto master: minor from 1[.]2[.]0[)]'
expect_grep '^Version-Allocated: 1[.]3[.]0 [(]minor from 1[.]2[.]0[)]$'
[ "$(scripts/release-version)" = 1.1.0 ] || { echo "    --allocate --dry-run wrote"; exit 1; }
expect_exit 0 "$RB" release bump --base master --allocate
expect_grep 'apps/majordomus-cli/Cargo.toml now declares 1[.]3[.]0'
trailer="$(printf '%s\n' "$LAST_OUT" | grep '^Version-Allocated: ')"
[ "$trailer" = "Version-Allocated: 1.3.0 (minor from 1.2.0)" ] || { echo "    the trailer is '$trailer'"; exit 1; }
[ "$(scripts/release-version)" = 1.3.0 ] || { echo "    --allocate wrote $(scripts/release-version)"; exit 1; }
expect_exit 0 "$RB" release bump --base master --allocate
expect_grep 'already 1[.]3[.]0'
# the composer commits with the trailer it printed, and the gate accepts the top
version_sites 1.3.0
git add -A >/dev/null && git commit -qm "chore(release): the top's allocation" -m "$trailer"
expect_exit 0 "$RB" release analyze --base master
plan --base master
is '.landing.trailers | join(",")' 1.3.0 "the composer's trailer"
# where the trunk does not allocate, there is nothing to allocate
git checkout -q self-landing
expect_exit 10 "$RB" release bump --base off-trunk --allocate
expect_grep 'does not allocate the version at landing; nothing was written'
[ "$(scripts/release-version)" = 1.1.0 ] || { echo "    --allocate under off wrote"; exit 1; }
