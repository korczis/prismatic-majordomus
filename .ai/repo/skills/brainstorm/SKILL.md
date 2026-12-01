---
schema: skill/v1
id: brainstorm
version: 1
title: Brainstorm into records
description: Explore a question before anything is built, from the repository's own records out through ranked options to one recommendation, and close every option into an intent, a question or a decision instead of leaving it in a conversation.
status: active
tags: [exploration, planning, decisions, intents]
inputs:
  - a question, a problem or an idea, in the person's words
  - a checkout whose layer can be read (context, search, intents, decisions, the plan)
outputs:
  - three or more distinct options, ranked against criteria stated before the ideas
  - one recommendation, and what would change it
  - every option closed into a record that travels with the repository - the chosen ones as proposed intents (or an ADR the person accepts), the undecided ones as questions carried into that record, the rejected ones in its non_goals or Alternatives and in the decision, each with its reason
  - the records finish listed, and the checkout-local remainder published through continuity
---

# Purpose

A brainstorm that ends in a conversation is lost when the conversation ends: the next worker
re-argues it, and nothing the repository derives knows it happened. This skill is the order in
which to explore a question with the layer's own organs, so that the exploration starts from
what the repository already holds and closes back into it. Every option ends as exactly one
record: an intent that says what must become true, a question that says what blocks deciding,
or a line of a decision that says why it was rejected.

It is not for building. A brainstorm writes records and changes no source file; the work an
accepted intent asks for is planned and implemented afterwards, under its own task and profile.

# When to use

- Someone asks to brainstorm, explore, compare approaches, or "think about" a change before it
  exists.
- A problem has no known shape yet, and starting to implement would mean choosing silently.
- A finding, a review or a failed attempt raised a question of direction, not of a fix.

Not when the design is already decided (use the implementation profile), or when the question
is about a defect (use the debugging profile).

# Procedure

## 1. Open the task under the explore profile

```bash
# when the question serves an existing intent
majordomus start "<the question>" --profile explore --scope .ai/repo/project --intent <id>
# otherwise, where the policy declares the exploration exemption class
majordomus start "<the question>" --profile explore --scope .ai/repo/project \
  --exempt exploration --because "<the question>"
```

The scope names only where records live, never source. Bind the task the way the policy's
`intent.binding` asks: to the intent the question serves, or to the exploration exemption
class; a policy that declares neither takes the task unbound. The profile requires a decision record
before `finish --outcome completed`, so the loop cannot be skipped by stopping early.

## 2. Read what the repository already holds

Before the first idea: `majordomus context`, `majordomus search "<terms>"`,
`majordomus intent list`, `majordomus decision list`, `majordomus plan list`, the ADRs, and
the curated knowledge. Note every record that already answers part of the question, every
decision in force that constrains it, and every earlier attempt. An option that an existing
record already rejected is not proposed again unless something has changed since, and that
change is named.

## 3. Frame before ideating

Write down the question, the constraints (rules and decisions in force, with their ids), and
the criteria that "better" means here, before any option. Criteria stated after the options
are chosen to fit the favourite.

## 4. Diverge

Produce at least three options that differ in mechanism, not in wording. Include doing nothing
and one option that removes or reuses something instead of adding. For each one: how it works,
what it reuses, what it costs, what could go wrong, and what would prove it worked. When other
workers or advisors are available, ask each one for its position before showing yours, and keep
the places where they disagree as findings.

## 5. Converge

Gather every advisor's position before yours is shown, then rank. The reasoning records hold
the positions and the disagreement between them, and `majordomus reasoning` derives the rest.

1. See who is declared: `majordomus reasoning advisors` lists each advisor the catalogue
   (`share/advisors.yaml`) and the mesh declare, with its status.
2. When it reports `0 available`, say so in the output and in the record this brainstorm
   closes into: "no advisor was declared" (or none of those declared was available), so the
   ranking is the worker's alone. Never skip this silently; go on to the ranking.
3. Otherwise record the framed question as an assessment, with its facts and evidence and
   without a `hypothesis`, so that no advisor is shown your position:
   `majordomus reasoning record` with `{"kind":"assessment","subject":"<the framed question>",
   "materiality":"high","facts":[...],"evidence":[...]}`.
