# majordomus-covers: none
# A page's link into its own source names the commit the site was built from, not master.
#
#   1. site/templates/source-links.html is the one place a source link is made, and a converted
#      template goes through it: rendered by zola in a fixture site, the real line of a converted
#      template (entity.html's canonical-file link) carries the commit data/build.json records,
#      and names no branch when the build is dirty or there is no build.json at all: it answers
#      the build's own record, /build.json, which says why (I4298);
#   2. the ratchet refuses one added blob/master under site/templates (exit 10), and one added
#      inline commit/ or pull/ URL copy (I4298), naming the file, and passes the tree as it is;
#   3. the pin is load-bearing: the same rendering over a copy of source-links.html with the
#      pin reverted to master is refused by the check of step 1, and the real file is left
#      byte-identical.
#
# The commit a built page names must be one scripts/ci/link-check can resolve against git; it is
# HEAD at build time, which `scripts/pages build && scripts/pages check` decide over the real site.
. "$ROOT/test/lib.sh"

SRC="$ROOT/site/templates/source-links.html"
CHECK="$ROOT/scripts/ci/source-pin-check"
BASE="$ROOT/.ai/repo/source-pin-baseline.txt"
[ -f "$SRC" ] || { echo "    $SRC is missing"; exit 1; }
[ -x "$CHECK" ] || { echo "    $CHECK is missing or not executable"; exit 1; }
[ -f "$BASE" ] || { echo "    $BASE is missing"; exit 1; }

# ---------------------------------------------------------------- 1. the one place, used
for c in source_ref source_unpinned source_blob source_tree source_commit source_built source_pull source_file source_line release_pointer; do
  grep -q "{% component $c(" "$SRC" || { echo "    source-links.html does not define the component $c"; exit 1; }
done
LINE="$(grep -E 'canonical file.*<source_blob path=\{e\.source\} />' "$ROOT/site/templates/entity.html" || true)"
[ -n "$LINE" ] || { echo "    entity.html's canonical-file link does not go through <source_blob>"; exit 1; }

REPO_URL="$(jq -r .repository_url "$ROOT/site/data/generated/project.json")"
COMMIT="$(git -C "$ROOT" rev-parse HEAD)"

# render <components-file> <build.json content or ""> -> the href of the canonical-file link
render() {
  local site; site="$(mktemp -d "$T/site.XXXXXX")"
  mkdir -p "$site/templates" "$site/content" "$site/data/generated"
  cp "$1" "$site/templates/source-links.html"
  printf 'base_url = "https://fixture.test"\n' > "$site/config.toml"
  printf '{"repository_url": "%s"}\n' "$REPO_URL" > "$site/data/generated/project.json"
  [ -z "$2" ] || printf '%s\n' "$2" > "$site/data/build.json"
  { printf '{%%- set e = {"source": "docs/ARCHITECTURE.md"} -%%}\n'; printf '%s\n' "$LINE"; } > "$site/templates/index.html"
  ( cd "$site" && zola build >/dev/null 2>&1 ) || { echo "zola-failed"; return 0; }
  grep -oE 'href="[^"]*(docs/ARCHITECTURE\.md|/build\.json)"' "$site/public/index.html" | head -1 | sed 's/^href="//; s/"$//'
}

# pinned <components-file>: 0 when the three builds name what they must
pinned() {
  local got
  got="$(render "$1" "{\"commit\": \"$COMMIT\", \"dirty\": false}")"
  [ "$got" = "$REPO_URL/blob/$COMMIT/docs/ARCHITECTURE.md" ] || { echo "    clean build: got '$got', want the commit $COMMIT"; return 1; }
  got="$(render "$1" "{\"commit\": \"$COMMIT\", \"dirty\": true}")"
  [ "$got" = "https://fixture.test/build.json" ] || { echo "    dirty build: got '$got', want the build record, no forge link"; return 1; }
  got="$(render "$1" "")"
  [ "$got" = "https://fixture.test/build.json" ] || { echo "    no build.json: got '$got', want the build record, no forge link"; return 1; }
  return 0
}

