# markdown-links.awk: every link a hand-written Markdown document carries resolves.
#
# A document is read where it is written: on the forge, in an editor, and projected onto the
# site by scripts/lib/project-links.awk. A relative link resolves against the directory of the
# file that carries it, and a fragment names an anchor of its target. This decides both offline,
# against what git tracks, and prints one row per link that does not:
#
#   awk -v have=FILE -v routes=FILE -f markdown-scan.awk -f markdown-links.awk <document>...
#
#   -v have=FILE     every tracked path, one per line
#   -v routes=FILE   "<path>\t<route>" for every document the docs index gives a page
#                    (site/data/generated/docs.json); may be empty
#
#   <document>:<line> <target> — <reason>
#
# What a link is, which text is shown rather than followed (a fence, a code span, an HTML
# comment, an indented code block, an escaped bracket), how a target is read and what is out of
# scope are scripts/lib/markdown-scan.awk's, shared with the projection so the two agree. Front
# matter and a footnote are not links either.
#
# A fragment is decided when its target is a Markdown document, against the anchors of the page
# the link lands on. A target the site gives a page (md_routed) is the site's page, and its
# anchors are Zola's: a heading's explicit `{#id}`, or its text slugified (md_slug_site:
# "this repository's mesh" is `this-repository-s-mesh`), a repeated slug numbered `-1`, `-2` in
# order; the projection drops the document's first-line title, so that heading has no anchor.
# Any other target is the forge's blob, and its anchors are GitHub's (md_slug_github:
# `this-repositorys-mesh`, `foo_bar`). An `id` or `name` raw HTML carries is an anchor of both.
#
# A document the site gives a page is read in both places, so a fragment of one must be an anchor
# of both: a link to a heading whose two slugs differ works for one reader and lands at the top of
# the page for the other, whichever form it takes. It is refused naming both slugs (I5391).
# `<a id="x"></a>` on a line of its own before the heading makes `#x` an anchor of both.
#
# Exit 10 when any link does not resolve, 0 otherwise.
#
# Rule: project.hand-written-links-resolve; scripts/ci/reference-check runs this.

function add_anchor(path, kind, id,   n) {
  if (id == "") return ""
  if ((path SUBSEP kind SUBSEP id) in anchor) {
    n = 1
    while ((path SUBSEP kind SUBSEP id "-" n) in anchor) n++
    id = id "-" n
  }
  anchor[path SUBSEP kind SUBSEP id] = 1
  return id
}