4. Gather each advisor's position: `scripts/advisor-consult --assessment <id> --question
   "<the framed question>"`, where the checkout carries that transport, records the plan and
   one consultation per advisor the plan selected. Without it, record the plan with
   `majordomus reasoning record` (`{"kind":"plan","assessment":"<id>"}`), ask each advisor it
   selected through the channel that reaches it (a mesh review for a peer), and record each
   answer as a `consultation` the same way. Pass no prior opinion.
5. Only now state your own position. Where the positions diverge, record the disagreement:
   `majordomus reasoning record` with `{"kind":"disagreement","assessment":"<id>",
   "positions":[{"source":"<consultation id>","position":"..."},{"source":"primary",
   "position":"<yours>"}],"divergent_assumptions":[...],"discriminating_question":"..."}`;
   `majordomus reasoning status` then shows the assessment `disputed`. Read each advisor's
   assumptions with `majordomus reasoning explain <consultation id>`.
6. The positions stay under `.ai/local/state/reasoning/<task>/`, checkout state that is never
   published. Carry the divergent assumptions and the discriminating question into the intent
   or ADR this brainstorm closes into, and settle a disagreement by evidence, never by
   counting who agrees.

Rank the options against the criteria from step 3, recommend one (or a combination with an
order), and say what fact would change the ranking. Ask the person what only the person can
decide, and record the answer word for word with its date in the record it settles.

## 6. Close every option into a record

What proves a brainstorm closed is a record that travels with the repository: an intent or an
ADR the task wrote. Decisions, questions and reasoning positions stay checkout-local under
`.ai/local`, so the profile refuses `finish --outcome completed`, `partial` and `blocked` until
the task has written at least one intent or ADR, and carries the substance of the local
records into it.

- Chosen: `majordomus intent propose --title "<one line>" --statement "<what must become
  true>"`, one intent each. Then give its file, `.ai/repo/project/intents/<id>.yaml`, a
  `non_goals:` list with one `"<option>: rejected - <reason>"` per rejected option. Planning it
  into milestones and issues is later work.
- An architectural decision the person accepts: an ADR, `.ai/repo/adrs/<nnnn>-<slug>.md`, with
  Context, Decision, Alternatives (each rejected option and why) and Consequences. Whether a
  decision is durable enough for an ADR is the person's judgement.
- Undecided, and blocking a decision: `majordomus question add "<question>"`, and the question
  written into the record it blocks, as the intent statement's closing "Open: ..." or the ADR's
  Consequences. The question is checkout-local: it counts toward `partial` only and never
  stands in for the record. An unresolved question refuses `finish --outcome completed`, so a
  brainstorm that leaves one open finishes `partial` and its next action is whoever must
  answer it.
- Rejected: in the intent's `non_goals` or the ADR's Alternatives, and named in the decision,
  each with its reason.
- The decision itself, still required before `completed`: `majordomus decision add "<what was
  decided>" --why "<the ranking and its criteria>" --rejected "<each rejected option and
  why>"`.
- Nothing worth recording: `majordomus finish --outcome no_match --note <note>`, the note's
  `# Reason` saying why. It is the one way out that asks for no record.

## 7. Finish

```bash
majordomus check
majordomus finish --outcome completed --verify-command "majordomus intent validate"
# or, with a question still open
majordomus finish --outcome partial --note <note>
majordomus continuity publish
majordomus continuity sync
```

Records under `.ai/` are the layer's, not changed files, so a brainstorm that kept to them is
asked for no verify command; a file changed outside the record sections refuses `completed`.
When a verify command is given, any check of the records written will do. `finish` lists every
record the task wrote (`record intent`, `record adr`, `record decision`, `record question`);
check that it names each one you meant to write. `continuity publish` carries the newest
handover and the task's decisions to another machine, and refuses a secret or a machine path;
it carries no question and no reasoning position, so their substance belongs in the intent or
the ADR. `continuity sync` exchanges what was published with the remote. Report with
`majordomus://skill/report-verification-state` when the repository has that skill.

# Output

- The question, constraints and criteria, as framed before the options.
- The options with mechanism, reuse, cost, risk and proof, ranked, and the recommendation with
  what would change it.
- The records written, as `finish` listed them: each intent and ADR by its path, with the
  rejected options in its `non_goals` or Alternatives; the decision and each question, which
  stay checkout-local; and the task id they belong to.
- The next action: who decides what remains, or which intent is planned first.
