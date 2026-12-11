# majordomus-covers: none
# majordomus-exclusive: builds the site into site/public of this checkout and reads the built pages
# A first-time visitor who asks "when I open Claude Code on another machine, what connects by
# itself, and how do I know it is the right node?" gets the answer from the homepage's existing
# mesh section and the existing mesh feature page, in English and in Czech (I5079).
#
# What is held, over the site scripts/site-build writes:
#
#   1  the English homepage's #mesh section links /features/mesh/#which-situation-is-yours, and
#      the Czech one /cs/features/mesh/#which-situation-is-yours, with translated link text
#   2  /features/mesh/ carries the "which situation is yours" block: a list of anchor links, one
#      per situation, each to an h3 the page carries (so it is deep-linkable and works with no
#      script), exactly the three situations below
#   3  each situation carries its check (a `majordomus ...` command in its "The check." paragraph,
#      the one it is about), a link to the docs/mesh anchor that holds its procedure, which the
#      built docs page carries, and its tests as GitHub blob links at a 40-hex commit, labelled as
#      tests and not as a passing run; a test link with a line anchor lands on the function its
#      text names, at that commit when the clone has it and in the tree otherwise
#   4  /cs/features/mesh/ carries the same anchors, its situation and procedure links are /cs/
#      routes, it links no English mesh route, and its block's heading is translated
#
# The situations are bound to their check, their procedure and their tests here, so a proof link
# moved to the wrong situation fails naming the situation, not only a missing link.
. "$ROOT/test/lib.sh"
mj_zola_ready "$ROOT" || skip "$(mj_zola_why "$ROOT")"
mj_runs python3 || skip "$(mj_runs_why python3)"
[ -d "$ROOT/node_modules/tailwindcss" ] || skip "node_modules absent"
expect_exit 0 "$ROOT/scripts/site-build"
P="$ROOT/site/public"

python3 - "$ROOT" "$P" > out.txt 2>&1 <<'PY' || { cat out.txt; exit 1; }
import os, re, subprocess, sys
root, pub = sys.argv[1], sys.argv[2]
errors = []
def bad(m): errors.append(m)
def read(rel):
    p = os.path.join(pub, rel, "index.html")
    if not os.path.exists(p):
        bad(f"the build wrote no /{rel}/"); return ""
    return open(p, encoding="utf-8").read()

BLOCK = "which-situation-is-yours"
REPO = "https://github.com/korczis/prismatic-majordomus/blob/"
# situation -> (the command its check runs, its docs/mesh anchor, a path each of its tests is under)
EXPECT = {
    "an-enrolled-machine-with-a-session-open":
        ("majordomus mesh verify", "out-of-the-box",
         ["test/cases/4654_", "apps/majordomus-cli/tests/mesh_cooperation.rs"]),
    "a-machine-nobody-has-enrolled-yet":
        ("majordomus mesh doctor", "trust",
         ["apps/majordomus-cli/tests/mesh_cooperation.rs", "apps/majordomus-cli/src/mesh/manager.rs"]),
    "a-machine-that-must-answer-with-no-session-open":
        ("majordomus mesh hub", "this-repository-s-mesh",
         ["apps/majordomus-cli/src/mesh/hub_service/tests.rs", "test/cases/4783_"]),
}

def route(href):
    """The site path of a link, with no scheme, host or leading slash."""
    return re.sub(r"^[a-z]+://[^/]+", "", href).lstrip("/")

def text(html):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", html)).strip()

# 1 the homepage's mesh section, each language
for lang, prefix in (("en", ""), ("cs", "cs/")):
    home = read(prefix.rstrip("/"))
    m = re.search(r'<section id="mesh"(.*?)</section>', home, re.S)
    if not m:
        bad(f"{lang} homepage: no #mesh section"); continue
    links = re.findall(r'<a href="([^"]*)"[^>]*>(.*?)</a>', m.group(1), re.S)
    hit = [(h, t) for h, t in links if route(h) == f"{prefix}features/mesh/#{BLOCK}"]
    if not hit:
        bad(f"{lang} homepage: #mesh links no /{prefix}features/mesh/#{BLOCK} (links: {[h for h, _ in links]})")
    elif lang == "cs" and "another machine" in text(hit[0][1]).lower():
        bad("cs homepage: the #mesh situation link's text is English")

