# majordomus-covers: none
# The README and the launch page say only what master does about model invocation and
# expedited landings (I3117; docs/CLAIMS.yaml claim readme-claims-bound).
#
# Two parts of the product ask a model, each run by name: scripts/advisor-consult, the optional
# advisor consult of `majordomus reasoning`, carries a recorded question to advisor CLIs and model
# APIs (scripts/lib/advisors), and `majordomus economics run` drives live sessions of a coding
# agent (apps/majordomus-cli/src/economics/runner.rs). So README.md, docs/LAUNCH.md, the
# homepage and manifesto data, docs/CONCEPTS.md and the site page the-bet-on-a-layer may not say,
# unqualified, that the product never invokes or calls a model; the first two must name each part
# while it exists; and the launch page must call an expedited landing an override on the
# owner's recorded word, naming the rule that governs it, while that rule exists. The judge runs
# on the committed pages and on planted copies, so each sentence fails the case when it stops
# being what master does.
. "$ROOT/test/lib.sh"

judge() { # <root> — one line per fault; exit 1 when there is one
  python3 - "$1" <<'PY'
import os, re, sys
root = sys.argv[1]
faults = []
def text(rel):
    p = os.path.join(root, rel)
    if not os.path.exists(p):
        faults.append(f"{rel} is missing")
        return ""
    return re.sub(r"\s+", " ", open(p, encoding="utf-8").read())
readme, launch = text("README.md"), text("docs/LAUNCH.md")
never = re.compile(r"never (?:invokes|calls) (?:a model|one)\b|it never invokes one|"
                   r"never invokes a model|never calls a model", re.I)
consult = os.path.exists(os.path.join(root, "scripts", "advisor-consult"))
adapters = os.path.join(root, "scripts", "lib", "advisors")
model_adapter = os.path.isdir(adapters) and any(
    re.search(r"api\.(?:anthropic|openai)\.com|codex|gemini|ollama", open(os.path.join(adapters, f), encoding="utf-8").read())
    for f in os.listdir(adapters) if f.endswith(".mjs") and not f.endswith(".test.mjs"))
runner = os.path.join(root, "apps", "majordomus-cli", "src", "economics", "runner.rs")
measures = os.path.exists(runner)
for rel, body in (("README.md", readme), ("docs/LAUNCH.md", launch)):
    m = never.search(body)
    if m:
        faults.append(f"{rel} says {m.group(0)!r}, and master asks one through scripts/advisor-consult or majordomus economics run")
    if consult and model_adapter and "scripts/advisor-consult" not in body:
        faults.append(f"{rel} does not name scripts/advisor-consult, which asks a model")
    if not consult and "scripts/advisor-consult" in body:
        faults.append(f"{rel} names scripts/advisor-consult, which master no longer carries")
    if measures and "majordomus economics run" not in body:
        faults.append(f"{rel} does not name majordomus economics run, which drives live agent sessions")
    if not measures and "majordomus economics run" in body:
        faults.append(f"{rel} names majordomus economics run, whose runner master no longer carries")
for rel in ("docs/CONCEPTS.md", "site/data/marketing.toml", "site/data/manifesto.toml",
            "site/content-src/the-bet-on-a-layer.md"):
    m = never.search(text(rel))
    if m:
        faults.append(f"{rel} says {m.group(0)!r}, and master asks one through scripts/advisor-consult or majordomus economics run")
rule = "project.an-expedited-landing-is-the-owners-word"
rule_file = os.path.join(root, ".ai", "repo", "rules", "project", "an-expedited-landing-is-the-owners-word.v1.md")
if not re.search(r"expedited landing[^.]*\boverride\b[^.]*owner's recorded word", launch):
    faults.append("docs/LAUNCH.md does not call an expedited landing an override on the owner's recorded word")
elif rule not in launch:
    faults.append(f"docs/LAUNCH.md does not name {rule}")
elif not os.path.exists(rule_file):
    faults.append(f"docs/LAUNCH.md names {rule}, which master does not carry")
for f in faults:
    print(f)
sys.exit(1 if faults else 0)
PY
}

