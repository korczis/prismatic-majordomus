# majordomus-timeout: 300
# majordomus-covers: doctor check update
# A mesh declaration the index cannot read is named (I5232). check and finish read the
# declaration's files and see the mesh on; the server, mesh doctor and the runtime read it
# only through the source class `mesh-declaration`. An adopter whose sources.yaml predates
# that class had a server that saw the mesh off, so no claim could be taken and every
# completed finish was refused with "never claimed", and no output named the missing class.
# Here doctor and check name it, and update lists every skeleton class sources.yaml lacks.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
export MAJORDOMUS_SHARE="$ROOT/share" MAJORDOMUS_BIN="$RB"

R="$T/repo"
mkdir -p "$R"
cd "$R" || exit 1
git init -q .
git config user.email t@example.com
git config user.name t
"$MJ" init >/dev/null
"$MJ" update >/dev/null
SRC=.ai/repo/knowledge/sources.yaml
mkdir -p lib && echo a > lib/a && git add -A && git commit -qm base
mkdir -p "$T/state" "$T/bin"
printf '#!/bin/sh\necho "gh: not here in this case" >&2\nexit 4\n' > "$T/bin/gh"
chmod +x "$T/bin/gh"
export PATH="$T/bin:$PATH" XDG_STATE_HOME="$T/state"

# ---------------------------------------------------------------- 1. every class present: nothing named
"$MJ" update >"$T/update0" 2>&1 || { cat "$T/update0"; exit 1; }
grep -q '^sources:' "$T/update0" && { echo "    update named a class a complete sources.yaml has"; cat "$T/update0"; exit 1; }
"$MJ" doctor >"$T/doctor0" 2>&1 || true
grep -q '^OK   sources .*declares every source class the skeleton does' "$T/doctor0" \
  || { echo "    doctor does not say the classes are complete"; grep sources "$T/doctor0"; exit 1; }

# ---------------------------------------------------------------- 2. the adopter's sources.yaml predates two classes
# drop the mesh-declaration and derive-offload classes, as a sources.yaml written before them
awk '
  /^  - id: (mesh-declaration|derive-offload)$/ { skip = 1; next }
  skip && /^  - id: / { skip = 0 }
  skip && /^[^ ]/ { skip = 0 }
  !skip
' "$SRC" > "$T/sources" && mv "$T/sources" "$SRC"
grep -q 'mesh-declaration' "$SRC" && { echo "    the fixture still declares the class"; exit 1; }
git add -A && git commit -qm "an older sources.yaml"
"$MJ" update >"$T/update1" 2>&1 || { cat "$T/update1"; exit 1; }
grep -q '^sources: .* lacks the skeleton source class(es) mesh-declaration derive-offload; ' "$T/update1" \
  || { echo "    update does not name the missing classes"; cat "$T/update1"; exit 1; }
# a disabled declaration the index cannot read: a warning for the class, not a failure
mkdir -p .ai/repo/mesh
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: false\n' > .ai/repo/mesh/majordomus.yaml
git add -A && git commit -qm "mesh declared off"
"$MJ" doctor >"$T/doctor1" 2>&1 || true
grep -q '^WARN sources .*lacks the skeleton.s source class(es): mesh-declaration derive-offload' "$T/doctor1" \
  || { echo "    doctor does not warn of the missing classes"; grep sources "$T/doctor1"; exit 1; }
grep -q '^FAIL sources' "$T/doctor1" && { echo "    a disabled declaration failed doctor"; grep sources "$T/doctor1"; exit 1; }

# ---------------------------------------------------------------- 3. enabled, unread: doctor and check name the class
printf 'schema: mesh/v1\nkind: mesh-declaration\nid: majordomus\nenabled: true\n' > .ai/repo/mesh/majordomus.yaml
printf 'multicast:\n  enabled: false\ntailscale:\n  enabled: false\ntrust:\n  policy: tofu\n' >> .ai/repo/mesh/majordomus.yaml
git add -A && git commit -qm "mesh enabled"
"$MJ" doctor >"$T/doctor2" 2>&1 || true
grep -q '^FAIL sources .*declares no source class of kind mesh-declaration' "$T/doctor2" \
  || { echo "    doctor does not name the class the index lacks"; grep sources "$T/doctor2"; exit 1; }
expect_exit 0 env MAJORDOMUS_RUNTIME=off "$MJ" start "Unread mesh" --scope lib
"$MJ" check >"$T/check" 2>&1 || true
grep -q '^FAIL mesh .*declares no source class of kind mesh-declaration' "$T/check" \
  || { echo "    check does not name the class"; grep -E 'mesh' "$T/check"; exit 1; }
grep -q 'never claimed on it: no shared server answered' "$T/check" \
  && { echo "    check blamed the server for what the index cannot read"; grep mesh "$T/check"; exit 1; }

# ---------------------------------------------------------------- 4. the class restored: nothing named
cp "$ROOT/share/skeleton/ai/repo/knowledge/sources.yaml" "$SRC"
"$MJ" doctor >"$T/doctor3" 2>&1 || true
grep -q '^FAIL sources' "$T/doctor3" && { echo "    the restored class still fails"; grep sources "$T/doctor3"; exit 1; }
grep -q '^OK   sources' "$T/doctor3" || { echo "    the restored class is not reported"; grep sources "$T/doctor3"; exit 1; }
exit 0