def situations(page, lang, prefix):
    m = re.search(r'<h2 id="' + BLOCK + r'"', page)
    if not m:
        bad(f"{lang} feature page: no h2 #{BLOCK}"); return
    end = page.find("<h2", m.end())
    block = page[m.start(): end if end > 0 else len(page)]
    h2 = re.search(r"<h2[^>]*>(.*?)</h2>", block, re.S)
    if lang == "cs" and h2 and "situation is yours" in text(h2.group(1)).lower():
        bad("cs feature page: the block's heading is English")
    # the build writes a fragment link as the page's own URL plus the fragment
    ul = re.search(r"<ul>(.*?)</ul>", block, re.S)
    listed = []
    for href in re.findall(r'href="([^"]*)"', ul.group(1) if ul else ""):
        page_route, _, frag = route(href).partition("#")
        if page_route not in ("", f"{prefix}features/mesh/"):
            bad(f"{lang} feature page: the situation list links {href}, not this page's /{prefix} route")
        listed.append(frag)
    heads = re.findall(r'<h3 id="([^"]+)"', block)
    if listed != heads:
        bad(f"{lang} feature page: the list links {listed}, the block's situations are {heads}")
    if sorted(heads) != sorted(EXPECT):
        bad(f"{lang} feature page: situations {heads}, expected {sorted(EXPECT)}")
    docs = read(prefix + "docs/mesh")
    for sid in heads:
        s0 = block.find(f'<h3 id="{sid}"')
        s1 = block.find("<h3", s0 + 4)
        sec = block[s0: s1 if s1 > 0 else len(block)]
        if sid not in EXPECT: continue
        cmd, frag, tests = EXPECT[sid]
        codes = [text(c) for c in re.findall(r"<code>(.*?)</code>", sec, re.S)]
        if not any(c.startswith(cmd) for c in codes):
            bad(f"{lang} {sid}: no check command `{cmd}`")
        dl = re.findall(r'href="([^"]*/docs/mesh/#([^"]+))"', sec)
        if not dl:
            bad(f"{lang} {sid}: no link to a docs/mesh anchor")
        for href, f in dl:
            if not route(href).startswith(prefix + "docs/mesh/"):
                bad(f"{lang} {sid}: the procedure links {href}, not a /{prefix}docs/mesh/ route")
            if f != frag:
                bad(f"{lang} {sid}: the procedure is #{f}, expected #{frag}")
            if f'id="{f}"' not in docs:
                bad(f"{lang} {sid}: /{prefix}docs/mesh/ carries no #{f}")
        proofs = re.findall(r'<a [^>]*href="' + re.escape(REPO) + r'([0-9a-f]{40})/([^"#]+)(?:#L(\d+))?"[^>]*>(.*?)</a>', sec, re.S)
        if not proofs:
            bad(f"{lang} {sid}: no test link at a 40-hex commit")
        first = sec.find(REPO)
        if lang == "en" and "Tests (not a passing run)" not in text(sec[:first] if first > 0 else sec):
            bad(f"{lang} {sid}: the test links are not labelled as tests, not a passing run")
        for sha, path, line, label in proofs:
            if not any(path.startswith(t) for t in tests):
                bad(f"{lang} {sid}: test link {path} belongs to no test of this situation ({tests})")
            if not os.path.exists(os.path.join(root, path)):
                bad(f"{lang} {sid}: test link {path} names no file of the tree")
            if line and lang == "en":
                fn = "fn " + re.sub(r"[^a-z0-9]+", "_", text(label).lower()).strip("_") + "("
                have = subprocess.run(["git", "-C", root, "show", f"{sha}:{path}"], capture_output=True, text=True)
                body = have.stdout if have.returncode == 0 else open(os.path.join(root, path), encoding="utf-8").read()
                lines = body.splitlines()
                if have.returncode == 0:
                    if int(line) > len(lines) or fn not in lines[int(line) - 1]:
                        bad(f"{lang} {sid}: {path}#L{line} at {sha[:11]} is not `{fn}`")
                elif fn not in body:
                    bad(f"{lang} {sid}: {path} holds no `{fn}`")
    if lang == "cs":
        # the language switcher and the alternates name the English page on purpose; the block
        # itself must stay in Czech routes
        eng = [h for h in re.findall(r'href="([^"]+)"', block)
               if re.match(r"^(?:features|docs)/mesh/", route(h))]
        if eng:
            bad(f"cs feature page: the situations link English mesh routes {sorted(set(eng))[:4]}")

for lang, prefix in (("en", ""), ("cs", "cs/")):
    page = read(prefix + "features/mesh")
    if page: situations(page, lang, prefix)

if errors:
    print("\n".join("    " + e for e in errors)); sys.exit(1)
print("ok: homepage #mesh (en, cs) -> the three mesh situations, each with its check, procedure and tests")
PY
cat out.txt
