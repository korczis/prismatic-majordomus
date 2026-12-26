# majordomus-covers: none
. "$ROOT/test/lib.sh"
# A page written by hand is never resolved as derived (I3775).
#
# `merge=derived` resolves a merge to one side with no conflict marker. scripts/gitattributes
# wrote `site/content/*.md merge=derived` into the managed block, and that glob covers the
# top-level pages nobody generates: site/content/roadmap.md, policy.md, limitations.md,
# getting-started.md, changelog.md and _index.md have no source under site/content-src/ and
# no generator writes them. A merge of two branches that both edit the roadmap's prose kept
# one side and dropped the other in silence, and the next derive did not restore it, because
# nothing derives it.
#
# The block now names each top-level page the site generator writes (one per page under
# site/content-src/), and `scripts/gitattributes --check` refuses any tracked path git
# resolves as merge=derived that the generators' own block does not claim, naming it, so a
# glob a person adds outside the block cannot claim a hand-written file either.
#
# The same holds for a root file's name: git matches a pattern with no slash in every
# directory, so `AGENTS.md merge=derived` claimed every campaign's hand-written AGENTS.md. The
# block takes that claim back below the root, and the gate reads such a name as the root's.
W="$(mktemp -d "${TMPDIR:-/tmp}/mj-ga.XXXXXX")"; trap 'rm -rf "$W"' EXIT
command -v jq >/dev/null 2>&1 || skip "jq is not installed"

# ---------------------------------------------------------------- the repository
# every top-level page git resolves as derived has a source the generator projects
derived_top="$(git -C "$ROOT" ls-files -- 'site/content/*.md' | grep -v '^site/content/.*/' \
  | git -C "$ROOT" check-attr --stdin merge | awk -F': ' '$3=="derived"{print $1}')"
[ -n "$(git -C "$ROOT" ls-files -- 'site/content-src/*.md')" ] \
  || { echo "    site/content-src holds no page; the assertion below would pass vacuously"; exit 1; }
for p in $derived_top; do
  [ -f "$ROOT/site/content-src/${p#site/content/}" ] \
    || { echo "    $p is resolved merge=derived and no generator writes it (no site/content-src/${p#site/content/})"; exit 1; }
done
# the roadmap is merged as text
attr="$(git -C "$ROOT" check-attr merge -- site/content/roadmap.md | awk -F': ' '{print $3}')"
[ "$attr" != derived ] || { echo "    site/content/roadmap.md is resolved merge=derived; a merge drops one side of its prose"; exit 1; }
# a root bootstrap is derived, and a file of its name below the root only when a generator writes it
attr_of() { git -C "$1" check-attr merge -- "$2" | awk -F': ' '{print $3}'; }
manifest="$(jq -r '.. | objects | select(has("path")) | .path' "$ROOT/docs/generated/artifacts.json")"
for p in $(git -C "$ROOT" ls-files -- 'AGENTS.md' '**/AGENTS.md' 'CLAUDE.md' '**/CLAUDE.md' 'GEMINI.md' '**/GEMINI.md' '**/.gitattributes'); do
  want=unspecified; printf '%s\n' "$manifest" | grep -qxF "$p" && want=derived
  [ "$(attr_of "$ROOT" "$p")" = "$want" ] \
    || { echo "    $p resolves merge=$(attr_of "$ROOT" "$p"), not $want"; exit 1; }
done
[ "$(attr_of "$ROOT" AGENTS.md)" = derived ] || { echo "    the root AGENTS.md is not derived; the loop above proved nothing"; exit 1; }
# and the gate passes on the repository: every derived path is claimed by the generators' block
run_quiet "$W/root.err" "$ROOT/scripts/gitattributes" --check > "$W/root.out" \
  || { echo "    scripts/gitattributes --check refuses the repository:"; sed 's/^/    | /' "$W/root.err" | head -20; exit 1; }

