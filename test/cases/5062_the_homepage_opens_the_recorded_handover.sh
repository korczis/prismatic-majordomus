# majordomus-covers: none
# The homepage opens the recorded handover, in every language (I5085): scripts/ci/homepage-check's
# `story` check, exercised against a tree this case builds, so it runs in seconds and needs no site
# build and no network.
#
# What is proved: a conforming tree in English and Czech reports OK; each of these reports FAIL with
# a finding that names it, the first being the negative mutation the mission asks for (an exit code
# that changed in the generated data, while the recorded evidence did not): a panel run whose exit
# differs from the recorded evidence; a page that shows another exit than the data; a Czech page that
# shows another exit than the English one (locale parity); a primary CTA that lands on another
# fragment; a primary CTA whose label is gone; a secondary CTA that does not reach install; a
# redirect loop on the way to the use case; a soft 404 behind the comparison link; a step readable
# only with JavaScript (in a <template>); a run whose full output is not linked; a panel of two
# steps; a comparison page without the sentence that no recall comparison was run; a comparison
# page that gives Majordomus a percentage; one without hreflang; a Czech hero whose comparison
# link reaches the English comparison's copy instead of the Czech one (its copy under /cs/ passes);
# a hero with no comparison link; and a tree with the use case but no generated panel data. A tree with neither has no story to hold and reports OK.
# Rule: project.homepage-tells-a-declared-story.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/ci/homepage-check"
[ -x "$CHECK" ] || { echo "    scripts/ci/homepage-check is missing or not executable"; exit 1; }

