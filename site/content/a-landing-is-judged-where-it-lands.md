+++
title = "A landing is judged where it lands"
description = "A green check judges a pull request's head, and what lands is that head merged into a master that has moved since. How Majordomus decides the relation with git rather than the forge, lands by a compare-and-swap, pays one run for a train of stacked heads, judges a combined top before it is pushed, and refuses a merge that would prove more than its head."
template = "page.html"
[extra]
lang = "en"
related = ["seats-not-names/", "silence-is-not-a-verdict/"]
[extra.translations]
cs = "pristani-se-posuzuje-tam-kam-pristava/"
+++
{% raw %}

A green check is a verdict on one commit: the head of a pull request, merged into the master of the moment the run started. What lands is something else. It is that head merged into the master of the moment it lands, and on a repository where several sessions land work every hour, the two are rarely the same tree.

[ADR 0101](@/adrs/adr-0101.md) (proposed) states what Majordomus does about it in one sentence, and [`docs/INTEGRATION.md`](@/docs/integration.md) opens with it: it does not merge a list of pull requests. It integrates the next provably safe change into the current master, verifies that it landed, discards what it assumed, and decides again from what is there now. The rule that carries this is [project.integration-follows-the-current-master](@/rules/project-integration-follows-the-current-master-3.md). The rest of this article is what each of those clauses costs and what it buys.

## The forge's word is not read

The forge has an opinion on every pull request: a `mergeable` flag. Majordomus never reads it. This repository resolves its derived files with a merge driver of its own (`merge=derived`), declared per clone, which the forge cannot run, so the forge calls nearly every pull request conflicting.

The relation to master is decided by git instead: `git merge-tree --write-tree` with the drivers, and `git check-attr merge` for which paths are derived, according to master's own `.gitattributes`. It is decided on exactly the head the forge reported. A head that moved during the refresh is `unknown` until the next one, and so is a relation where git could not say which paths are derived, never "nothing is derived". A relation is cached only under a pair of full commit ids, and an `unknown` is never cached.

The answers have names that say what git found. A head whose every commit is on master already as an equal patch is `patch_ids_upstream`: it landed by another road. A head that does not contain master but whose merge writes its own tree, while everything master has and it lacks is a merge commit, is `carries_master`. One change on master the head never saw, and it is `behind`.

## Decided twice, then a compare-and-swap

`majordomus prs drain` holds nothing between steps. It observes the forge and builds the queue, takes the first `ready` pull request, observes again, and acts only if the second decision names the same master, the same head and still says `ready`. Anything else is recorded as `stale_decision`, and the next step starts from a new observation.

The act itself is a non-forced fast-forward of master to the head. The owner chose it on 22 October 2026 (I3910), and the reason is in the branch protection: it does not require a branch to be up to date, so a merge commit pinned only to the head could land onto a master that moved after the decision, and two executors could each land one, the second with a tree nobody judged. A non-forced update of a ref is a compare-and-swap the forge enforces. Unless master is still an ancestor of the head, it is refused with `Update is not a fast forward`, and master therefore always holds exactly the tree the checks judged. The refusal is not a failed landing: it is recorded as `merge_failed` of class `stale`, and the drain goes on to decide again.

After the act comes the check of the act. The forge must show the pull request merged, and the fetched master must be what was decided. The landing is recorded with master before and after, its method and the commit master became. Every flag the command takes, and an example that runs, is on its own page: [`majordomus prs drain`](@/docs/cli/prs/drain.md).

The honest price is written down too. Every landing puts every other pull request behind master, and each needs master merged in and its checks run again: one pull request per run of the required check.

## A train pays the run once

[ADR 0129](@/adrs/adr-0129.md) (proposed) pays that run once for several heads. The links of a train are pull requests stacked on each other: the second is brought up to date on the first one's head rather than on master, and says so with a `Stacked on #N` line. Every link's checks run at the same time, each on a head that already holds everything below it. When the lowest link is fast-forwarded to, master is that link, and the next one up contains master and is fast-forwarded to in turn, on the verdict its head already has.

What makes the second landing safe is not the stacking. It is the relation, decided by git again at the link's turn: its merge into the master that now holds the link below must write the link's own tree. A link above one that landed after its head moved is `needs_refresh`, and one above a link closed without a merge is `blocked` until a person decides. A red link costs the links above it one ordinary refresh, which is what each of them costs without a train, and never a merge of a tree nobody judged.

[ADR 0138](@/adrs/adr-0138.md) (proposed) made the train something you can look at. [`majordomus prs trains`](@/docs/cli/prs/trains.md) lists each train with its roots, its tops, the next link at its turn, and per link its position, its depth and what it stands on. The same answer is `GET /api/v1/pull-requests/trains` and the MCP tool `majordomus_pull_request_trains`, and the Cockpit draws it as a graph at `/cockpit/trains`. All of it is read; nothing is fetched, pushed or moved.

