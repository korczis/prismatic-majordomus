# majordomus-covers: none
# Every link a hand-written Markdown document carries resolves, and nothing hides a broken one
# (I4862, project.hand-written-links-resolve).
#
# Two holes let a broken link reach master and stay there. scripts/ci/reference-check read only
# path-shaped tokens written from the repository root, so a `../x.md`, a same-directory `x.md`
# and every `#fragment` were decided by nothing; and scripts/generate-site-data projected a link
# whose target git does not track as plain text, so scripts/ci/link-check, which reads the built
# site, never saw it either. docs/QUALITY.md linked "ADR 0023" to a file that never existed (the
# decision is ADR 0028), and .bb/AGENTS.md linked `.ai/` under .bb/, for weeks.
#
# What is proved here, against fixtures this case builds:
#   1. reference-check passes a repository whose links all resolve: relative paths up and down,
#      a directory, a reference definition, an image; a fragment of a page the site routes that
#      GitHub and Zola give the same anchor (a repeated heading -1, a raw HTML anchor before a
#      heading whose slugs differ), a fragment of a file the forge shows by GitHub's slug (an
#      underscore kept), a fragment of such a file itself by either; and it ignores
#      what is not a link (a code span on one line or across two, a fence a shorter fence does
#      not close, an indented code block, an escaped bracket, an HTML comment, a footnote, front
#      matter, an absolute URL, a site route) and the exempt trees (a record, the site
#      projection, the suite's fixtures).
#   2. it refuses, as `file:line target — reason`, a broken relative link, a broken fragment, a
#      forge file's fragment in Zola's form, the title a routed page's projection drops, a broken
#      `<a href>`, a link out of the repository and a link only an untracked file satisfies; and,
#      naming both slugs, any link to a heading of a routed page whose GitHub and Zola slugs
#      differ, in either form and from the page itself (I5391: docs/CI.md linked
#      #the-crates-tests-in-lanes within itself, the gate passed it, and the site build, in CI,
#      was the first to refuse it); core-check runs it.
#      Asked with --links --since REV, it judges the changed documents and those that link to a
#      changed document's headings or to a deleted file, and no other.
#   3. the projection (scripts/lib/project-links.awk, over scripts/lib/markdown-scan.awk) agrees
#      with the gate on the same document: it refuses nothing the gate passes and the broken
#      link the gate refuses, keeps a record's broken link as text, and the site generator, run
#      over a tree it is asked to judge whole, refuses the generation (exit 10) naming the link.
. "$ROOT/test/lib.sh"
GATE="$ROOT/scripts/ci/reference-check"

# ---------------------------------------------------------------- wired
expect_grep 'scripts/lib/markdown-links.awk' "$GATE"
expect_grep 'scripts/lib/markdown-scan.awk' "$GATE"
expect_grep '^scripts/ci/reference-check$' "$ROOT/scripts/ci/core-check"
expect_grep 'scripts/lib/markdown-scan.awk' "$ROOT/scripts/generate-site-data"
# mawk 1.3.4, the Linux runners' awk, panics on an interval before an alternation, and this Mac's
# awk does not: no interval is written in the scanners, whatever awk runs this case
if grep -nE '^[^#]*\{[0-9]+(,[0-9]*)?\}' "$ROOT/scripts/lib/markdown-scan.awk" \
  "$ROOT/scripts/lib/markdown-links.awk" "$ROOT/scripts/lib/project-links.awk" > "$T/intervals"; then
  echo "    a scanner writes a regex interval mawk cannot compile:"; cat "$T/intervals"; exit 1
fi

# ---------------------------------------------------------------- 1. a repository whose links resolve
R="$T/repo"
mkdir -p "$R/docs/sub" "$R/.ai/repo/adrs" "$R/site/content" "$R/site/data/generated" "$R/test/fixtures"
git -C "$R" init -q
git -C "$R" config user.email t@example.com
git -C "$R" config user.name t
# the site routes docs/A.md and docs/C.md; docs/sub/B.md is shown by the forge
printf '{"docs":[{"path":"A.md","route":"/docs/a/"},{"path":"C.md","route":"/docs/c/"}]}\n' \
  > "$R/site/data/generated/docs.json"
