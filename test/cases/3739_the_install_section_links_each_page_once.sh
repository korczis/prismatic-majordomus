# majordomus-covers: none
# The install section links each page once, and the recorded refusals are grouped by the use case
# they prove (I3766). scripts/ci/homepage-check `links` refuses a section that links one page twice
# under the same words, and `refusals` refuses a refusal list that names one use case twice or
# lists another number of refusals than terminal.json counts; both are exercised against a tree
# this case builds. The template is held too: the install section leaves the install reference to
# the component, the button after it carries marketing.toml [install] next, and the refusals
# disclosure renders one group per use case.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/ci/homepage-check"
[ -x "$CHECK" ] || { echo "    scripts/ci/homepage-check is missing or not executable"; exit 1; }

F="$PWD/fixture"
group() { # <use case> <n refusals>
  printf '<li data-refusal-group="%s"><a href="/use-cases/%s/">The use case %s &rarr;</a><ul>' "$1" "$1" "$1"
  i=0; while [ "$i" -lt "$2" ]; do printf '<li data-refusal><span>$ majordomus finish</span> exit 10</li>'; i=$((i + 1)); done
  printf '</ul></li>'
}
page() { # <install section body> <refusals list body>
  { printf '<html><head><title>home</title></head><body><main>\n'
    printf '<section id="hero"><a href="/ui/">Open the product</a> <a href="/ui/">Open the product: UI &rarr;</a> <a href="/r/v1/">v1</a> <a href="/r/v1/">v1</a></section>\n'
    printf '<section id="refuses"><details><summary>Every other refusal on record (3)</summary><ol data-refusals>%s</ol></details></section>\n' "$2"
    printf '<section id="install">%s</section>\n' "$1"
    printf '</main></body></html>\n'; } > "$F/site/public/index.html"
}
ONCE='<p>Generates the bootstraps. <a href="/docs/install/">Platforms, pinning a version, the security model &rarr;</a></p><a href="/getting-started/">From nothing to a supervised repository</a>'
fresh() {
  rm -rf "$F"; mkdir -p "$F/site/data/registry" "$F/site/data/generated" "$F/site/public" "$F/docs/generated"
  printf 'order = ["hero", "refuses", "install"]\n' > "$F/site/data/homepage.toml"
  printf '[indexing]\nunlisted = []\n' > "$F/site/data/nav.toml"
  printf '%s\n' '{"features":[],"providers":[],"evidence":{"available":false,"claims":{}}}' > "$F/site/data/registry/product.json"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  printf '%s\n' '{"status_order":["guaranteed"],"claims":[]}' > "$F/site/data/generated/capabilities.json"
  printf '%s\n' '{"states":{"guaranteed":"neutral","unknown":"neutral"}}' > "$F/site/data/registry/design.json"
  printf '%s\n' '{"install_command":"i","next_command":"n","verify_command":"v"}' > "$F/site/data/registry/distribution.json"
  printf '%s\n' '{"registry":{"builtin":[]}}' > "$F/site/data/registry/registry.json"
  printf '%s\n' '{"counts":{"refusals":3},"refusals":[{"use_case":"a","route":"/use-cases/a/"},{"use_case":"b","route":"/use-cases/b/"},{"use_case":"a","route":"/use-cases/a/"}]}' > "$F/site/data/generated/terminal.json"
  printf '<?xml version="1.0"?><urlset><url><loc>https://x.test/</loc></url></urlset>\n' > "$F/site/public/sitemap.xml"
  page "$ONCE" "$(group a 2)$(group b 1)"
}
run() { rc=0; MJ_ROOT="$F" "$CHECK" --only links,refusals > out.txt 2>&1 || rc=$?; }
expect() { grep -qE "$1" out.txt || { echo "    $2: no line matching '$1'"; cat out.txt; exit 1; }; }
refuse() { ! grep -qE "$1" out.txt || { echo "    $2: a line matched '$1'"; cat out.txt; exit 1; }; }

# --- each page linked once per section, refusals grouped: both pass; a short value repeated is not judged
fresh; run
expect '^OK   links +no section of the 3 links one page twice' "a homepage linking each page once"
expect '^OK   refusals +the 3 recorded refusals are listed under 2 use case' "refusals grouped by use case"
[ "$rc" = 0 ] || { echo "    a clean tree exited $rc"; cat out.txt; exit 1; }

# --- negative: the install reference linked twice under the same words, the arrow aside
fresh; page "$ONCE<p><a href=\"/docs/install/\">Platforms, pinning a version, the security model</a></p>" "$(group a 2)$(group b 1)"; run
expect "^FAIL links +section install links /docs/install/ 2 times as 'Platforms, pinning a version, the security model'" "the install reference linked twice"
[ "$rc" = 10 ] || { echo "    a doubled link exited $rc, not 10"; exit 1; }

# --- negative: one use case named twice
fresh; page "$ONCE" "$(group a 1)$(group b 1)$(group a 1)"; run
expect "^FAIL refusals +the recorded refusals name use case 'a' 2 times" "a use case named twice"

# --- negative: a refusal missing from the list
fresh; page "$ONCE" "$(group a 1)$(group b 1)"; run
expect '^FAIL refusals +the recorded refusals list 2 refusal\(s\) and terminal.json counts 3' "a refusal left out"

# --- negative: no list at all while terminal.json records refusals
fresh; page "$ONCE" ""; sed -i.bak 's#<ol data-refusals></ol>##' "$F/site/public/index.html"; run
expect '^FAIL refusals +terminal.json records 3 refusal\(s\) and the homepage renders no <ol data-refusals>' "no refusal list"

# --- the template: the install section links the reference once, the button names the next step
T="$ROOT/site/templates/index.html"
inst="$(awk '/<section id="install"/{f=1} f{print} f&&/<\/section>/{exit}' "$T")"
[ -n "$inst" ] || { echo "    site/templates/index.html renders no install section"; exit 1; }
! printf '%s\n' "$inst" | grep -q 'href="{{ get_url(path="/docs/install/"' \
  || { echo "    the install section links /docs/install/ beside the component's own link"; exit 1; }
printf '%s\n' "$inst" | grep -q 'docs_href={get_url(path="/docs/install/"' \
  || { echo "    the install component is not given the install reference"; exit 1; }
printf '%s\n' "$inst" | grep -q '{{ m.install.next }}' \
  || { echo "    the button after the copy button does not carry marketing.toml [install] next"; exit 1; }
next="$(python3 -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["install"].get("next", ""))' "$ROOT/site/data/marketing.toml")"
[ -n "$next" ] || { echo "    marketing.toml [install] declares no next"; exit 1; }
! printf '%s\n' "$next" | grep -qi '^install' || { echo "    [install] next repeats the install action: $next"; exit 1; }
grep -q 'data-refusal-group="{{ u.id }}"' "$T" || { echo "    the refusals disclosure renders no group per use case"; exit 1; }

echo "    install: each page linked once per section; refusals: each use case named once, every refusal under it"
