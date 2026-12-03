# majordomus-covers: usecase
# An auditor sees what the agents did (I4949).
#
# On 2026-12-01 the owner asked for the evidence Majordomus keeps about the work of AI agents
# to be shown to the people who must answer for it: a reviewer, an auditor, whoever is
# responsible for how a team uses AI. Two artefacts carry it. The use case
# show-an-auditor-what-the-agents-did runs the real tool through a claimed scope, a refused
# stray file, a refused claim of done, an accepted one and the ledger read back; the article
# an-auditor-reads-what-the-agents-did (and its Czech counterpart) says what that evidence is,
# where it is kept, where it fits the EU AI Act and ISO/IEC 42001, and what Majordomus does
# not do.
#
# A page like this one is only worth what it refuses to say. What is held, in both languages:
# - it keeps its section on what Majordomus does not do, with at least three items;
# - it keeps its section on where the record lives, saying the ledger is checkout-local state
#   under .ai/local that git ignores, and linking the guarantee that states it: an independent
#   review of the first draft found the page implying the trail travels with the repository;
# - every guarantee it links is a claim of docs/CLAIMS.yaml, guaranteed or advisory, whose test
#   exists in this tree, and both languages link the same guarantees;
# - it names Article 11 with Annex IV, Article 17 and ISO/IEC 42001, and keeps the paragraph
#   saying Article 12 and Article 14 are requirements on a deployed system and do not fit;
# - it names no year other than the Regulation's own number: the page cites articles, not the
#   Act's application schedule, which has been under revision.
# Each of those is refused on a mutated copy, naming what went missing. Then the real pages
# pass, and the use case they link runs against this tree's own tool and passes.
. "$ROOT/test/lib.sh"

EN="$ROOT/site/content-src/an-auditor-reads-what-the-agents-did.md"
CS="$ROOT/site/content-src/auditor-cte-co-agenti-udelali.md"
CLAIMS="$ROOT/docs/CLAIMS.yaml"

# judge EN CS CLAIMS: exit 0 and one OK line when both pages hold, else exit 1 and one FAIL
# line per finding
judge() {
  python3 -I - "$ROOT" "$1" "$2" "$3" <<'PY'
import os, re, sys
root, en, cs, claims_file = sys.argv[1:5]
claims, cur, inside = {}, None, False
for line in open(claims_file, encoding="utf-8"):
    if re.match(r"^claims:\s*$", line):
        inside = True; continue
    if inside and re.match(r"^\S", line):
        inside = False
    if not inside:
        continue
    m = re.match(r"^  - id: (\S+)\s*$", line)
    if m:
        cur = m.group(1); claims[cur] = {}; continue
    m = re.match(r"^    (test|status): (\S+)\s*$", line)
    if m and cur:
        claims[cur][m.group(1)] = m.group(2)
want = {
    en: {"not": "## What it does not do", "lives": "## Where the record lives",
         "unfit": "do not fit", "deployed": "deploy",
         "cite": ["Article 11", "Annex IV", "Article 17", "ISO/IEC 42001"], "art": "Article"},
    cs: {"not": "## Co nedělá", "lives": "## Kde záznam leží",
         "unfit": "nesedí", "deployed": "nasad",
         "cite": ["Článek 11", "přílohou IV", "Článek 17", "ISO/IEC 42001"], "art": "[Čč]lánek"},
}
fails, linked, usecases = [], {}, {}
for page, w in want.items():
    name = os.path.basename(page)
    body = open(page, encoding="utf-8").read().split("+++", 2)[2]
    lines = body.splitlines()
    def section(head):
        if head not in lines:
            return None
        out = []
        for l in lines[lines.index(head) + 1:]:
            if l.startswith("## "):
                break
            out.append(l)
        return "\n".join(out)
    nots = section(w["not"])
    if nots is None:
        fails.append(f"{name} has no section '{w['not']}': the page must say what Majordomus does not do")
    elif len(re.findall(r"^- \*\*", nots, re.M)) < 3:
        fails.append(f"{name} says too little under '{w['not']}': fewer than three items")
    lives = section(w["lives"])
    if lives is None:
        fails.append(f"{name} has no section '{w['lives']}': the page must say the trail is checkout-local")
    elif ".ai/local/" not in lives or "(@/guarantees/local-state-ignored.md)" not in lives:
        fails.append(f"{name} no longer says, under '{w['lives']}', that the ledger lives under .ai/local and git ignores it")
    for c in w["cite"]:
        if c not in body:
            fails.append(f"{name} does not cite {c}")
    paras = [p for p in body.split("\n\n") if w["unfit"] in p]
    if not any(re.search(w["art"] + r" 12", p) and re.search(w["art"] + r" 14", p) and w["deployed"] in p for p in paras):
        fails.append(f"{name} lost the paragraph saying Article 12 and Article 14 concern a deployed system and do not fit")
    m = re.search(r"(?<![\d/])20[2-3]\d(?![\d/])", body)
    if m:
        fails.append(f"{name} names the year {m.group(0)}: the page cites articles, not the Act's schedule")
    anchors = re.findall(r"\(@/guarantees/", body)
    ids = re.findall(r"\(@/guarantees/([^)#]+)\.md(?:#[^)]*)?\)", body)
    if len(anchors) != len(ids):
        fails.append(f"{name} has a guarantee link this check cannot read")
    if not ids:
        fails.append(f"{name} names no guarantee")
    linked[name] = set(ids)
    for g in ids:
        c = claims.get(g)
        if c is None:
            fails.append(f"{name} names the guarantee {g}, which is no claim of docs/CLAIMS.yaml")
        elif c.get("status") not in ("guaranteed", "advisory"):
            fails.append(f"{name} names the guarantee {g}, whose claim is {c.get('status')}, not guaranteed or advisory")
        elif not c.get("test") or not os.path.exists(os.path.join(root, c["test"])):
            fails.append(f"{name} names the guarantee {g}, whose proving test ({c.get('test')}) is not in this tree")
    usecases[name] = set(re.findall(r"\(@/use-cases/([a-z0-9-]+)\.md\)", body))
a, b = (linked[os.path.basename(p)] for p in (en, cs))
if a != b:
    fails.append(f"the two languages link different guarantees: only in English {sorted(a - b)}, only in Czech {sorted(b - a)}")
u = set().union(*usecases.values())
if len(u) != 1 or any(len(v) != 1 for v in usecases.values()):
    fails.append(f"the pages must link one and the same use case, and link {sorted(u)}")
for f in fails:
    print("FAIL governance " + f)
if fails:
    sys.exit(1)
print(f"OK   governance both pages keep what they must not lose; {len(a)} guarantee(s), each a claim whose test is in this tree; use case {u.pop()}")
PY
}

