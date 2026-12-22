# project-links.awk: resolves every relative Markdown link of one projected document against the
# directory of the file it came from, and rewrites it to where a reader of the site can follow it.
# A canonical document is written for GitHub, where `../share/commands.yaml` and `SCHEMAS.md` resolve
# beside the file; projected under site/content they resolve against the page's URL instead, which is
# how 197 links on the published site came to 404. Rule: project.every-link-and-control-is-tested;
# scripts/ci/link-check is what refuses a link this leaves broken.
#
#   -v src=PATH       the document's path in the repository (docs/MCP.md, docs/claims/x.md, AGENTS.md)
#   -v repo=URL       the forge URL of the repository, from site/data/generated/project.json
#   -v tracked=FILE   `git ls-files`, one path per line
#   -v docs=FILE      "<repository path>\t<route>" for every document that has a page (docs/MCP.md\t/docs/mcp/)
#   -v mode=zola|url  zola: internal links as @/ content paths (projected content, checked by the build);
#                     url: as absolute site URLs, for fragments rendered by the markdown filter
#   -v base=URL       the site base, for mode=url
#   -v broken=FILE    where a link that resolves to nothing is reported, one row appended per link; empty
#                     in a tree that is a partial copy (a test fixture), where every such link keeps its text
#
# A link target is resolved to a repository path, then:
#   a document with a page      -> its route        (docs/MCP.md, docs/claims/<id>.md, AGENTS.md, docs/CLAIMS.yaml)
#   a tracked file              -> <repo>/blob/@source-ref@/<path>
#   a tracked directory         -> <repo>/tree/@source-ref@/<path>
#   anything else               -> a broken link. In a record (a session, an ADR, an issue or milestone, a
#                                  curated note, a campaign brief: true of the day it was written) it
#                                  keeps its text and loses its link. In any other document it is refused:
#                                  a row "<src>: <target> — ..." goes to -v broken=FILE, and
#                                  scripts/generate-site-data fails, because a link turned into plain text
#                                  is a broken link scripts/ci/link-check can no longer see
#                                  (project.hand-written-links-resolve).
# Absolute URLs, @/ links, #fragments, mailto:, front matter, and what a reader is shown rather than follows
# (a fenced block, a code span, an HTML comment, an indented code block, an escaped bracket: md_mask) are
# left as written and never refused.
#
# @source-ref@ is a placeholder for the ref, resolved at build time. What this writes is committed
# (site/content, site/data/generated), and a committed file cannot name the commit it is in, so the
# link cannot carry that commit here; naming master instead links a page to whatever master holds on
# the day it is followed, not the text the page was rendered from. scripts/site-build replaces the
# placeholder in the built site with the commit data/build.json records, the same ref
# site/templates/source-links.html gives the template-made links (a dirty or unknown build has none,
# and its links lead to /build.json, which says why), and refuses a build that still carries one;
# scripts/ci/link-check refuses one too.
# What a link is, where a fence ends and how a target is read are scripts/lib/markdown-scan.awk's,
# loaded first (awk -f markdown-scan.awk -f project-links.awk), so that scripts/ci/reference-check,
# which reads links with the same functions, refuses every link this would refuse.
function internal(route, frag,   path) {
  if (mode == "url") return base route (frag != "" ? "#" frag : "")
  # a section's page is its _index.md, every other route a page of its own (zola resolves @/ content paths)
  path = route; sub(/^\//, "", path); sub(/\/$/, "", path)
  if (path == "" || (route in section)) return "@/" (path == "" ? "" : path "/") "_index.md" (frag != "" ? "#" frag : "")
  return "@/" path ".md" (frag != "" ? "#" frag : "")
}
function resolve(target,   frag, r) {
  if (!md_target(target) || MD_PATH == "") return "\002"
  frag = MD_FRAG
  r = md_normalise((dir != "" ? dir "/" : "") MD_PATH)
  if (r == "\001") return "\002"
  if (r in route_of) return internal(route_of[r], frag)
  if (r ~ /^docs\/claims\/[^\/]+\.md$/ && (r in is_file)) { sub(/^docs\/claims\//, "", r); sub(/\.md$/, "", r); return internal("/guarantees/" r "/", frag) }
  if (r in is_file) return repo "/blob/" SOURCE_REF "/" r (frag != "" ? "#" frag : "")
  if (r in is_dir) return repo "/tree/" SOURCE_REF "/" r
  return "\003"
}
BEGIN {
  SOURCE_REF = "@source-ref@"
  dir = md_dirname(src)
  record = (src ~ /^(\.ai\/repo\/(sessions|adrs|project|knowledge\/curated)|campaigns)\//)
  # an unreadable list of tracked paths would make every relative link resolve to nothing; that is
  # a run that cannot decide, never a document full of broken links, and it is refused as such
  if ((getline line < tracked) < 0 && broken != "")
    print src ": the list of tracked paths (" tracked ") cannot be read, so no link can be resolved" >> broken
  close(tracked)
  while ((getline line < tracked) > 0) {
    if (line == "") continue
    is_file[line] = 1
    n = split(line, seg, "/"); p = ""
    for (i = 1; i < n; i++) { p = p (i > 1 ? "/" : "") seg[i]; is_dir[p] = 1 }
  }
  close(tracked)
  md_load_routes(docs, route_of)
  # the routes above that are sections rather than pages
  section["/docs/"] = 1; section["/guarantees/"] = 1
  fence = ""; front = ""
  md_begin()
}
# front matter is the page's metadata, never a link a reader follows
FNR == 1 && ($0 == "---" || $0 == "+++") { front = $0; print; next }
front != "" { if ($0 == front) front = ""; print; next }
fence != "" { if (md_fence_close($0, fence)) fence = ""; print; next }
md_fence_open($0) != "" { fence = md_fence_open($0); print; next }
{
  # the mask says which "](" a reader follows: one inside a code span, a comment, an indented
  # code block or after an escaped bracket is shown, never followed, so it is never refused
  mask = md_mask($0); off = 0
  out = ""; rest = $0
  while (match(rest, /\]\([^)[:space:]]+\)/)) {
    target = substr(rest, RSTART + 2, RLENGTH - 3)
    head = substr(rest, 1, RSTART - 1); tail = substr(rest, RSTART + RLENGTH)
    shown = !md_is_link(mask, off + RSTART)
    off += RSTART + RLENGTH - 1
    # what a reader is shown, a link written in a code span or a code block, is left as written
    if (shown) { out = out head "](" target ")"; rest = tail; continue }
    if (target ~ /^([a-zA-Z][a-zA-Z0-9+.-]*:|#|@\/|\/)/) { out = out head "](" target ")"; rest = tail; continue }
    to = resolve(target)
    if (to == "\002") { out = out head "](" target ")"; rest = tail; continue }
    if (to == "\003" && broken != "" && !record)
      print src ": " target " — git tracks no file or directory it names" >> broken
    if (to == "\003") {
      # unlink: drop the matching "[" before the label and the "(target)" after it
      depth = 0; cut = 0
      for (i = length(head); i >= 1; i--) {
        c = substr(head, i, 1)
        if (c == "]") depth++
        else if (c == "[") { if (depth == 0) { cut = i; break } depth-- }
      }
      if (cut) { out = out substr(head, 1, cut - 1) substr(head, cut + 1); rest = tail; continue }
      out = out head "](" target ")"; rest = tail; continue
    }
    out = out head "](" to ")"; rest = tail
  }
  print out rest
}
