+++
title = "Landed is not released"
description = "Work on master helps nobody until it is in a release, and a release helps nobody until every surface offers it. How Majordomus measures the version from the public contract, gives the writer a starter and the tag an owner, measures how long landed work has waited, and holds the site to the release that was published."
template = "page.html"
[extra]
lang = "en"
related = ["written-once-derived-everywhere/", "automation-is-a-capability/"]
[extra.translations]
cs = "pristalo-neni-vydano/"
+++
{% raw %}

A change that reached master is finished for the session that made it. For everybody else it does not exist yet: the installer resolves a release, not a commit, and the site, the archives and the changelog speak of releases. Between landing and releasing there are four questions, and on this repository each of them was once answered wrong while every check stayed green. Which version does the release take? Who cuts it? How long has the work waited? And does every surface offer what was published?

## The version is measured, not claimed

`feat:` means minor and `fix:` means patch, by convention. That convention describes what an author believed, not what a caller can still call. Between `v0.3.1` and `0.4.0` the command `majordomus scope classify` left the command line and every gate stayed green, because no gate was looking at the surface.

[ADR 0051](@/adrs/adr-0051.md) (proposed) moved the decision onto the surface itself. The capability registry is the one declaration that MCP, HTTP, OpenAPI and the command line are projections of, and its generated file is committed at every commit and every tag, so two releases can be compared without building either. What a caller can hold is compared: a capability's identity, its tool, its route, its command and both of its schemas. Schemas are compared as contracts, in both directions. An input accepting more is compatible and demanding more is breaking; an output promising less is breaking. A constraint the comparator has no rule for is counted breaking rather than guessed at, because a false major is an argument someone can win, and a false patch is a caller who finds out by breaking.

[`majordomus release analyze`](@/docs/cli/release/analyze.md) gives the verdict and `--explain` says why each movement counts. The gate `version-surface` refuses a change whose declared version is below what its surface requires, before it lands. The rule is [project.the-version-is-measured](@/rules/project-the-version-is-measured-2.md), and the changelog is no file anybody writes: it is one typed value rendered by the same module, on the command line, over HTTP and over MCP.

## A writer needs a starter, and a tag needs an owner

The measurement worked, the gate worked and the writer, [`majordomus release bump`](@/docs/cli/release/bump.md), worked. Until 15 September 2026 a search of the repository found `release bump` only inside error messages advising a person. A complete, tested mechanism with nobody to start it is, in CI, indistinguishable from a wired one.

The starter is a workflow that asks on every push that can move the surface and on a clock, runs the analysis, and when the declared version is too low, bumps, derives and opens a pull request. It does not tag. A tag starts the release pipeline, and creating it is a decision; case 353 refuses a variant of the workflow with `git tag` appended. Since 16 October 2026 the decision has an owner: the release seat of [Seats, not names](@/seats-not-names.md) cuts a release whenever master holds landed work past the last tag, not once per milestone. The tag still waits for the tagged commit's own `ci` to have succeeded.

## How long the work has waited

A rule that says "release whenever there is something to release" is a cadence, not a measurement. Master could hold a day of landed work past the last tag while every check, the brief, doctor and the delivery screen stayed green. `release.currency` (I3070) is the measurement, and every surface that shows it reads the one answer: `majordomus run release.currency`, `GET /api/v1/release/currency`, the MCP tool `majordomus_release_currency`, the brief, doctor and the delivery screen of the UI.

It is made of three readings of git, taken when it is asked:

<div class="overflow-x-auto" tabindex="0">

| reading | what it is |
|---|---|
| the last release | the newer of the newest release record and the newest `v*` tag the trunk contains, since a tag is pushed before its record lands |
| the landed work | every commit of the trunk past that release, except merges and release commits |
| the wait | the age of the oldest landing that brought anything else, from when the trunk first held it |

</div>


The last reading is the subtle one. A combined top is composed for hours and lands by a fast-forward, so its commits are older than its landing. The wait is read from the reflog of the clone's remote-tracking trunk, which sees a landing no earlier than it lands: a lower bound. Where the reflog does not show it arrive, as in a fresh clone, the commit time is used and the answer says "at most": an upper bound. The forge's own merge time was weighed and measured on 21 October 2026; the reflog saw each of the last four landings 12 to 94 seconds after it, against a threshold of six hours, and reading it costs no network at all.

The stance is `current` when nothing has landed past the release, `owed` when something has, `overdue` past six hours by the reflog, and `unknown` with the reason. A bound alone makes nothing overdue, so a top that has just landed does not read overdue for the hours it took to compose.

## The tag comes first, the record second

A release record carries what is known only after publishing: the archives' names, their digests and the release page. So it cannot be written before the tag, and it is proposed after publication on `release/record-<tag>`, where its pull request needs a full run of its own. Until I2054 the gate that refuses a published tag with no record refused it on every head in that window: on 8 October 2026 four pull requests about other things went red on it. Now a tag whose record a fresh enough branch proposes, or whose release run the forge shows, is `pending` and passes, for up to a day. Past that grace, a tag with no record is refused on every head. The procedure is in [`docs/DISTRIBUTION.md`](@/docs/distribution.md).

## The site offers what was published

On 12 October 2026 v0.21.0 was tagged at 09:43 UTC, its six archives were published and at 10:23 its `releases/latest.json`, which the installer resolves, was on the site. The homepage beside the install command went on offering 0.20.0 for as long as the record took to reach master, an hour or two. Each check read one surface at a time, and each surface was right about its own source. On 6 November the same happened on the pre-release channel: alpha.10 was published, and three deploys of master that evening rebuilt the hero as alpha.9 and took alpha.10's document off the site.

The rule [project.the-site-offers-the-release-it-published](@/rules/project-the-site-offers-the-release-it-published-1.md) ends it with one derivation. The site build takes the newer of two readings of one fact, the newest release record and the `releases/latest.json` the published branch already serves, writes the result into `build.json`, and every page that names a release reads that and nothing else; the pre-release beside it is derived the same way. A deploy keeps every release document the published site serves that the build does not carry. A build whose pages, `build.json` and served metadata disagree is refused before it is pushed. After each deploy, the live homepage, `/releases/latest.json` and the newest GitHub release are read together: one version passes, a disagreement younger than the declared window is a publication in flight, and an older one fails. Since I4530 the page is also read as a person sees it: `scripts/release-probe` renders the published homepage in a real browser after every deploy and after every release, holds its trust strip, navbar badge, hero and footer to what was published, and keeps a screenshot as the run's artifact.

## What is not done

[ADR 0051](@/adrs/adr-0051.md) and [ADR 0131](@/adrs/adr-0131.md) are still `proposed`; the rules that carry them are active and blocking.

`release.currency` reports and does not refuse: doctor warns on `owed` and `overdue`, and nothing stops a landing because the release is late. The tag is still a decision the release seat takes, and the record still needs its own pull request and run after each publication; the lander reopens such a pull request so that its run starts, because the workflow token that opened it starts none. For up to a day, the gate trusts a record branch rather than a merged record. And a fresh clone, such as a CI runner, has no reflog of its trunk, so there the wait is only ever an upper bound.

The manual is [`docs/RELEASE.md`](@/docs/release.md) for the version and the changelog, and [`docs/DISTRIBUTION.md`](@/docs/distribution.md) for the tag, the pipeline and the record.
{% endraw %}
