# majordomus-covers: none
# The Czech copy says what the English says, in one vocabulary (I3753). This first slice holds
# site/i18n/cs/guide.json, the style guide scripts/site-translate hands every Czech translation:
# it names one rendering for each of the five terms the 2026-10-20 audit found rendered two ways
# (contract, worker, surface, domain, intent), it no longer fixes the doubled noun phrase
# "řídicí dozorová vrstva" for supervisory control layer, and it says that command names stay
# verbatim. The judge runs on the committed guide and on planted copies, so a guide that drops
# one of the five terms, keeps the doubled phrase or loses the verbatim rule fails, naming it.
. "$ROOT/test/lib.sh"
GUIDE="$ROOT/site/i18n/cs/guide.json"
[ -f "$GUIDE" ] || { echo "    site/i18n/cs/guide.json is missing"; exit 1; }

judge() { # <guide.json> — prints one line per fault, exits 1 when there is one
  python3 - "$1" <<'PY'
import json, sys
g = json.load(open(sys.argv[1], encoding="utf-8"))
gl = g.get("glossary") or {}
faults = []
for term in ("contract", "worker", "surface", "domain", "intent"):
    if not str(gl.get(term) or "").strip():
        faults.append(f"the glossary names no rendering for '{term}'")
scl = str(gl.get("supervisory control layer") or "")
if not scl.strip():
    faults.append("the glossary names no rendering for 'supervisory control layer'")
elif "řídicí dozorová" in scl:
    faults.append(f"'supervisory control layer' is still the doubled noun phrase '{scl}'")
if "verbatim" not in str(g.get("instructions") or "") or "Command names" not in str(g.get("instructions") or ""):
    faults.append("the instructions do not say that command names stay verbatim")
for f in faults:
    print(f)
sys.exit(1 if faults else 0)
PY
}

# --- the committed guide passes
out="$(judge "$GUIDE")" || { echo "    site/i18n/cs/guide.json:"; printf '      %s\n' "$out"; exit 1; }

# --- negative: a guide missing one of the five terms fails, naming the term
for term in contract worker surface domain intent; do
  python3 - "$GUIDE" "$term" > planted.json <<'PY'
import json, sys
g = json.load(open(sys.argv[1], encoding="utf-8"))
g["glossary"].pop(sys.argv[2], None)
print(json.dumps(g, ensure_ascii=False))
PY
  if out="$(judge planted.json)"; then echo "    a guide without '$term' passed"; exit 1; fi
  printf '%s\n' "$out" | grep -q "no rendering for '$term'" \
    || { echo "    a guide without '$term' failed without naming it: $out"; exit 1; }
done

# --- negative: the doubled noun phrase planted back fails
python3 - "$GUIDE" > planted.json <<'PY'
import json, sys
g = json.load(open(sys.argv[1], encoding="utf-8"))
g["glossary"]["supervisory control layer"] = "řídicí dozorová vrstva"
print(json.dumps(g, ensure_ascii=False))
PY
if out="$(judge planted.json)"; then echo "    the doubled noun phrase passed"; exit 1; fi
printf '%s\n' "$out" | grep -q 'doubled noun phrase' || { echo "    the doubled phrase failed for another reason: $out"; exit 1; }

# --- negative: a guide whose instructions lose the verbatim rule fails
python3 - "$GUIDE" > planted.json <<'PY'
import json, sys
g = json.load(open(sys.argv[1], encoding="utf-8"))
g["instructions"] = "Natural Czech."
print(json.dumps(g, ensure_ascii=False))
PY
if out="$(judge planted.json)"; then echo "    a guide without the verbatim rule passed"; exit 1; fi

echo "    cs guide: one rendering for contract, worker, surface, domain and intent; no doubled phrase; command names verbatim"
