# majordomus-covers: knowledge
# majordomus-negative: knowledge
# A knowledge lookup answers in an order it can explain, and asking writes nothing (I0811).
#
# `knowledge search` places a node on the first rung of a fixed ladder it reaches — id,
# title, title-prefix, path, body, bm25 — and says which rung, so the order of an answer is
# read off the answer rather than trusted. The bm25 rung reads a question as its content
# words and scores the rest by BM25, so a question no file holds verbatim still finds the
# records that answer it, each with its score and what every word added to it. `show` prints one node, `related` the edges into and
# out of it. None of the three writes: there is no stored index to go stale, each call
# compiles from the version-control index, and git status reads the same after all of them.
. "$ROOT/test/lib.sh"

"$MJ" init >/dev/null
mkdir -p docs
printf '# Widget\n\nThe exact title.\n' > docs/EXACT.md
printf '# Widget tooling and its limits\n\nA title that begins with the query.\n' > docs/PREFIX.md
printf '# Notes kept beside the code\n\nNothing here names it in the title.\n' > docs/WIDGET_NOTES.md
printf '# Unrelated heading\n\nOnly the body says WIDGET, and only once.\n' > docs/BODY.md
printf '# Nothing at all\n\nNo match anywhere.\n' > docs/NONE.md
printf '# Docs\n\nSee [the exact one](EXACT.md).\n' > docs/README.md
printf '# Ledger one\n\nAlice paid for the dinner with Bob.\n' > docs/DINNER.md
printf '# Ledger two\n\nBob moved house in March; his payments are late.\n' > docs/MOVE.md
mkdir -p .ai/repo/knowledge/curated
# records the schema admits (the index refuses one that lacks a required field, and a refused
# record is no node, so a malformed fixture would leave recall nothing to choose from)
rec() { printf -- '---\nschema: knowledge/v1\nid: %s\nkind: knowledge\nclass: fact\ntitle: "%s"\ndescription: "%s"\nstatus: verified\nepistemics: observed\ndate: %s\n---\n\n%s\n' "$1" "$2" "$2" "$3" "$4" > ".ai/repo/knowledge/curated/$1.md"; }
rec r1 "Dinner" 2026-01-02 "Alice paid 30 dollars for the dinner at Luigis."
rec r2 "Closing" 2026-01-03 "Luigis closed for the whole of May."
rec r3 "Weather" 2026-01-01 "The weather stayed mild and dry all week long."
rec r4 "Moving" 2026-01-04 "Carol rented a van and drove north to Leeds."
git add -A >/dev/null && git commit -q -m "install"

"$MJ" knowledge nodes --json > nodes.json
id_of() { jq -r --arg p "$1" '.nodes[] | select(.source == $p) | .id' nodes.json | head -n 1; }
exact="$(id_of docs/EXACT.md)"; prefix="$(id_of docs/PREFIX.md)"
path="$(id_of docs/WIDGET_NOTES.md)"; body="$(id_of docs/BODY.md)"; none="$(id_of docs/NONE.md)"
for v in exact prefix path body none; do
  [ -n "$(eval "printf %s \"\$$v\"")" ] || { echo "    the fixture produced no node for $v"; cat nodes.json; exit 1; }
done

before="$(git status --porcelain --untracked-files=all)"

# ---------------------------------------------------------------- the ladder, in order
"$MJ" knowledge search widget --json > s.json || { echo "    search exited non-zero"; cat s.json; exit 1; }
jq -e '.ladder == ["id","title","title-prefix","path","body","bm25"]' s.json >/dev/null \
  || { echo "    the answer does not state the ladder"; jq .ladder s.json; exit 1; }
got="$(jq -r '.results[] | "\(.matched) \(.id)"' s.json)"
want="title $exact
title-prefix $prefix
path $path
body $body"
# other nodes may match too (the fixture's own policy and skeleton); the four must be in this
# relative order, each on its own rung
order="$(printf '%s\n' "$got" | grep -F -x -e "title $exact" -e "title-prefix $prefix" -e "path $path" -e "body $body")"
[ "$order" = "$want" ] || { echo "    the rungs came back out of order:"; printf '%s\n' "$got"; exit 1; }
printf '%s\n' "$got" | grep -qF " $none" && { echo "    a node that matches nowhere was returned"; exit 1; }
jq -e 'all(.results[]; has("id") and has("kind") and has("title") and has("source") and has("matched") and (.rung | type == "number"))' s.json >/dev/null \
  || { echo "    a result is missing id, kind, title, source, matched or rung"; jq '.results[0]' s.json; exit 1; }

