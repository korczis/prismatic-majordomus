+++
title = "The README and the launch page say that the task cycle calls no model and name the two parts that ask one when run by name (the optional advisor consult and the economics measurement), and that an expedited landing is an override on the owner's recorded word, and a test fails when either stops being what master does"
description = "README.md and docs/LAUNCH.md say that the task cycle calls no model, and they name the two"
weight = 273
[extra]
claim_id = "readme-claims-bound"
status = "guaranteed"
source = "docs/claims/readme-claims-bound.md"
+++
{% raw %}

## What it means

`README.md` and `docs/LAUNCH.md` say that the task cycle calls no model, and they name the two
parts of the product that do ask one, each only when somebody runs it by name: the optional
advisor consult (`scripts/advisor-consult`) and the measured sessions of `majordomus economics
run`. The launch page also says that an expedited landing is an override on the owner's recorded
word, and names the rule that governs it.

## Why it exists

An audit on 2026-10-08 named the README's sentence "never invokes a model" false, because the
advisor consult already carried questions to advisor tools. A public sentence that stops being
true gives no error by itself, so this one is held by a test.

## How it works

The case reads both pages, the homepage and manifesto data (`site/data/marketing.toml`,
`site/data/manifesto.toml`), `docs/CONCEPTS.md` and `site/content-src/the-bet-on-a-layer.md`, and
refuses an unqualified sentence saying that the product never invokes or calls a model. It
requires `README.md` and `docs/LAUNCH.md` to name the advisor consult while
`scripts/advisor-consult` exists with a model adapter under `scripts/lib/advisors`, and the
measurement while `apps/majordomus-cli/src/economics/runner.rs` exists; a page that still names
a part the tree no longer carries fails too. The launch page's sentence about expedited landings
must stand while `project.an-expedited-landing-is-the-owners-word` does. Every refusal is proven
on a planted copy of the pages.

## How to see it

```bash
bash test/run.sh 5242_readme_claims_bound
grep -n "advisor-consult\|economics run" README.md docs/LAUNCH.md
```

## What it does not cover

Only these six files are read, not every page of the site, and the README's sentences about
baselines are not judged. The case recognises the parts it names by their files: a new part
that asks a model is not found by it. A person's own agent calls a model all the time; the claim
is about Majordomus, not about the worker it supervises.
{% endraw %}