## A top is judged before it is pushed

The landing seat of [Seats, not names](@/seats-not-names.md) lands combined tops: one validation run for many members. On 31 October 2026 that run turned out to be the first time anybody looked. Train 13, a top of 29 members, was pushed at 09:12 UTC although the local pre-push plan on it had reported four failed structure gates; its validate run failed those four and more, and the top's pull request was closed 1.6 hours after the push. Train 13b came back red in coverage with 609 uncovered changed items. Train 13c boarded 16 members, each with none, and took 3 hours 17 minutes from its pull request to its merge. That night the owner gave the measure in Czech: fewer than one merged pull request per 30 minutes is a failure of the product.

The procedure that came out of it is in [`docs/INTEGRATION.md`](@/docs/integration.md), and its steps are short:

<div class="overflow-x-auto" tabindex="0">

| step | what it requires |
|---|---|
| a member boards | judged on its own head merged with the current master; a cancelled run is no verdict |
| the composer pushes | only a top that passed fmt, clippy, the crate's tests and the planned gates on the merged, derived tree |
| the pre-push hook | refuses a push of an `integration/train-*` branch whose before-push gates fail |
| a member blocks | it moves to the next train at once, unless its fix is small and ready; then the fix rides in the top as its own commit naming the member |
| a top goes red | each finding is blamed to the member that introduced it, and those members leave |
| a session resumes | it reads master, the heads and the board again before acting on an earlier decision |

</div>


The third row is a blocking rule, [project.a-push-runs-what-ci-would-find-first](@/rules/project-a-push-runs-what-ci-would-find-first-3.md): on a member's own branch the hook reports, because there a red CI run costs one run; on a top it refuses, because every member waits on it.

## A merge must not prove more than its head

The published site counts what each landing delivered, inferred from the trunk's history at the commit it was built from, and the homepage's check refuses a product view whose counts differ from it. A merge commit is part of that history, and it does not exist when the pull request is judged.

On 17 November 2026 the title of top #3077 named issues its head did not prove. Its merge counted two more issues than its head did, master's validation failed in the site, site-probe and interactions jobs and in two suite cases, and #3084 repaired it. Between 1 and 17 November, nineteen commits of the kind "derive delivery observed at the merge of" had landed on master to catch up with merges like it.

Since I4634 the merge is read before it exists. [`majordomus plan delivery`](@/docs/cli/plan/delivery.md) with `--at`, `--merge-title`, `--merge-branch` and `--merge-number` reads a commit as the merge the forge will write, and says so with the source `anticipated_merge`. The gate `merge-delivery` asks it at the pull request's test merge and refuses, with exit 10, when the merged or released tally differs from the committed projection, naming each issue that would move, its cause and its remedy. The landing seat's own merges into a top now name their pull request and branch (`Merge #<n> (<branch>) into the combined top on <sha>`), so a top's head proves its members before the top lands. How the delivery is read is in [`docs/PLANNING.md`](@/docs/planning.md).

## What GitHub shows follows the landing

A landing that changes a plan record leaves GitHub's issues and milestones behind by exactly that change. Until 12 October 2026 a person applied it, and master went red on the day that person was busy for longer than the window. Now every push to master starts a workflow that asks what GitHub does not show yet, applies it, and proves the result with the gate that validation runs too. It holds `issues: write` and nothing broader, runs one at a time, is never cancelled and refuses to apply without the Rust executable. The rule is [project.the-projection-is-applied-at-landing](@/rules/project-the-projection-is-applied-at-landing-2.md).

## What is not done

[ADR 0101](@/adrs/adr-0101.md), [ADR 0129](@/adrs/adr-0129.md) and [ADR 0138](@/adrs/adr-0138.md) are still `proposed`. The practice is in force because the rules that carry it are active and blocking.

The executor decides each link of a train on what git says of it, and does not build a train itself: whoever brings the heads up to date prepares one. A combined top is the landing seat's act, not the executor's, and its record is its pull request. `prs drain --continuous` stays refused until the audit trail holds five verified merges since the last one that could not be verified.

A top's local judgement is bounded by the machine it runs on. A macOS host is not CI's Linux, so a case that passes there can fail in CI, and the UI audit and the site probe are judged in CI only. Below 35 GiB of free disk nobody builds the top's executable, and CI's coverage and Rust jobs are then the only judges of the crate; the composer says so in the top's pull request. And a retitled pull request starts no validation run, so a `merge-delivery` refusal that names its title asks for the run to be repeated by hand.
{% endraw %}
