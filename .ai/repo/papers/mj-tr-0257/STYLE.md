---
schema: context/v1
id: ai.repo.papers.mj-tr-0257.style
kind: context
title: House style of the paper's figures and pages
description: How MJ-TR-0257 draws a flow, sets its type and words a page; geom.mjs and typo-check.mjs refuse a page that breaks it.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# House style

Owner, 2026-12-13: the flows must be aligned, vertical, free of crossings and not one-way;
they get a codified house style, not full UML. The rules below are short so that every worker
draws the same way. `geom.mjs` checks the ones a machine can check.

## Figures (React Flow, laid out by ELK)

**Direction.** Top to bottom. The requester is at the top, the thing that does the work at the
bottom; a reply goes back up the same line. A figure is never drawn left to right, except a
term's neighbourhood graph (left: what refers to it; right: what it relies on).

**Size.** At most nine boxes and at most three boxes side by side (two is better). A system
that needs more is two figures, or the map page.

**Node kinds.** The kind sets the colour; the colour means the same thing in every figure.

| kind     | colour | means                                                  |
|----------|--------|--------------------------------------------------------|
| `actor`  | sky    | a person, client or agent that starts something        |
| `edge`   | lime   | the public edge and what runs on it                    |
| `home`   | cyan   | proton, the fleet, anything behind the home NAT        |
| `infra`  | violet | a third party: DNS, the platform, the coordination plane, a relay we do not run |
| `store`  | slate  | a file, a record, a declaration                        |
| `relay`  | amber  | a fallback path (DERP, TURN)                            |
| `hazard` | rose   | an attacker, an exposure, a refusal                    |

**Edge kinds.**

| kind       | drawn as                                       | use for                                  |
|------------|------------------------------------------------|------------------------------------------|
| `duplex`   | solid, arrowheads at both ends, a packet each way | a request and its response on one path   |
| `req`      | solid, one arrowhead, a packet                 | a one-way message with no reply          |
| `ctl`      | dashed violet                                  | signalling, coordination, configuration  |
| `fallback` | dashed amber                                   | the path taken only when the first fails |
| `deny`     | dashed rose, ending at a refusal               | what is refused                          |

A request and its answer are one `duplex` edge, never two edges and never only the request:
a figure that shows only the way in is wrong (the v2 DNS lookup was).

**Labels.** At most three words, sentence case, no full stop. A box has a title of at most three
words and a subtitle of at most five; the box links to its term's page with `go`.

**No crossing.** No edge crosses another edge, a box or a label, no box overlaps another, and
nothing is clipped by the frame. Reorder the nodes or split the figure; never shrink below
0.75 zoom at 1280 px. No text is cut off inside a box: a title or subtitle that needs an
ellipsis is too long.

**Size.** At 1280 px a box is 204 px wide, its title 14 px and its subtitle 13 px, drawn at zoom
1 when the figure fits the column. On a phone a box is 136 px wide, without its icon, and the whole
figure is scaled to the column (never below 0.55); the reader maximises a figure, or pinches, to
read it larger, and nothing is ever cut off at the side. A figure is
framed by its whole ELK drawing, labels included, never by its boxes alone.

`geom.mjs` measures all of this in a browser, at both widths, and refuses a figure that breaks it.

**Every figure** has a caption that states its finding, a text equivalent (`alt`) that a screen
reader reads and print shows, a maximise button and a deep link (`#<page>--f<n>`).

## Type and pages

- Body text is set in Source Serif 4 at 18 px (17 px on a phone) with a line height of 1.6
  and a measure of 60 to 75 characters; interface text in Inter. Nothing a reader must read is
  below 13 px or under 4.5:1 contrast; body text is at 7:1 or better.
- Quotes, dashes, apostrophes and non-breaking spaces are set by `typo.mjs` at build time, per
  language; the source keeps plain ASCII.
- A page opens with its perex and its key points, then short sections, each with a heading;
  no paragraph runs over about 90 words. Tables use tabular numerals.
- Every fact names its source (`src`): a file and line, a command, an ADR or an RFC.
- Never: a secret, a key, a token, a password, a seed or a Keychain item name; and never a
  person's name.