if mj_zola_ready "$ROOT"; then
  pinned "$SRC" || { echo "    a converted page's source link does not name the built commit"; exit 1; }

  # ------------------------------------------------------------ 3. the mutation
  before="$(cksum < "$SRC")"
  MUT="$T/source-links.mutant.html"
  sed 's/{{ build\.commit }}/master/' "$SRC" > "$MUT"
  cmp -s "$SRC" "$MUT" && { echo "    the mutation did not change source-links.html"; exit 1; }
  rc=0; pinned "$MUT" >/dev/null || rc=$?
  [ "$rc" != 0 ] || { echo "    the check passed with the pin reverted to master; it proves nothing"; exit 1; }
  [ "$(cksum < "$SRC")" = "$before" ] || { echo "    the mutation touched the real source-links.html"; exit 1; }
elif [ "${CI:-}" = true ]; then
  echo "    zola is absent on CI, where the site cases must run rather than skip"; exit 1
else
  echo "    zola absent; the rendering and its mutation are skipped (the ratchet still runs)"
fi

# ---------------------------------------------------------------- 2. the ratchet
rc=0; out="$("$CHECK" 2>&1)" || rc=$?
[ "$rc" = 0 ] || { echo "    source-pin-check fails on this tree ($rc): $out"; exit 1; }
out_tree="$out"

# At zero the gate still answers. Every template link was converted on 2026-10-08, and the
# gate then exited 1 without a word: with nothing measured and nothing allowed both of its
# pipelines ended in a `grep -v` that printed nothing, and under pipefail that was the
# script's own status. A gate that dies when its debt is paid would have been "fixed" by
# putting a link back. So the paid state is held by name: no template names master, the
# baseline allows none, and the gate says so and exits 0.
occ="$(grep -rhoE '(blob|tree|\}\})/master/' "$ROOT/site/templates" | wc -l | tr -d ' ')"
[ "$occ" = 0 ] || { echo "    $occ source link(s) under site/templates name master again"; exit 1; }
allowed="$({ grep -v -e '^#' -e '^$' "$BASE" || true; } | awk 'NF == 2' | wc -l | tr -d ' ')"
[ "$allowed" = 0 ] || { echo "    the baseline allows $allowed template(s) to name master; it was paid to zero"; exit 1; }
printf '%s\n' "$out" | grep -q '0 occurrence(s) under site/templates' \
  || { echo "    at zero the gate did not say what it measured: $out"; exit 1; }
# and an empty tree with an empty baseline is an answer too, not a crash
Z="$T/zero"; mkdir -p "$Z/.ai/repo" "$Z/site/templates"
printf '<p>no links</p>\n' > "$Z/site/templates/page.html"
printf '# nothing is allowed\n' > "$Z/.ai/repo/source-pin-baseline.txt"
rc=0; out_zero="$(MJ_ROOT="$Z" "$CHECK" 2>&1)" || rc=$?
[ "$rc" = 0 ] || { echo "    source-pin-check fails on a tree with no link and an empty baseline ($rc): $out_zero"; exit 1; }

R="$T/ratchet"; mkdir -p "$R/.ai/repo" "$R/site"
cp -R "$ROOT/site/templates" "$R/site/templates"
cp "$BASE" "$R/.ai/repo/source-pin-baseline.txt"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 0 ] || { echo "    source-pin-check fails on an unchanged copy ($rc)"; exit 1; }
printf '<a href="%s/blob/master/README.md">readme</a>\n' "$REPO_URL" >> "$R/site/templates/entity.html"
rc=0; out="$(MJ_ROOT="$R" "$CHECK" 2>&1)" || rc=$?
[ "$rc" = 10 ] || { echo "    source-pin-check accepted an added blob/master (exit $rc)"; exit 1; }
printf '%s\n' "$out" | grep -q 'NEW  site/templates/entity.html' \
  || { echo "    source-pin-check did not name the template that grew: $out"; exit 1; }
