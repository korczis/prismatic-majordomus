# Majordomus DoD engine: implementation prompt pack (ADR 0252)

This pack holds one self-contained prompt per phase of ADR 0252, "The definition of done
lives in .ai/repo/dod as monotonic scoped layers, each obligation blocking or advisory". An
agent session wrote it in the repository on 2026-12-10 at the owner's request, which reads,
verbatim: "Rozpracuj detailní ADR a implementační prompt pack pro Majordomus DoD Engine podle
těchto rozhodnutí: canonical=.ai/repo/dod/ + scoped DOD.md alias; inheritance=monotónní
aditivní; enforcement=blocking/advisory. Vycházej z ověřených existujících obligations, finish
contractu a gates. Navrhni migraci bez duplicit, schéma, Rust model, CLI, CI, API, MCP,
Cockpit, testy a postupné implementační fáze."

Like every pack under `campaigns/`, this pack is a brief and not a rule. Where the pack and
the repository disagree, the repository wins: the ADR, the issues and the code. Every prompt
tells its agent to re-verify the `file:line` citations, because line numbers drift.

## Order

The prompts are listed below by phase.

| file | phase | issue | needs | ships |
|---|---|---|---|---|
| `_SHARED_CONTRACT.md` | all | none | none | the decisions, the verified existing pieces, the easy-to-miss semantics, how to work here, the definition of done of a phase |
| `01_PHASE1_WHERE_DONE_IS_DECIDED.md` | 1 | I5131 | none | a generated map of every place done is decided, each fact with its one source |
| `02_PHASE2_THE_STORE_AND_THE_RESOLVER.md` | 2 | I5132 | 1 | the `dod` kind, the schema, the store, the resolver, monotonicity, `blocking_obligations`, `dod resolve/explain/validate` on every transport |
| `03_PHASE3_DOD_MD_IS_AN_ALIAS.md` | 3 | I5151 | 2 | `DOD.md` as a `generate` target, with its four refusals |
| `04_PHASE4_EVERY_ANSWER_EXPLAINED_ON_EVERY_SURFACE.md` | 4 | I5133 | 2 | explanation rows, `dod diff` with the removal ratchet, `/cockpit/dod`, the bootstrap sentence |
| `05_PHASE5_THE_FINISH_TIME_FACTS_ARE_SHOWN_NOT_COPIED.md` | 5 | I5152 | 2 | the doctrine rows of the read-only annex, and refusal of a store restatement |

Phases 3, 4 and 5 are independent of each other. Each phase ships alone and leaves master
green.

## Supporting files

- `schemas/dod.v1.schema.json`: the JSON Schema of an entry under `.ai/repo/dod/`.
- `schemas/dod-alias.v1.schema.json`: the JSON Schema of a `DOD.md`'s front matter.

Both schemas are proposed and live here for now, because `majordomus doctor` refuses a schema
under `share/schemas/` that nothing applies. Phases 2 and 3 move them to
`share/schemas/majordomus/dod/` in the change that applies them.

The `examples/` directory holds fixtures:

- `root.yaml` and `apps-cli.yaml` are valid, and show an addition and a raise.
- Every file under `negative/` must be refused, for the reason its first line gives:
  `duplicate-id`, `duplicate-source`, `raised-unknown`, `dual-declared`, or a schema refusal
  of `remove`, of an enforcement inside a raise, or of a blocking `elsewhere:` source.
- `DOD.md.example` is an illustrative generated alias.

## Review

The ADR draft was criticised before this pack was written. The advisor codex was consulted
twice through `scripts/advisor-consult`. chatgpt and gemini refused their credentials and
ollama had no model; each failure is recorded as typed. A fresh-context Plan subagent also
reviewed the draft. Every finding and its resolution is in
`.ai/repo/project/critiques/the-completion-policy-composes-in-layers.yaml`, under the ids
prefixed `advisor-` and `review-`.

## Open questions for the owner

ADR 0252 lists three open questions, each with a recommended answer:

1. Should waivers ever be allowed? (Recommended: no.)
2. Should `finish_requires` move into the store? (Recommended: not yet.)
3. Should a repository-tier blocking obligation refuse an answer of unknown? (Recommended:
   yes, as the ADR decides.)
