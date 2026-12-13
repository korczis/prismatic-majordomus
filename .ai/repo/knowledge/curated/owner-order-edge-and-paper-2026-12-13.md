---
schema: knowledge/v1
id: owner-order-edge-and-paper-2026-12-13
kind: knowledge
class: fact
title: "Owner order 2026-12-13: Gigalixir and proton become an edge between balancer, proxy, router, DNS and NAT, with end-to-end tests, benchmarks and a maintained bilingual paper"
description: "When a session works on the edge (ADR 0257) or on the MJ-TR-0257 paper and needs the owner's own words"
status: verified
epistemics: decided
date: 2026-12-13
tags:
  - decision
  - edge
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:.ai/repo/adrs/0257-the-gigalixir-edge-fronts-the-proton-origin.md
relations:
  - type: relates_to
    target: file:.ai/repo/adrs/0257-the-gigalixir-edge-fronts-the-proton-origin.md
  - type: relates_to
    target: file:.ai/repo/project/intents/the-public-edge-fronts-the-home-origin.yaml
---

# Owner order 2026-12-13: the edge and its paper

Given at about 05:00Z to session 58976437 (86c213), recorded verbatim. It is carried out
without asking again; the edge lead owns the design and implementation, another worker owns
the paper.

## The order, verbatim

> pouzij trick a udelej z gigalyxir + proton (using stun/nat traversal + back shell + mothership + you know the game) neco mezi balancer / proxy / router / dns / nat, me repos znas, porad se s peers/ais/llms
> vse dotahni
> pokryj end to end testy
> benchmarks
> end to end
> artifact like a academic paper jak delam vzdycky
> ten paper budu chtit udrzovat, tak at je k tomu .ai/**
> o muj boze, flowbite pro (follow the rules llm - google for it), tailwind,  prose.js, typography.js, echarts.js, p5.js
> a jaktoze neni zdokumentovany mothership, majordomus, discovery, algoglyph webmcp, etc
> udelej to poradne
> bilingual
> musi to splnovat veskere typograficke pravidla pouzivat best knihovny
> byt citelne / nazorne / ilustrovane / p5.js / interaktivni / sexy (Ve smyslu visaully and technically appealing)
> zadny wall of texts, rozdelene, splnutjici best practices visaual architecture, inforamtion architecture, est of best
> nezapomen na aria a citalneost a mobile first a responsibility
> kazdou kapitolu, termin, rozvin, udelej ji vlasni page, navigovatelnou, et
> [Image #2]
> obtizne citelne , typograficky a co se DTP tyce otresne
> vse zapis do .ai/ a enforce it at to mzue mesh implementovat

The image was a screenshot of the paper's second version, which the owner judged hard to read
and typographically poor.

## Standing constraint it runs under

From the owner's review of ADR 0256, relayed by a peer at 04:45Z: the hosted hub stays scaled
to 0, and nothing is publicly exposed, until the review's section 11 acceptance matrix holds
with evidence from the lifecycle stages Dark, Candidate, Verified, Published and Withdrawn.
The issues I5174, I5175, I5177, I5178 and I5181 carry that review's P0 findings for the edge.

## What it means for the work

- The edge is built in full but dark: Dark to Candidate only, never Published, until the
  matrix holds.
- NAT traversal is outbound only: proton dials out; nothing inbound on the home router.
- End-to-end tests run a real edge in front of a real origin, driven by a real client over
  HTTP, MCP and WebSocket; benchmarks compare direct and edge paths.
- The paper is maintained from `.ai/repo/papers/`, bilingual, one page per chapter and term.
