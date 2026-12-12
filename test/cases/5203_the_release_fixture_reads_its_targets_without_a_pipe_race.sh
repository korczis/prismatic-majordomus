# majordomus-covers: none
# I5158: scripts/release-fixture finds a target's triple and artifact without a pipe race.
#
# On 2026-12-12 case 1017 failed in validate run 48963153413 (suite-shard 1) with "the
# fixture release could not be built" and "release-fixture: line 95: printf: write error:
# Broken pipe". `triple_of` and `artifact_of` piped `printf '%s\n' "$published"` into an awk
# that exits on its first match. bash writes that printf a line at a time, so a printf still
# writing when awk has gone gets SIGPIPE, and under `set -o pipefail` the function fails with
# the match already printed: the fixture died on a target it had found. Whether it did was
# a matter of scheduling, so it redded pull requests that had not touched the installer.
#
# The race is made certain here rather than waited for: the list is far larger than a pipe
# holds and the target asked for is its first line, so awk is gone long before the writer
# is done. The two functions are taken from the script as it is, not copied, and run the way
# the script runs them: under `set -euo pipefail`, inside a command substitution whose
# status ends the script. Before I5158 both died; with the list in a here-string both
# answer, and say nothing on stderr.
. "$ROOT/test/lib.sh"
SCRIPT="$ROOT/scripts/release-fixture"
[ -f "$SCRIPT" ] || { echo "    $SCRIPT is missing"; exit 1; }

# The definitions, from `triple_of() ` to the `}` that closes `artifact_of`.
awk '/^triple_of\(\) / { on = 1 } on { print } on && seen && /^}/ { exit } /^artifact_of\(\) / { seen = 1 }' \
  "$SCRIPT" > "$T/functions.sh"
grep -q '^triple_of() ' "$T/functions.sh" && grep -q '^artifact_of() ' "$T/functions.sh" \
  || { echo "    triple_of and artifact_of are not defined in $SCRIPT"; sed 's/^/      /' "$T/functions.sh"; exit 1; }

# A published list in the script's shape (id, rust target, artifact name with {tag}), 40000
# lines and about 2.6 MB: no pipe buffer holds it, so a writer into an awk that has exited
# cannot finish.
awk 'BEGIN {
  print "linux-x86_64 x86_64-unknown-linux-musl majordomus-{tag}-x86_64-unknown-linux-musl.tar.gz"
  for (i = 1; i < 40000; i++) printf "padding-%05d padding-triple-%05d padding-%05d-{tag}.tar.gz\n", i, i, i
}' > "$T/published.txt"

cat > "$T/drive.sh" <<'EOF'
set -euo pipefail
published="$(cat "$1")"
tag=v9.9.9
. "$2"
triple="$(triple_of linux-x86_64)"
artifact="$(artifact_of linux-x86_64)"
printf 'triple=%s\nartifact=%s\n' "$triple" "$artifact"
EOF

# Several runs: the old spelling failed in every one of them on this list, and one pass of a
# scheduling race proves nothing.
for run in 1 2 3 4 5; do
  expect_exit 0 bash "$T/drive.sh" "$T/published.txt" "$T/functions.sh" \
    || { echo "    run $run: the release-fixture lookups failed on a list larger than a pipe"; exit 1; }
  expect_grep '^triple=x86_64-unknown-linux-musl$'
  expect_grep '^artifact=majordomus-v9\.9\.9-x86_64-unknown-linux-musl\.tar\.gz$'
  expect_no_grep 'Broken pipe|write error'
done

# A target the list does not carry still answers empty, and the script's status is still 0.
cat > "$T/absent.sh" <<'EOF'
set -euo pipefail
published="$(cat "$1")"
tag=v9.9.9
. "$2"
printf 'triple=[%s] artifact=[%s]\n' "$(triple_of no-such-target)" "$(artifact_of no-such-target)"
EOF
expect_exit 0 bash "$T/absent.sh" "$T/published.txt" "$T/functions.sh"
expect_grep '^triple=\[\] artifact=\[\]$'
