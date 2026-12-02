# knowledge-bm25.awk — the one lexical scorer behind `knowledge search` (its bm25 rung) and
# `knowledge recall`. Run with LC_ALL=C and every input named by a -v variable; it reads no
# standard input and writes one tab-separated row per scored or selected source.
#
#   -v mode=terms   with the query in the environment as MJ_KNOWLEDGE_QUERY (never -v, which
#                   BSD awk refuses for a newline and which turns a backslash into an escape)
#                   and -v stop=WORDS -v max=N: print the query's content words, one per
#                   line, normalised, in the order they first appear, and stop
#   -v words=FILE   the query's content words, one per line, as mode=terms printed them
#   -v list=FILE    the corpus: one row per source, "path<TAB>id<TAB>title" (id and title
#                   may be empty); every row is a document of the corpus statistics
#   -v k1=, -v b=   Okapi BM25 parameters
#   -v mode=search  print "path<TAB>score<TAB>word:contribution,..." for each source scoring
#                   above zero
#   -v mode=recall  also -v budget=N (tokens) and -v stop=WORDS, the function words no
#                   expansion shares: print the selected sources as
#                   "R<TAB>rung<TAB>order<TAB>path<TAB>id<TAB>cost<TAB>score<TAB>why", then one
#                   "S<TAB>candidates<TAB>candidate_cost<TAB>used<TAB>budget<TAB>fits" line
#
# A document is the text of a source with its leading YAML front matter removed, the value of
# its title kept: keys every record carries (schema, status, provenance) say nothing about
# what one record knows. Words are runs of ASCII letters, digits and non-ASCII bytes, lower-
# cased, normalised by norm(); a document word counts for a query word when it begins with
# it. The cost of a document is its byte length divided by four, rounded up: the estimate
# is stated, not a tokenizer's, and the same on every machine.

# Light suffix normalisation, the same for the index and the query: plural and the two most
# regular verb endings, never below three characters. Deterministic and explainable; not a
# stemmer, so "paid" stays apart from "pay".
function norm(w,   n) {
  n = length(w)
  if (n > 4 && w ~ /ies$/) return substr(w, 1, n - 3) "y"
  if (n > 4 && w ~ /(ss|x|z|ch|sh)es$/) return substr(w, 1, n - 2)
  if (n > 3 && w ~ /s$/ && w !~ /(ss|us|is)$/) return substr(w, 1, n - 1)
  if (n > 5 && w ~ /ing$/) return substr(w, 1, n - 3)
  if (n > 4 && w ~ /ed$/) return substr(w, 1, n - 2)
  return w
}