cat > "$R/docs/A.md" <<'DOC'
---
title: front matter is not a link: [x](nowhere.md)
---
<a id="this-repositorys-mesh"></a>

# This repository's mesh

## The `run` command {#custom}

## The crate's tests

## Fish &amp; chips

## Repeat

## Repeat

Setext heading
--------------

<a id="raw-anchor"></a>

Here: [m](#this-repositorys-mesh), [r](#repeat-1),
[s](#setext-heading), [h](#raw-anchor), [b](sub/B.md#b-title), [u](sub/B.md#snake_case),
[d](sub/), [angle](<sub/B.md>), ![image](sub/B.md "a title"), [root](../README.md),
[c-body](C.md#c-body), [ref][r1] and <a href="sub/B.md">B</a>.
Not links: `[code](missing.md)`, <!-- [comment](missing.md) -->, [web](https://example.org/x.md),
[route](/docs/route/), \[escaped](missing.md), a footnote[^1], and a span that runs `across
[two lines](missing.md)` of one paragraph.

    [indented code](missing.md)

[r1]: sub/B.md#b-title
[^1]: [the footnote is text](https://example.org/)

````md
```
[fenced](missing.md)
```
[still fenced](missing.md)
````
DOC
printf '# B title\n\n## snake_case\n\nBack to [A](../A.md#repeat), [mine](#snake-case) and [the root](../../README.md).\n' \
  > "$R/docs/sub/B.md"
printf '# C title\n\n## C body\n\nBody.\n' > "$R/docs/C.md"
printf '# Root\n\n[A](docs/A.md#this-repositorys-mesh) and [plain](docs/plain.txt)\n' > "$R/README.md"
printf 'text\n' > "$R/docs/plain.txt"
printf -- '---\nid: 1\n---\n\n# A record\n\nIt linked [a file](../../../docs/GONE.md) then.\n' \
  > "$R/.ai/repo/adrs/0001-a-record.md"
printf '# Projected\n\n[gone](GONE.md)\n' > "$R/site/content/page.md"
printf '# A fixture\n\n[broken on purpose](GONE.md)\n' > "$R/test/fixtures/bad.md"
git -C "$R" add -A && git -C "$R" commit -qm seed
expect_exit 0 "$GATE" "$R"
expect_grep 'reference-check: every reference resolves'

# ---------------------------------------------------------------- 2. and each fault is refused
refused() { # <line to append to docs/A.md> <pattern the refusal names>
  printf '\n%s\n' "$1" >> "$R/docs/A.md"
  expect_exit 1 "$GATE" "$R"
  expect_grep 'a link in a hand-written document does not resolve'
  expect_grep "$2"
  git -C "$R" checkout -q -- docs/A.md
}
refused '[gone](MISSING.md)' 'docs/A\.md:[0-9]+ MISSING\.md — git tracks no file or directory docs/MISSING\.md'
refused '[gone](sub/B.md#nope)' 'docs/A\.md:[0-9]+ sub/B\.md#nope — no heading of docs/sub/B\.md has the anchor #nope \(GitHub'
refused '[zola form on the forge](sub/B.md#snake-case)' 'sub/B\.md#snake-case — no heading of docs/sub/B\.md has the anchor #snake-case'
refused '[github form on the site](C.md#c-body-x)' 'no heading of docs/C\.md has the anchor #c-body-x \(its page on the site'
refused '[the dropped title](C.md#c-title)' 'C\.md#c-title — the title of docs/C\.md is #c-title on GitHub and has no anchor on its page on the site'
refused '[nothing](#nowhere-here)' 'docs/A\.md:[0-9]+ #nowhere-here — no heading of docs/A\.md'
refused '<a href="sub/C.md">C</a>' 'docs/A\.md:[0-9]+ sub/C\.md — git tracks no file'
refused '[out](../../outside.md)' '\.\./\.\./outside\.md — climbs out of the repository'
# a heading of a routed page whose slugs differ breaks for one reader whichever form a link
# takes, within the page as from another, and the refusal names both (I5391)
both() { printf 'this heading of docs/A\\.md is #%s on GitHub and #%s on its page on the site' "$1" "$2"; }
refused '[github form](#the-crates-tests)' "docs/A\.md:[0-9]+ #the-crates-tests — $(both the-crates-tests the-crate-s-tests)"
refused '[zola form](#the-crate-s-tests)' "#the-crate-s-tests — $(both the-crates-tests the-crate-s-tests)"
expect_grep 'put <a id="the-crates-tests"></a> on a line of its own before the heading and link #the-crates-tests'
refused '[an explicit id](#custom)' "#custom — $(both the-run-command-custom custom)"
refused '[an entity](#fish-chips)' "#fish-chips — $(both fish--chips fish-chips)"
printf '\n[from another page](../A.md#the-crates-tests)\n' >> "$R/docs/sub/B.md"
expect_exit 1 "$GATE" "$R"
expect_grep "docs/sub/B\.md:[0-9]+ \.\./A\.md#the-crates-tests — $(both the-crates-tests the-crate-s-tests)"
git -C "$R" checkout -q -- docs/sub/B.md
# a file present but untracked satisfies nothing: a fresh clone does not have it
printf '# Missing\n' > "$R/docs/MISSING.md"
refused '[now on disk](MISSING.md)' 'MISSING\.md — git tracks no file'
git -C "$R" add docs/MISSING.md
printf '\n[tracked](MISSING.md)\n' >> "$R/docs/A.md"
expect_exit 0 "$GATE" "$R"
git -C "$R" checkout -q -- docs/A.md

# before a push: only what the changes can break is judged, and that is judged
git -C "$R" reset -q --hard
since() { "$GATE" --links --since HEAD "$R"; }
expect_exit 0 since
expect_grep '^reference-check: every link of 0 document\(s\) resolves$'
printf '# C title\n\n## C text\n\nBody.\n' > "$R/docs/C.md"     # A links to C.md#c-body
expect_exit 1 since
expect_grep 'docs/A\.md:[0-9]+ C\.md#c-body — no heading of docs/C\.md'
git -C "$R" checkout -q -- docs/C.md
printf '\nMore.\n' >> "$R/docs/C.md"                          # C, and A which links into it
expect_exit 0 since
expect_grep '^reference-check: every link of 2 document\(s\) resolves$'
git -C "$R" checkout -q -- docs/C.md
git -C "$R" rm -q docs/plain.txt                              # a file that is gone
expect_exit 1 since
expect_grep 'README\.md:3 docs/plain\.txt — git tracks no file'
git -C "$R" reset -q --hard
printf '{"docs":[]}\n' > "$R/site/data/generated/docs.json"   # other pages, so every document
expect_exit 0 since
expect_grep '^reference-check: every link of 4 document\(s\) resolves$'
git -C "$R" checkout -q -- site/data
expect_exit 0 "$GATE" --links "$R"
expect_grep '^reference-check: every link of 4 document\(s\) resolves$'
expect_exit 12 "$GATE" --links --since no-such-commit "$R"
expect_grep 'what changed since no-such-commit cannot be read'
expect_exit 2 "$GATE" --since HEAD "$R"
expect_exit 2 "$GATE" --links --since
expect_exit 2 "$GATE" --no-such-option
# and it is what a push asks (case 1021 drives the step)
expect_grep "links='scripts/ci/reference-check --links'" "$ROOT/scripts/ci/run-plan"

# ---------------------------------------------------------------- 3. the projection agrees, and hides nothing
git -C "$R" ls-files > "$T/tracked"
printf 'docs/A.md\t/docs/a/\ndocs/C.md\t/docs/c/\n' > "$T/routes"
project() { # <source path> [file]: project the file (or stdin), the rows it refuses land in $T/broken
  : > "$T/broken"
  awk -v src="$1" -v repo=https://forge.example/r -v tracked="$T/tracked" -v docs="$T/routes" \
    -v mode=zola -v base=/ -v broken="$T/broken" \
    -f "$ROOT/scripts/lib/markdown-scan.awk" -f "$ROOT/scripts/lib/project-links.awk" ${2:+"$2"}
}
# the same document the gate passed: nothing refused, every shown link left as written
out="$(project docs/A.md "$R/docs/A.md")"
[ ! -s "$T/broken" ] || { echo "    the projection refuses a link the gate passes:"; cat "$T/broken"; exit 1; }
case "$out" in *'[indented code](missing.md)'*'[still fenced](missing.md)'*) ;;
  *) echo "    the projection rewrote an indented or a fenced block:"; printf '%s\n' "$out"; exit 1 ;; esac
for want in '](@/docs/c.md#c-body)' '](https://forge.example/r/blob/@source-ref@/docs/sub/B.md#snake_case)'; do
  case "$out" in *"$want"*) ;;
    *) echo "    a resolving link was not projected as $want:"; printf '%s\n' "$out"; exit 1 ;; esac
done
# and the link the gate refuses, the projection refuses too
printf '\n[gone](GONE.md)\n' >> "$R/docs/A.md"
expect_exit 1 "$GATE" "$R"
expect_grep 'docs/A\.md:[0-9]+ GONE\.md — git tracks no file'
project docs/A.md "$R/docs/A.md" >/dev/null
expect_grep '^docs/A\.md: GONE\.md — git tracks no file or directory it names$' "$T/broken"
git -C "$R" checkout -q -- docs/A.md
# a record keeps a broken link as its text, refusing nothing
out="$(printf '[gone](GONE.md)\n' | project .ai/repo/adrs/0001-a-record.md)"
[ ! -s "$T/broken" ] || { echo "    a record's link was refused:"; cat "$T/broken"; exit 1; }
[ "$out" = gone ] || { echo "    a record's broken link was not kept as its text: $out"; exit 1; }

# a list of tracked paths that cannot be read decides nothing, and is refused rather than read as
# a document full of broken links (the generator once removed it before its last projections)
printf '[ok](sub/B.md)\n' | awk -v src=docs/A.md -v repo=https://forge.example/r -v tracked="$T/no-such-list" \
  -v docs="$T/routes" -v mode=zola -v base=/ -v broken="$T/broken" \
  -f "$ROOT/scripts/lib/markdown-scan.awk" -f "$ROOT/scripts/lib/project-links.awk" >/dev/null
expect_grep 'the list of tracked paths .* cannot be read' "$T/broken"

# the generator itself, over a tree it judges whole
command -v jq >/dev/null || skip "jq absent: the site generator cannot run here"
# the copy has no target/, so it is handed this tree's executable, as case 47's copy is
MJB="$(rust_bin)" || rust_bin_exit $?
[ "$(head -c 2 "$MJB")" != '#!' ] \
  || skip "only the installed release's launcher answers here, and a copy of the tool can be handed only the executable (just build)"
export MAJORDOMUS_BIN="$MJB"
G="$T/gen"
fixture_repo "$G" AGENTS.md docs
git -C "$G" init -q; git -C "$G" config user.email t@example.com; git -C "$G" config user.name t
mkdir -p "$G/site/data" "$G/test"
cp "$ROOT/site/data/marketing.toml" "$ROOT/site/data/nav.toml" "$G/site/data/"
cp -R "$ROOT/site/content-src" "$G/site/"; cp -R "$ROOT/test/cases" "$G/test/"
printf '\nThe [missing decision](../.ai/repo/adrs/0000-never-written.md).\n' >> "$G/docs/QUALITY.md"
git -C "$G" add -A >/dev/null; git -C "$G" commit -qm fixture
cd "$G" || exit 1
expect_exit 10 env MJ_SITE_DATA_PARTIAL_TREE=0 "$G/scripts/generate-site-data" --out "$T/gen-out" --no-scenarios
expect_grep 'a projected document links to a path git does not track'
expect_grep 'docs/QUALITY\.md: \.\./\.ai/repo/adrs/0000-never-written\.md — git tracks no file or directory it names'
[ ! -e "$T/gen-out" ] || { echo "    a refused generation published its data"; exit 1; }

echo "    every hand-written link resolves; a broken path, fragment or href is named; the projection agrees and the generation refuses one"
