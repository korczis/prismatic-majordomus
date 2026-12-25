# positional-answers.awk — a tool's answer read by its place in the frames: `tail -n 1 frames |
# jq .result...`. The last line is not the answer: macOS 13's tail can print the line before a
# long last line too, so the initialize answer was read beside the tool's, and two engines that
# agreed were called different (I5387). The reader is mcp_frame or mcp_answer of test/lib.sh,
# which choose the frame by the id the call sent.
#
# Prints `<file>:<line>: <reason>` for the first line of each such command; a command is one
# logical line, its backslash continuations and its trailing pipes joined, and a line that begins
# with a pipe belongs to the one before it. It is one when it takes the last line with tail and names a JSON-RPC
# result, the frames file or the `mcp` command.
function judge(c) {
  if (c ~ /^[[:space:]]*#/) return
  if (c !~ /(^|[^[:alnum:]_.\/-])tail[[:space:]]+(-n[[:space:]]*-?1|-1|--lines[= ]-?1)([^0-9]|$)/) return
  if (c !~ /\.result([^[:alnum:]_]|$)/ && c !~ /(^|[^[:alnum:]_])frames([^[:alnum:]_]|$)/ \
      && c !~ /[[:space:]]mcp[[:space:]]/) return
  printf "%s:%d: a tool's answer is read as the last line of the frames; read it by its id with mcp_answer or mcp_frame (test/lib.sh)\n", FILENAME, start
}
{
  line = $0
  if (!cont && held != "" && line !~ /^[[:space:]]*\|/) { judge(held); held = "" }
  if (held == "") start = FNR
  cont = (line ~ /\\$/ || (line ~ /\|[[:space:]]*$/ && line !~ /^[[:space:]]*#/))
  sub(/\\$/, "", line)
  held = held line
}
END { if (held != "") judge(held) }
