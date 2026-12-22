---
schema: knowledge/v1
id: owner-answers-2026-12-19-the-lan-reaches-the-ui-and-1-5-1-builds-on-macbook-2
kind: knowledge
class: fact
title: "Owner answers 2026-12-19: a caller on the private LAN reaches the server without a token and only an outside caller is refused (I5155); the 1.5.1 executable the hooks need is built on macbook-2"
description: "When a session reworks or reviews the access gate of I5155 (#3621) or I5159 (#3625), or needs an executable of this tree's generation on a machine that may not build"
status: verified
epistemics: decided
date: 2026-12-19
tags:
  - decision
  - security
  - owner-answer
provenance:
  origin: extracted
  derived_from:
    - file:SECURITY.md
    - file:.ai/repo/rules/project/a-derive-offload-waits-its-turn.v1.md
relations:
  - type: relates_to
    target: file:SECURITY.md
  - type: relates_to
    target: file:.ai/repo/rules/project/a-derive-offload-waits-its-turn.v1.md
---

# Owner answers 2026-12-19: a caller on the private LAN reaches the server without a token and only an outside caller is refused (I5155); the 1.5.1 executable the hooks need is built on macbook-2

## The access gate lets the LAN in

Pull request #3621 (I5155), as written on 2026-12-12, answers 401 to every caller that is not
loopback and holds no access token, the UI included. A browser sends no bearer token, so
nobody on the LAN could open `/ui`. That collides with the owner's order of 2026-12-18 to try
`/ui/idd` over the LAN. The owner chose that loopback and the private LAN ranges pass without a
token and that every other caller is refused with 401. The caller is judged by the socket's
peer address, never by a forwarding header such as `X-Forwarded-For`, so that no header can
make an outside caller look like a LAN one. #3625 (I5159) builds on #3621 and follows it.

## The executable of this tree is built on macbook-2

After master declared 1.5.1, the pre-commit hook on the owner's workstation refused every
merge commit: the installed 1.5.0 cannot judge a 1.5.1 tree, and that machine was below the
build floor. The owner chose to build the 1.5.1 executable on macbook-2, bring it back and name
it for the hooks only, without replacing the installed release.

# Evidence

- When: 2026-12-19, during the repair lane of the parked pull requests.
- Asker: session d9c5357a-9355-4dbd-8bac-f5a2a81c54f7, through AskUserQuestion.
- Question 1, verbatim: "prismatic-majordomus I5155 (#3621, #3625): gate on /ui returns 401 to
  every non-loopback caller, including the LAN, and a browser sends no token. You ordered on
  2026-12-18 to try /ui/idd over the LAN. What should apply?"
- Answer 1, verbatim: "LAN allowed, outside refused (Recommended)".
- Question 2, verbatim: "Six staged master merges in the prismatic-majordomus PRs (#3103,
  #3142, #3446, #3626, #3105, #3717) can't be committed: the pre-commit hook needs majordomus
  1.5.1 and 1.5.0 is installed. Building on this Mac is ruled out (disk 15 GB) and offload on
  lundra/imac fails on sccache. How do I get 1.5.1?"
- Answer 2, verbatim: "Build on macbook-2 (Recommended)".
- The same session's third answer of that day is
  `.ai/repo/knowledge/curated/parked-pull-requests-land-in-small-batches.md`.