# a forge kind held in a variable names master just the same
cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
printf '<a href="{{ repo }}/{{ f.forge }}/master/{{ f.path }}">x</a>\n' >> "$R/site/templates/entity.html"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 10 ] || { echo "    source-pin-check accepted {{ f.forge }}/master/ (exit $rc)"; exit 1; }
# one more in a file the baseline already allows some in is refused too
cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
f="$(awk '!/^#/ && NF == 2 { print $1; exit }' "$BASE")"
if [ -n "$f" ]; then
  printf '<a href="%s/tree/master/docs">docs</a>\n' "$REPO_URL" >> "$R/$f"
  rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
  [ "$rc" = 10 ] || { echo "    source-pin-check accepted one more tree/master in $f (exit $rc)"; exit 1; }
fi
# an inline commit or pull request copy is the second kind (I4298): one added to a template
# the baseline allows none in is refused and named, and one more in a baselined file too
cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
printf '<a href="{{ project.repository_url }}/commit/{{ x.sha }}">x</a>\n' >> "$R/site/templates/entity.html"
rc=0; out="$(MJ_ROOT="$R" "$CHECK" 2>&1)" || rc=$?
[ "$rc" = 10 ] || { echo "    source-pin-check accepted an inline commit/ copy (exit $rc)"; exit 1; }
printf '%s\n' "$out" | grep -q 'NEW  site/templates/entity.html copies a commit or pull request URL inline' \
  || { echo "    source-pin-check did not name the template with the inline commit copy: $out"; exit 1; }
cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
printf '<a href="{{ repo }}/pull/{{ n }}">x</a>\n' >> "$R/site/templates/roadmap.html"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 10 ] || { echo "    source-pin-check accepted an inline pull/ copy (exit $rc)"; exit 1; }
cp "$ROOT/site/templates/roadmap.html" "$R/site/templates/roadmap.html"
# the last inline copies were paid on 2026-12-22 (I4298): none is left and none is allowed
[ -z "$(awk '!/^#/ && NF == 3 && $3 == "commit"' "$BASE")" ] \
  || { echo "    the baseline allows an inline commit or pull request copy again; it was paid to zero"; exit 1; }
printf '%s\n' "$out_tree" | grep -q '; 0 inline commit/pull copy(ies)' \
  || { echo "    the gate counts an inline commit or pull request copy: $out_tree"; exit 1; }
# and one more in a file a baseline allows one in is refused, so an allowance is a ceiling
cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
printf 'site/templates/entity.html 1 commit\n' >> "$R/.ai/repo/source-pin-baseline.txt"
printf '<a href="{{ r }}/commit/{{ c }}">x</a>\n' >> "$R/site/templates/entity.html"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 0 ] || { echo "    source-pin-check refused the one inline copy its baseline allows (exit $rc)"; exit 1; }
printf '<a href="{{ r }}/commit/{{ c }}">x</a>\n' >> "$R/site/templates/entity.html"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 10 ] || { echo "    source-pin-check accepted one more inline commit copy than its baseline allows (exit $rc)"; exit 1; }
# the component itself is the one place those URLs are made, and is never counted
cp "$BASE" "$R/.ai/repo/source-pin-baseline.txt"; cp "$ROOT/site/templates/entity.html" "$R/site/templates/entity.html"
printf '<a href="{{ r }}/commit/{{ c }}">x</a>\n' >> "$R/site/templates/source-links.html"
rc=0; MJ_ROOT="$R" "$CHECK" >/dev/null 2>&1 || rc=$?
[ "$rc" = 0 ] || { echo "    source-pin-check counted the component's own commit URL (exit $rc)"; exit 1; }
exit 0
