# handover-panel.jq: site/data/generated/handover-panel.json, from the panel's declaration and
# the recorded run of the use case it names (scripts/generate-site-data, gen:handover-panel.json).
#
#   jq -S --slurpfile decl <declaration lines> --argjson scenarios <0|1> \
#     -f scripts/lib/handover-panel.jq catalogue.json
#
# $decl is what scripts/lib/panel-toml.awk read from site/data/handover-panel.toml, one object
# per key. The output is the panel the use case's page renders, plus `problems`: every way the
# declaration or the run fails to hold, as sentences. The caller refuses a non-empty list and
# deletes the key before publishing. Nothing here types an exit code or a line of output; each
# comes from the use case's recorded evidence, and the assertions read the same evidence.
($decl
 | {top: (map(select(.table == "" and .key)) | map({key: .key, value: .value}) | from_entries),
    panel: (map(select(.table == "panel" and .key)) | map({key: .key, value: .value}) | from_entries),
    steps: (map(select(.table == "step" and .key)) | group_by(.n)
            | map(map({key: .key, value: .value}) | from_entries)),
    control: (map(select(.table == "control" and .key)) | map({key: .key, value: .value})
              | if length == 0 then null else from_entries end),
    errors: map(select(.error) | "line \(.line) is not a key = \"string\" or a flat list of strings: \(.error)"),
    keys: map(select(.key) | {table, n, key})}) as $d
| ["label", "title", "lead", "tabs_label", "scope_title", "scope", "verify_title", "verify_note",
   "reproduce_title", "reproduce_lead", "source_label", "output_label", "consequence_label"] as $panel_keys
