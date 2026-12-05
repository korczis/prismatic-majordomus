# majordomus-covers: none
# majordomus-negative: rules
# Every language of the site is derived from the English build and a translation memory.
#
# ADR 0218: the copy of a page under /<lang>/ is the English page with each segment the memory
# knows replaced, its internal links pointed at that language, its language and canonical URL
# declared, and the language switch pointed at each copy. A translation is admitted only with
# the placeholders of its English, and a segment the memory does not know stays English and
# is listed as missing. Each of those is asserted here over a two-page fixture site, built
# by the shipped pass; nothing in the repository is written.
. "$ROOT/test/lib.sh"
PASS="$ROOT/scripts/lib/site-i18n.mjs"
[ -f "$PASS" ] || { echo "    scripts/lib/site-i18n.mjs is missing"; exit 1; }

SITE="$PWD/site"
mkdir -p "$SITE/public/guide" "$SITE/i18n/cs/memory"
printf '{"schema":"site-languages/v1","source":"en","languages":["en","cs"],"names":{"en":"English","cs":"Czech"}}\n' \
  > "$SITE/i18n/languages.json"
page() {
  cat <<HTML
<!doctype html>
<html lang="en"><head><title>Getting started</title>
<link rel="canonical" href="https://example.test$1"></head>
<body><nav translate="no"><a href="https://example.test$1" data-i18n-keep data-i18n-current data-i18n-lang="en">en</a><a href="https://example.test$1" data-i18n-keep data-i18n-current data-i18n-lang="cs">cs</a></nav>
<div data-i18n-notice hidden><p>Translated automatically.</p></div>
<main><h1>Getting started</h1>
<p>Read <a href="https://example.test/guide/">the guide</a> before you run <code>majordomus init</code>.</p>
<p>An untranslated sentence.</p>
<p>3 of 5 milestones done, I3091 stays.</p>
<pre><code>Code is never translated.</code></pre>
<p><a href="https://example.test/releases/latest.json">Release metadata</a></p></main></body></html>
HTML
}
page / > "$SITE/public/index.html"
page /guide/ > "$SITE/public/guide/index.html"
# a Zola alias, which carries no words and only a target
mkdir -p "$SITE/public/old"
printf '<!doctype html>\n<meta charset="utf-8">\n<title>Redirect</title>\n<meta http-equiv="refresh" content="0; url=https://example.test/guide/">\n' \
  > "$SITE/public/old/index.html"
printf '<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n  <url><loc>https://example.test/</loc></url>\n  <url><loc>https://example.test/guide/</loc></url>\n</urlset>\n' \
  > "$SITE/public/sitemap.xml"

# The memory, keyed as the pass keys it: a good translation, and one that drops a placeholder.
node --input-type=module - "$PASS" "$SITE/i18n/cs/memory" <<'JS' || { echo "    the memory could not be written"; exit 1; }
const [pass, dir] = process.argv.slice(2);
const { keyOf, saveMemory } = await import(pass);
const entries = [
  ['Getting started', 'Začínáme'],
  ['Read <t1>the guide</t1> before you run <t2/>.', 'Než spustíte <t2/>, přečtěte si <t1>návod</t1>.'],
  ['Release metadata', 'Metadata vydání'],
  ['Translated automatically.', 'Přeloženo automaticky.'],
  // a count is a slot: the memory holds the template, and the page's own numbers fill it
  ['<n1/> of <n2/> milestones done, I3091 stays.', '<n1/> z <n2/> milníků hotovo, I3091 zůstává.'],
  // a translation that lost its code placeholder: refused, the English stays
  ['An untranslated sentence.', 'Nepřeložená věta <t9/>.'],
];
saveMemory(dir, new Map(entries.map(([en, cs]) => [keyOf(en), { k: keyOf(en), en, cs }])));
JS

out="$(node "$PASS" build "$SITE/public" "$SITE/i18n" https://example.test "$PWD/missing.json")" \
  || { echo "    the pass failed: $out"; exit 1; }
CS="$SITE/public/cs/index.html"
[ -s "$CS" ] && [ -s "$SITE/public/cs/guide/index.html" ] || { echo "    no Czech copy of every page"; exit 1; }
grep -q '<html lang="cs">' "$CS" || { echo "    the Czech copy does not declare its language"; exit 1; }
grep -q '<title>Začínáme</title>' "$CS" || { echo "    the title was not translated"; exit 1; }
grep -q 'Než spustíte <code>majordomus init</code>, přečtěte si <a href="https://example.test/cs/guide/">návod</a>.' "$CS" \
  || { echo "    the placeholders were not restored, or the link was not pointed at the Czech copy"; exit 1; }
