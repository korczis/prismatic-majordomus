# majordomus-covers: none
# A site built from uncommitted changes links no forge (I4298), so scripts/site-check asks the
# supervises pages for each source by name and refuses a link to it; a build of a commit still
# has to link that commit. Until 2026-12-23 it asked a dirty build for links to master and
# failed 380 times. The block is run from the script itself, over planted pages.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null || skip "jq absent"
SITE="$PWD/site"; PUB="$PWD/public"; LOCAL=.ai/local; PREFIX=""
P="$PUB/supervises/doctor/index.html"
mkdir -p "$SITE/data/generated" "$PUB/supervises/doctor"
printf '%s\n' '{"does":[{"slug":"doctor","files":[{"path":"docs","forge":"tree"},{"path":".ai/local/state"}],"implementation":"lib/doctor.sh"}]}' \
  > "$SITE/data/generated/readme.json"
# the ref's derivation, and the loop over the files a page names, as the script has them
grep -A1 '^SRC_REF=' "$ROOT/scripts/site-check" > ref.sh
{ sed -n '/^  while IFS=.*read -r f kind; do$/,/^EOF$/p' "$ROOT/scripts/site-check"; } > loop.sh
[ -s ref.sh ] && [ -s loop.sh ] || { echo "    the blocks this case runs are no longer in scripts/site-check"; exit 1; }
sha=0123456789abcdef0123456789abcdef01234567
page() { printf '<h2>x</h2><a href="/build.json">%s</a><a href="/build.json">%s</a><span>%s</span>%s\n' docs lib/doctor.sh .ai/local/state "${1:-}" > "$P"; }
judge() { # <dirty> -> the findings
  printf '{"commit":"%s","dirty":%s}\n' "$sha" "$1" > "$SITE/data/build.json"
  # shellcheck disable=SC2034  # read by the two blocks sourced here
  ( bad() { echo "$1: $2"; }; : "$LOCAL$PREFIX"; slug=doctor; page="$P"; respbad=0; . ./ref.sh; . ./loop.sh ) 2>&1
}
U=https://forge.example/o/r
page; got="$(judge true)"
[ -z "$got" ] || { echo "    a dirty build that names its sources was refused: $got"; exit 1; }
page "<a href=\"$U/blob/master/lib/doctor.sh\">x</a>"; got="$(judge true)"
printf '%s' "$got" | grep -q 'links lib/doctor.sh from a build no commit holds' || { echo "    a dirty build's forge link passed: $got"; exit 1; }
page; sed 's/>lib\/doctor.sh</></' "$P" > p2 && mv p2 "$P"; got="$(judge true)"
printf '%s' "$got" | grep -q 'does not name lib/doctor.sh' || { echo "    a source a dirty build does not name passed: $got"; exit 1; }
page; got="$(judge false)"
printf '%s' "$got" | grep -q 'does not link lib/doctor.sh as blob' || { echo "    a committed build without its link passed: $got"; exit 1; }
page "<a href=\"$U/blob/$sha/lib/doctor.sh\">x</a><a href=\"$U/tree/$sha/docs\">x</a>"; got="$(judge false)"
[ -z "$got" ] || { echo "    a committed build that links its commit was refused: $got"; exit 1; }
