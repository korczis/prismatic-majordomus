# majordomus-covers: script:scripts/ci/link-check
# The external-link allowlist (I5188). A link to another origin cannot be decided offline, so
# scripts/ci/link-check refuses one — unless its URL begins with a prefix in
# scripts/ci/external-allow.txt, which classes it `external` and passes. The academy links the
# diagrams' layered-ordering and pathfinding algorithms to algoglyph, a companion product of the
# same owner, and this is how those links resolve while every other off-origin link stays refused.
#
# What is proved, against a built fixture site this case writes (so the answer for each link is
# known before the check runs): an allowlisted external link passes and is counted `external`; the
# same host without the allowlist is refused; a different, non-allowlisted host is refused and the
# finding names the allowlist. Then the repository's own external-allow.txt is held to its
# contract — present, the algoglyph prefix in it, and every entry an http(s) URL prefix.
. "$ROOT/test/lib.sh"
mj_runs python3 || skip "$(mj_runs_why python3)"
CHECK="$ROOT/scripts/ci/link-check"
REPO=https://github.com/owner/fixture

# fresh DIR: a minimal built fixture site with a git history, a web topology, and a page whose
# only link is the external URL the test sets. The allowlist is written by the caller.
fresh() {
  F="$PWD/site-$1"; rm -rf "$F"; mkdir -p "$F/site/public" "$F/site/data/generated" "$F/docs/generated" "$F/scripts/ci"
  printf 'base_url = "https://example.test"\n' > "$F/site/config.toml"
  printf '{"repository_url": "%s"}\n' "$REPO" > "$F/site/data/generated/project.json"
  printf '%s\n' '{"surfaces":[{"id":"app","kind":"static-directory","mount":"/","artifact":"site/public","availability":"published-only"}]}' > "$F/docs/generated/web.json"
  git -C "$F" init -q -b master && git -C "$F" add -A && git -C "$F" -c user.name=t -c user.email=t@t commit -qm first
}
page() { cat > "$F/site/public/index.html" <<HTML
<!doctype html><html><head><link rel="canonical" href="https://example.test/"></head>
<body>$1</body></html>
HTML
}
run() { rc=0; MJ_ROOT="$F" "$CHECK" > out.txt 2>&1 || rc=$?; echo "$rc" > rc.txt; }

# ---------------------------------------------------------------- an allowlisted external link passes
fresh allow
printf 'https://allowed.example/ok/\n' > "$F/scripts/ci/external-allow.txt"
page '<a href="https://allowed.example/ok/plate">a companion</a>'
run
[ "$(cat rc.txt)" = 0 ] || { echo "    allowlisted link: expected exit 0, got $(cat rc.txt)"; cat out.txt; exit 1; }
grep -E '1 external' out.txt >/dev/null || { echo "    allowlisted link was not counted external"; cat out.txt; exit 1; }
! grep -E '^FAIL' out.txt || { echo "    allowlisted link produced a finding"; exit 1; }

# ---------------------------------------------------------------- the same host, no allowlist, is refused
fresh noallow
: > "$F/scripts/ci/external-allow.txt"
page '<a href="https://allowed.example/ok/plate">a companion</a>'
run
[ "$(cat rc.txt)" = 10 ] || { echo "    no allowlist: expected exit 10, got $(cat rc.txt)"; cat out.txt; exit 1; }
grep -E 'FAIL refused .*allowed\.example cannot be decided offline' out.txt >/dev/null \
  || { echo "    no-allowlist did not refuse the external link"; cat out.txt; exit 1; }

# ---------------------------------------------------------------- a non-allowlisted host is refused
fresh other
printf 'https://allowed.example/ok/\n' > "$F/scripts/ci/external-allow.txt"
page '<a href="https://blocked.example/x">not allowed</a>'
run
[ "$(cat rc.txt)" = 10 ] || { echo "    blocked host: expected exit 10, got $(cat rc.txt)"; cat out.txt; exit 1; }
grep -E 'FAIL refused .*blocked\.example cannot be decided offline \(not in scripts/ci/external-allow\.txt\)' out.txt >/dev/null \
  || { echo "    blocked host was not refused with the allowlist hint"; cat out.txt; exit 1; }

# ---------------------------------------------------------------- the repository's allowlist contract
ALLOW="$ROOT/scripts/ci/external-allow.txt"
[ -f "$ALLOW" ] || { echo "    scripts/ci/external-allow.txt is missing"; exit 1; }
grep -E '^https://korczis\.github\.io/algoglyph/' "$ALLOW" >/dev/null \
  || { echo "    the algoglyph prefix is not in the allowlist"; exit 1; }
if grep -vE '^\s*(#|$)' "$ALLOW" | grep -vE '^https?://' >/dev/null; then
  echo "    the allowlist has a line that is not an http(s) URL prefix"; exit 1
fi
echo "OK   external-allow: allowlisted passes, others refused; the repository's allowlist names algoglyph"