# mutate SRC DST PYTHON: DST is SRC's text after the Python statement rewrites `s`; refuses a
# mutation that changes nothing, so a target that drifted out of the page cannot pass silently
mutate() {
  python3 -I -c 'import re, sys
s = open(sys.argv[1], encoding="utf-8").read(); before = s
exec(sys.argv[3])
if s == before: sys.exit("the mutation changed nothing: " + sys.argv[3])
open(sys.argv[2], "w", encoding="utf-8").write(s)' "$1" "$2" "$3"
}

# --- the real pages hold
expect_exit 0 judge "$EN" "$CS" "$CLAIMS" || exit 1
expect_grep '^OK   governance both pages keep what they must not lose; [0-9]+ guarantee\(s\), .*use case show-an-auditor-what-the-agents-did$' || exit 1
UC="$(sed -n 's/.*use case \([a-z0-9-]*\)$/\1/p' <<<"$LAST_OUT")"

# --- the section on what it does not do, in either language, and its items
mutate "$EN" en.md 's = s.replace("## What it does not do", "## Further reading")'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep "FAIL governance en\.md has no section '## What it does not do'" || exit 1
mutate "$CS" cs.md 's = s.replace("## Co nedělá", "## Dále")'
expect_exit 1 judge "$EN" cs.md "$CLAIMS" || exit 1
expect_grep "FAIL governance cs\.md has no section '## Co nedělá'" || exit 1
mutate "$EN" en.md 's = re.sub(r"(## What it does not do\n\n)(- \*\*[^\n]*\n){2}", r"\1", s)'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep "FAIL governance en\.md says too little under '## What it does not do'" || exit 1

# --- where the record lives: the section, and what it must say
mutate "$EN" en.md 's = s.replace("## Where the record lives", "## Storage")'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep "FAIL governance en\.md has no section '## Where the record lives'" || exit 1
mutate "$CS" cs.md 's = s.replace("([lokální stav](@/guarantees/local-state-ignored.md))", "")'
expect_exit 1 judge "$EN" cs.md "$CLAIMS" || exit 1
expect_grep "FAIL governance cs\.md no longer says, under '## Kde záznam leží', that the ledger lives under \.ai/local" || exit 1

