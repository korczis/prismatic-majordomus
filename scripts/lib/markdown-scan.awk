# markdown-scan.awk: what a Markdown link is, defined once for every program that reads one.
#
# A library of functions and nothing else (no BEGIN, no pattern), loaded before its caller:
#
#   awk -f scripts/lib/markdown-scan.awk -f scripts/lib/markdown-links.awk ...   the gate
#   awk -f scripts/lib/markdown-scan.awk -f scripts/lib/project-links.awk ...    the site projection
#
# The gate (scripts/ci/reference-check) refuses a link that does not resolve, and the projection
# (scripts/generate-site-data) refuses a link it would otherwise turn into plain text. The two
# must agree on what a link is, where a fence ends, what text a reader is shown rather than
# follows, how a target is read and which documents the site gives a page, or one would accept
# what the other refuses (project.hand-written-links-resolve). Every name here starts with md_.
#
# Up to three leading spaces are written ` ? ? ?`, never ` {0,3}`: mawk 1.3.4, the awk of the
# Linux runners, panics compiling an interval followed by a group with an alternation.

function md_dirname(p) { return match(p, /\/[^\/]*$/) ? substr(p, 1, RSTART - 1) : "" }

# the repository path `p` names, "\001" when it climbs out of the repository
function md_normalise(p,   n, parts, out, i, k) {
  n = split(p, parts, "/"); k = 0
  for (i = 1; i <= n; i++) {
    if (parts[i] == "" || parts[i] == ".") continue
    if (parts[i] == "..") { if (k == 0) return "\001"; k--; continue }
    out[++k] = parts[i]
  }
  p = ""
  for (i = 1; i <= k; i++) p = p (i > 1 ? "/" : "") out[i]
  return p
}

function md_hexval(c) { return index("0123456789abcdef", tolower(c)) - 1 }

# %XX decoded byte by byte, so `a%20b.md` is the file `a b.md`. A byte above 127 is written with
# sprintf("%c"), which a multibyte awk (gawk under a UTF-8 locale) writes as a character, not a
# byte; no tracked path of this repository needs one, and such a target is reported rather than
# silently accepted.
function md_urldecode(s,   out, i, c, h, l) {
  out = ""
  for (i = 1; i <= length(s); i++) {
    c = substr(s, i, 1)
    if (c == "%" && i + 2 <= length(s)) {
      h = md_hexval(substr(s, i + 1, 1)); l = md_hexval(substr(s, i + 2, 1))
      if (h >= 0 && l >= 0) { out = out sprintf("%c", h * 16 + l); i += 2; continue }
    }
    out = out c
  }
  return out
}

