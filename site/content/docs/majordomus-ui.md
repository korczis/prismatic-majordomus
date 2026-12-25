+++
title = "`majordomus ui`"
description = "`majordomus ui`, the primary surface: how it differs from the Cockpit, where every value on it comes from and how a missing one reads, how the first screen stays fast with slow panels on routes of their own, the page without JavaScript, the assets and gates that hold it, and how a screen is added"
weight = 54
[extra]
source = "docs/MAJORDOMUS_UI.md"
+++

{% raw %}

How the delivery is shown to a person: what the UI is, how it relates to the Cockpit, where
every value on it comes from, how it stays fast and current, and how a screen is added. It
describes behaviour as implemented and tested; where the two disagree, this document is
wrong and changes in the same commit as the fix.

- The decision is
  [ADR 0135](https://github.com/korczis/prismatic-majordomus/blob/master/.ai/repo/adrs/0135-majordomus-ui-is-the-primary-surface.md).
- The rule the UI is held to is `project.ui-derived-state`.
- The feature record is `.ai/repo/features/ui.md` (stable since 2026-10-12, when the owner
  accepted ADR 0135).
- The claim a reader can check is `ui-dashboard-cites-its-sources`
  (`docs/claims/ui-dashboard-cites-its-sources.md`), proven by
  `apps/majordomus-cli/tests/ui_surface.rs`.
- The owner's brief, with its reference screens, is
  `campaigns/majordomus-ui-complete-opus-fable-v3-20261011/`.

## Opening it

`majordomus ui` opens the dashboard and `majordomus ui <screen>` opens one screen, named by
the last word of its route (`majordomus ui roadmap` is `/ui/roadmap`). The command does
three things:
- it converges on this checkout's shared server exactly as `serve ensure` does, so a server
  that already answers is used and no second one is started;
- it prints the address alone on standard output;
- it opens that address with the platform's opener.

`--no-open` prints the address and opens nothing. When no browser can be launched, the
command says so on standard error and still prints the address. An unknown screen is
refused with exit 2 before anything is started, and the refusal lists every screen there
is. The command has no `status` and no `stop` of its own: `serve status` and `serve stop`
answer for the server it ensured. `test/cases/2484_majordomus_ui_opens_the_dashboard.sh`
holds this behaviour.

## The product and its technical reference

The shared server of a checkout serves two surfaces a person reads.

<div class="overflow-x-auto" tabindex="0">

| Surface | Mount | What it is |
|---|---|---|
| The UI | `/ui` | the product: the delivery in the project's own words, dense, linked and clickable |
| The Cockpit | `/cockpit` | its technical reference: the registry rendered, one page per capability, object, graph and route |

</div>


The UI is where a person is sent first, and it is not a view of the registry: its navigation
is its screens, its words are the delivery's. It refers to the Cockpit only as the technical
view of what a screen read (ADR 0135), and in the frame:
- the "technical view" link on each line of a screen's Sources disclosure, to the Cockpit's
  page for that capability;
- the technical view of an object a screen names and the UI has no screen of its own for (a
  document, a test, a declaring file, a feature's or a deployment's record), to the Cockpit's
  page for that object;
- the Cockpit entry among the other surfaces in the tool bar, and the tool bar's search, which
  is the Cockpit's search (`/cockpit/search`) until the UI has a search of its own.

Both surfaces are projections (ADR 0012): they hold no data, they compose capabilities
through the executor every transport calls, and the same process serves them under one
content-security policy. The UI is a native surface of the web topology (`web.surfaces`
lists it), declared beside the Cockpit in `apps/majordomus-cli/src/web/discover.rs`.

## The screens

<div class="overflow-x-auto" tabindex="0">

| Screen | Route | Reads |
|---|---|---|
| Dashboard | `/ui` | `repository.info`, `health.report`, `release.version`, `distribution.releases`, `plan.status`, `plan.roadmap`, `mesh.peers`; the queue on its own route |
| Command | `/ui/command` | `commands.list` (its `origin` filter is the screen's tabs), `executions.list`; one execution (`?execution=`) from `executions.get` and `executions.events`: where it stands, its steps, output and outcome, read again until it ends, and withheld from a reader on another host; `capabilities.list` for the capability a command is |
| Intent workspace | `/ui/idd` | `intents.list`, `intents.record` (the chosen intent in full, with the gap and the critique recorded for it, or that none is), `plan.roadmap`, `plan.issues`, `plan.waves`, `plan.next`: the list of intents and the one chosen from it as master and detail — from 1024 px side by side, the list on the left and kept in view while the intent is read, so that at 1280 px both are in the first viewport; one column below that width, the list first (I2911, measured by case 3220), each row with its progress, the criteria met of all from `intents.list` and the issues done of all that serve it from `plan.issues` (I2913) — one intent (`?intent=`, else the first `intents.list` reports executing, then verifying, planned, declared — the rule is printed) with its inspector, the milestones it names in the roadmap's order with what each waits for, every issue of those milestones or naming the intent by wave with its status, priority, blockers and the move its status allows (`plan::Transition`'s own rule, the one `plan.transition` refuses by, I2902), narrowed to one status by `?status=` (I2918) — an intent whose criteria are met while its milestones hold open issues says how many (I2904), and the list is walked with the arrow keys (I2919); `?issue=` opens that issue's move panel on the screen itself, the form the Cockpit's issue page renders, wired by the one module both surfaces load (`share/cockpit/moves.js`, named by the page as `data-moves-lib`) and made by `plan.transition` as an execution, which refuses a move the plan does not allow and names why, the waves those issues occupy with the scope conflicts that serialise them, and their dependency graph over a table of the same edges. Why the intent stands where it stands is asked on its own route (`/ui/panels/standing?intent=`, `intent_realization.explain`, which takes seconds): the sentences its stage and verdict rest on, each unmet criterion with its evidence state, the command that reproduces it and the issues serving it, the work realising the intent with each link's provenance, and its drift. `executions.list` gives every `plan.transition` this server ran on the intent's issues, newest first, each leading to its execution on the Cockpit. The screen reads itself again when an execution of its server ends on `/events`, and says what that channel is doing (below). It decides no status, wave or membership of its own |
| Roadmap | `/ui/roadmap` | `plan.roadmap`, `plan.status`, `intents.list`; one milestone (`?milestone=`) in the inspector, with `plan.issues`: its issues, what can start, its critical path and its neighbours; one intent (`?intent=`) in its inspector: its statement, invariants and criteria with their evidence, and the milestones and issues that serve it |
| Issues & PRs | `/ui/work` | `plan.status`, `plan.issues`; the queue on its own route, one pull request (`?pr=`) in its detail |
| Issues | `/ui/issues` | `plan.issues`, `plan.status`, `plan.roadmap`: every issue, narrowed by `?status=` (the plan's own statuses as tabs), `?milestone=`, `?priority=` and `?q=`, fifty at a time (`?page=`), each leading to its inspector |
| PR Drain | `/ui/prs` | `plan.issues` (one issue, `?issue=`), with what realised it on a route of its own (`/ui/panels/issue-trace`): `trace.issue`, the branches that name the issue, how each stands to the trunk and its commits, each a link where `deploy.observed` states the forge, and the pull request `integration.queue` holds for the branch; `integration.queue` (one count per lane it counted) and `integration.events` on its own route (`/ui/panels/drain`), narrowed by `?disposition=`, `?lane=` and `?q=`, one pull request (`?pr=`) in the inspector with what the executor did to it, the lane's recent activity, and its merges per day over the fortnight the trail ends on |
| Capabilities | `/ui/capabilities` | `repository.info`, `capabilities.list` by kind; one capability (`?id=`) from `capabilities.describe` |
| Mesh | `/ui/mesh` | `mesh.peers`, `mesh.events`, `mesh.state` (live claims); one machine (`?node=`) in the inspector, and who holds each seat of [rule `project.the-cooperation-model-is-the-owners-word`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md) read from the claims |
| Peers | `/ui/peers` | `blackboard.snapshot`, read through the live channel's shared read: every worker of every board and linked machine with its intent and claims, the claims that meet, the reviews and handovers that wait, the typed relations and every source; read again when the channel says the blackboard changed ([Followed live](#followed-live)). A review is answered, a handover taken and a claim of this runtime's current run released from it, each through its capability; which claims are of that run is `mesh.cooperation`'s to say ([Acting on the blackboard](#acting-on-the-blackboard)) |
| CI/CD & Releases | `/ui/delivery` | `distribution.releases`, `release.version`, `release.currency` (whether the work landed since the last release is released: current, owed or overdue, how many commits wait and since when, the release it is measured from and the version required next), `deploy.list`, `gates.model`, `integration.timings` (each check's median, 90th percentile and longest run, and the open heads that waited longest, each leading to its pull request) |
| Deployments | `/ui/deployments` | `deploy.list` (what the layer declares); `deploy.observed` (what the forge recorded: where each environment stands, every deployment to every environment — GitHub Pages among them — and every release, each commit, ref, environment, run and release a link); `delivery.report` on its own route |
| Trends | `/ui/trends` | `delivery.trends`: the series `scripts/pages trends` wrote to `site/data/trends.json` (schema `trends/v1`, never committed, never derived), read from the checkout when the screen is asked. Coverage as percentage lines (lines, functions, regions: covered over total) and wall and queued minutes per run as inline SVG, the slowest job medians in a table and every run's figures as text. A run that measured no coverage is a gap in the line, never zero. A checkout with no such file, or a file of another schema, answers `no trends recorded in this checkout: the series is written by the pages publication`; the screen writes nothing |
| Evidence | `/ui/evidence` | `evidence.report`; one claim (`?claim=`) in its inspector from `evidence.claim`: what settles it, its last run, what changed since, how to reproduce it, and the claims its test also proves |
| Knowledge | `/ui/knowledge` | `knowledge_base.status`, `knowledge_base.candidates`: the candidates awaiting review, newest first and bounded with what is left out counted, the subjects they are about, and whether the deriver is still writing. The review's commands are named as text; the screen promotes and rejects nothing |
| Components | `/ui/components` | `design.components` |
| Documentation | `/ui/docs` | `objects.list` (features, documents), `web.surfaces` |
| Governance | `/ui/governance` | `rules.report`, each rule named and leading to its inspector; one rule (`?rule=`) from `rules.show`: what it states, how it is enforced, the tests that prove it, what is missing, and the rules around it |
| Observatory | `/ui/observatory`, and `/ui/kiosk` as its preset | `mesh.peers`, `mesh.events`, `blackboard.snapshot`, `plan.roadmap`, `distribution.releases`, `release.version`, `health.report`, `economics.runs`, `repository.info`, `rules.report`, `evidence.report`, `quality.report`, `plan.waves`, `distribution.status`, `capabilities.list`: fifteen scenes, each drawn from what its sources answered or named as unavailable with the source's reason ([The Observatory](#the-observatory)) |

</div>


The navigation is `SCREENS` in `apps/majordomus-cli/src/ui/mod.rs` and nothing else. A test
compares it with the dispatcher's arms, so a screen without a route, or a route without a
screen, fails. A screen of the owner's concept that has no producer yet is not in the
navigation: a link to nothing is a dead end.

Every screen has the same shape:
- a hero band, with the screen's glyph, title, tagline and lead, the brand mark lit behind
  them, and a row of KPI tiles;
- a grid of panels — or, on the Intent workspace, a list and the entry chosen from it side
  by side (master and detail, `mj-ui-split`);
- the frame around both: at the top the site's navbar ([below](#the-navbar-comes-from-the-site)),
  beneath it the sidebar of screens with the version card at its foot, and the tool bar with
  the search, the time the screen was read, and the other surfaces (documentation, API,
  Cockpit).

## The navbar comes from the site

majordomus.dev is the reference for how the product looks, and the bar at the top of every
screen — and of every page of the Cockpit — is the site's own navbar (`project.the-ui-wears-the-sites-navbar`), not a bar drawn
after it: the brand and the version, the site's four questions as menus, the search, the theme
toggle, the product, GitHub and the call to action.

<pre class="mermaid">
flowchart LR
  nav["site/data/nav.toml&lt;br&gt;the declaration"] --&gt; partial["site/templates/partials/navbar.html&lt;br&gt;the one renderer"]
  partial --&gt; built["site/public/404.html&lt;br&gt;the built bar"]
  built --&gt;|"scripts/ui navbar --write"| copy["apps/majordomus-cli/src/ui/navbar.html&lt;br&gt;compiled in"]
  copy --&gt; shell["ui/shell.rs&lt;br&gt;every screen"]
  copy --&gt;|"@source"| css["share/ui/ui.css&lt;br&gt;the same utilities"]
  sitejs["site/nav.js, site/theme.js"] --&gt;|"scripts/cockpit-assets"| uijs["share/ui/nav.js, theme.js"]
</pre>


<div class="overflow-x-auto" tabindex="0">

| What | Where it comes from |
|---|---|
| the markup | the site's partial over `site/data/nav.toml`, cut out of the built site by `scripts/ui navbar --write` into `apps/majordomus-cli/src/ui/navbar.html` and compiled in ([`ui/navbar.rs`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/apps/majordomus-cli/src/ui/navbar.rs)) |
| the styles | the utilities that file names, compiled into `share/ui/ui.css` and `share/cockpit/cockpit.css` from the same Tailwind, Flowbite theme and design sheets as the site's `app.css` |
| the menus and the theme toggle | the site's `nav.js` and `theme.js`, served from `share/ui/` and `share/cockpit/` as byte copies `scripts/cockpit-assets` writes and `--check` holds; the theme contract is on `<html>`, where the site's script reads it |
| the search button | the surface's: on the UI it, `/` and Ctrl/Cmd+K lead to the tool bar's search; on the Cockpit it opens the palette |
| the version in the badge | the executable's, where the site names the release it offers |
| the product entry | the UI itself, where the site leads to its published snapshot |
| every other link | the site, at its own address |

</div>


To change the bar, change the site — the declaration or the partial — then rebuild and let
the copy follow: `scripts/site-build && scripts/ui navbar --write && scripts/cockpit-assets`.
`scripts/ui navbar`, which `scripts/ui audit` runs first in the `ui` job, refuses a copy that
is not the built bar, and then compares the bar a browser draws on the site's front page with
the ones it draws on `/ui` and `/cockpit`: every element, its box and its computed styles, in both themes, at
every width the design declares, with the bar closed and with a menu open.

KPI tiles lead to the screen that explains them. A panel whose whole is on another screen
says "View all". A milestone row leads to that milestone on the Roadmap, where the row it
lands on is lit. A capability row opens its detail (`?id=`), a pull request of the queue opens
its detail (`?pr=`), and a machine of the mesh — in its table or as a node of its graph — opens
its inspector (`?node=`); every selection is a URL, so it survives a reload and the browser's
Back.

## What a screen names is a link

Every entity a screen names leads somewhere (I2481):

<div class="overflow-x-auto" tabindex="0">

| What is named | Where it leads |
|---|---|
| an issue, a pull request, a milestone, an intent, a claim, a rule, a capability, a machine | its inspector in the UI |
| a gate | its row in the CI model, `/ui/delivery#gate-<id>`; the gates it implies lead to theirs |
| a deployment | its row on Deployments, `/ui/deployments#deployment-<id>` |
| a deployed commit, the ref it was deployed from, an environment, the run that deployed it, a published release | the forge's page for it, built from the repository address the forge itself gave when it was observed (`deploy.observed`) |
| an issue or a milestone that a milestone's own prose names | its inspector; the prose is the record's, drawn with its markup (`ui/prose.rs`) |
| a command the registry also serves as a capability | that capability's inspector; the two are one when the capability's declared command-line path is the command's invocation |
| a release | the record the distribution publishes for it, at the address `distribution.releases` gives |
| a document, a test, a feature, a rule's or a deployment's declaration | its technical view, the Cockpit's page for that object |
| the public address the delivery report probed | that address |

</div>


A link to a technical view is drawn only when the index holds the object: the source said so
(a rule's own URI, a test the proof found on disk), or `objects.get` resolves it. What the
index does not hold is text, so no link leads to a page that answers 404. Two kinds of name
stay text because nothing derives where they lead: a commit outside the Deployments screen,
since no capability the other screens ask at first paint states the forge's address (the PR
Drain, which asks the queue, and Deployments, which asks what was observed, do link the
forge), and a path that is not an object of the index.

What the forge recorded is read from one observation, taken by `majordomus served forge` and
kept beside the pull-request observation, which `majordomus prs refresh` takes. A checkout
that has never asked says so, with that command, instead of drawing empty tables; the
published snapshot's job asks before it reads, so the public Deployments and PR Drain are not
empty. It then asks `plan delivery` and fails when the publication is still unread for any
reason but "no successful deployment" (I4315, ADR 0227): the roadmap and delivery screens
were published reading `deployed` for no issue, because the reader looked for the release
pointer at its authored path in a gh-pages commit that carries it at `releases/latest.json`.

A list a screen cuts short says so: "The first 8 of 31; 23 more not shown here", with a link
to the screen that shows them all when there is one. Case 1091 and
`apps/majordomus-cli/tests/ui_links.rs` read every screen through a real server and follow
every link under `/ui` and every technical view it draws; one that does not answer fails them.

A pull request's detail is read from the queue's own answer, so it costs no second call: what
the pull request is, every gate with its verdict, the evidence each verdict was read from, why
it stands where it stands, the next action that would move it, the paths it authors and the
factors of its rank. A number the queue did not observe is said to be unobserved.

## Where a value comes from

Every value is a reading: the value at an RFC 6901 pointer into one capability's answer
(`apps/majordomus-cli/src/ui/source.rs`). A tile shows its capability and pointer under its
value. A screen closes with its sources: one "Sources" disclosure at its foot, closed until it
is opened, naming every capability the screen's panels read, once, with how long it took
(I2912). Each panel declares its sources in place and the frame gathers the lines
(`view::disclose_sources`), so no panel carries a footer of its own; a panel fetched into the
screen after it painted (below) hands its lines to the same disclosure, and a source two panels
read from is named one time. Each source is named with how long it took, and with every other
way to ask the same question, as the capability declares them through `capabilities.describe`:
- **API**: the route, linked, so a browser opens the same answer as JSON;
- **CLI**: the command a person types, `majordomus <path>`;
- **MCP**: the tool an agent calls;
- **technical view**: the capability's page in the Cockpit.

Nothing is computed on the UI's behalf:
- A list it shows is a list a capability returned.
- A count is the number at a pointer, or the length of the list there.
- A meter is a picture of the two numbers written beside it.
- A donut draws the counts its legend lists.
- A status word is the source's own word, styled by the design system's status vocabulary.
- A window is the source's own. The merge tiles are labelled with the queue's
  `throughput/window_days`, and the PR Drain's throughput chart counts the trail's merges per
  day over that same window; when the queue states no window, the tile says so and no day is
  counted. The chart's bars are the one thing a screen tallies itself, each from the trail's
  own `merge_succeeded` events of that day, with the count written beside the bar.

Classes that overlap, such as a rule report's coverage, are listed and never summed. What is
missing says so:

<div class="overflow-x-auto" tabindex="0">

| The source | The UI shows |
|---|---|
| answered, and the pointer holds a value | the value (a fraction rounded to two places) |
| answered, and the pointer holds nothing | `none` |
| answered a row without its status word | `unknown` |
| could not answer | `not answered`, with the reason |

</div>


None of them is ever drawn as zero or healthy. The `ui-integrity` and `cockpit-projection`
gates hold the UI's sources exactly as they hold the Cockpit's:
`scripts/ci/cockpit-projection-check` scans both directories. Cases 389 and 547 prove it
refuses, in the UI, a read of the index or the registry and an absent count drawn as zero.

## Fast, and current

**A screen does not wait for its sources** (ADR 0142, rule
`project.no-screen-waits-for-a-source`). It asks for the *latest reading* of each one
(`Context::read`, `capability::readings`): what the process knows now, handed over from
memory. Handlers, git and files are touched by a worker behind the reader, never on the path
of the request.

<div class="overflow-x-auto" tabindex="0">

| The source was | What the reader gets | What happens behind them |
|---|---|---|
| read in the repository as it is now | the reading, at once | read again once it is older than a second |
| read before the repository last changed | the new reading if it lands within 50 ms, otherwise the old one, marked stale | read again, with every other source read in the last five minutes |
| never read in this process | the first reading, waited for | nothing more; past a minute it is said to be pending |

</div>


The repository's own reload is not waited for either. When the repository has changed, a
screen is drawn from the generation the server has, opens with "The repository changed: this
screen shows it as it was, and is being read again", and the next generation loads behind it.
An answer over the API, MCP or the command line still waits for the generation its caller
saw.

A reading says how it stands on its source line. A current one older than five seconds says
its age ("read 12 s ago"). A stale one says "read 12 s ago, before the repository changed;
reading again", and its line carries `data-catching-up`. `ui.js` reads a screen with such a
line again after 0.4 s, then after twice that, up to 6.4 s, until none is left, after every
reading that brought one: the page's first, the minute's, and the one a live channel's change
frame asked for. A change frame is often the only one, and its reading comes back stale whenever
the blackboard takes longer than the 50 ms to read again, which it does under load. A stale value
is never drawn as current.

The first reader of the UI starts one pass over every screen and panel in the background, so
the screen opened next has its sources read before it is asked for. The pass walks `SCREENS`
and `PANELS`; no other list of sources exists.

An answer is not a reading. `execute`, and so the API, MCP and the command line, still run
the handler or return exactly what it would return. Two switches settle a doubt:
- `MAJORDOMUS_CAPABILITY_CACHE=off` makes every reading run its handler and wait for it.
- `MAJORDOMUS_READING_PATIENCE_MS=wait` keeps the readings and makes every read wait for a
  current one. A number sets the 50 ms.

Sources that have no reading yet are asked at once, each on a thread of its own, so a first
paint costs its slowest source rather than the sum of them (`source::ask_all`).

A source too slow for a first paint is a **panel with a route of its own**. The pull-request
queue (`integration.queue`) is `/ui/panels/pull-requests`:
- with `?fragment` the route answers the panel alone, and `ui.js` puts it in place once the
  screen has painted;
- without JavaScript the placeholder is a link to the same route.

While a screen is visible, `ui.js` asks the server for it again every minute, puts the new
rendering in place, and updates the time in the tool bar. That time is when the page was
rendered; each source line says when its own reading is older. This is a refresh and is said
as one. A streamed page and one stream of changed readings replace it in I2487.

The intent workspace also follows the executions its server runs (I2783). Its screen carries
`data-follows-executions`, and the page names the channel (`data-events`, `/events`) and the
Cockpit's one WebSocket client (`share/cockpit/socket.js`, `data-socket-lib`). When an execution
ends there (completed, failed or cancelled), `ui.js` reads the screen again within seconds, once
for a burst and at most every two seconds. It does the same after a reconnect or a gap, which
may have missed an end. After the read time, the top bar says what that channel is doing:
`executions live`, `reconnecting` or `offline`, taken from the socket's own state. The channel
only signals when to read again; the screen still says only what its sources answer. It
carries only this server's executions, so a move another process makes still shows at the
next minute.

How fast is measured, not written here. `majordomus bench` derives a target from every
screen in `SCREENS` and every panel in `PANELS`, cold and warm:
- `system.http.ui.<route>` reads the page over a pinned context.
- `system.http.live.ui.<route>` reads a screen over the live view that `serve` answers from,
  so it pays the per-request git stamp. `system.http.live.index` measures that stamp alone,
  on `/`.
- A panel is measured only by `--profile full`, because its source is the reason it is a panel.

The targets are listed in [`generated/benchmarks.md`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/docs/generated/benchmarks.md).

**A screen over its budget fails the build** (I2489). The benchmark policy,
`.ai/repo/benchmarks/rust/policy.yaml`, declares that a warm screen answers within 100 ms at
p95, for both views. `majordomus bench --check` holds every budget with or without a
baseline and on every host, prints each bounded screen with its value and its bound, and
exits 10 when one is over. The `ui` job of CI runs it before the browser audit:

<!-- majordomus:unrun a benchmark of every screen over a real socket: the ui job of validate runs it, and case 1099 runs it against a fixture -->
```bash
majordomus bench system.http. --transport system --profile ci --no-write --check
```

A regression threshold could not do this: a screen that was always slow never regresses, and
a platform with no baseline compares nothing. The first run of the check found `/ui/command`
at 400-660 ms, where every other screen read 1-21 ms. The first request after the repository
moved is not measured by the bench yet (I2485).

## Followed live

A screen that shows what changes faster than a minute follows the server's live channel instead
of waiting for the minute's refresh (ADR 0176). Its markup names the channel (`data-follow`)
and the module that follows it (`data-follow-lib`, `share/ui/live.js`), which opens it through
`share/ui/socket.js`, a byte copy of the Cockpit's one socket client that
`scripts/cockpit-assets` keeps. The module draws nothing: on every snapshot frame, a
connection's first one included, it asks `ui.js` to read the screen again, and `ui.js` reads one
screen at a time, asking once more after a reading that a frame arrived during. The screen is
rendered by the server, and its reading follows the blackboard's own change generation as well
as the repository's (`crate::change::generation_of`), so a screen read after a change frame
shows that change or says it is catching up with it. The line marked `data-follow-state` says
whether the channel is live, reconnecting or closed, and while it is not live the minute's
refresh runs as on every other screen.
`/ui/peers` is the first such screen. The published snapshot withholds it (I2984): it names
every worker's intent, worktree and machine as they are now.

### Proposing and implementing on the Intent workspace

`/ui/idd` carries the loop from its first step. "What should become true next?" is the form of
`intents.propose`: one sentence, kept word for word, written as an intent record with no
milestone. "Should its ready work start now?" is the Implement panel of the chosen intent: the
server's preview names every issue it would start and every one it leaves, and only its own
confirmation starts anything. A reader on another host is offered no proposal and told why.

### Acting on the blackboard

`/ui/peers` puts the actions the blackboard's records already have beside the records (I2999).
An open review carries the form of `mesh.review.answer` (a verdict and a note), an untaken
handover the form of `mesh.handover.consume`, and a claim of this runtime's current run the
form of `mesh.release`, the only claims that capability lets go of. Each form names the
capability (`data-mj-act`), its route, the input field that names the record and the record.
`ui.js` posts it as JSON to the capability's own route, through the Cockpit's JSON client
(`api.js`). What the server sends back is what any HTTP client gets. The page has no session of
its own, so the operator names the session to answer or take as once, above the table.

Everything about an action is read from `capabilities.describe`: the route, the title, and the
execution policy. The policy decides whether this reader is offered the action
(`ExecutionPolicy::admits_remote`, the router's own test) and whether the page asks before it
runs (`needs_confirmation`). A reader on another host is offered no form, and each panel says
why in the words the route would answer (ADR 0126). Buttons are rendered disabled and enabled by
the script, so a page without it offers nothing it cannot do.

A refusal is shown with the capability's own code and reason, and the row stays. An answer the
capability accepted changes nothing on the page. The form says it waits, and the row leaves
only when a reading of the screen no longer holds the record, which the blackboard's next frame
brings. The line marked `data-mj-acted` then says it is done. Nothing is decided on a timer.
What an operator typed in a form survives the screen being read again on every frame.
`test/cases/5076_blackboard_actions_go_through_capabilities.sh` proves it in a real browser at
desktop and phone width. It holds the frames back to show that the row waits for the blackboard,
then reads the page from another host and finds no action offered.

## Reading a document

The Documentation screen reads every document of the repository in place:
`/ui/docs?document=docs/DIAGRAMS.md` is that document, with its links leading to the documents
they name, its code highlighted and its diagrams drawn by the site's viewer
([in the app](@/docs/diagrams.md#in-the-app)).

## Relationship graphs

A relationship the source records is drawn as a graph: the dependencies between
milestones (laid out in their direction; a node opens that milestone's inspector), the open pull requests that depend on one another
(a dependency already merged is not drawn; one the queue does not hold is a small node that
leads to the forge), and the mesh's machines, the runtimes they run and the sessions those
hold (laid out by force, sessions as small leaves labelled when selected). The server puts the nodes and edges on the page (`view::graph`). The vendored
Cytoscape, loaded only by a screen that has a graph, draws them:
- in the tones of the design system, read from the stylesheet;
- with a layout that does not animate under reduced motion;
- with nodes that lead where their row is.

The table of the same edges stays beneath the graph, and it is what a reader without
JavaScript, or without the library, reads. Only nodes that take part in an edge are drawn.

## The Observatory

The other screens are rows for a person who came to decide something. The Observatory is the
same facts as a picture, for a display nobody is sitting at (ADR 0158). It is one screen and it
adds no capability:

<div class="overflow-x-auto" tabindex="0">

| Route | What it is |
|---|---|
| `/ui/observatory` | the screen, inside the application's frame |
| `/ui/kiosk` | the same screen, projection and script, filling the window over the frame, for a display left running |
| `/ui/screensaver` | a permanent redirect to `/ui/kiosk`, its better name |
| `/ui/obsrvatory` | a permanent redirect to `/ui/observatory` |

</div>


The scenes are one list, `SCENES` in `apps/majordomus-cli/src/ui/observatory.rs`. Each
declares its label, the capabilities it requires, what its marks mean, the screen that shows
the same facts as rows, how long it stays, and its character:
- a **semantic** scene binds marks to records: a machine, an event, a milestone, a release;
- an **ambient** scene is decoration, is labelled as decoration, and stands for no fact.

<div class="overflow-x-auto" tabindex="0">

| Scene | Label | Requires | Its rows |
|---|---|---|---|
| `mesh` | Mesh Cosmos | `mesh.peers` | Mesh |
| `activity` | Event River | `mesh.events` | Mesh |
| `intents` | Intent Nebula | `plan.roadmap` | Roadmap |
| `tokens` | Token Spectrum | `economics.runs` | Evidence |
| `heartbeat` | System Pulse | `health.report` | Dashboard |
| `delivery` | Delivery Tree | `distribution.releases` | CI/CD & Releases |
| `coop` | Cooperation Choreography | `blackboard.snapshot` | Peers |
| `proof` | Proof Lattice | `rules.report` | Governance |
| `claims` | Claim Ledger | `evidence.report` | Evidence |
| `surface` | Surface Atlas | `quality.report` | Capabilities |
| `waves` | Wave Front | `plan.waves` | Roadmap |
| `matrix` | Release Matrix | `distribution.status` | CI/CD & Releases |
| `registry` | Registry Treemap | `capabilities.list` | Capabilities |
| `ladder` | Milestone Ladder | `plan.roadmap` | Roadmap |
| `ambient` | Ambient Intelligence | nothing: it is decoration | Dashboard |

</div>


The table is a reading aid; the list in the module is what the page, the script and case 3011
read, and the page prints each scene's own `requires`.

The cooperation scene (`coop`) is the blackboard's (I2985, ADR 0176). It asks
`blackboard.snapshot` exactly as `/ui/peers` asks it and joins no journal of its own, so the
wall display shows the workers that screen shows: a board peer with no mesh session is a dancer,
and a peer and a session are one dancer only where the blackboard joined them. Board peers stand
on the inner ring and mesh sessions on the outer one, bright while they are here. A ribbon is a
claim, thick when exclusive and rose when the mesh marked it conflicted; a line joins two workers
whose claims meet, solid when the conflict is confirmed and dashed while it is potential; a
thread carries a review from the worker who asked to the worker it asks; the sparks at the
centre are the untaken handovers and the reviews asked of nobody the blackboard found, because
the journal names no recipient for a handover. The scene carries each worker's key, a short name
(its board position or its session's own name), where it was found, whether it is here, its
client and the kind of each claim, and never an intent, a scope, a path, a worktree, a branch or
a machine; a source the blackboard could not read is named with its state, not its reason. Those
are `/ui/peers`'s to show, and the scene links to it.

The scene declares the channel it follows (`follows` in `SCENES`): the blackboard's,
`/events?follow=blackboard&frames=snapshot`. The script opens it through the UI's one socket
client, where the page names the live channel, and reads its page again on every snapshot frame,
a connection's first one included, one reading at a time. A reading whose blackboard was read
before the change that asked comes back `catching_up`, and the page is read again after 400 ms,
doubling to 6.4 s, until it is current. The status says how the scene is fed: pushed by the
server, opening or reconnecting its channel, or read every minute once the channel is closed;
the stage carries the same word in `data-channel`. Case 5074 holds it in a real browser: an
announcement made after the page loaded is drawn without a reload, at desktop and phone width.

The last seven (`proof` to `ladder`, ADR 0160) read what the repository proves and need no
mesh, so they are drawn on the public site too. They are counted, never estimated: a mark is a
rule, a kind of claim, a measured count, a wave or a check, and where a source reports more
items than a display holds the scene groups them and says how many it drew. They are drawn with
p5 in instance mode onto a surface of their own that the director composes onto its stage, from
`share/ui/observatory-kiosk.js`; p5 is the pinned library `scripts/cockpit-assets` copies into
`share/ui/vendor/`, is not committed, and is loaded only when one of these scenes is shown. A
checkout built without it says "p5 is not built here" on the stage and keeps the same facts in the
table below it.

The page carries its whole projection as one document, `observatory/v1`, in the
`data-observatory` attribute of its section: when it was observed, the revision, every source
asked with the state it answered in (`answered` or `failed`, with the reason and the time
taken), and every scene with its model. The rule of the screen is in that document:

<div class="overflow-x-auto" tabindex="0">

| A scene's sources | The scene |
|---|---|
| answered, with something to draw | `available`, with a model |
| answered with nothing to draw, or could not answer | unavailable: no model, the source's own reason, and the script does not rotate to it |

</div>


A scene is never drawn empty, never drawn with stand-in marks and never replaced by a picture
of health. An event of the mesh is projected as its identity (stream and sequence), its kind,
its node, its logical time and its wall time, and never as its body.

The status word says how the page was read:
- `LIVE`: read again within 90 seconds. The script asks for its own page every 60 seconds, and
  between those readings follows the mesh journal from a cursor every 3 seconds through
  `observatory.events`, which answers only the events above the cursor, projected exactly as
  the scene projects them. An event delivered twice is one mark, the river holds at most 200,
  and both readers back off to 120 seconds when the server does not answer;
- `RESYNCED`: for ten seconds after the cursor named a clock the journal never reached (another
  runtime's journal, or one that restarted); the page was read again at once;
- `STALE`: not read again within the bound;
- `REPLAY`: a scene of the mesh drawn from the repository's recording, with the time it was
  recorded;
- `SNAPSHOT`: the public site, which reads nothing again and names its revision.

Without JavaScript the same projection is a table: one row per scene, with its state in words
(`available`, `decorative` or `unavailable`), its meaning or its reason, what it requires and
the link to its rows.

A reader's choice of a scene holds for five minutes, then the rotation resumes. New events of
the journal interrupt the rotation for the river once the scene shown has had 12 seconds, and
at most once every 120 seconds, so a busy journal cannot hold the display; a reader's choice is
never interrupted. A scene whose
renderer throws is quarantined for the rest of the display's life: the rotation skips it, the
others go on, and the scene says `QUARANTINED` with what failed when a reader asks for it.
Nothing on the screen starts work or writes a record.

The display's own state is readable for an inspector or an evidence run: the section's
`observatory` property answers `data()` (the projection it is drawing now), `quarantined()`
and `trace()` (the last 24 choices of the rotation with their reasons). The evidence of the
gates is taken through it by `scripts/lib/ui-observatory.mjs`.

On the public site the process that takes the snapshot runs no mesh and no server, so the
blackboard it reads holds no worker. There `mesh`, `activity` and `coop` draw the recording the
repository carries (`.ai/repo/observatory/recording.json`, read by `observatory.replay`), and
the status says `REPLAY` with the time it was recorded and `not live`. A scene the recording
does not carry is unavailable and says why; a recording that cannot be read is a failed source,
never a scene. The cooperation scene replays only a recording of the blackboard's model: the
recording committed on 2026-10-14 predates it, so the scene says that its recording is of an
earlier model and is not drawn until it is captured again. `tokens` is unavailable while no run
is recorded.

The recording is the answer of `observatory.capture` on a server that runs the mesh, saved as
it came and committed. It names nothing by its identity: machines are `machine 1`, `machine 2`
in the order the mesh listed them, runtimes are ordinals, the blackboard's workers are
`worker 1`, `worker 2` in the order it listed them (a conflict's sides and a review's thread
name those ordinals), and an event keeps its kind, its logical clock and its time. Its manifest names the capabilities it was read from,
the window of events it holds (first and last time and logical clock) and what was removed
and why; `observatory.replay` refuses a recording with an event that lacks its kind, clock or
time, naming the event. A recording is a moment; it is replaced by capturing again. What is still open is in [What it does not do yet](#what-it-does-not-do-yet).

## Without JavaScript

Every screen is complete HTML, and the menu of a narrow screen opens with a checkbox and its
label. `share/ui/ui.js` is the only script of the UI's own: it pulls in slow panels, refreshes
the screen, draws graphs, loads `live.js` on a screen that follows the live channel, wires the
actions `/ui/peers` offers ([Acting on the blackboard](#acting-on-the-blackboard)), reveals
the bar's search button and keeps the sidebar beneath the bar. The bar's menus and theme toggle run on the site's own two scripts. The one inline script is the theme
statement the policy allows by its digest, the same one the Cockpit ships. A served test
asserts that the UI and the Cockpit carry one identical policy.

## Assets and design

The UI's files live in `share/ui/`.

<div class="overflow-x-auto" tabindex="0">

| File | How it is made | Committed |
|---|---|---|
| `ui.css` | compiled from `share/ui/src/ui.css` by `scripts/cockpit-assets`, beside the Cockpit's stylesheet; `--check` fails when either is stale | yes |
| `nav.js`, `theme.js` | copied byte for byte from `site/nav.js` and `site/theme.js` by `scripts/cockpit-assets`; `--check` fails when either differs | yes |
| `favicon.svg` | written from the canonical mark by `majordomus generate` | yes |
| `vendor/cytoscape.min.js` | copied from the pinned npm package by `scripts/cockpit-assets`; a distribution without it is never asked for it, and each graph's table stands instead (I2900) | no |

</div>


The `ui` class of the CI model (`.ai/repo/ci/gates.yaml`) selects the asset check, the probe,
the design gate and the UI audit whenever a file under `share/ui/` or
`apps/majordomus-cli/src/ui/` changes.

The stylesheet imports the tokens, the status vocabulary, the primitives and the kit from
`share/design/`, where the site and the Cockpit import the same files. Every colour is a role,
a status or a tone; none is a literal. The markup names what a thing is, never a utility
class, because the stylesheet compiles only what is written in it — except the site's bar,
which is the site's markup and is compiled from its copy. The components are `crate::web::kit`'s, the
same ones the Cockpit draws and the site's templates are held to ([the
kit](@/docs/design-system.md#the-kit)). The icons are the kit's,
declared once in `site/data/kit/icons.toml` and compiled into the crate by `majordomus
generate` (`apps/majordomus-cli/src/ui/icons.toml`); a test holds the two equal.

## Choices are addresses

What a reader picks on a screen is in its URL: a tab, a search, a row, a dependency, an
issue. Every control is a link or a GET form to the same screen with the choice in its query,
so a view can be bookmarked, shared and reloaded, the back button undoes a choice, and the
screen needs no script to be used. A value a link carries is read as the source's own
vocabulary or dropped: a disposition or lane is a word of the queue (lower case, digits,
underscores), an issue is a word with the plan's one record id grammar (a capital letter and
three or more digits, as `majordomus plan ids` reads it; I2901), a pull request is a number;
anything else is not echoed. The issues a pull request names, in its title or its branch, are
the words of that grammar whose record the tree holds — `V603` when `V603.yaml` is under the
plan's issues, never a word with the shape and no record. On the PR Drain the choices travel to the deferred panel's route, so the slow
part of the screen answers the same question as the rest of it.

## Adding a screen

1. Add a module under `apps/majordomus-cli/src/ui/` that asks its sources with
   `source::ask_all` and composes `view` components from readings, never a value of its own.
2. Add it to `SCREENS` in `ui/mod.rs` with its icon, and its arm to the dispatcher.
3. A source too slow for a first paint becomes a panel route in `PANELS`, drawn as a
   placeholder with `data-panel-src`.
   Either list makes the route a benchmark target; nothing else is edited.
4. Lead somewhere: a tile with `kpi_to`, a panel with `panel_to`, a row with a link.

## On the public site: a snapshot

The UI is a projection a running process answers, and the public site is files. So the site
carries the UI as a **snapshot** at `/ui/` (ADR 0141): the UI's own answers, read once at the
commit the site publishes, written down.

```sh
majordomus web report ui-snapshot --limit 20
```

It writes into `target/web/ui-snapshot`. `--limit` bounds the pages and `--budget-seconds`
the time spent on the pages the screens link to; the command's own help states the defaults.

The command builds the same UI the server routes to, in-process, and asks it for every screen
and panel, then for the pages those link to: one page per family in turn (every rule's
inspector, every claim's, every issue's) until `--limit` pages are written or
`--budget-seconds` have passed, whichever is first. The screens and panels are written whatever
they cost. The families take their turn by name and each gives its least page first, so the
order a reading met the links in decides nothing. The PR Drain, the Dashboard's pull-request
panel, Evidence and the Mesh draw what the forge, the nearest validated run or the mesh said at
that minute: each of their pages is written, but nothing they link to enters the snapshot
through them, and a view by what only that minute had (a pull request, the drain's tabs and
search, a node, a claim of Evidence) is no page. A view by what the commit holds stays one:
the drain's inspector of an issue, which the Issues and Roadmap screens link. So the page set
is the commit's and the bound's, and a second snapshot of one commit holds the same pages
(I4925). It renders nothing itself. What it
changes is only what a file cannot do that a route can:

<div class="overflow-x-auto" tabindex="0">

| In the UI | In the snapshot |
|---|---|
| a link to another screen or inspector | a relative link to that page's file; an inspector's query is a directory (`governance/_rule/<id>/`) |
| a link to a page past the bound, a pull request of the PR Drain, a claim of Evidence or a node of the Mesh, a filter of several fields, a form, the API | the snapshot's page about the live UI, carrying the path the link meant |
| a link to a page of the Cockpit: the "technical view" of a source or of an object | that page of the Cockpit's own snapshot at `/cockpit/` when it holds it (ADR 0147), and the page about the live UI when it does not |
| a link to a surface a publication holds (`/rustdoc`, `/openapi.json`) | unchanged |
| a link into the served documentation (`/docs/…`) | the same page of the published site |
| the script reads the screen again every minute and follows the executions of its server | it does neither: the body carries `data-snapshot` |
| a slow panel is a placeholder (`data-panel-src`) the script fills once the screen has painted | the panel itself, already read: the snapshot asks every page with the `X-Majordomus-Snapshot` header and the UI puts each panel where its placeholder stood |
| a move (`data-live-move`): the workspace's primary action, a move in the table of an intent's work | a disabled control naming the same move, with "live only" beside it leading to the move's route, which the snapshot relinks to its page about the live UI (I2910) |
| "Read at" in the tool bar | also a notice on every page: the commit, the time, the executable, and a link to the live UI |

</div>


A snapshot knows what the UI could read where it was taken. A Pages runner has no mesh, no
recorded forge observation and no running execution, so those panels read `none`, `unknown`
or `not answered`, never zero. A snapshot is not evidence of the live state of anything: for
that, run `majordomus serve` in a checkout and open `/ui`.

**Evidence is the exception.** A Pages runner does have a record of the tests: the `evidence`
artifact the validation of the same commit, or of its nearest ancestor, recorded. The snapshot
job puts that run's ledger in place before the UI is read. A publication whose evidence screen
would still show more claims as not run than the declared baseline is refused
(`scripts/pages published-evidence`, rule `project.published-evidence-is-what-ci-recorded`).

The directory declares itself (`surface.json`) as the surface `ui-snapshot`, mounted at `/ui`,
`published-only`, built from the commit it was read at. A process serves the UI at `/ui` and a
publication holds the snapshot there, and `majordomus web validate` holds both without a
collision. `snapshot.json` beside it lists every page written, every page left to the live
UI, and what ended the reading (`complete`, `limit` or `budget`). `test/cases/1092_the_ui_snapshot_holds_every_screen.sh` and
`test/cases/1093_the_ui_snapshot_links_nothing_absent.sh` hold it to this.

The Cockpit is published the same way, by the same exporter (ADR 0147,
[`COCKPIT.md`](@/docs/cockpit.md#on-the-public-site-a-snapshot)). It is written after the UI's
snapshot: it reads first the Cockpit pages the UI's snapshot wanted to link to, and then leads
those links to the pages it wrote, so a capability a screen cites is a page a reader can
open. Each surface is read once. `test/cases/2982_two_snapshots_link_what_the_other_holds.sh`
holds it.

The published snapshot is held to the trunk (`project.the-published-ui-is-the-trunks`). The
publication model declares that a publication holds it (`deploy.snapshots` in
`.ai/repo/ci/pages.yaml`), `scripts/site-deploy` refuses to publish a site without one read at
`HEAD`, and `scripts/pages verify-ui` asks the public site for it after a deploy and inside the
`pages-live` gate: the commit `surface.json`, the banner and `snapshot.json` name, and every
page the record lists. A snapshot that stopped at its bound passes and the probe states what
it left out; one that is missing, names an older commit or does not say what ended its
reading fails. `docs/GITHUB_PAGES_ARCHITECTURE.md` has the details and
`test/cases/2983_the_published_ui_is_the_trunks.sh` holds them.

The first screen leads only with figures the reader of a snapshot can decide. That process is
no server, so `health.report` says `unknown` for the attached clients and the mesh runtime and
therefore for the whole report. The Dashboard's health figure is the report's `repository`
verdict instead: the worst of the dimensions that describe the repository and not the process
serving it. The Health panel below it still lists every dimension with its own word. Where no
mesh runtime is active the mesh figure reads `Mesh active: no` and counts no machines. The
probe refuses a published first screen with an undecided figure, and
`test/cases/1092_the_ui_snapshot_holds_every_screen.sh` holds the snapshot to the same.

## What it does not do yet

- An intent is proposed from the command line (`majordomus intent propose`): `/ui/idd` shows,
  explains and moves the work but has no form that writes a new intent.
- A running execution is followed in the panel that started it; there is no page of its own yet
  (I4483). An action on a mesh node waits behind the executor (V5); the inspector says so.
- There is no Settings screen: no capability holds a reader's settings.
- CI timings are what the open pull requests' latest runs took, measured from the recorded
  forge observation (`integration.timings`); there is no history of runs yet, so no trend is
  drawn.
- Milestones carry no dates, so the roadmap is a sequence and a graph, never a calendar.
- The Observatory's replay on the public site is as old as the last capture that was
  committed; nothing captures one on a schedule. Between readings of its page the river
  follows the journal by asking for the events above its cursor, and only the cooperation
  scene is pushed (the blackboard's channel). Its gates and
  the measurements behind them are in `.ai/repo/benchmarks/observatory/manifest.json`; a
  frame rate there is headless Chromium's on the machine it names, not a panel's.
{% endraw %}