# --- a guarantee that is no claim, whose claim is not in force, or whose test is gone
mutate "$EN" en.md 's = s.replace("(@/guarantees/scoped-task.md)", "(@/guarantees/no-such-guarantee.md)", 1)'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance en\.md names the guarantee no-such-guarantee, which is no claim' || exit 1
mutate "$EN" en.md 's = s.replace("(@/guarantees/scoped-task.md)", "(@/guarantees/guaranteed.md)", 1)'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance en\.md names the guarantee guaranteed, which is no claim' || exit 1
mutate "$CLAIMS" claims.yaml 's = re.sub(r"(  - id: scoped-task\n(?:    [^\n]*\n)*?    status: )guaranteed", r"\1planned", s, count=1)'
expect_exit 1 judge "$EN" "$CS" claims.yaml || exit 1
expect_grep 'FAIL governance an-auditor-reads-what-the-agents-did\.md names the guarantee scoped-task, whose claim is planned' || exit 1
mutate "$CLAIMS" claims.yaml 's = re.sub(r"(  - id: scoped-task\n(?:    [^\n]*\n)*?    test: )\S+", r"\1test/cases/0_gone.sh", s, count=1)'
expect_exit 1 judge "$EN" "$CS" claims.yaml || exit 1
expect_grep 'FAIL governance an-auditor-reads-what-the-agents-did\.md names the guarantee scoped-task, whose proving test \(test/cases/0_gone\.sh\) is not in this tree' || exit 1
mutate "$EN" en.md 's = s.replace("(@/guarantees/scoped-task.md)", "(@/guarantees/scoped-task.md#why)", 1)'
expect_exit 0 judge en.md "$CS" "$CLAIMS" || exit 1

# --- the two languages link the same guarantees and the same use case
mutate "$CS" cs.md 's = s.replace(" ([přiřazení záznamu](@/guarantees/record-attribution.md))", "")'
expect_exit 1 judge "$EN" cs.md "$CLAIMS" || exit 1
expect_grep "FAIL governance the two languages link different guarantees: only in English \['record-attribution'\]" || exit 1
mutate "$EN" en.md 's = s.replace("(@/use-cases/show-an-auditor-what-the-agents-did.md)", "(@/use-cases/catch-an-agent-that-says-it-is-done.md)")'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance the pages must link one and the same use case' || exit 1

# --- the articles the evidence supports, and the paragraph on the two that do not fit
mutate "$EN" en.md 's = s.replace("Article 17", "Article 99")'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance en\.md does not cite Article 17' || exit 1
mutate "$EN" en.md 's = re.sub(r"\n\nTwo articles are often cited here[^\n]*", "", s)'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance en\.md lost the paragraph saying Article 12 and Article 14' || exit 1
mutate "$CS" cs.md 's = re.sub(r"(Dva články se tu často citují a nesedí\.[^\n]*)", lambda m: m.group(1).replace("nasad", "postav"), s)'
expect_exit 1 judge "$EN" cs.md "$CLAIMS" || exit 1
expect_grep 'FAIL governance cs\.md lost the paragraph saying Article 12 and Article 14' || exit 1

# --- a year of the Act's schedule is refused, in either language and any spelling
mutate "$EN" en.md 's = s.replace("This page cites articles, not dates", "High-risk duties apply from 2 December 2027; this page cites articles")'
expect_exit 1 judge en.md "$CS" "$CLAIMS" || exit 1
expect_grep 'FAIL governance en\.md names the year 2027' || exit 1
mutate "$CS" cs.md 's = s.replace("Tato stránka cituje články, ne termíny", "Platí od 2. srpna 2026; tato stránka cituje články")'
expect_exit 1 judge "$EN" cs.md "$CLAIMS" || exit 1
expect_grep 'FAIL governance cs\.md names the year 2026' || exit 1

# --- the use case the pages link runs against this tree's own tool, and passes every step
STEPS="$(awk '/^```yaml$/{y=1;next} /^```$/{y=0} y && /^  - id: /{n++} END{print n+0}' "$ROOT/.ai/repo/use-cases/$UC.md")"
[ "$STEPS" -gt 0 ] || { echo "    the use case $UC declares no step"; exit 1; }
expect_exit 0 "$MJ" usecase run "$UC" --repo "$ROOT" || exit 1
expect_grep "^$UC +pass +$STEPS step" || exit 1