# a query that matches one node at two levels is placed on the higher rung: the exact id
# beats the body of every document that mentions it
"$MJ" knowledge search "$exact" --json > i.json
[ "$(jq -r '.results[0] | "\(.matched) \(.id)"' i.json)" = "id $exact" ] \
  || { echo "    the exact id was not the first result"; jq -c '.results[0:3]' i.json; exit 1; }
[ "$(jq --arg i "$exact" '[.results[] | select(.id == $i)] | length' i.json)" = 1 ] \
  || { echo "    one node was returned twice"; exit 1; }

# the order is a rule: the same question twice is the same answer
"$MJ" knowledge search widget --json > s2.json
cmp -s s.json s2.json || { echo "    two searches disagreed"; diff s.json s2.json | head; exit 1; }

# ---------------------------------------------------------------- the bm25 rung
# no file holds the question verbatim; its content words find the records by BM25, the
# record holding more and rarer words first ("paid" does not begin with "pay", "payments"
# does). Each result prints its score and what each word added, and the score is their sum,
# so the order can be recomputed from the answer. Function words and words under three
# letters ("How", "did", "a", "of") are not searched for.
dinner="$(id_of docs/DINNER.md)"; move="$(id_of docs/MOVE.md)"
"$MJ" knowledge search "How did Alice pay for a dinner with Bob?" --json > t.json \
  || { echo "    a question search exited non-zero"; cat t.json; exit 1; }
jq -e '.terms == ["alice","pay","dinner","bob"]' t.json >/dev/null \
  || { echo "    the question was not read as its content words"; jq -c .terms t.json; exit 1; }
[ "$(jq -r --arg d "$dinner" --arg m "$move" '[.results[] | select(.id == $d or .id == $m) | "\(.matched) \(.id) \(.bm25.terms | keys_unsorted | join(","))"] | join(";")' t.json)" \
  = "bm25 $dinner alice,dinner,bob;bm25 $move pay,bob" ] \
  || { echo "    the bm25 rung is out of order or names the wrong words:"; jq -c '.results[] | [.id, .bm25]' t.json | head; exit 1; }
jq -e 'all(.results[]; .rung == 6 and .matched == "bm25" and .bm25.score > 0
         and ((.bm25.score - ([.bm25.terms[]] | add)) | fabs) < 0.001)' t.json >/dev/null \
  || { echo "    a bm25 score is not the sum of its terms, or a result is off the rung"; jq -c '.results[0]' t.json; exit 1; }
jq -e '[.results[].bm25.score] as $s | $s == ($s | sort | reverse)' t.json >/dev/null \
  || { echo "    the bm25 rung is not in descending score order"; exit 1; }
"$MJ" knowledge search "How did Alice pay for a dinner with Bob?" --json > t2.json
cmp -s t.json t2.json || { echo "    two bm25 searches disagreed"; diff t.json t2.json | head; exit 1; }
# a literal hit stays on its own rung and is not scored again on the bm25 rung
[ "$(jq --arg i "$body" '[.results[] | select(.id == $i)] | length' s.json)" = 1 ] \
  || { echo "    a body hit was repeated"; exit 1; }
"$MJ" knowledge search "Alice paid for the dinner" --json > l.json
[ "$(jq -r --arg d "$dinner" '.results[] | select(.id == $d) | .matched' l.json)" = body ] \
  || { echo "    a verbatim phrase was not placed on the body rung"; jq -c '.results[0:3]' l.json; exit 1; }
"$MJ" knowledge search "How did Alice pay for a dinner with Bob?" | grep -E "^bm25 .*\[bm25 [0-9.]+: alice [0-9.]+, dinner [0-9.]+, bob [0-9.]+\]" | grep -qF "$dinner" \
  || { echo "    the text answer does not show the score and its words"; "$MJ" knowledge search "How did Alice pay for a dinner with Bob?" | head -3; exit 1; }