grep -q '<p>An untranslated sentence.</p>' "$CS" \
  || { echo "    a translation that dropped a placeholder was admitted"; exit 1; }
grep -q 'Code is never translated.' "$CS" || { echo "    code was touched"; exit 1; }
grep -q '<p>3 z 5 milníků hotovo, I3091 zůstává.</p>' "$CS" \
  || { echo "    a sentence with counts was not translated from its template, or its numbers were lost"; exit 1; }
grep -q 'href="https://example.test/releases/latest.json">Metadata vydání' "$CS" \
  || { echo "    a link to a file that is not a page was rewritten"; exit 1; }
grep -q '<link rel="canonical" href="https://example.test/cs/">' "$CS" \
  || { echo "    the Czech copy is not its own canonical URL"; exit 1; }
grep -q 'hreflang="cs" href="https://example.test/cs/"' "$SITE/public/index.html" \
  || { echo    "    the English page has no alternate naming its Czech copy"; exit 1; }
grep -q 'href="https://example.test/cs/" data-i18n-keep data-i18n-current data-i18n-lang="cs" aria-current="true"' "$CS" \
  || { echo "    the switch does not point at the Czech copy and mark it current"; exit 1; }
grep -q 'href="https://example.test/" data-i18n-keep data-i18n-current data-i18n-lang="en">' "$CS" \
  || { echo "    the switch does not lead back to the English original"; exit 1; }
grep -q '<div data-i18n-notice><p>Přeloženo automaticky.</p>' "$CS" \
  || { echo "    the translation notice is not revealed on the Czech copy"; exit 1; }
grep -q '<div data-i18n-notice hidden>' "$SITE/public/index.html" \
  || { echo "    the translation notice is shown on the English original"; exit 1; }
jq -e '.cs | map(.en) | index("An untranslated sentence.") != null' "$PWD/missing.json" >/dev/null \
  || { echo "    the refused segment is not listed as missing"; exit 1; }
jq -e '.languages.cs.translated > 0 and .languages.cs.coverage < 100' "$SITE/public/cs/i18n.json" >/dev/null \
  || { echo "    the coverage is not published"; exit 1; }

grep -q '<title>Redirect</title>' "$SITE/public/cs/old/index.html" \
  && grep -q 'url=https://example.test/cs/guide/' "$SITE/public/cs/old/index.html" \
  || { echo "    an alias is not carried as a redirect to its target's copy"; exit 1; }
grep -q '<loc>https://example.test/cs/guide/</loc>' "$SITE/public/sitemap.xml" \
  || { echo "    the sitemap does not list the Czech copy"; exit 1; }
grep -q 'hreflang="cs" href="https://example.test/cs/guide/"' "$SITE/public/sitemap.xml" \
  || { echo "    the sitemap does not name the copies as alternates"; exit 1; }

# A second build over the same input writes the same bytes.
cp -R "$SITE/public" "$PWD/before"
node "$PASS" build "$SITE/public" "$SITE/i18n" https://example.test "$PWD/missing.json" >/dev/null
diff -r "$PWD/before" "$SITE/public" >/dev/null || { echo "    a second pass changed the site"; exit 1; }

# A memory edit says which pages each changed key reaches, and one that reaches none is refused
# (I3092). On 2026-10-20 the Czech of the bar's toggle went onto the key of the plain sentence,
# which no bar carries; the memory took it and the bar stayed English. Here: an edit changes a
# translation every page reads and adds one for a sentence no page carries.
node --input-type=module - "$PASS" "$PWD/reach.json" <<'JS' || exit 1
const [pass, file] = process.argv.slice(2);
const { keyOf } = await import(pass);
const keys = JSON.parse((await import('node:fs')).readFileSync(file, 'utf8')).keys;
const r = keys[keyOf('Getting started')];
if (!r || r.pages !== 2) { console.log(`    reach.json does not count the title on both pages: ${JSON.stringify(r)}`); process.exit(1); }
JS
cp -R "$SITE/i18n/cs/memory" "$PWD/memory-before"
cp -R "$SITE/i18n/cs/memory" "$PWD/memory-after"
node --input-type=module - "$PASS" "$PWD/memory-after" <<'JS' || exit 1
const [pass, dir] = process.argv.slice(2);
const { keyOf, loadMemory, saveMemory } = await import(pass);
const m = loadMemory(dir);
m.set(keyOf('Getting started'), { k: keyOf('Getting started'), en: 'Getting started', cs: 'Jak začít' });
m.set(keyOf('How it works'), { k: keyOf('How it works'), en: 'How it works', cs: 'Princip' });
saveMemory(dir, m);
JS
rc=0; out="$(node "$PASS" reach "$PWD/reach.json" "$PWD/memory-after" "$PWD/memory-before" cs)" || rc=$?
[ "$rc" = 10 ] || { echo "    an edit with a key no page carries exited $rc, not 10: $out"; exit 1; }
printf '%s\n' "$out" | grep -q 'reaches no page: no English page carries "How it works"' \
  || { echo "    the unreachable key is not named: $out"; exit 1; }