# --- the committed pages pass
out="$(judge "$ROOT")" || { printf '    %s\n' "$out"; exit 1; }

F="$PWD/fixture"
PAGES="docs/CONCEPTS.md site/data/marketing.toml site/data/manifesto.toml site/content-src/the-bet-on-a-layer.md"
fresh() {
  rm -rf "$F"; mkdir -p "$F/docs" "$F/scripts/lib/advisors" "$F/apps/majordomus-cli/src/economics" "$F/.ai/repo/rules/project" "$F/site/data" "$F/site/content-src"
  for p in $PAGES; do cp "$ROOT/$p" "$F/$p"; done
  cp "$ROOT/README.md" "$F/README.md"; cp "$ROOT/docs/LAUNCH.md" "$F/docs/LAUNCH.md"
  cp "$ROOT/apps/majordomus-cli/src/economics/runner.rs" "$F/apps/majordomus-cli/src/economics/"
  cp "$ROOT/scripts/advisor-consult" "$F/scripts/advisor-consult"
  cp "$ROOT"/scripts/lib/advisors/*.mjs "$F/scripts/lib/advisors/"
  cp "$ROOT/.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md" "$F/.ai/repo/rules/project/"
}
refused() { # <what> <regex>
  if out="$(judge "$F")"; then echo "    $1 passed"; exit 1; fi
  printf '%s\n' "$out" | grep -qE "$2" || { echo "    $1 failed for another reason: $out"; exit 1; }
}

# --- negative: the old sentence planted back in either page fails
fresh; printf '\nIt never invokes a model.\n' >> "$F/README.md"
refused "README.md saying it never invokes a model" "README.md says 'never invokes a model'"
fresh; printf '\nIt runs locally and never calls a model.\n' >> "$F/docs/LAUNCH.md"
refused "docs/LAUNCH.md saying it never calls a model" "docs/LAUNCH.md says 'never calls a model'"

# --- negative: the site or the concepts page says it again
for page in $PAGES; do
  fresh; printf '\nMajordomus never invokes a model.\n' >> "$F/$page"
  refused "$page saying it never invokes a model" "$page says 'never invokes a model'"
done

# --- negative: the sentence outlives the advisor consult it names
fresh; rm "$F/scripts/advisor-consult"
refused "a README naming an advisor consult master no longer carries" "names scripts/advisor-consult, which master no longer carries"
fresh; rm "$F/apps/majordomus-cli/src/economics/runner.rs"
refused "a README naming a measurement master no longer carries" "names majordomus economics run, whose runner master no longer carries"

# --- negative: a page leaves out a part that asks a model
for part in scripts/advisor-consult "majordomus economics run"; do for page in README.md docs/LAUNCH.md; do
  fresh; python3 - "$F/$page" "$part" <<'PY'
import re, sys
p, part = sys.argv[1:]; s = open(p, encoding="utf-8").read()
open(p, "w", encoding="utf-8").write(re.sub(r"\s+".join(map(re.escape, part.split())), "it", s))
PY
  refused "$page without $part" "$page does not name $part"
done; done

# --- negative: the expedited-landing sentence is removed, or its rule is
fresh; python3 - "$F/docs/LAUNCH.md" <<'PY'
import re, sys
p = sys.argv[1]; s = open(p, encoding="utf-8").read()
open(p, "w", encoding="utf-8").write(re.sub(r"an expedited landing past the check\s+is an override", "a landing", s))
PY
refused "a launch page without the expedited-landing override" "expedited landing an override"
fresh; rm "$F/.ai/repo/rules/project/an-expedited-landing-is-the-owners-word.v1.md"
refused "a launch page naming a rule master does not carry" "master does not carry"

echo "    readme-claims-bound: README and LAUNCH say what master does about models and expedited landings"