"$MJ" knowledge search "zqxv" --json > z.json
jq -e '.terms == ["zqxv"] and (.results | length) == 0' z.json >/dev/null \
  || { echo "    a word no file holds found something"; cat z.json; exit 1; }
"$MJ" knowledge search "of it" --json > f.json
jq -e '.terms == []' f.json >/dev/null || { echo "    function words were searched for"; cat f.json; exit 1; }
# a query is one line: a question asked over several lines (the question, then the form of
# its answer) is the same question, and a backslash is a character, never an escape
"$MJ" knowledge search "$(printf 'How did Alice pay\nfor a dinner\twith Bob?\n')" --json > t3.json \
  || { echo "    a search over several lines exited non-zero"; cat t3.json; exit 1; }
cmp -s t.json t3.json || { echo "    a question over several lines was not the same question"; diff t.json t3.json | head; exit 1; }
"$MJ" knowledge search 'Alice\tdinner' --json > bs.json \
  || { echo "    a search with a backslash exited non-zero"; cat bs.json; exit 1; }
jq -e '.terms == ["alice","tdinner"]' bs.json >/dev/null \
  || { echo "    a backslash in the query was read as an escape"; jq -c .terms bs.json; exit 1; }
expect_exit 2 "$MJ" knowledge search "$(printf ' \n\t ')"

# ---------------------------------------------------------------- recall
# recall hands a model the records of one kind within a budget, in write order: all of them
# when they fit (and it says so, and where the default budget came from), else the best BM25
# scores, then the records sharing the most rare words with those, each naming the words
"$MJ" knowledge recall "What did Alice pay for the dinner?" --json > r.json \
  || { echo "    recall exited non-zero"; cat r.json; exit 1; }
jq -e '.budget.fits == true and (.budget.source | test("share/models.yaml")) and .estimator == "bytes/4"
       and ([.results[].id] == ["knowledge:r3","knowledge:r1","knowledge:r2","knowledge:r4"])
       and all(.results[]; .rung == "fits-budget" and .cost > 0)
       and .budget.used == ([.results[].cost] | add) and .budget.used == .budget.candidate_cost' r.json >/dev/null \
  || { echo "    a budget that holds every record did not return all of them in write order"; jq -c . r.json; exit 1; }
c1="$(jq '.results[] | select(.id == "knowledge:r1") | .cost' r.json)"
c2="$(jq '.results[] | select(.id == "knowledge:r2") | .cost' r.json)"
"$MJ" knowledge recall "What did Alice pay for the dinner?" --budget "$((c1 + c2))" --json > rb.json
jq -e --argjson b "$((c1 + c2))" '.budget.fits == false and .budget.tokens == $b and .budget.used <= $b
       and ([.results[] | "\(.id) \(.rung)"] == ["knowledge:r1 bm25","knowledge:r2 expansion"])
       and (.results[0].terms | keys_unsorted) == ["alice","dinner"]
       and .results[1].shared == ["luigis"] and .results[0].order < .results[1].order' rb.json >/dev/null \
  || { echo "    an over-budget recall did not pick by bm25 then expansion, in write order"; jq -c . rb.json; exit 1; }
"$MJ" knowledge recall "What did Alice pay for the dinner?" --budget "$((c1 + c2))" --json > rb2.json
cmp -s rb.json rb2.json || { echo "    two recalls disagreed"; exit 1; }
"$MJ" knowledge recall "What did Alice pay for the dinner?" --budget "$((c1 + c2))" \
  | grep -q "^knowledge recall: 2 of 4 knowledge record(s), $((c1 + c2)) of $((c1 + c2)) token(s) (bm25, expansion, then fill)" \
  || { echo "    the text answer does not account for the budget"; exit 1; }
"$MJ" knowledge recall "anything" --kind document --budget 100000 --json > rk.json
jq -e '.kind == "document" and (.results | length) > 0 and all(.results[]; .id | startswith("document:"))' rk.json >/dev/null \
  || { echo "    --kind did not choose the candidates"; jq -c '.results[0:2]' rk.json; exit 1; }
