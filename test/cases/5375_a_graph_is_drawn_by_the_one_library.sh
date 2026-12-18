# majordomus-covers: none
# A graph of nodes and edges is drawn by the one graph component, a flowchart included (I5325,
# rule project.a-graph-is-drawn-by-the-one-library).
#
# The gate's own tests plant each thing it must refuse: every engine outside the component, an
# exception that counts more than is there, another library in package.json, a flowchart it
# cannot read. The reader's tests hold what a mermaid flowchart means. Both must run every line
# of the file they test. Then the gate judges this repository.
. "$ROOT/test/lib.sh"
mj_runs node || skip "$(mj_runs_why node)"

# the layout's tests run ELK itself
units='flowchart graph-library'
[ -d "$ROOT/node_modules/elkjs" ] && units="$units flowchart-layout" || echo "    node_modules/elkjs is absent: the layout's tests run where it is installed"
for unit in $units; do
  node --test --experimental-test-coverage --test-coverage-include="scripts/lib/$unit.mjs" \
    --test-coverage-lines=100 --test-reporter=tap "$ROOT/scripts/lib/$unit.test.mjs" > "$unit.txt" 2>&1 || {
    echo "    the tests of scripts/lib/$unit.mjs fail, or leave a line of it unrun"
    grep -E "^not ok|error:|$unit\.mjs|coverage" "$unit.txt" | head -20; exit 1; }
done

node "$ROOT/scripts/lib/graph-library.mjs" "$ROOT" > gate.txt 2>&1 || {
  echo "    this repository draws a graph outside the one component"; cat gate.txt; exit 1; }
grep -q '^graph-library: OK' gate.txt || { echo "    the gate passed without a verdict"; cat gate.txt; exit 1; }