# A link target split into its path and fragment, the query dropped and both decoded: sets
# MD_PATH and MD_FRAG. Returns 0 for a target out of scope here — a scheme (`https:`, `mailto:`),
# a root-relative or protocol-relative path (a route of the site, which scripts/ci/link-check
# decides in the build), a Zola content path (`@/`), a template placeholder — and 1 otherwise.
function md_target(target,   h) {
  MD_PATH = ""; MD_FRAG = ""
  sub(/^</, "", target); sub(/>$/, "", target)
  if (target == "") return 0
  if (target ~ /^[A-Za-z][A-Za-z0-9+.-]*:/ || target ~ /^(\/|@\/)/ || target ~ /\{\{|\{%/) return 0
  h = index(target, "#")
  if (h) { MD_FRAG = substr(target, h + 1); target = substr(target, 1, h - 1) }
  h = index(target, "?"); if (h) target = substr(target, 1, h - 1)
  MD_PATH = md_urldecode(target); MD_FRAG = md_urldecode(MD_FRAG)
  return 1
}

# the fence a line opens (its run of backticks or tildes), or "" when it opens none; any
# indentation, since a fence inside a list item is indented with it
function md_fence_open(line,   t) {
  if (!match(line, /^[ \t]*(```+|~~~+)/)) return ""
  t = substr(line, RSTART, RLENGTH); sub(/^[ \t]+/, "", t)
  return t
}
# whether `line` closes `fence`: the same character, at least as many, nothing after it
function md_fence_close(line, fence,   t) {
  if (!match(line, /^[ \t]*(```+|~~~+)[ \t]*$/)) return 0
  t = line; sub(/^[ \t]+/, "", t); sub(/[ \t]+$/, "", t)
  return substr(t, 1, 1) == substr(fence, 1, 1) && length(t) >= length(fence)
}

# Every document a page of the site renders, and its route: the documents the docs index
# routes, loaded by the caller into `routes` as "<path>\t<route>" lines, and the fixed ones
# below. A claim document (docs/claims/<id>.md) is its guarantee page.
function md_load_routes(file, routes,   line, t) {
  if (file != "") {
    while ((getline line < file) > 0) { t = index(line, "\t"); if (t) routes[substr(line, 1, t - 1)] = substr(line, t + 1) }
    close(file)
  }
  routes["AGENTS.md"] = "/docs/contract/"
  routes["docs/CLAIMS.yaml"] = "/guarantees/"
  routes["docs/README.md"] = "/docs/"
}
function md_routed(path, routes) { return (path in routes) || path ~ /^docs\/claims\/[^\/]+\.md$/ }

# Reset the per-document state md_mask carries from line to line.
function md_begin() { MD_COMMENT = 0; MD_SPAN = ""; MD_INDENT = 0; MD_PREV_BLANK = 1; MD_INLIST = 0 }

# `line` with every character a reader is shown rather than follows replaced by a space, the
# length kept, so a position in the mask is a position in the line: an HTML comment and a code
# span (each may run across lines; a blank line ends a span), an indented code block (four
# spaces or a tab after a blank line, outside a list); a backslash-escaped bracket is marked, so
# md_is_link can tell that it opens no label. Fenced
# blocks are the caller's: it never hands md_mask a line inside one.
function md_mask(line,   out, i, n, c, run, blank) {
  blank = (line ~ /^[ \t]*$/)
  if (blank) { MD_SPAN = ""; MD_PREV_BLANK = 1; return line }
  if (line ~ /^ ? ? ?([-*+]|[0-9]+[.)])[ \t]/) MD_INLIST = 1
  else if (line !~ /^[ \t]/) MD_INLIST = 0
  if (!MD_COMMENT && MD_SPAN == "" && (MD_INDENT || (MD_PREV_BLANK && !MD_INLIST)) && line ~ /^(    |\t)/) {
    MD_INDENT = 1; MD_PREV_BLANK = 0
    return sprintf("%" length(line) "s", "")
  }
  MD_INDENT = 0; MD_PREV_BLANK = 0
  out = ""; n = length(line)
  for (i = 1; i <= n; i++) {
    c = substr(line, i, 1)
    if (MD_COMMENT) {
      if (substr(line, i, 3) == "-->") { out = out "   "; i += 2; MD_COMMENT = 0 } else out = out " "
      continue
    }
    if (c == "`") {
      run = c; while (substr(line, i + length(run), 1) == "`") run = run "`"
      if (MD_SPAN == "") MD_SPAN = run
      else if (run == MD_SPAN) MD_SPAN = ""
      out = out sprintf("%" length(run) "s", ""); i += length(run) - 1
      continue
    }
    if (MD_SPAN != "") { out = out " "; continue }
    if (substr(line, i, 4) == "<!--") { MD_COMMENT = 1; out = out "    "; i += 3; continue }
    # an escaped bracket opens or closes no label: "\034" marks a "\[", "\035" a "\]"
    if (c == "\\" && substr(line, i + 1, 1) == "[") { out = out " \034"; i++; continue }
    if (c == "\\" && substr(line, i + 1, 1) == "]") { out = out " \035"; i++; continue }
    out = out c
  }
  return out
}

# Whether the "](" at `pos` of a mask closes a link's label: scanning back, the label's "[" is
# met before an escaped one. A label that began on an earlier line is a link too.
function md_is_link(mask, pos,   i, c, depth) {
  if (substr(mask, pos, 2) != "](") return 0
  depth = 0
  for (i = pos - 1; i >= 1; i--) {
    c = substr(mask, i, 1)
    if (c == "]") depth++
    else if (c == "[") { if (depth == 0) return 1; depth-- }
    else if (c == "\034" && depth == 0) return 0
  }
  return 1
}

# the target of the inline link whose "(" opens `s`: up to its matching ")" or the space before
# a title, a "<...>" target kept whole
function md_inline_target(s,   i, c, depth, t) {
  if (substr(s, 2, 1) == "<") { i = index(s, ">"); return i ? substr(s, 2, i - 1) : "" }
  depth = 0; t = ""
  for (i = 2; i <= length(s); i++) {
    c = substr(s, i, 1)
    if (c == "(") depth++
    else if (c == ")") { if (depth == 0) break; depth-- }
    else if (c == " " || c == "\t") break
    t = t c
  }
  return t
}

# the text a reader sees of a heading's Markdown: a link keeps its label, an image its alt,
# raw HTML tags and emphasis markers nothing, an entity its character
function md_heading_text(s) {
  gsub(/\]\([^)]*\)/, "", s)
  gsub(/\]\[[^]]*\]/, "", s)
  gsub(/!?\[/, "", s)
  gsub(/\]/, "", s)
  gsub(/<[^>]*>/, "", s)
  gsub(/&amp;/, "\\&", s); gsub(/&lt;/, "<", s); gsub(/&gt;/, ">", s)
  gsub(/&quot;/, "\"", s); gsub(/&#39;|&apos;/, "'", s); gsub(/&nbsp;/, " ", s)
  return s
}

# Zola's anchor (`slugify.anchors = "on"`): lower case, every run of characters other than
# a-z and 0-9 one hyphen, none at either end. Zola transliterates a character outside ASCII
# first; here it is a separator.
function md_slug_site(s) {
  gsub(/[`*~]/, " ", s); gsub(/_/, " ", s)
  s = tolower(s)
  gsub(/[^a-z0-9]+/, "-", s)
  sub(/^-+/, "", s); sub(/-+$/, "", s)
  return s
}
# GitHub's anchor: lower case, every character other than a letter, a digit, a space, a hyphen
# or an underscore dropped, each space a hyphen. GitHub keeps a letter outside ASCII; here it
# is dropped.
function md_slug_github(s) {
  gsub(/[`*~]/, "", s)
  s = tolower(s)
  gsub(/[^a-z0-9 _-]/, "", s)
  gsub(/ /, "-", s)
  return s
}