# Read one source into body[d] (its words) and len[d] (its byte cost).
function load(d, path,   line, front, first, n, k, i, t, txt) {
  front = 0; first = 1; txt = ""
  while ((getline line < path) > 0) {
    if (first && line == "---") { front = 1; first = 0; continue }
    first = 0
    if (front) {
      if (line == "---") { front = 0; continue }
      if (line ~ /^title:[ \t]/) { sub(/^title:[ \t]+/, "", line); gsub(/^["']|["']$/, "", line) } else continue
    }
    txt = txt line "\n"
  }
  close(path)
  len[d] = int((length(txt) + 3) / 4)
  doc[d] = txt
  t = tolower(txt); gsub(/[^a-z0-9\200-\377]+/, " ", t)
  k = split(t, tok, " "); dl[d] = k
  for (i = 1; i <= k; i++) {
    w = norm(tok[i])
    for (j = 1; j <= nq; j++) if (substr(w, 1, ql[j]) == q[j]) tf[d, j]++
    if (mode == "recall" && length(w) >= 3 && !(tok[i] in isstop)) { if (!((d, w) in has)) { has[d, w] = 1; dfw[w]++; vocab[d] = vocab[d] " " w } }
  }
}

function bm25(d,   j, c, norm_d) {
  score[d] = 0; parts[d] = ""
  norm_d = k1 * (1 - b + b * (avg > 0 ? dl[d] / avg : 1))
  for (j = 1; j <= nq; j++) {
    if (tf[d, j] == 0) continue
    c = idf[j] * tf[d, j] * (k1 + 1) / (tf[d, j] + norm_d)
    score[d] += c; parts[d] = parts[d] (parts[d] == "" ? "" : ",") q[j] ":" sprintf("%.4f", c)
  }
  score[d] = sprintf("%.4f", score[d]) + 0
}

# order[] gets 1..n of the indexes in by[], highest key first, ties by name ascending
function rank(n, by,   i, j, x) {
  for (i = 1; i <= n; i++) order[i] = i
  for (i = 2; i <= n; i++) {
    x = order[i]
    for (j = i - 1; j >= 1 && (by[order[j]] < by[x] || (by[order[j]] == by[x] && key[order[j]] > key[x])); j--)
      order[j + 1] = order[j]
    order[j + 1] = x
  }
}

BEGIN {
  ns = split(stop, sw, /[[:space:]]+/); for (i = 1; i <= ns; i++) if (sw[i] != "") isstop[sw[i]] = 1
  if (mode == "terms") {
    t = tolower(ENVIRON["MJ_KNOWLEDGE_QUERY"]); gsub(/[^a-z0-9\200-\377]+/, " ", t); k = split(t, tok, " ")
    for (i = 1; i <= k; i++) {
      if (length(tok[i]) < 3 || (tok[i] in isstop)) continue
      w = norm(tok[i])
      if ((w in seen) || out >= max) continue
      seen[w] = 1; out++; print w
    }
    exit 0
  }
  while ((getline w < words) > 0) if (w != "") { nq++; q[nq] = w; ql[nq] = length(w) }
  while ((getline row < list) > 0) {
    split(row, f, "\t"); docs++
    name[docs] = f[1]; id[docs] = f[2]; key[docs] = (f[2] != "" ? f[2] : f[1])
    load(docs, f[1])
  }
  for (d = 1; d <= docs; d++) { total += dl[d]; cost += len[d]; for (j = 1; j <= nq; j++) if (tf[d, j] > 0) df[j]++ }
  avg = docs ? total / docs : 0
  for (j = 1; j <= nq; j++) idf[j] = log(1 + (docs - df[j] + 0.5) / (df[j] + 0.5))
  for (d = 1; d <= docs; d++) bm25(d)

  if (mode == "search") {
    for (d = 1; d <= docs; d++) if (score[d] > 0) printf "%s\t%.4f\t%s\n", name[d], score[d], parts[d]
    exit 0
  }

  # recall: the whole candidate set when it fits the budget, in the order the sources were
  # given (the caller gives them in write order); otherwise the best-scoring sources that
  # fit, then the sources sharing the most rare words with them, each named
  if (cost <= budget) {
    for (d = 1; d <= docs; d++) printf "R\tfits-budget\t%d\t%s\t%s\t%d\t%.4f\t\n", d, name[d], id[d], len[d], score[d]
    printf "S\t%d\t%d\t%d\t%d\ttrue\n", docs, cost, cost, budget
    exit 0
  }
  used = 0
  rank(docs, score)
  for (i = 1; i <= docs; i++) {
    d = order[i]
    if (score[d] <= 0) break
    if (used + len[d] > budget) continue
    pick[d] = "bm25"; why[d] = parts[d]; used += len[d]; seeds = seeds " " d
  }
  # a rare word is one no more than a tenth of the candidates hold (at least two do, so it is
  # shared); a source no score reached is added for the rare words it shares with the picks
  limit = docs / 10; if (limit < 2) limit = 2
  ns = split(seeds, sd, " ")
  for (s = 1; s <= ns; s++) {
    nv = split(vocab[sd[s]], v, " ")
    for (i = 1; i <= nv; i++) if (dfw[v[i]] >= 2 && dfw[v[i]] <= limit) rare[v[i]] = log(1 + (docs - dfw[v[i]] + 0.5) / (dfw[v[i]] + 0.5))
  }
  for (d = 1; d <= docs; d++) {
    ex[d] = 0; shared[d] = ""
    if (d in pick) continue
    nv = split(vocab[d], v, " ")
    for (i = 1; i <= nv; i++) if (v[i] in rare) { ex[d] += rare[v[i]]; shared[d] = shared[d] (shared[d] == "" ? "" : ",") v[i] }
    ex[d] = sprintf("%.4f", ex[d]) + 0
  }
  rank(docs, ex)
  for (i = 1; i <= docs; i++) {
    d = order[i]
    if (ex[d] <= 0) break
    if (used + len[d] > budget) continue
    pick[d] = "expansion"; why[d] = shared[d]; used += len[d]
  }
  for (d = 1; d <= docs; d++) if (d in pick)
    printf "R\t%s\t%d\t%s\t%s\t%d\t%.4f\t%s\n", pick[d], d, name[d], id[d], len[d], (pick[d] == "bm25" ? score[d] : ex[d]), why[d]
  printf "S\t%d\t%d\t%d\t%d\tfalse\n", docs, cost, used, budget
  exit 0
}
