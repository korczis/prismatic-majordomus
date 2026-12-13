/* MJ-TR-0257: the core of the paper as data. Pages, navigation, links, backlinks, tags, the table
   of contents and every graph are derived from TERMS, CHAPTERS and FLOWS, which content/*.js fill.
   Nothing here touches the DOM, so export.mjs loads the same files in Node.
   Source of record: .ai/repo/papers/mj-tr-0257-fronting-a-home-origin.md */
'use strict';
var L = (en) => ({ en });
var a = (slug, text) => `<a href="#t-${slug}">${text}</a>`;
var TERMS = {};
var CHAPTERS = [];
var FLOWS = {};

var GROUPS = {
  network: L('Networking'), home: L('The home lab'), system: L('Majordomus and the mesh'),
  edge: L('The edge'), security: L('Security'), resilience: L('Resilient ingress')
};
var PARTS = {
  motivation: L('Motivation'), network: L('Networking'), system: L('System'), edge: L('The edge'),
  evaluation: L('Evaluation'), resilience: L('Resilience'), review: L('Review'), close: L('Closing')
};

var UI = {
  title: L('Fronting a Home Origin from a PaaS Edge'),
  short: L('Edge and origin'),
  sub: L('An authenticated HTTP ingress over an overlay: one exposed PaaS slug in front of one home server, where neither accepts an inbound connection. Balancing, DNS and NAT are later contracts, each with its own proof.'),
  report: L('Majordomus technical report'),
  status: L('Proposed, revised after two reviews, dark: carries no public traffic'),
  home: L('Overview'), map: L('Map of the paper'), tags: L('Tags'), refs: L('Sources'), about: L('How this paper is made'),
  chapters: L('Chapters'), glossary: L('Glossary'), chapter: L('Chapter'), term: L('Term'), tag: L('Tag'),
  read: L('Start reading'), explore: L('Open the map'),
  related: L('Related terms'), backlinks: L('Mentioned in'), prev: L('Previous'), next: L('Next'),
  search: L('Filter pages'), onPage: L('On this page'), keyPoints: L('Key points'),
  wired: L('Wired to the running system'), sources: L('Sources'), neighbourhood: L('Neighbourhood'),
  figure: L('Figure'), maximize: L('Maximise figure'), restore: L('Restore figure'), copyLink: L('Copy link'),
  copied: L('Link copied'), describe: L('Text description of the figure'),
  hint: L('Laid out by ELK from the relations. Click a box to open its page; pinch or use the buttons to zoom.'),
  neighbourhoodCap: L('Solid arrows: what this term relies on. Dotted lines: the terms and chapters that refer to it. Derived from the paper itself.'),
  minutes: L('min read'), sourcesN: L('sources'), pages: L('pages'), figures: L('figures'), terms: L('terms'),
  abstract: L('Abstract'),
  abstractBody: L('A PaaS slug and an on-premises server form a lopsided pair: one has a public name and was burned as an open surface, the other has the compute and the fleet but cannot be dialed. Joined only by an outbound overlay path, the slug becomes an authenticating edge and the home server the origin it forwards to. The first release is deliberately narrow: one origin, an explicit authorization context and exposure policy, real MCP and Cockpit traffic, a restartable identity and evidence for the deployed artifact. Two independent reviews shaped that scope.'),
  kinds: { mcp: L('MCP tool'), api: L('HTTP route'), cli: L('Command'), ui: L('Interface'), file: L('File'), doc: L('Document'), none: L('Not wired') },
  langName: L('English'), skip: L('Skip to content'), openNav: L('Open navigation'), closeNav: L('Close navigation'),
  language: L('Language'), breadcrumb: L('Breadcrumb'), pagesNav: L('Pages'), tagged: L('Pages tagged'),
  tagsLead: L('Every tag is derived from the terms that carry it; a chapter inherits the tags of its terms.'),
  mapLead: L('Every chapter and every term as one connected graph, derived from the links in the text.'),
  mapCap: L('Chapters are violet; terms take the colour of their group. Every line is a link somewhere in the paper.'),
  refsLead: L('Every source the paper cites, gathered from its pages, with the pages that cite it.'),
  citedBy: L('Cited by'), print: L('Printed from'), source: L('Source of record'),
  security: L('Security note'), securityBody: L('Hostnames and internal or tailnet addresses of the lab appear on purpose; no credential, key, token, seed or secret-store path appears anywhere in this paper.'),
  heroCap: L('A request goes down from the client through the edge and the tunnel to proton, and its answer comes back up the same path; DERP relays the tunnel only when no direct path forms.'),
  partOf: L('Part'), updated: L('Updated'), fig: L('Fig.')
};
