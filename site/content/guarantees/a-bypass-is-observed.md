+++
title = "A default branch whose protection stopped requiring the ci verdict is refused by scripts/ci/github-check with the gh api command that restores it, and a requirement the gate could not read (a 403, an unread ruleset) is reported not read, never as a pass"
description = "Every gate this repository runs is worth what the protection that requires the ci"
weight = 118
[extra]
claim_id = "a-bypass-is-observed"
status = "guaranteed"
source = "docs/claims/a-bypass-is-observed.md"
+++
{% raw %}

## What it means

Every gate this repository runs is worth what the protection that requires the `ci`
verdict is worth. If the default branch stops requiring it, any merge goes through while
every gate goes on passing, and nothing said so: no gate read the requirement. This claim
is that one does now, on every run of the [GitHub projection gate](@/guarantees/github-projection-gated.md),
and that a requirement it could not read is said as such rather than read as kept.

## How it works

`scripts/ci/github-check` reads the requirement of the default branch in two places and
types each reading:

<div class="overflow-x-auto" tabindex="0">

| reading | endpoint | readings it can make |
|---|---|---|
| ruleset | `repos/{repo}/rules/branches/{base}`, readable with the Actions token | requires, lacks, unread |
| classic | `repos/{repo}/branches/{base}/protection`, administration rights only | requires, lacks, no-status-checks, not-protected (404 "Branch not protected"), forbidden (403), unread |

</div>


The check required is declared once, as `protection.requires` in
[`.ai/repo/ci/github.yaml`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/.ai/repo/ci/github.yaml), beside the workflow whose job of
that name produces it; a declaration naming a job the workflow does not have is refused.

- Either reading that requires the check passes.
- Both read and neither requiring it is refused (exit 10) with the `gh api` command that
  restores it. The gate never changes protection itself.
- A 403, an unread ruleset or an unread document is UNKNOWN: a `NOTE` in the full run,
  because the Actions token cannot read classic protection, and exit 13 under
  `--protection`, the reading a credential with administration rights makes. Never 0.

## How to see it

```bash
scripts/ci/github-check --protection   # 0 required, 10 refused, 13 could not be read
scripts/ci/github-check                # the full run prints the requirement after the projection
```

## What it does not cover

The other half of a bypass, a merge past the required check without a recorded
authorisation, is I3114's and is not claimed here. Nor is the landing seat's credentialed
run of `--protection` recorded as an execution yet; that is the rest of I3113.

## Why it exists

A protection rule lives outside the repository, so removing it leaves no diff: every gate
stays green and nobody is told that a red change can merge. A gate that read the setting and
took an unreadable answer for a kept one would be no better, so this one names what it could
not read.

## Evidence

`test/cases/5301_protection_drift_is_refused.sh` (`case_protection_drift_refused`) drives
every reading over a fixture forge, offline: a ruleset or a classic protection requiring
`ci` passes, classic protection requiring other checks, one without status checks and a
branch not protected are refused with their remedies, a 403 and every unread reading exit
13, a declared job the workflow lacks is refused, and the full run says the reading after
the projection without failing on a 403.
{% endraw %}
