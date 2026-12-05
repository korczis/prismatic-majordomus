# majordomus-covers: none
# A command that names an agent type the Claude Code roster does not hold is refused, with
# the plugin that would provide it; an agent file without front matter is refused; and this
# repository's own commands and skills name only agent types the roster holds (I5087).
#
# The regression it pins: on 2026-12-05 the owner's /orchestrate named feature-dev and
# pr-review-toolkit agents months after those plugins were disabled, and `Bash`, which never
# was an agent type. Nothing compared the list with the roster.
. "$ROOT/test/lib.sh"
RB="$(rust_bin)" || rust_bin_exit $?
[ -x "$RB" ] || { echo "    the build produced no executable at $RB"; exit 1; }
MAJORDOMUS_SHARE="$ROOT/share"; export MAJORDOMUS_SHARE

H="$(mktemp -d "${TMPDIR:-/tmp}/mj-5064-home.XXXXXX")"; trap 'rm -rf "$H"' EXIT
P="$H/.claude/plugins/cache/official/feature-dev/1.0.1"
mkdir -p "$P/agents" "$H/.claude/commands" "$H/.claude/agents"
printf -- '---\nname: code-reviewer\ndescription: Reviews code.\n---\n' >"$P/agents/code-reviewer.md"
printf '{"plugins":{"feature-dev@official":[{"installPath":"%s"}]}}\n' "$P" \
  >"$H/.claude/plugins/installed_plugins.json"
printf '{"enabledPlugins":{"feature-dev@official":false}}\n' >"$H/.claude/settings.json"
printf '| Review | `feature-dev:code-reviewer` |\nUse a valid `subagent_type`: `Explore`, `Bash`\n' \
  >"$H/.claude/commands/orchestrate.md"
printf '# Sig Nihl\n' >"$H/.claude/agents/sig-nihl.md"

echo "  a disabled plugin's agent, a tool named as an agent and an unloadable agent are refused"
expect_exit 10 "$RB" agents check --repo "$ROOT" --home "$H"
expect_grep 'disabled feature-dev@official: feature-dev:code-reviewer'
expect_grep 'FAIL agents.unknown_reference ~/.claude/commands/orchestrate.md:1 `feature-dev:code-reviewer`'
expect_grep 'installed but not enabled'
expect_grep 'FAIL agents.unknown_reference ~/.claude/commands/orchestrate.md:2 `Bash`'
expect_grep 'FAIL agents.no_front_matter ~/.claude/agents/sig-nihl.md `sig-nihl`'

echo "  enabling the plugin and routing by a chain with a present fallback clears the references"
printf '{"enabledPlugins":{"feature-dev@official":true}}\n' >"$H/.claude/settings.json"
printf '| Review | `feature-dev:code-reviewer` -> `general-purpose` |\n' >"$H/.claude/commands/orchestrate.md"
rm "$H/.claude/agents/sig-nihl.md"
expect_exit 0 "$RB" agents check --repo "$ROOT" --home "$H"
expect_grep 'roster plugin: feature-dev:code-reviewer'
expect_grep '0 finding\(s\)'

echo "  this repository's own commands and skills name only agent types the roster holds"
E="$H/empty"; mkdir -p "$E"
expect_exit 0 "$RB" agents check --repo "$ROOT" --home "$E"