| ["scenario_steps", "title", "consequence"] as $step_keys
| ($d.top.use_case // "") as $id
| ([ .use_cases[] | select(.id == $id) ] | first) as $u
| ($u.scenario.steps // [] | map(.id)) as $declared
| ($u.evidence.steps // []) as $ev
| ($ev | map({key: .id, value: .}) | from_entries) as $byid
| def run($sid):
    ($byid[$sid] // null) as $s
    | ([ $u.scenario.steps[]? | select(.id == $sid) ] | first) as $dd
    | { id: $sid, anchor: ("step-" + $sid),
        command: ($s.command // null), argv: ($s.argv // null),
        exit: ($s.exit // null), stdin: ($s.stdin // null),
        stdin_source: (if ($s.stdin // null) then "test/fixtures/commands/stdin/" + $s.stdin else null end),
        note: ($dd.note // null),
        outcome: (if $s == null then null elif $s.exit == 0 then "accepted" else "refused" end),
        output: ($s.output // null),
        checks: [ ($s.output // "") | split("\n")[] | select(test("^(OK|FAIL) "))
                  | select(test("^(OK|FAIL) +use-case ") | not)
                  | capture("^(?<v>OK|FAIL) +(?<name>[^ ]+)") | {name, pass: (.v == "OK")} ],
        verdict: ([ ($s.output // "") | split("\n")[] | select(test("^(check|finish): ")) ] | last) };
  def lines($r): ($r.output // "") | split("\n");
  def has($r; $re): any(lines($r)[]; test($re));
  ($d.steps | to_entries | map(.key as $i | .value
     | { n: ($i + 1), title, consequence, final: ($i == (($d.steps | length) - 1)),
         runs: [ (.scenario_steps // [])[] | run(.) ] })) as $steps
| (if $d.control == null then null
   else { title: $d.control.title, consequence: $d.control.consequence,
          runs: [ ($d.control.scenario_steps // [])[] | run(.) ] } end) as $control
| ([ $d.steps[].scenario_steps[]?, ($d.control.scenario_steps // [])[] ]) as $mapped
| ($steps | last | .runs | last) as $final
| ($control.runs // [] | last) as $ctl_last
| { schema: 1,
    source: "site/data/handover-panel.toml names the use case and groups its steps; every command, exit code and line of output is its recorded run in catalogue.json",
    use_case: { id: $id, title: ($u.title // null), anchor: "handover",
                route: ("/use-cases/" + $id + "/"), source: (".ai/repo/use-cases/" + $id + ".md"),
                setup: ($u.evidence.setup // $u.scenario.setup // null),
                setup_source: ("test/fixtures/commands/setup/" + ($u.evidence.setup // $u.scenario.setup // "") + ".sh"),
                result: ($u.evidence.result // null) },
    reproduce: ("majordomus usecase run " + $id),
    panel: $d.panel,
    steps: $steps,
    control: $control,
    problems: (
      $d.errors
      + [ $d.keys | group_by([.table, .n, .key])[] | select(length > 1) | first
          | "key \(.key) is declared twice in \(if .table == "" then "the top level" else "[\(.table)]" end)" ]
      + [ $d.keys[] | select(
            (.table == "" and .key != "use_case")
            or (.table == "panel" and (.key as $k | $panel_keys | index($k) | not))
            or ((.table == "step" or .table == "control") and (.key as $k | $step_keys | index($k) | not))
            or ([.table] | inside(["", "panel", "step", "control"]) | not))
          | "key \(.key) in \(if .table == "" then "the top level" else "[\(.table)]" end) is not one the panel reads; exit codes and output come only from the recorded evidence, never from the declaration" ]
      + (if $id == "" then ["it names no use_case"]
         elif $u == null then ["it names use case '\($id)', which the catalogue does not have"]
         else [] end)
      + [ $panel_keys[] | select(. as $k | $d.panel | has($k) | not) | "[panel] declares no \(.)" ]
      + (if ($d.steps | length) == 0 then ["it declares no [[step]]"] else [] end)
      + [ ($d.steps + (if $d.control then [$d.control] else [] end))[] | . as $s
          | $step_keys[] | select(. as $k | $s | has($k) | not) | "a step declares no \(.)" ]
      + [ ($d.steps + (if $d.control then [$d.control] else [] end))[]
          | select((.scenario_steps // []) | length == 0) | "a step names no scenario step" ]
      + (if $u == null then [] else
          [ $mapped[] | select(. as $m | $declared | index($m) | not)
            | "step '\(.)' is not a step of the scenario of \($id) (it has: \($declared | join(", ")))" ]
          + [ $mapped | group_by(.)[] | select(length > 1) | "step '\(first)' is named twice" ]
          + (if ($mapped | map(. as $m | $declared | index($m)) | map(select(. != null))) as $ix
                | $ix != ($ix | sort) then ["the panel's steps are not in the order the scenario runs them"] else [] end)
         end)
      + (if $scenarios != 1 or $u == null then [] else
          (if ($u.evidence.result // null) != "pass" then
             ["the scenario of \($id) did not pass; the panel would show a run that does not hold"] else [] end)
          + [ $mapped[] | select(. as $m | $declared | index($m)) | select($byid[.] == null)
              | "step '\(.)' has no recorded run in the evidence of \($id)" ]
          # an exit code shown is the evidence's, read back here from the evidence itself
          + [ ($steps[].runs[], ($control.runs // [])[]) | select($byid[.id] != null)
              | select(.exit != $byid[.id].exit or .command != $byid[.id].command or .output != $byid[.id].output)
              | "step '\(.id)' does not show the exit code, command and output its recorded run has" ]
          + (if ([ $steps[] | select(.final | not) | .runs[] | select(.exit == 10 and has(.; "^FAIL +blockers ")) ] | length) == 0
             then ["no step before the last shows the open question refusing (exit 10 with FAIL blockers); the next agent does not find it"] else [] end)
          + (if $final == null then ["the last step shows no run"]
             elif $byid[$final.id] == null then []   # already named: the step has no recorded run
             else
               (if ($final.argv[0] // "") != "finish" then ["the last step's last run is not a finish but '\($final.command)'"] else [] end)
               + (if $final.exit != 10 then ["the last step's finish exits \($final.exit), not 10: it is no longer refused"] else [] end)
               + (if has($final; "^FAIL +blockers ") | not then ["the last step's finish does not print FAIL blockers"] else [] end)
               + (if has($final; "^FAIL +note ") | not then ["the last step's finish does not print FAIL note; the panel says it fails on the blocker and on the note"] else [] end)
               + (if has($final; "^OK +verification ") | not then ["the last step's finish does not print OK verification; the panel says the verification passed"] else [] end)
             end)
          + (if $control == null then []
             elif $ctl_last == null then ["the positive control shows no run"]
             else
               (if ($ctl_last.argv[0] // "") != "finish" or $ctl_last.exit != 0 then
                  ["the positive control does not end in a finish that exits 0 (its last run is '\($ctl_last.command)', exit \($ctl_last.exit))"] else [] end)
               + (if ([ $control.runs[] | select((.argv[0] // "") == "finish" and .exit == 10
                          and has(.; "^FAIL +blockers ") and has(.; "^OK +note ")
                          and ([lines(.)[] | select(test("^FAIL "))] | length) == 1) ] | length) == 0
                  then ["the positive control shows no finish refused by the open question alone (FAIL blockers as its only FAIL, OK note)"] else [] end)
             end)
         end) ) }
