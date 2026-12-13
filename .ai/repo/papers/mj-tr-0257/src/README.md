---
schema: context/v1
id: ai.repo.papers.mj-tr-0257.src
kind: context
title: MJ-TR-0257 artifact sources
description: The paper as data (core.js and content/*.js), its renderer (app.js), the models, the page shell and the styles.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Sources of the MJ-TR-0257 artifact

The paper is data. The build (`../build.mjs`) loads the files in this order and the reader derives
every page, link, backlink, tag page, table of contents and graph from them:

1. `core.js`: `L()`, `a()`, the icon names, `GROUPS`, `PARTS` and the interface strings `UI`.
2. `content/*.js`, in file-name order: each file adds terms to `TERMS`, chapters to `CHAPTERS` and
   figures to `FLOWS`. No file reads the DOM, so `../export.mjs` can load them in Node and write
   the whole paper as JSON for the site's Academy, Blog and Glossary.
   `content/05-models.js` holds `MUI`, the strings of each interactive model, and
   `content/95-about.js` holds `ABOUT`, the colophon page; both are data like the rest.
3. `app.js`, `models.js`: the reader (hash router, Flowbite shell, React Flow, p5.js, ECharts).
   `models.js` defines `MODELS[name] = { html(id, T, ui), mount(el, T, ui, ctx) }` for `nat`,
   `rtt`, `lat`, `hats` and `dns`; a block `{ model: 'nat' }` or a term's `model` places one.

When the page has drawn every figure of a route it sets `document.body.dataset.ready` to the
route; the checks (`../walk.mjs`, `../geom.mjs`, `../typo-check.mjs`) wait for that mark.

Every string a reader sees is English wrapped in `L()`. Its Czech lives in the translation memory
`site/i18n/cs/papers/mj-tr-0257.json`, keyed by the exact English string. The build typesets both
languages (`../typo.mjs`); never type a non-breaking space or a typographic quote by hand.

## A term: one page per piece of technology

```js
TERMS['hole-punching'] = {
  group: 'network',                 // a key of GROUPS
  icon: 'bolt',                     // a key of ICONS in app.js
  tags: ['nat-traversal', 'udp'],   // lowercase, hyphenated; a tag page is derived per tag
  t: L('Hole punching'),            // title
  s: L('A path through two NATs'),  // subtitle, at most six words
  perex: L('One or two sentences that tell the reader what this is and why it matters here.'),
  key: [L('Three to five key points,'), L('each one sentence.')],
  secs: [                           // four to seven sections; each one to three short paragraphs
    { h: L('What it is'), b: L('<p>…</p>') },
    { h: L('How it works'), b: L('<p>…</p><ul><li>…</li></ul>') },
    { h: L('In this design'), b: L('<p>…</p>') },
    { h: L('Pitfalls'), b: L('<ul><li>…</li></ul>') }
  ],
  fig: 'holepunch',                 // a FLOWS key drawn on the page, or omitted
  model: 'nat',                     // an interactive model on the page, or omitted (nat, rtt, lat, hats, dns)
  wire: [                           // where this lives in the running system; [] with a reason if nowhere
    { k: 'mcp', v: 'majordomus_mesh_peers' },  // k: mcp | api | cli | ui | file | doc | none
    { k: 'none', v: L('Not wired: the overlay is Tailscale, not Majordomus code.') }
  ],
  src: ['docs/MESH.md:139-142', 'ADR 0202'],  // every fact on the page traces to one of these
  r: ['stun', 'derp']               // related terms; backlinks are derived from these and from links
};
```

Inside prose, link a term with `${a('slug', 'text')}` and a chapter with
`<a href="#ch-slug">text</a>`. A link to a page that does not exist fails the walk.

## A chapter

```js
CHAPTERS.push({ slug: 'home-lab', part: 'system', e: L('The home lab'), t: L('Title'),
  lead: L('The perex.'), key: [L('…')], src: ['…'], rel: ['mothership'],
  blocks: [ { h: L('A section heading') }, { p: L('<p>…</p>') }, { flow: 'id', cap: L('…') },
            { model: 'rtt' }, { cards: [{ t: L(''), d: L(''), go: 'slug' }] }, { steps: [L('')] },
            { callout: L('') }, { table: { head: [L('')], rows: [[L(''), L('')]] } }, { code: '' } ] });
```

`{ h }` blocks become the page's table of contents. The chapter order is the order of `CHAPTERS`.

## A figure

Figures follow the house style in `../STYLE.md`; `../geom.mjs` refuses one that breaks it.

```js
FLOWS.holepunch = { alt: L('Text equivalent, one sentence per step.'),
  nodes: [{ id: 'a', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('behind PaaS NAT'), go: 'edge' }],
  edges: [{ s: 'a', t: 'b', kind: 'duplex', l: L('WireGuard') }] };
```