# every `id="x"` and `name="x"` the raw HTML of this line carries
function html_ids(path, line,   tok) {
  while (match(line, /(^|[ \t<])(id|name)="[^"]*"/)) {
    tok = substr(line, RSTART, RLENGTH)
    sub(/^[^"]*"/, "", tok); sub(/"$/, "", tok)
    html[path SUBSEP tok] = 1
    line = substr(line, RSTART + RLENGTH)
  }
}

# a heading's anchors: its explicit {#id} on the site, else the slug of its text on each; `twin`
# names, for each of the two, the one the same heading has in the other place
function heading_anchor(path, text, title,   id, t, s, g) {
  t = text
  if (match(t, /[ \t]*\{#[^}]+\}[ \t]*$/)) {
    id = substr(t, RSTART); sub(/^[ \t]*\{#/, "", id); sub(/\}[ \t]*$/, "", id)
    t = substr(t, 1, RSTART - 1)
    if (!title) { anchor[path SUBSEP "site" SUBSEP id] = 1; s = id }
  } else if (!title) s = add_anchor(path, "site", md_slug_site(md_heading_text(t)))
  g = add_anchor(path, "github", md_slug_github(md_heading_text(text)))  # GitHub shows a {#id} as text
  twin[path SUBSEP "site" SUBSEP s] = g; twin[path SUBSEP "github" SUBSEP g] = s
}

# read the anchors of the document at `path` (repository-relative) once
function load_anchors(path,   line, fence, prev, n, front, t, routed, title, first) {
  if (path in loaded) return
  loaded[path] = 1
  routed = md_routed(path, route)
  fence = ""; prev = ""; n = 0; front = ""; first = ""
  while ((getline line < path) > 0) {
    n++
    if (n == 1 && (line == "---" || line == "+++")) { front = line; continue }
    if (front != "") { if (line == front) front = ""; continue }
    if (fence != "") { if (md_fence_close(line, fence)) fence = ""; continue }
    t = md_fence_open(line)
    if (t != "") { fence = t; prev = ""; continue }
    html_ids(path, line)
    if (line ~ /^ ? ? ?#+([ \t]|$)/) {
      # the projection drops a title on the first line (after a leading comment line, for
      # AGENTS.md), and the page template renders its own
      title = routed && line ~ /^# / && (n == 1 || (n == 2 && first ~ /^<!--/))
      t = line
      sub(/^ *#+[ \t]*/, "", t); sub(/[ \t]+#+[ \t]*$/, "", t)
      heading_anchor(path, t, title)
      prev = ""
      continue
    }
    if (n == 1) first = line
    if (prev != "" && line ~ /^ ? ? ?(=+|-+)[ \t]*$/) { heading_anchor(path, prev, 0); prev = ""; continue }
    if (line ~ /^[ \t]*$/ || line ~ /^ ? ? ?([-*+>|]|[0-9]+[.)])/) prev = ""
    else prev = line
  }
  close(path)
}

function report(target, reason) {
  printf "%s:%d %s — %s\n", FILENAME, FNR, target, reason
  found++
}

function check(target,   raw, path, r, s, g) {
  raw = target
  if (!md_target(target)) return
  if (MD_PATH == "") path = doc
  else {
    r = md_normalise((dir != "" ? dir "/" : "") MD_PATH)
    if (r == "\001") { report(raw, "climbs out of the repository"); return }
    if (!(r in tracked) && !(r in isdir)) { report(raw, "git tracks no file or directory " r); return }
    path = r
  }
  if (MD_FRAG == "" || path !~ /\.(md|markdown)$/ || (path in isdir)) return
  load_anchors(path)
  if ((path SUBSEP MD_FRAG) in html) return
  s = (path SUBSEP "site" SUBSEP MD_FRAG) in anchor
  g = (path SUBSEP "github" SUBSEP MD_FRAG) in anchor
  if (!md_routed(path, route)) {
    # the forge's page; a fragment of the document itself is taken in either form, as before
    if (g || (s && path == doc)) return
    report(raw, "no heading of " path " has the anchor #" MD_FRAG (path == doc ? "" : " (GitHub slugifies its headings)"))
    return
  }
  if (s && g) return
  if (!s && !g) {
    report(raw, "no heading of " path " has the anchor #" MD_FRAG " (its page on the site slugifies its headings)")
    return
  }
  r = s ? twin[path SUBSEP "site" SUBSEP MD_FRAG] : MD_FRAG
  s = s ? MD_FRAG : twin[path SUBSEP "github" SUBSEP MD_FRAG]
  if (s == "") report(raw, "the title of " path " is #" r " on GitHub and has no anchor on its page on the site; link the document without a fragment")
  else report(raw, "this heading of " path " is #" r " on GitHub and #" s " on its page on the site, so the link breaks on one of them; put <a id=\"" r "\"></a> on a line of its own before the heading and link #" r ", or reword the heading so that both agree")
}

BEGIN {
  while ((getline line < have) > 0) {
    if (line == "") continue
    tracked[line] = 1
    n = split(line, seg, "/"); p = ""
    for (i = 1; i < n; i++) { p = p (i > 1 ? "/" : "") seg[i]; isdir[p] = 1 }
  }
  close(have)
  md_load_routes(routes, route)
  found = 0
}

FNR == 1 {
  doc = FILENAME; dir = md_dirname(doc); fence = ""; front = ""
  md_begin()
  if ($0 == "---" || $0 == "+++") { front = $0; next }
}
front != "" { if ($0 == front) front = ""; next }
fence != "" { if (md_fence_close($0, fence)) fence = ""; next }
{
  t = md_fence_open($0)
  if (t != "") { fence = t; next }
  line = md_mask($0)
  # a reference definition, [label]: target; a footnote, [^label]: text, is not one
  if (match(line, /^ ? ? ?\[[^]]+\]:[ \t]+[^ \t]+/) && line !~ /^ ? ? ?\[\^/) {
    t = substr(line, RSTART, RLENGTH); sub(/^[^]]*\]:[ \t]+/, "", t)
    check(t)
    next
  }
  # inline links and images: ](target)
  pos = 1
  while ((i = index(substr(line, pos), "](")) > 0) {
    pos += i - 1
    if (md_is_link(line, pos)) check(md_inline_target(substr(line, pos + 1)))
    pos += 2
  }
  # <a href="target">
  rest = line
  while (match(rest, /<a[ \t][^>]*href="[^"]*"/)) {
    t = substr(rest, RSTART, RLENGTH); sub(/^.*href="/, "", t); sub(/"$/, "", t)
    check(t)
    rest = substr(rest, RSTART + RLENGTH)
  }
}

END { exit (found > 0 ? 10 : 0) }
