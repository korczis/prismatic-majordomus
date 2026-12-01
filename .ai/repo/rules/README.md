---
schema: context/v1
id: ai.repo.rules
kind: context
title: Repository rules
description: The rule object format, where rules live, how they are loaded and composed.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
tracks: [lib/rules.sh, lib/doctrine.sh, share/standard/majordomus, share/allow/rule.txt]
children:
  require_contract: true
  exempt: [.ai/repo/rules/vendor]
---

# Repository rules

A rule is a Markdown document with YAML front matter. The front matter is the machine
side: identity, class, dependencies, and how the tool enforces it. The body is the human
side: rationale, required behaviour, failure behaviour, verification.

## Locations

```text
project/                  rules this repository wrote
vendor/majordomus/        the pinned Majordomus baseline; do not edit, upgrade explicitly
vendor/shipped/MANIFEST   the stamp of the profiles and skills the tool ships that init and update wrote
```

The vendored package carries `manifest.yaml` naming every rule file with its identity and
content hash. A hand edit under `vendor/` is detected against that manifest and refused.

Because the package is installed rather than authored here, it owes no context document,
and this contract says so: `children.exempt` names `vendor/` and everything below it. The
exemption is declared by the contract that governs the subtree, so it travels with the
tree instead of living as a special case inside the tool — a directory of the layer that
this repository does write still owes a contract, vendored or not.

## Front matter

```yaml
---
id: project.example-rule        # identity; namespaced by origin
version: 1                       # an exact integer
kind: rule
title: One line
description: What the rule requires, in one sentence.
statement: The normative sentence a worker follows.
status: active                   # active | deprecated
class: blocking                  # blocking | advisory
depends_on: []                   # exact references: id@version
tags: []
x-majordomus:                    # present only on a rule the tool enforces
  validator: example             # the function mj_validate_<validator>
  category: example              # the finding category the validator reports under
  enforced_by: [check]           # the commands that dispatch it
  exit_code: 10
  claims: []                     # ids in docs/CLAIMS.yaml
  tests: []                      # the behavioural cases that prove it
---
```

Identity comes from `id` and `version`, never from the file name. A rule without an
`x-majordomus` block is normative for whoever reads it and enforced by nobody; the class
still says what a violation means.

## Loading

Resolve `depends_on` as a graph, deterministically: a missing dependency, a cycle, or two
rules claiming one identity at the same scope is an error, and a set that does not resolve
is not applied at all.

## Composition

The effective set is additive: every active vendored rule plus every active project rule.
A project rule may add a constraint. There is no override mechanism: nothing here disables
or weakens a vendored rule, and a project rule may not reuse a vendored identity.