printf '%s\n' "$out" | grep -q 'reaches 2 page(s): / /guide/  "Getting started"' \
  || { echo    "    the reachable key does not list its pages: $out"; exit 1; }
# the same edit without the stray key passes
node --input-type=module - "$PASS" "$PWD/memory-after" <<'JS' || exit 1
const [pass, dir] = process.argv.slice(2);
const { keyOf, loadMemory, saveMemory } = await import(pass);
const m = loadMemory(dir);
m.delete(keyOf('How it works'));
saveMemory(dir, m);
JS
node "$PASS" reach "$PWD/reach.json" "$PWD/memory-after" "$PWD/memory-before" cs >/dev/null \
  || { echo "    an edit whose every key reaches a page was refused"; exit 1; }

# A link marked data-i18n-authored follows the page it names to the page written in this
# language, where that page names one among its alternates (I5085): the Czech homepage's
# comparison reaches the Czech article's copy under /cs/, carried as written, while an unmarked
# link to the same page still reaches that page's own copy.
A="$PWD/authored"
mkdir -p "$A/public/compare" "$A/public/srovnani" "$A/i18n/cs/memory"
cp "$SITE/i18n/languages.json" "$A/i18n/languages.json"
printf '<!doctype html>\n<html lang="en"><head><title>Home</title><link rel="canonical" href="https://example.test/"></head><body><main><p><a href="https://example.test/compare/" data-i18n-authored>Compare</a> <a href="https://example.test/compare/">Compare, plain</a> <a href="https://example.test/compare/#top" data-i18n-authored>Compare, top</a></p></main></body></html>\n' \
  > "$A/public/index.html"
printf '<!doctype html>\n<html lang="en"><head><title>Compare</title><link rel="canonical" href="https://example.test/compare/">\n<link rel="alternate" hreflang="en" href="https://example.test/compare/">\n<link rel="alternate" hreflang="cs" href="https://example.test/srovnani/"></head><body><main><p>English.</p></main></body></html>\n' \
  > "$A/public/compare/index.html"
printf '<!doctype html>\n<html lang="cs"><head><title>Srovnání</title><link rel="canonical" href="https://example.test/srovnani/">\n<link rel="alternate" hreflang="cs" href="https://example.test/srovnani/">\n<link rel="alternate" hreflang="en" href="https://example.test/compare/"></head><body><main><p>Česky.</p></main></body></html>\n' \
  > "$A/public/srovnani/index.html"
printf '<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"></urlset>\n' > "$A/public/sitemap.xml"
out="$(node "$PASS" build "$A/public" "$A/i18n" https://example.test "$PWD/missing-authored.json")" \
  || { echo "    the pass failed over the authored fixture: $out"; exit 1; }
grep -q '<a href="https://example.test/cs/srovnani/" data-i18n-authored>Compare</a>' "$A/public/cs/index.html" \
  || { echo "    a link marked data-i18n-authored does not reach the page written in Czech"; exit 1; }
grep -q '<a href="https://example.test/cs/compare/">Compare, plain</a>' "$A/public/cs/index.html" \
  || { echo "    an unmarked link no longer reaches the copy of the page it names"; exit 1; }
grep -q '<a href="https://example.test/cs/srovnani/#top" data-i18n-authored>' "$A/public/cs/index.html" \
  || { echo "    a marked link lost its fragment on the way to the page written in Czech"; exit 1; }
grep -q '<p>Česky.</p>' "$A/public/cs/srovnani/index.html" \
  || { echo "    the page written in Czech is not carried as written under /cs/"; exit 1; }
