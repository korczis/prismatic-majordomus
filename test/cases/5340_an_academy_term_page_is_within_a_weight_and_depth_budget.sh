# majordomus-covers: script:scripts/site-check
# A benchmark, not only a check (I5188): a glossary term page of the academy is held to a weight
# and depth budget, so the academy deepens rather than sprouting stubs and no page balloons past
# what a reader can take in one sitting. Check 25 of scripts/site-check (academy_weight) reads the
# term pages from site/content-src, so it needs no build; `--academy-weight <content-dir>` runs it
# alone. Each glossary page that declares a language owes a source weight within [4000, 16000]
# bytes and at least 6 `## ` sections.
#
# What is proved, against fixtures: a term page within the band passes; a stub below the byte floor
# is refused; a page over the byte ceiling is refused; a page with too few sections is refused; and
# then the real tree passes, counting its term pages.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/site-check"

# term DIR BYTES SECTIONS: a glossary term page padded to about BYTES bytes with SECTIONS headings.
term() {
  local dir="$1" bytes="$2" sections="$3" f i pad
  rm -rf "$dir"; mkdir -p "$dir/academy/glossary"
  printf '+++\ntitle = "Glossary"\ntemplate = "academy-index.html"\n+++\nAn index, no language.\n' > "$dir/academy/glossary/_index.md"
  f="$dir/academy/glossary/term.md"
  {
    printf '+++\ntitle = "Term"\ntemplate = "page.html"\n[extra]\nlang = "en"\n[extra.translations]\ncs = "academy/glossary/pojem/"\n+++\n'
    printf '## Perex\n\nA term page under test. See [the MCP tools](@/docs/mcp.md).\n\n'
    printf '```mermaid\nflowchart LR\n  a --> b\n```\n\n'
    i=2
    while [ "$i" -le "$sections" ]; do printf '## Section %s\n\nBody.\n\n' "$i"; i=$((i + 1)); done
  } > "$f"
  # pad the body to about BYTES bytes with a paragraph of filler, so weight is what the case means
  while [ "$(wc -c < "$f" | tr -d ' ')" -lt "$bytes" ]; do
    pad="$(head -c 400 /dev/zero | tr '\0' 'x')"
    printf 'Padding %s.\n\n' "$pad" >> "$f"
  done
}
run() { expect_exit "$1" "$CHECK" --academy-weight "$PWD/$2"; }

# ---------------------------------------------------------------- a page within the band passes
term fx 6000 7
run 0 fx
expect_grep '^OK   academy-weight .*every glossary term page \(1\)'
expect_no_grep 'FAIL'

# ---------------------------------------------------------------- a stub below the floor is refused
term fx 1200 7
run 10 fx
expect_grep 'FAIL academy-weight .*term\.md is [0-9]+ bytes, below the 4000-byte depth floor'

# ---------------------------------------------------------------- a page over the ceiling is refused
term fx 17000 7
run 10 fx
expect_grep 'FAIL academy-weight .*term\.md is [0-9]+ bytes, over the 16000-byte legibility ceiling'

# ---------------------------------------------------------------- too few sections is refused
term fx 6000 3
run 10 fx
expect_grep 'FAIL academy-weight .*term\.md has [0-9]+ .*section.*below the 6'

# ---------------------------------------------------------------- the real tree
expect_exit 0 "$CHECK" --academy-weight "$ROOT/site/content-src"
expect_grep '^OK   academy-weight .*every glossary term page'
