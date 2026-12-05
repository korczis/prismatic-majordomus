+++
title = "Explorer"
description = "Ask the data this site is built from anything, in SQL or by a preset: the plan, delivery, the object graph, decisions, claims, capabilities, the changelog and sessions, joined in your browser by DuckDB."
template = "explore.html"
[extra]
source = "scripts/lib/explore-tables.mjs"
next = [["Roadmap", "/roadmap/"], ["Milestones and issues", "/plan/"], ["Changelog", "/changelog/"]]

[[extra.presets]]
id = "issues"
label = "Every issue"
view = "table"
sql = "SELECT id, title, milestone, status, stage FROM issues ORDER BY id"

[[extra.presets]]
id = "milestone-stage"
label = "Issues by milestone and stage"
view = "chart"
sql = "SELECT milestone, stage, count(*) AS issues FROM issues GROUP BY milestone, stage ORDER BY issues DESC, milestone, stage"

[[extra.presets]]
id = "findings"
label = "Findings by code"
view = "chart"
sql = "SELECT code, level, count(*) AS findings FROM findings GROUP BY code, level ORDER BY findings DESC, code"

[[extra.presets]]
id = "neighbourhood"
label = "Graph neighbourhood of an id"
view = "table"
sql = "SELECT e.kind AS edge, n.kind, n.label, n.id FROM graph_edges e JOIN graph_nodes n ON n.id = CASE WHEN e.source = 'majordomus://issue/I0001' THEN e.target ELSE e.source END WHERE 'majordomus://issue/I0001' IN (e.source, e.target) ORDER BY n.kind, n.label"

[[extra.presets]]
id = "cadence"
label = "Release cadence"
view = "chart"
sql = "SELECT version, CAST(date AS DATE) AS day, changes FROM releases WHERE date IS NOT NULL AND NOT unreleased ORDER BY date"

[[extra.presets]]
id = "issue-nodes"
label = "Issues joined to their graph nodes"
view = "table"
sql = "WITH ends AS (SELECT source AS node FROM graph_edges UNION ALL SELECT target FROM graph_edges) SELECT i.id, i.title, i.milestone, n.id AS node, count(*) AS edges FROM issues i JOIN graph_nodes n ON n.kind = 'issue' AND n.label = i.id JOIN ends ON ends.node = n.id GROUP BY ALL ORDER BY edges DESC, i.id LIMIT 50"
+++
Every table below is a dataset this build rendered its pages from, flattened to one row per
record and published beside the pages, so a count here agrees with the page that shows it. The
query runs in your browser: DuckDB is fetched from this site on your first query, reads only the
tables the query names, and asks no other address for anything, an extension included. Nothing is
stored; reload the page and the tables are read again from the build.

Pick a preset or write SQL, and join any two tables on their ids. Every id in a result links to
its page, the query and the view stay in the address bar, so a result is a link you can share, and
the panel opens to the full window and closes with Escape.