F="$PWD/fixture"
UC=carry-a-blocker-across-a-handover
page() { # <path under site/public> <lang> <canonical path> <body>
  mkdir -p "$F/site/public/$1"
  printf '<html lang="%s"><head><title>%s</title><link rel="canonical" href="https://x.test%s"><link rel="alternate" hreflang="en" href="https://x.test/%s"><link rel="alternate" hreflang="cs" href="https://x.test/%s"></head><body><main>%s</main></body></html>\n' \
    "$2" "$1" "$3" "${5:-}" "${6:-cs/}" "$4" > "$F/site/public/$1/index.html"
}
hero() { # <lang prefix> <primary> <secondary> <comparison href>
  printf '<section id="hero"><h1>t</h1><a href="https://x.test%s/use-cases/%s/#handover" data-cta="handover">%s</a> <a href="#install" data-cta="install">%s</a> <a href="https://x.test%s" data-compare="ncm">compare</a></section><section id="install"><code>i</code></section>' \
    "$1" "$UC" "$2" "$3" "$4"
}
panel() { # <exits of the three steps' runs, e.g. "0|0 10 0|10"> [step to put in a <template>]
  out='<section id="handover"><p>Recorded run</p><div role="tablist">'
  for n in 1 2 3; do out="$out<button role=\"tab\" data-handover-step=\"$n\" aria-controls=\"handover-step-$n\" aria-selected=\"false\">Step $n</button>"; done
  out="$out</div>"
  wrap="${2:-0}"; n=0
  old_ifs="$IFS"; IFS='|'; set -- $1; IFS="$old_ifs"
  for group in "$@"; do
    n=$((n + 1))
    case "$n" in 1) ids="hand-over" ;; 2) ids="follow-up still-blocked still-listed" ;; *) ids="refused" ;; esac
    step="<div role=\"tabpanel\" id=\"handover-step-$n\">"
    set -- $ids
    for e in $group; do step="$step<p><code>$1</code> <span data-exit>exit $e</span> <a href=\"#step-$1\">Full output</a></p>"; shift; done
    step="$step</div>"
    [ "$n" = "$wrap" ] && step="<template>$step</template>"
    out="$out$step"
  done
  out="$out</section><ol>"
  for id in hand-over follow-up still-blocked still-listed refused; do out="$out<li id=\"step-$id\">$id</li>"; done
  printf '%s</ol>' "$out"
}
fresh() {
  rm -rf "$F"; mkdir -p "$F/site/data/registry" "$F/site/data/generated" "$F/site/public" "$F/docs/generated" "$F/site/i18n"
  printf 'order = ["hero", "install"]\n\n[budget]\nhtml_bytes = 40000\nassets_bytes = 100\ninline_json_bytes = 20\n' > "$F/site/data/homepage.toml"
  printf '[indexing]\nunlisted = []\n' > "$F/site/data/nav.toml"
  printf '%s\n' '{"features":[],"providers":[],"evidence":{"available":false,"claims":{}}}' > "$F/site/data/registry/product.json"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  printf '%s\n' '{"status_order":["guaranteed"],"claims":[]}' > "$F/site/data/generated/capabilities.json"
  printf '%s\n' '{"states":{"guaranteed":"neutral","unknown":"neutral"}}' > "$F/site/data/registry/design.json"
  printf '%s\n' '{"install_command":"i","next_command":"n","verify_command":"v"}' > "$F/site/data/registry/distribution.json"
  printf '%s\n' '{"source":"en","languages":["en","cs"]}' > "$F/site/i18n/languages.json"
  # the recorded evidence of the use case, and the panel generated from it: three steps of runs
  cat > "$F/site/data/generated/catalogue.json" <<JSON
{"use_cases":[{"id":"$UC","evidence":{"result":"pass","steps":[
 {"id":"hand-over","exit":0},{"id":"follow-up","exit":0},{"id":"still-blocked","exit":10},
 {"id":"still-listed","exit":0},{"id":"refused","exit":10}]}}]}
JSON
  cat > "$F/site/data/generated/handover-panel.json" <<JSON
{"schema":1,"use_case":{"id":"$UC","anchor":"handover","route":"/use-cases/$UC/"},"steps":[
 {"n":1,"runs":[{"id":"hand-over","anchor":"step-hand-over","exit":0}]},
 {"n":2,"runs":[{"id":"follow-up","anchor":"step-follow-up","exit":0},{"id":"still-blocked","anchor":"step-still-blocked","exit":10},{"id":"still-listed","anchor":"step-still-listed","exit":0}]},
 {"n":3,"runs":[{"id":"refused","anchor":"step-refused","exit":10}]}]}
JSON
  page . en / "$(hero '' 'See the handover' 'Try it in your repository' /majordomus-vs-ncm/)" "" "cs/"
  page cs cs /cs/ "$(hero /cs 'Ukázat předání práce' 'Vyzkoušet ve vlastním repozitáři' /majordomus-a-ncm/)" "" "cs/"
  page "use-cases/$UC" en "/use-cases/$UC/" "$(panel '0|0 10 0|10')" "use-cases/$UC/" "cs/use-cases/$UC/"
  page "cs/use-cases/$UC" cs "/cs/use-cases/$UC/" "$(panel '0|0 10 0|10')" "use-cases/$UC/" "cs/use-cases/$UC/"
  page majordomus-vs-ncm en /majordomus-vs-ncm/ "<p>NCM reports 61 % on its own test. We have not run a direct comparison of recall quality.</p>" "majordomus-vs-ncm/" "majordomus-a-ncm/"
  page majordomus-a-ncm cs /majordomus-a-ncm/ "<p>Přímé srovnání kvality vybavování jsme neprovedli.</p>" "majordomus-vs-ncm/" "majordomus-a-ncm/"
  printf '<html><head><title>Not found — X</title></head><body>nf</body></html>\n' > "$F/site/public/404.html"
  printf '<?xml version="1.0"?><urlset><url><loc>https://x.test/</loc></url></urlset>\n' > "$F/site/public/sitemap.xml"
}
run() { MJ_ROOT="$F" "$CHECK" --only story > out.txt 2>&1 || true; }
expect_ok() {
  run; grep -qE '^OK   story ' out.txt || { echo "    $1: story did not report OK"; cat out.txt; exit 1; }
  grep -q '^FAIL story' out.txt && { echo "    $1: story reported a finding"; cat out.txt; exit 1; }
  return 0
}
expect_fail() { # <pattern> <what>
  run; grep -qE "^FAIL story .*$1" out.txt || { echo "    $2: no story finding matching '$1'"; cat out.txt; exit 1; }
}
uc_en="$F/site/public/use-cases/$UC/index.html"
uc_cs="$F/site/public/cs/use-cases/$UC/index.html"

