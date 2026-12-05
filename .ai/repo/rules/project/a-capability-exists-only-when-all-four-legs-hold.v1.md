---
id: project.a-capability-exists-only-when-all-four-legs-hold
version: 1
kind: rule
title: A capability exists only when it is tested, documented, enforced and visible
description: Every capability module the executable declares is placed in a stable feature of the product model, and every stable feature holds four legs at once — a test proves it, every relevant Markdown names it, a rule of the layer enforces it, and the site shows it — judged by one gate derived from the registry and the product model, with the backlog it arrived to printed on every run.
statement: A capability that is not covered by tests, named in every relevant Markdown, enforced through the layer and visible on the landing, app or home page does not exist; the gate existence-check derives its subjects from the capability registry and the product model, refuses any leg that does not hold, and lets an exemption list only shrink.
status: active
class: blocking
depends_on: [project.new-code-is-covered@1, project.no-claim-without-test@1, project.native-cli-documented@1, project.product-surface-derived@1, project.homepage-tells-a-declared-story@2]
tags: [product, testing, documentation, enforcement, site, doctrine]

x-majordomus:
  tests: [scripts/ci/existence-check, test/cases/5056_a_capability_exists_only_when_all_four_legs_hold.sh]
---

# Rationale

On 2026-12-05 the owner gave the order this rule encodes, in Czech: "co neni pokryto testy,
zmineno ve vsech relevantnich markdowns, enforced via .ai, visible on landing / app page /
home page tak neexistuje, to si zapamatuj a enforce". What is not covered by tests, named in
every relevant Markdown, enforced through `.ai` and visible on the landing, app or home page
does not exist.

Each leg already had a rule that held part of it, and none held the conjunction:

- **tested.** `project.new-code-is-covered` refuses a changed executable line no test runs,
  `majordomus.command-coverage` owes every public command a behavioural and a negative case,
  and `project.rust-command-tested-in-file` owes every capability module an assertion beside
  its declaration. Nothing asked whether a *feature* had evidence of its own.
- **documented.** `project.native-cli-documented` holds the command line's reference and
  `project.no-claim-without-test` holds the converse direction (a sentence in the docs owes
  a test). Nothing asked whether the product's front page in Markdown named a feature at all.
- **enforced.** Nothing. A feature could name no rule, and a capability module could belong
  to no feature, so no rule, page or document claimed it.
- **visible.** `project.product-surface-derived` makes every feature page a projection and
  `project.homepage-tells-a-declared-story` refuses a homepage link to a feature that is not
  stable. Nothing refused a stable feature the built site did not show.

ADR 0071 already computes a feature's delivery (on master, deployed, publicly verified,
tests current, evidence published, linked from the interface) on every read, and the global
rule that only what is merged, deployed and verified exists stays with it and with the
publication-currency gates. This rule adds the three legs delivery does not ask — documented,
enforced, placed — and makes all four a refusal at the gate rather than a verdict a person
must remember to read.

# Required behaviour

The subjects are derived and never listed. Every module of source `builtin` in
`site/data/registry/registry.json` (a `capability!` module of the executable) and every
feature of status `stable` in `site/data/registry/product.json` (the product model) is
judged; both are projections the derive writes and derive-check holds current.

1. **placed.** Every capability module is named by at least one stable feature. A draft that
   names a module claims nothing and does not place it.
2. **tested.** Every stable feature has at least one guaranteed claim whose test is in the
   tree, and every module it names is behaviorally verified. A claim is guaranteed only when
   its test is recorded passing, which the claim-proof gate holds; changed lines stay held by
   `project.new-code-is-covered`.
3. **documented.** Every stable feature names at least one document in the tree, and
   `README.md`, the product's front page in Markdown, names one of those documents or the
   feature's route. These are the relevant Markdown the gate reads: the feature's own
   documents and the README. The provider bootstraps and the skills are relevant to a feature
   only when it names them, and a feature names neither today.
4. **enforced.** Every stable feature names at least one rule that is blocking and enforced,
   and that rule's file is in the tree.
5. **visible.** Every stable feature's page source `site/content/features/<id>.md` is in the
   tree; over the built site, its page exists and the home page or the features page links
   it. The order names landing, app or home page; either of the two pages read is enough, and
   the app (`/ui`) is not read.

What the gate reads is the model's word on each leg: a test file, a document or a rule that
exists. Whether the test passed is the claim-proof gate's question, whether the rule runs is
the rule-proof gate's, and whether the published site serves the feature is delivery's (ADR
0071); this rule does not answer them a second time.

The findings that stood when this rule arrived are the backlog,
`.ai/repo/existence-baseline.txt`, written only by `scripts/ci/existence-check
--write-baseline`. The gate prints every exempted finding as `KNOWN` on every run, so the
backlog is never silent; it refuses a line whose finding no longer stands, and a line the
trunk's copy of the list does not carry (`exemption added`), so the list only shrinks. Paying
an item is removing its line in the change that pays it.

A feature that is not `stable` claims nothing and is counted, not judged: the honest state
of a capability that lacks a leg is a status below stable, not an exemption.

# Failure behaviour

`scripts/ci/existence-check` prints `FAIL existence <subject> <leg>: <why>` for a finding
outside the backlog, a stale exemption and an added one, and exits 10; `CANNOT` and exit 12
when an input is missing, jq cannot read it, or a population reads as empty, because what
cannot be measured is not passed. The gate `existence-check` runs it in the structure job on
every plan, because its inputs change under almost every class and it reads files only;
`scripts/site-check` runs it again with `--site --site-only` over the built site, so the
visible leg is judged on what is published and no other leg is counted twice.

# Verification

`test/cases/5056_a_capability_exists_only_when_all_four_legs_hold.sh` builds a fixture tree
that holds every leg and watches the gate pass, then breaks each leg in turn (a module only a
draft names, a feature with no guaranteed test, an unverified module, a document missing or
unnamed in the README, no enforced rule, no page source, a built site that does not have or
link the page) and watches it refuse each one by name. It then proves the backlog: an
exempted finding prints `KNOWN` and passes, a stale exemption fails, an exemption the base
revision does not carry fails, and `--strict` honours none; and it proves that a model jq
cannot read, an empty population and a missing input are `CANNOT`, never a pass.
