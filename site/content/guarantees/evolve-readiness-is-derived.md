+++
title = "Every closed episode records exactly one evolve readiness verdict, skip, defer or run, with its factors, and the next session is told, with a directive to run the evolve skill on run"
description = "When an episode closes, the repository decides once, with no model, whether evolving its layer is due: skip, defer or run. The decision is one evolve.readiness line in the ledger with the reason that decided it and every factor it read: whether the episode itself evolved, the last evolve.run and the evidence since it, the cooldown and the budget the policy declares, and the live mesh claims on the evolve scope and on the landing and release seats. The next session's start briefing and majordomus context name the verdict and its factors, and on run direct the session to run the evolve skill now, with the reason. knowledge status, brief.session and /ui/knowledge carry the same verdict, so a provider that runs no start hook is told too."
weight = 247
[extra]
claim_id = "evolve-readiness-is-derived"
status = "guaranteed"
source = "docs/claims/evolve-readiness-is-derived.md"
+++
{% raw %}

## What it means

When an episode closes, the repository decides once, with no model, whether evolving its layer is due: `skip`, `defer` or `run`. The decision is one `evolve.readiness` line in the ledger with the reason that decided it and every factor it read: whether the episode itself evolved, the last `evolve.run` and the evidence since it, the cooldown and the budget the policy declares, and the live mesh claims on the evolve scope and on the landing and release seats. The next session's start briefing and `majordomus context` name the verdict and its factors, and on `run` direct the session to run the evolve skill now, with the reason. `knowledge status`, `brief.session` and `/ui/knowledge` carry the same verdict, so a provider that runs no start hook is told too.

## How it works

`mj_session_close` (lib/session.sh) calls `mj_knowledge_evolve_readiness` (lib/knowledge.sh) after the knowledge derive and before `session.closed`; `knowledge derive` never writes a verdict, so a compaction, a hand derive or the evolve skill's own derive adds none. One pass over the checkout's ledger reads the facts; the mesh's live claims are read from this checkout's shared server only when no skip decided. The evolve skill marks its run with `majordomus knowledge evolve-run --phase start|end`, the one `evolve.run` marker, which the new-evidence condition, the cooldown and the budget read, and which makes the episode that carried the run close with skip. `mj_knowledge_briefing_section` prints the newest verdict and the directive; `knowledge_base.status` and `brief.session` read the same line in Rust.

## How to see it

```bash
majordomus session start
majordomus knowledge observe --kind friction --subject lib/a "the parser was met twice"
majordomus session close < /dev/null
grep '"event":"evolve.readiness"' .ai/local/state/ledger.jsonl | tail -n 1
majordomus context | grep -A3 'Evolve readiness'
bin/majordomus-cli knowledge status --format json | jq '.evolve_readiness, .last_evolve_run'
bash test/run.sh 4786_evolve_readiness_is_derived_at_the_close
```

## What it does not cover

The verdict proposes and never acts: nothing runs the evolve skill from a hook, and nothing promotes a candidate; promotion stays a person's act (ADR 0091). The facts are this checkout's ledger, so the cooldown and the budget count the runs this checkout marked; concurrent `run` verdicts in several checkouts lead to one run because the evolve skill claims its scope exclusively on the mesh first. What a session does next at entry stays proceed.plan's answer; this is the briefing's directive beside it.

## Why it exists

The owner asked on 2026-10-16 that evolve run at the right time without being called by hand. ADR 0183 schedules it at the episode boundary and leaves the run to a session; this is that schedule, written as a typed line every close leaves, and told to the next session in words it acts on.
{% endraw %}
