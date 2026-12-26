# majordomus-covers: none
# The homepage's provider figure says what it counts, and every provider it names is a name a
# visitor can recognise (I3765). The hero figure that counts providers carries a label declared in
# site/data/marketing.toml [providers] figure, which does not call every entry an AI coding tool
# (two are a convention and a worker with none), and links /features/, which lists every provider
# the product model names. share/providers.yaml titles no provider by its bare id, bb included,
# and scripts/ci/homepage-check `providers` refuses one that is, exercised against a tree this case
# builds, while still refusing a provider named on one side only.
. "$ROOT/test/lib.sh"
CHECK="$ROOT/scripts/ci/homepage-check"
[ -x "$CHECK" ] || { echo "    scripts/ci/homepage-check is missing or not executable"; exit 1; }

F="$PWD/fixture"
fresh() { # <providers json> <chips html>
  rm -rf "$F"; mkdir -p "$F/site/data/registry" "$F/site/data/generated" "$F/site/public" "$F/docs/generated"
  printf 'order = ["hero"]\n' > "$F/site/data/homepage.toml"
  printf '[indexing]\nunlisted = []\n' > "$F/site/data/nav.toml"
  printf '{"features":[],"providers":%s,"evidence":{"available":false,"claims":{}}}\n' "$1" > "$F/site/data/registry/product.json"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  printf '%s\n' '{"status_order":["guaranteed"],"claims":[]}' > "$F/site/data/generated/capabilities.json"
  printf '%s\n' '{"states":{"guaranteed":"neutral","unknown":"neutral"}}' > "$F/site/data/registry/design.json"
  printf '%s\n' '{"install_command":"i","next_command":"n","verify_command":"v"}' > "$F/site/data/registry/distribution.json"
  printf '%s\n' '{"registry":{"builtin":[]}}' > "$F/site/data/registry/registry.json"
  printf '<html><head><title>home</title></head><body><main><section id="hero"><dl><dd data-providers>%s</dd></dl></section></main></body></html>\n' "$2" > "$F/site/public/index.html"
  printf '<?xml version="1.0"?><urlset><url><loc>https://x.test/</loc></url></urlset>\n' > "$F/site/public/sitemap.xml"
}
run() { rc=0; MJ_ROOT="$F" "$CHECK" --only providers > out.txt 2>&1 || rc=$?; }
expect() { grep -qE "$1" out.txt || { echo "    $2: no line matching '$1'"; cat out.txt; exit 1; }; }

GOOD='[{"id":"bb","title":"bb, the getbb.app agent orchestrator"},{"id":"codex","title":"Codex"}]'
CHIPS='<span>bb, the getbb.app agent orchestrator</span><span>Codex</span>'

# --- every provider titled by what it is, named on both sides: OK
fresh "$GOOD" "$CHIPS"; run
expect '^OK   providers +the homepage names every worker tool the product model does \(2' "providers with real titles"
[ "$rc" = 0 ] || { echo "    a clean tree exited $rc"; exit 1; }

# --- negative: a provider titled by its bare id fails, naming it
fresh '[{"id":"bb","title":"bb"},{"id":"codex","title":"Codex"}]' '<span>bb</span><span>Codex</span>'; run
expect "^FAIL providers +provider 'bb' is titled by its bare id" "a provider titled by its id"
[ "$rc" = 10 ] || { echo "    a bare-id title exited $rc, not 10"; exit 1; }
fresh '[{"id":"bb","title":""},{"id":"codex","title":"Codex"}]' '<span>Codex</span>'; run
expect "^FAIL providers +provider 'bb' is titled by its bare id" "a provider with an empty title"

# --- the both-directions check still holds
fresh "$GOOD" '<span>Codex</span>'; run
expect '^FAIL providers +the product model names worker tool\(s\) the homepage does not: bb, the getbb.app agent orchestrator' "a provider the page leaves out"
fresh "$GOOD" "$CHIPS<span>Typed</span>"; run
expect '^FAIL providers +the homepage names worker tool\(s\) the product model does not: Typed' "a provider typed into the page"

# --- the declarations: no provider of share/providers.yaml is titled by its id
python3 - "$ROOT/share/providers.yaml" <<'PY' || exit 1
import sys, yaml
prov = (yaml.safe_load(open(sys.argv[1], encoding="utf-8")) or {}).get("providers") or {}
bare = [pid for pid, p in prov.items() if not str((p or {}).get("title") or "").strip()
        or str(p.get("title")).strip() == pid]
if bare:
    print("    share/providers.yaml titles provider(s) by their bare id: " + ", ".join(bare)); sys.exit(1)
if "orchestrator" not in str(prov.get("bb", {}).get("title", "")):
    print("    share/providers.yaml does not say what bb is in its title"); sys.exit(1)
PY

# --- the template: the figure's label is declared, says what it counts, and links the provider list
T="$ROOT/site/templates/index.html"
grep -q '"l": m.providers.figure, "v": model.telemetry.providers, "h": "/features/"' "$T" \
  || { echo "    the hero figure counting providers does not carry marketing.toml [providers] figure and link /features/"; exit 1; }
label="$(python3 -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["providers"].get("figure", ""))' "$ROOT/site/data/marketing.toml")"
[ -n "$label" ] || { echo "    marketing.toml [providers] declares no figure label"; exit 1; }
! printf '%s\n' "$label" | grep -qi 'coding tools' || { echo "    the label still calls every provider a coding tool: $label"; exit 1; }
grep -q 'for p in model.providers' "$ROOT/site/templates/features-section.html" \
  || { echo "    /features/ no longer lists the product model's providers"; exit 1; }

echo "    providers: the figure says what it counts and links the list; no provider is titled by its id"