# --- a conforming tree passes, in both languages
fresh; expect_ok "a conforming tree"

# --- the negative mutation: the generated panel says another exit than the recorded evidence
fresh; sed -i.bak 's/"id":"refused","anchor":"step-refused","exit":10/"id":"refused","anchor":"step-refused","exit":0/' "$F/site/data/generated/handover-panel.json"
expect_fail "says run 'refused' exited 0, the recorded evidence says 10" "an exit code changed in the generated data"

# --- the page shows another exit than the data and the evidence
fresh; page "use-cases/$UC" en "/use-cases/$UC/" "$(panel '0|0 10 0|0')" "use-cases/$UC/" "cs/use-cases/$UC/"
expect_fail "en: step 3 shows exit code\(s\) \[0\]; handover-panel.json says \[10\]" "a page showing a stale exit"

# --- locale parity: the Czech page shows another exit for the same run
fresh; page "cs/use-cases/$UC" cs "/cs/use-cases/$UC/" "$(panel '0|0 0 0|10')" "use-cases/$UC/" "cs/use-cases/$UC/"
expect_fail "locale parity: step 2 shows exit code\(s\) \[0, 10, 0\] in en and \[0, 0, 0\] in cs" "a Czech exit that differs"

# --- the primary CTA lands elsewhere, or is gone
fresh; sed -i.bak "s|/use-cases/$UC/#handover|/use-cases/$UC/#step-refused|" "$F/site/public/index.html"
expect_fail "en: the primary CTA reaches /use-cases/$UC/#step-refused, not /use-cases/$UC/#handover" "a CTA to another fragment"
fresh; sed -i.bak 's|>Ukázat předání práce<|>Více<|' "$F/site/public/cs/index.html"
expect_fail "cs: the hero has no link labelled 'Ukázat předání práce'" "a CTA without its label"

# --- the secondary CTA does not reach install
fresh; sed -i.bak 's|href="#install"|href="#hero"|' "$F/site/public/index.html"
expect_fail "en: the secondary CTA reaches /#hero, which is not the install" "a secondary CTA off install"

# --- a redirect loop on the way to the use case
fresh; sed -i.bak "s|https://x.test/cs/use-cases/$UC/#handover|https://x.test/cs/a/#handover|" "$F/site/public/cs/index.html"
mkdir -p "$F/site/public/cs/a" "$F/site/public/cs/b"
printf '<html><head><title>Redirect</title><meta http-equiv="refresh" content="0; url=https://x.test/cs/b/"></head></html>\n' > "$F/site/public/cs/a/index.html"
printf '<html><head><title>Redirect</title><meta http-equiv="refresh" content="0; url=https://x.test/cs/a/"></head></html>\n' > "$F/site/public/cs/b/index.html"
expect_fail "cs: the primary CTA .*redirect loop /cs/a/ -> /cs/b/ -> /cs/a/" "a redirect loop"

# --- a soft 404 behind the comparison link
fresh; printf '<html><head><title>Not found — X</title></head><body>nf</body></html>\n' > "$F/site/public/majordomus-vs-ncm/index.html"
expect_fail "en: the comparison page /majordomus-vs-ncm/: /majordomus-vs-ncm/ is a soft 404" "a soft 404"