"$MJ" knowledge recall "anything" --kind no-such-kind --json > rn.json
jq -e '.budget.candidates == 0 and .results == []' rn.json >/dev/null || { echo "    an empty kind answered something"; cat rn.json; exit 1; }
expect_exit 2 "$MJ" knowledge recall
expect_exit 2 "$MJ" knowledge recall "q" --budget 0
expect_exit 2 "$MJ" knowledge recall "q" --budget ten
expect_exit 2 "$MJ" knowledge recall "q" "r"
expect_exit 2 "$MJ" knowledge recall "q" --scope nowhere
expect_exit 2 "$MJ" knowledge recall "q" --bogus
"$MJ" knowledge recall "$(printf 'What did Alice pay\nfor the dinner?\n')" --budget "$((c1 + c2))" --json > rb3.json \
  || { echo "    a recall over several lines exited non-zero"; cat rb3.json; exit 1; }
cmp -s rb.json rb3.json || { echo "    a recall over several lines was not the same question"; diff rb.json rb3.json | head; exit 1; }
expect_exit 2 "$MJ" knowledge recall "$(printf ' \n\t ')"

# ---------------------------------------------------------------- recall: cost, dates, fill
# In a ledger of its own: a record's cost is the text it hands over, so a title that is the
# body's first sentence is counted once; a date reads the same however it is written; and
# the budget bm25 and expansion leave is filled with whatever still fits, newest first.
mkdir ledger
( cd ledger && git init -q && git commit -q --allow-empty -m scratch && "$MJ" init >/dev/null ) \
  || { echo "    the ledger repository could not be made"; exit 1; }
lrec() { mkdir -p ledger/.ai/repo/knowledge/curated
  printf -- '---\nschema: knowledge/v1\nid: %s\nkind: knowledge\nclass: memory\ntitle: "%s"\ndescription: "A ledger line."\nstatus: verified\nepistemics: observed\ndate: %s\n---\n\n%s\n' \
    "$1" "$2" "$3" "$4" > "ledger/.ai/repo/knowledge/curated/$1.md"; }
lrec l1 "Carol paid 40 dollars for lunch on March 6th, 2026." 2026-01-01 "Carol paid 40 dollars for lunch on March 6th, 2026."
lrec l2 "Dan paid 20 dollars for tea on 2/17/2026." 2026-01-02 "Dan paid 20 dollars for tea on 2/17/2026."
lrec l3 "Erin paid 10 dollars for cake." 2026-01-03 "Erin paid 10 dollars for cake."
lrec l4 "Station" 2026-01-04 "Frank paid 15 dollars for soup and bread at the old station cafe near the river."
( cd ledger && git add -A && git commit -q -m ledger ) || { echo "    the ledger could not be committed"; exit 1; }
body_cost() { awk 'f >= 2 { print } /^---$/ { f++ }' "ledger/.ai/repo/knowledge/curated/$1.md" | wc -c | awk -v t="$2" '{ print int(($1 + t + 3) / 4) }'; }
( cd ledger && "$MJ" knowledge recall "What did Carol pay for lunch?" --budget 100000 --json ) > lr.json \
  || { echo "    a ledger recall exited non-zero"; cat lr.json; exit 1; }
[ "$(jq -r '[.results[] | "\(.id)=\(.cost)"] | join(" ")' lr.json)" \
  = "knowledge:l1=$(body_cost l1 0) knowledge:l2=$(body_cost l2 0) knowledge:l3=$(body_cost l3 0) knowledge:l4=$(body_cost l4 8)" ] \
  || { echo "    a record was not charged the text it hands over (title once):"; jq -c '[.results[] | [.id, .cost]]' lr.json; exit 1; }
( cd ledger && "$MJ" knowledge search "What did the group buy on 2026-03-06?" --json ) > ld.json
jq -e '.terms[0] == "20260306" and .results[0].id == "knowledge:l1"' ld.json >/dev/null \
  || { echo "    an ISO date did not find the record that writes it as March 6th, 2026"; jq -c '[.terms, [.results[] | .id]]' ld.json; exit 1; }