# ---------------------------------------------------------------- a fixture checkout
F="$W/repo"; mkdir -p "$F/scripts" "$F/docs/generated" "$F/site/content-src" "$F/site/content"
cp "$ROOT/scripts/gitattributes" "$ROOT/scripts/generate-site-data" "$F/scripts/"
mkdir -p "$F/campaign/one" "$F/.p"
for p in AGENTS.md .p/AGENTS.md campaign/AGENTS.md campaign/one/AGENTS.md; do printf 'bootstrap\n' > "$F/$p"; done
printf '{"artifacts":[{"path":"docs/generated/one.json"},{"path":"AGENTS.md"},{"path":".p/AGENTS.md"}]}\n' > "$F/docs/generated/artifacts.json"
printf '{}\n' > "$F/docs/generated/one.json"
printf '+++\ntitle = "Projected"\n+++\nfrom content-src\n' > "$F/site/content-src/projected.md"
cp "$F/site/content-src/projected.md" "$F/site/content/projected.md"
printf '+++\ntitle = "Roadmap"\n+++\nline one\nline two\n' > "$F/site/content/roadmap.md"
(
  cd "$F" && git init -q . && git config user.email t@example.invalid && git config user.name t \
    && git config merge.derived.driver true && scripts/gitattributes >/dev/null \
    && git add -A && git commit -qm init
) || { echo "    the fixture could not be built"; exit 1; }
# the projected page is claimed one by one, the hand-written one is not
grep -qE '^site/content/projected\.md +merge=derived$' "$F/.gitattributes" \
  || { echo "    the block does not name the page the generator projects:"; grep -n 'site/content' "$F/.gitattributes" | head; exit 1; }
grep -qE '^site/content/\*\.md ' "$F/.gitattributes" \
  && { echo "    the block still claims every top-level page with a glob"; exit 1; }
[ "$(git -C "$F" check-attr merge -- site/content/roadmap.md | awk -F': ' '{print $3}')" != derived ] \
  || { echo "    the hand-written page is resolved as derived in the fixture"; exit 1; }
expect_exit 0 "$F/scripts/gitattributes" --check
for p in AGENTS.md:derived .p/AGENTS.md:derived campaign/AGENTS.md:unspecified campaign/one/AGENTS.md:unspecified; do
  [ "$(attr_of "$F" "${p%:*}")" = "${p##*:}" ] \
    || { echo "    ${p%:*} resolves merge=$(attr_of "$F" "${p%:*}") in the fixture, not ${p##*:}"; exit 1; }
done

# a merge of two branches that edit the hand-written page's prose conflicts instead of
# keeping one side (the derived driver here is `true`, which would keep ours in silence)
(
  cd "$F" && git checkout -qb a && sed -i.bak 's/^line one$/line one, as a says/' site/content/roadmap.md \
    && rm -f site/content/roadmap.md.bak && git commit -qam a \
    && git checkout -q - && git checkout -qb b && sed -i.bak 's/^line one$/line one, as b says/' site/content/roadmap.md \
    && rm -f site/content/roadmap.md.bak && git commit -qam b
) || { echo "    the two branches could not be made"; exit 1; }
if (cd "$F" && git merge -q --no-edit a >/dev/null 2>&1); then
  echo "    a merge of two edits of the roadmap's prose completed without a conflict:"; cat "$F/site/content/roadmap.md"; exit 1
fi
grep -q '^<<<<<<<' "$F/site/content/roadmap.md" || { echo "    the merge failed without a conflict marker in the page"; exit 1; }
(cd "$F" && git merge --abort)

# negative: a glob a person writes outside the managed block claims the hand-written page,
# and the gate refuses it, naming the file and not the projected page
(cd "$F" && printf '\nsite/content/*.md merge=derived\n' >> .gitattributes && git commit -qam glob) \
  || { echo "    the person's glob could not be committed"; exit 1; }
[ "$(git -C "$F" check-attr merge -- site/content/roadmap.md | awk -F': ' '{print $3}')" = derived ] \
  || { echo "    the person's glob does not claim the page; the refusal below would be vacuous"; exit 1; }
expect_exit 10 "$F/scripts/gitattributes" --check
expect_grep 'site/content/roadmap\.md'
expect_no_grep 'site/content/projected\.md'
expect_grep 'no generator writes'
# and so is a bare name a person writes, which git matches in every directory
(cd "$F" && printf '\nAGENTS.md merge=derived\n' >> .gitattributes && git commit -qam name) \
  || { echo "    the bare name could not be committed"; exit 1; }
expect_exit 10 "$F/scripts/gitattributes" --check
expect_grep 'campaign/one/AGENTS\.md'
expect_no_grep '  \.p/AGENTS\.md'