# --- a step readable only with JavaScript
fresh; page "use-cases/$UC" en "/use-cases/$UC/" "$(panel '0|0 10 0|10' 2)" "use-cases/$UC/" "cs/use-cases/$UC/"
expect_fail "en: step 2 is not readable without JavaScript" "a step inside a template"

# --- a run whose full output is not linked
fresh; sed -i.bak 's|<a href="#step-still-listed">Full output</a>||' "$uc_cs"
expect_fail "cs: step 2 links no full output of run 'still-listed' \(#step-still-listed\)" "a run without its full output"

# --- a panel of two steps
fresh; sed -i.bak 's|<button role="tab" data-handover-step="3" aria-controls="handover-step-3" aria-selected="false">Step 3</button>||' "$uc_en"
expect_fail "en: #handover shows 2 step\(s\), handover-panel.json declares 3" "a panel of two steps"

# --- the comparison page: the sentence, no Majordomus percentage, hreflang
fresh; sed -i.bak 's|We have not run a direct comparison of recall quality.|We compared recall.|' "$F/site/public/majordomus-vs-ncm/index.html"
expect_fail "en: the comparison page /majordomus-vs-ncm/ does not say 'We have not run a direct comparison of recall quality.'" "a comparison without its sentence"
fresh; sed -i.bak 's|Přímé srovnání|Majordomus vybaví 95,7 % faktů. Přímé srovnání|' "$F/site/public/majordomus-a-ncm/index.html"
expect_fail "cs: the comparison page /majordomus-a-ncm/ gives Majordomus a percentage" "a Majordomus percentage"
fresh; sed -i.bak 's|<link rel="alternate" hreflang="cs" href="https://x.test/majordomus-a-ncm/">||' "$F/site/public/majordomus-vs-ncm/index.html"
expect_fail "en: the comparison page /majordomus-vs-ncm/ carries no hreflang=cs alternate" "a comparison without hreflang"

# --- the hero's comparison link: the Czech page's copy under /cs/, carried as written, is the
#     Czech comparison too (data-i18n-authored); the English page's copy there is not, and a hero
#     without a comparison link is refused
fresh; page cs/majordomus-a-ncm cs /majordomus-a-ncm/ "<p>Přímé srovnání kvality vybavování jsme neprovedli.</p>" "majordomus-vs-ncm/" "majordomus-a-ncm/"
sed -i.bak 's|href="https://x.test/majordomus-a-ncm/" data-compare|href="https://x.test/cs/majordomus-a-ncm/" data-compare|' "$F/site/public/cs/index.html"
expect_ok "a Czech hero that links the Czech comparison's copy under /cs/"
fresh; page cs/majordomus-vs-ncm cs /majordomus-a-ncm/ "<p>We have not run a direct comparison of recall quality.</p>" "majordomus-vs-ncm/" "majordomus-a-ncm/"
sed -i.bak 's|href="https://x.test/majordomus-a-ncm/" data-compare|href="https://x.test/cs/majordomus-vs-ncm/" data-compare|' "$F/site/public/cs/index.html"
expect_fail "cs: the hero's comparison link reaches /cs/majordomus-vs-ncm/, not the comparison written in cs, /majordomus-a-ncm/" "a Czech hero that links the English comparison's copy"
fresh; sed -i.bak 's| data-compare="ncm"||' "$F/site/public/index.html"
expect_fail "en: the hero links no comparison \(data-compare\)" "a hero without a comparison link"

# --- the use case without the generated panel: a story no data carries
fresh; rm "$F/site/data/generated/handover-panel.json"
expect_fail "handover-panel.json missing" "no generated panel data"

# --- neither the panel nor the use case: no story to hold
fresh; rm "$F/site/data/generated/handover-panel.json"; printf '%s\n' '{"use_cases":[{"id":"a"}]}' > "$F/site/data/generated/catalogue.json"
expect_ok "a tree with no story"
echo "    the homepage opens the recorded handover in both languages; 17 ways it does not are each refused"