( cd ledger && "$MJ" knowledge search "Who paid on 17 February 2026?" --json ) > ld2.json
jq -e '.terms[0] == "20260217" and .results[0].id == "knowledge:l2"' ld2.json >/dev/null \
  || { echo "    a written-out date did not find the record that writes it as 2/17/2026"; jq -c '[.terms, [.results[] | .id]]' ld2.json; exit 1; }
fb="$(( $(body_cost l1 0) + $(body_cost l3 0) ))"
( cd ledger && "$MJ" knowledge recall "What did Carol pay for lunch?" --budget "$fb" --json ) > lf.json
jq -e --argjson b "$fb" '.budget.fits == false and .budget.used == $b
       and ([.results[] | "\(.id) \(.rung)"] == ["knowledge:l1 bm25","knowledge:l3 fill"])' lf.json >/dev/null \
  || { echo "    the budget bm25 left was not filled newest first with what still fits"; jq -c . lf.json; exit 1; }
# the bm25 rung spends the budget on score per token: the long record scores higher on three
# words, the short one on one, and under a budget the long one would use up alone, the short
# one goes first
( cd ledger && "$MJ" knowledge search "Who had soup and bread with Frank, or cake with Erin?" --json ) > ls.json
jq -e '[.results[] | .id] == ["knowledge:l4","knowledge:l3"]' ls.json >/dev/null \
  || { echo "    the fixture no longer scores the long record above the short one"; jq -c '[.results[] | [.id, .bm25.score]]' ls.json; exit 1; }
c4="$(body_cost l4 8)"
( cd ledger && "$MJ" knowledge recall "Who had soup and bread with Frank, or cake with Erin?" --budget "$c4" --json ) > lp.json
jq -e '([.results[] | select(.rung == "bm25") | .id] == ["knowledge:l3"]) and ([.results[].id] | index("knowledge:l4") == null)' lp.json >/dev/null \
  || { echo "    the bm25 rung did not take the most score per token first"; jq -c '[.results[] | [.id, .rung, .cost]]' lp.json; exit 1; }
( cd ledger && "$MJ" knowledge recall "What did Carol pay for lunch?" --budget "$fb" ) \
  | grep -qE '^fill +knowledge:l3 ' || { echo "    the text answer does not name the fill rung"; exit 1; }

# ---------------------------------------------------------------- show and related
"$MJ" knowledge show "$exact" --json > show.json
jq -e --arg i "$exact" '.node.id == $i and .node.source == "docs/EXACT.md" and (.node.hash | length) > 0' show.json >/dev/null \
  || { echo "    show did not print the node with its source and hash"; cat show.json; exit 1; }
expect_exit 12 "$MJ" knowledge show no-such-node
"$MJ" knowledge related "$exact" --json > rel.json
jq -e '.edges | type == "array"' rel.json >/dev/null || { echo "    related printed no edge list"; cat rel.json; exit 1; }
jq -e 'all(.edges[]; (.direction == "in" or .direction == "out") and .provenance != "")' rel.json >/dev/null \
  || { echo "    an edge carries no direction or no provenance"; cat rel.json; exit 1; }
expect_exit 12 "$MJ" knowledge related no-such-node
expect_exit 2 "$MJ" knowledge search

# ---------------------------------------------------------------- nothing was written
"$MJ" knowledge search widget > /dev/null
"$MJ" knowledge show "$exact" > /dev/null
"$MJ" knowledge related "$exact" > /dev/null
after="$(git status --porcelain --untracked-files=all)"
# the case's own answer files are the only difference
strip() { printf '%s\n' "$1" | grep -vE -e '^\?\? (nodes|s|s2|i|t|t2|t3|bs|l|z|f|r|rb|rb2|rb3|rk|rn|show|rel|lr|ld|ld2|lf|ls|lp)\.json$' -e '^\?\? ledger/$' || true; }
[ "$(strip "$before")" = "$(strip "$after")" ] || {
  echo "    a read-only lookup changed the working tree:"; diff <(strip "$before") <(strip "$after"); exit 1; }
