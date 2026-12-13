/* MJ-TR-0257 — the paper as data. Pages, navigation, links, backlinks and figures are derived
   from these three tables; nothing about the structure is written twice.
   Source of record: .ai/repo/papers/mj-tr-0257-fronting-a-home-origin.md */
'use strict';
const L = (en) => ({ en, get cs() { return (typeof CS !== 'undefined' && CS[en]) || en; } });
const a = (slug, text) => `<a href="#t-${slug}">${text}</a>`;

/* ---------- glossary: one page per piece of technology ---------- */
const TERMS = {
  'authz-context': { group: 'security', icon: 'key',
    t: L('Authorization context'), s: L('Who may call which capability, where'),
    b: L(`<p>A token checked at the edge has no meaning at the origin by itself. The origin's shared executor must receive a verified context:</p><ul><li>the person or agent requesting</li><li>the edge service that delivered it</li><li>the resource and project</li><li>the capability and its effect</li><li>the data scope</li><li>validity and revocation</li></ul><p>The same capability gets the same decision over REST, MCP and <code>executions.start</code>. The first version supports the owner only, and says so (I5177).</p>`),
    r: ['gate', 'exposure-policy', 'mcp', 'edge'] },
  'exposure-policy': { group: 'security', icon: 'shield',
    t: L('Exposure policy'), s: L('Discovery finds; policy publishes'),
    b: L(`<p>Discovery says what exists. An explicit exposure policy decides what may be reachable from the internet, and by whom; routes, the offered capabilities, network grants and the test matrix are derived from both.</p><p><code>visibility: public</code> on a web surface means offered to a person, not exposed to the internet. A missing decision is a denial: adding a capability or a <code>surface.json</code> never widens the public surface by itself (I5178).</p>`),
    r: ['discovery', 'authz-context', 'reverse-proxy'] },
  'gate-lifecycle': { group: 'security', icon: 'check',
    t: L('Gate lifecycle'), s: L('Dark, candidate, verified, published, withdrawn'),
    b: L(`<p>"Zero replicas until verified externally" is circular: an external test needs a reachable candidate. So exposure has five states:</p><ul><li><strong>Dark</strong> — built artifact, local evidence</li><li><strong>Candidate</strong> — the same artifact on the real ingress, limited verification traffic</li><li><strong>Verified</strong> — positive and negative evidence for the target configuration</li><li><strong>Published</strong> — the allowed scope, with matching evidence</li><li><strong>Withdrawn</strong> — exposure pulled when an assumption breaks</li></ul><p>Each claim carries commit, artifact digest, effective configuration, policy revision, origin identity, environment, time, reproduction command and result (I5181).</p>`),
    r: ['gate', 'exposure-policy'] },
  'unknown-outcome': { group: 'edge', icon: 'alert',
    t: L('Unknown outcome'), s: L('Why a lost answer is never retried'),
    b: L(`<p>An execution's idempotence key holds only while that server retains the execution. If proton starts a task and the answer is lost, retrying the POST on lundra starts a second task: both servers keep their contracts, and their composition breaks.</p><p>So the edge keeps the MCP contract: an uncertain sent call without an answer is not retried; it reports <code>unknown_outcome</code>, and stateful continuations go to their owning runtime (I5174).</p>`),
    r: ['health', 'authz-context', 'mcp'] },
  nat: { group: 'network', icon: 'wall',
    t: L('NAT'), s: L('Network address translation'),
    b: L(`<p>A NAT rewrites and remembers your <em>outbound</em> flows, so many devices share one public address.</p><p>An <em>unsolicited inbound</em> packet has no mapping, so it is dropped. That is why neither a home box nor a PaaS slug can simply be dialed — and why both ends of this fabric dial <em>out</em>.</p>`),
    r: ['stun', 'holepunch', 'masquerade', 'origin'] },
  stun: { group: 'network', icon: 'radar',
    t: L('STUN'), s: L('Learning your public mapping'),
    b: L(`<p>STUN is a small protocol a peer uses to learn its own public address and port as the outside sees them.</p><p>A rendezvous server speaks it, so two NATed peers can exchange mappings and start ${a('holepunch', 'hole punching')}.</p>`),
    r: ['nat', 'holepunch', 'derp'] },
  holepunch: { group: 'network', icon: 'bolt',
    t: L('Hole punching'), s: L('A path through two NATs'),
    b: L(`<p>Both peers send to each other at the same moment. Each NAT takes the other's probe as a <em>reply</em> to what it just sent, keeps the mapping open, and a direct path forms with no port forwarding.</p><p>When a NAT is too strict, traffic falls back to a ${a('derp', 'relay')}.</p>`),
    r: ['stun', 'derp', 'wireguard'] },
  wireguard: { group: 'network', icon: 'lock',
    t: L('WireGuard'), s: L('The encrypted UDP tunnel'),
    b: L(`<p>A small, fast, modern tunnel over UDP. UDP makes hole punching <em>possible</em> on many networks — never guaranteed: a path may start relayed and upgrade to direct, or stay relayed.</p><p>The ${a('tailnet', 'tailnet')} supplies keys, coordination and the relay, so each machine keeps a stable private address whatever NAT it sits behind.</p>`),
    r: ['tailnet', 'derp', 'userspace'] },
  tailnet: { group: 'network', icon: 'mesh',
    t: L('Tailnet'), s: L('The private overlay network'),
    b: L(`<p>The private mesh WireGuard builds across the owner's machines. Every node has a stable address any other node can reach.</p><p>The whole home fleet lives here; the public ${a('edge', 'edge')} joins it to reach them, with an ${a('acl', 'ACL grant')} that limits what it may touch.</p>`),
    r: ['wireguard', 'derp', 'acl', 'discovery'] },
  derp: { group: 'network', icon: 'relay',
    t: L('DERP'), s: L('The encrypted relay fallback'),
    b: L(`<p>When two NATs are too strict for a direct path, the packets go through a DERP relay instead.</p><p>It carries still-encrypted WireGuard packets, so it reads no content — but it sees metadata and adds latency. Here it is a fallback, and the route list bounds what the edge may reach.</p>`),
    r: ['holepunch', 'wireguard', 'latency'] },
  userspace: { group: 'edge', icon: 'chip',
    t: L('Userspace tailscaled'), s: L('A tunnel with no TUN device'),
    b: L(`<p>A PaaS slug cannot create a kernel <code>TUN</code> device: it has no <code>CAP_NET_ADMIN</code>.</p><p>So the edge runs the overlay client in userspace (<code>--tun=userspace-networking</code>) and reaches the tailnet through a local ${a('socks5', 'SOCKS5 proxy')}. This one fact makes the whole edge possible on a slug.</p>`),
    r: ['socks5', 'slug', 'wireguard', 'authkey'] },
  socks5: { group: 'edge', icon: 'plug',
    t: L('SOCKS5 proxy'), s: L('How the edge dials into the tailnet'),
    b: L(`<p>Userspace tailscaled exposes a local SOCKS5 port. The edge's ${a('reverse-proxy', 'reverse proxy')} opens every upstream connection through it, so no kernel routing is needed and nothing listens publicly but the slug's one HTTP port.</p>`),
    r: ['userspace', 'reverse-proxy'] },
  authkey: { group: 'security', icon: 'key',
    t: L('Ephemeral tagged key'), s: L('How the edge joins, and why it is narrow'),
    b: L(`<p>The edge joins the tailnet with a key that is <strong>single-use, pre-authorized, ephemeral and tagged</strong> <code>tag:edge</code>.</p><p>When the slug restarts its node disappears; the tag decides its grants. A reusable broad key in the slug's environment would turn one leak into tailnet access. The key lives in the platform config, never in the repository.</p><p>A single-use key is spent by the first boot: the restart without local state, overlapping replicas, per-instance identity, re-issuing a credential and really removing a compromised node are an operating contract of their own (I5179).</p>`),
    r: ['acl', 'userspace', 'gate'] },
  acl: { group: 'security', icon: 'shield',
    t: L('ACL grant'), s: L('Only the origin port, nothing else'),
    b: L(`<p>Membership in the tailnet is not permission. An ACL grant lets <code>tag:edge</code> reach exactly the origin's proxied port — not SSH, not the vault, not the rest of the LAN.</p><p>But grants <strong>add up</strong>: a narrow rule does not override a broader one elsewhere. The check reads the whole effective policy and makes real negative attempts from the edge to forbidden services (I5175).</p>`),
    r: ['authkey', 'tailnet', 'origin'] },
  'reverse-proxy': { group: 'edge', icon: 'route',
    t: L('Reverse proxy'), s: L('The one mechanism behind every hat'),
    b: L(`<p>The edge accepts a request, decides which origin should answer it, forwards it and streams the answer back.</p><p>Every function in this paper — proxy, balancer, router, DNS front, NAT gateway — is a configuration of this one mechanism: see ${a('hats', 'the five hats')}.</p>`),
    r: ['hats', 'edge', 'health', 'axum'] },
  health: { group: 'edge', icon: 'pulse',
    t: L('Health checks'), s: L('Choosing a live origin'),
    b: L(`<p>Each origin declares a health path (<code>/api/v1/ready</code>). The edge probes it and only sends traffic to members that answer; weights split the rest.</p><p>Readiness is not suitability: <code>/ready = 200</code> does not prove a backend holds the right repository, runtime, session or execution. The first release has <strong>one origin</strong>; balancing comes only for reads proven interchangeable, and a mutation whose answer was lost is never retried elsewhere — the truthful answer is <code>503</code> or <code>unknown_outcome</code> (I5174).</p>`),
    r: ['reverse-proxy', 'origin', 'latency'] },
  'split-dns': { group: 'network', icon: 'book',
    t: L('Split-horizon DNS'), s: L('One public name, a private map'),
    b: L(`<p>The world resolves one record: the slug's hostname. Inside, the ${a('mothership', 'mothership')}'s resolver is the authority for every fleet name.</p><p>Nothing internal is ever published in public DNS.</p>`),
    r: ['hats', 'mothership'] },
  masquerade: { group: 'network', icon: 'door',
    t: L('Masquerade NAT'), s: L('A gateway to chosen inside services'),
    b: L(`<p>The origin masquerades its home subnet and advertises overlay routes, so the edge can reach a <em>chosen</em> inside service — a camera, a dashboard — through proton.</p><p>Only services a route names; never the whole LAN.</p>`),
    r: ['nat', 'hats', 'origin'] },
  slug: { group: 'edge', icon: 'cloud',
    t: L('The slug (Gigalixir)'), s: L('The public PaaS container'),
    b: L(`<p>A metered PaaS container behind the platform's router, which terminates public TLS and forwards to it; a stable public hostname — but no raw ports, no tunnel device, ephemeral egress and about 256&nbsp;MB of memory.</p><p>It is the only box with a public name, so it becomes the ${a('edge', 'edge')}. It may hold no secret-bearing surface, because it once was an open one.</p>`),
    r: ['edge', 'userspace', 'exposure', 'procfile'] },
  edge: { group: 'edge', icon: 'gate',
    t: L('The edge'), s: L('A dumb authenticated front door'),
    b: L(`<p>The public slug in its new role. The platform router terminates TLS; the edge receives the request, <strong>authenticates</strong> it at the ${a('gate', 'auth gate')}, strips client-supplied trust headers, and forwards only what a declared route names.</p><p>It serves nothing of its own beyond liveness, readiness and signed mesh routes. "Dumb" is the point: there is nothing on it to steal.</p>`),
    r: ['origin', 'gate', 'reverse-proxy', 'slug'] },
  origin: { group: 'home', icon: 'server',
    t: L('The origin (proton)'), s: L('Where the work happens'),
    b: L(`<p>The home server behind the tunnel. It does the real work and holds every real surface — <code>/mcp</code>, <code>/api</code>, <code>/ui</code>, <code>/cockpit</code>.</p><p>It is reached only over the ${a('tailnet', 'tailnet')}, never by an inbound connection, and it fans requests across the fleet. It is also the ${a('mothership', 'mothership')}.</p>`),
    r: ['mothership', 'edge', 'health', 'acl'] },
  mothership: { group: 'home', icon: 'ship',
    t: L('The mothership'), s: L('proton, the always-on home anchor'),
    b: L(`<p>proton — the owner's on-prem Xeon server, reinstalled as the always-on anchor.</p><ul><li>mirrored RAID disk and a secrets vault</li><li>an internal ${a('split-dns', 'resolver')} and a ${a('masquerade', 'NAT service')}</li><li>the fleet behind it: lundra, jetson, rpi4</li><li>a ${a('mesh-hub', 'mesh hub')}, reachable with no interactive session</li></ul>`),
    r: ['origin', 'mesh-hub', 'majordomus', 'split-dns'] },
  'mesh-hub': { group: 'system', icon: 'hub',
    t: L('Mesh hub'), s: L('An always-on meeting point'),
    b: L(`<p>A declared, always-on Majordomus server that peers find and link to. It relays sessions, claims and handovers between machines.</p><p>A hub is found by ${a('discovery', 'discovery')} but trusted only through the signed trust list.</p>`),
    r: ['discovery', 'majordomus', 'mothership'] },
  majordomus: { group: 'system', icon: 'crown',
    t: L('Majordomus'), s: L('The supervisory layer'),
    b: L(`<p>The supervisory layer and its Rust executable: <strong>one shared server per checkout</strong>, serving the layer over HTTP, ${a('mcp', 'MCP')} and the command line from one capability registry.</p><p>Every rule, record and surface is a derived object. This edge is declared on its deployment object and rendered by its ${a('procfile', 'generator')}; nothing under <code>deploy/</code> is hand-edited.</p>`),
    r: ['mcp', 'procfile', 'discovery', 'mesh-hub'] },
  mcp: { group: 'system', icon: 'api',
    t: L('MCP'), s: L('Model Context Protocol'),
    b: L(`<p>The protocol through which agents call a server's tools and read its resources. Majordomus serves every capability as an MCP tool or resource; ${a('algoglyph', 'algoglyph')} serves algorithms the same way.</p><p>An MCP endpoint is a control surface, so it lives on the origin, behind the ${a('gate', 'gate')}.</p>`),
    r: ['majordomus', 'algoglyph', 'gate'] },
  discovery: { group: 'system', icon: 'radar',
    t: L('Discovery'), s: L('Awareness, not authority'),
    b: L(`<p>How machines find each other (ADR&nbsp;0050): multicast, a broadcast fallback and tailnet rendezvous produce <em>candidates</em>; every datagram is checked against a signed trust list.</p><p>Its invariant — <strong>discovery creates awareness, not authority</strong> — is the principle this edge keeps too: being found is not being trusted.</p>`),
    r: ['tailnet', 'mesh-hub', 'gate'] },
  algoglyph: { group: 'system', icon: 'glyph',
    t: L('algoglyph WebMCP'), s: L('Algorithms as web MCP tools'),
    b: L(`<p>A sibling project that serves classic algorithms — Dijkstra, A*, sorting, mazes, the sieve, Knuth–Morris–Pratt — as ${a('mcp', 'MCP')} tools, computed locally in the browser by WebAssembly on a static site.</p><p>Its ordinary computation therefore never needs the home origin; it could optionally reach a remote capability or a private dataset through this edge, under the same exposure policy.</p>`),
    r: ['mcp', 'majordomus'] },
  procfile: { group: 'system', icon: 'gear',
    t: L('The generator'), s: L('Procfile, hooks and image from one object'),
    b: L(`<p>The deployment object <code>.ai/repo/deployments/majordomus.yaml</code> is the only place the slug is described. The generator renders it into <code>deploy/gigalixir/Procfile</code>, the buildpack hooks and <code>deploy/Dockerfile</code>.</p><p><code>majordomus generate --check</code> refuses a hand edit, so the slug can never drift from its declaration.</p>`),
    r: ['majordomus', 'slug', 'axum'] },
  axum: { group: 'edge', icon: 'cpu',
    t: L('serve --edge (axum)'), s: L('One process, no sidecar'),
    b: L(`<p>The edge is the same Majordomus binary on its async (axum) path, started with <code>serve --edge</code> — not a Caddy sidecar.</p><p>No second proxy — but the slug still runs two processes, the application and <code>tailscaled</code>, so memory, CPU, connections and buffers are measured for the whole runtime (I5182), and 256&nbsp;MB stays a hypothesis until measured.</p>`),
    r: ['reverse-proxy', 'procfile', 'gate'] },
  hats: { group: 'edge', icon: 'hat',
    t: L('The five hats'), s: L('One mechanism, five functions'),
    b: L(`<p>A ${a('reverse-proxy', 'reverse proxy')} over the tunnel gives HTTP routing and, later, balancing. It does <strong>not</strong> by itself make an authoritative DNS or a NAT gateway: those are separate contracts with their own proofs, staged after the first release (an authenticated HTTP ingress).</p><p>Try them in the interactive model on <a href="#ch-inversion">the role inversion</a>.</p>`),
    r: ['reverse-proxy', 'split-dns', 'masquerade', 'health'] },
  gate: { group: 'security', icon: 'shield',
    t: L('The auth gate (I5155)'), s: L('Dark until proven'),
    b: L(`<p>Fail-closed: a caller from another host without a valid credential gets <code>401</code>. Liveness may be public; a signed mesh message is not an exemption but another authentication, with its own signature contract, signer permissions and replay protection.</p><p>A closed issue is not evidence of the deployed state. Exposure moves through a ${a('gate-lifecycle', 'lifecycle')} — dark, candidate, verified, published, withdrawn — and each step carries evidence for the exact artifact and policy that run.</p>`),
    r: ['edge', 'exposure', 'authkey'] },
  exposure: { group: 'security', icon: 'alert',
    t: L('The exposure (2026-12-12)'), s: L('Why this exists'),
    b: L(`<p>The hosted application was scaled to zero by its platform because anonymous callers read its control surfaces; the only guard was a deny-list an audit defeated.</p><p>The key was revoked and the fail-closed ${a('gate', 'gate')} opened. This fabric is the clean way to bring the public box back — emptied of surfaces.</p>`),
    r: ['gate', 'edge', 'slug'] },
  latency: { group: 'network', icon: 'clock',
    t: L('Latency path'), s: L('Where the milliseconds go'),
    b: L(`<p>A request crosses five legs: client to edge (TLS), the edge's auth and proxy, edge to origin, the origin's service, and the way back.</p><p>One input is an observation from this session — a 61&nbsp;ms tailnet round trip to proton, not yet a recorded measurement. One RTT does not determine an HTTP p95: the simulator shows an <em>illustrative</em> scenario until I5182 records real distributions. The rest depend on how far the edge's region sits from the origin; drive it on <a href="#ch-evaluation">the evaluation page</a>.</p>`),
    r: ['derp', 'health', 'edge'] }
};

const GROUPS = {
  network: L('Network'), edge: L('The edge'), home: L('Home'),
  security: L('Security'), system: L('System')
};

/* ---------- declarative figures (React Flow). x/y are grid units; tone colours the edge. ---------- */
const FLOWS = {
  hero: { h: 420,
    nodes: [
      { id: 'client', x: 0, y: 1.6, t: L('Client'), s: L('anywhere on the internet'), icon: 'user' },
      { id: 'dns', x: 0, y: 0, t: L('Public DNS'), s: L('one record'), icon: 'book', go: 'split-dns' },
      { id: 'edge', x: 1.55, y: 1.6, t: L('Edge · slug'), s: L('auth → proxy'), icon: 'gate', go: 'edge', tone: 'lime', pulse: true },
      { id: 'ts', x: 1.55, y: 3.2, t: L('userspace tailscaled'), s: L('SOCKS5, no TUN'), icon: 'chip', go: 'userspace' },
      { id: 'derp', x: 3.1, y: 0, t: L('DERP relay'), s: L('fallback'), icon: 'relay', go: 'derp' },
      { id: 'nat', x: 3.1, y: 3.2, t: L('Home NAT'), s: L('no inbound, ever'), icon: 'wall', go: 'nat', tone: 'rose' },
      { id: 'proton', x: 4.65, y: 1.6, t: L('proton · origin'), s: L('the mothership'), icon: 'ship', go: 'mothership', tone: 'cyan', pulse: true },
      { id: 'mj', x: 4.65, y: 0, t: L('Majordomus'), s: L('/mcp /api /ui'), icon: 'crown', go: 'majordomus' },
      { id: 'fleet', x: 4.65, y: 3.2, t: L('Fleet'), s: L('lundra · jetson · rpi4'), icon: 'server', go: 'health' }
    ],
    edges: [
      { s: 'client', t: 'dns', l: L('resolve'), tone: 'muted' },
      { s: 'client', t: 'edge', l: L('HTTPS + token'), tone: 'lime', pulse: true },
      { s: 'edge', t: 'ts', l: L('dial out'), tone: 'violet', pulse: true },
      { s: 'ts', t: 'nat', l: L('WireGuard'), tone: 'cyan', pulse: true },
      { s: 'edge', t: 'derp', l: L('if punching fails'), tone: 'amber', dashed: true },
      { s: 'derp', t: 'proton', l: L('relayed'), tone: 'amber', dashed: true },
      { s: 'nat', t: 'proton', l: L('tailnet'), tone: 'cyan', pulse: true },
      { s: 'proton', t: 'mj', l: L('serves'), tone: 'lime' },
      { s: 'proton', t: 'fleet', l: L('balances'), tone: 'lime', pulse: true }
    ] },
  problem: { h: 300,
    nodes: [
      { id: 'anon', x: 0, y: 0.6, t: L('Anonymous caller'), s: L('no token'), icon: 'user', tone: 'rose' },
      { id: 'old', x: 2.2, y: 0.6, t: L('Before: the slug'), s: L('/mcp /api /ui open'), icon: 'alert', tone: 'rose', go: 'exposure' },
      { id: 'anon2', x: 0, y: 2.4, t: L('Anonymous caller'), s: L('no token'), icon: 'user' },
      { id: 'new', x: 2.2, y: 2.4, t: L('After: the edge'), s: L('401, nothing behind it'), icon: 'gate', tone: 'lime', go: 'edge', pulse: true },
      { id: 'surf', x: 4.4, y: 2.4, t: L('Surfaces on proton'), s: L('only after auth'), icon: 'ship', tone: 'cyan', go: 'origin' }
    ],
    edges: [
      { s: 'anon', t: 'old', l: L('reads everything'), tone: 'rose', pulse: true },
      { s: 'anon2', t: 'new', l: L('refused'), tone: 'rose' },
      { s: 'new', t: 'surf', l: L('authenticated only'), tone: 'lime', pulse: true }
    ] },
  traversal: { h: 320,
    nodes: [
      { id: 'a', x: 0, y: 1.6, t: L('Edge'), s: L('behind PaaS NAT'), icon: 'gate', go: 'edge' },
      { id: 'na', x: 1.6, y: 1.6, t: L('NAT A'), s: L('outbound only'), icon: 'wall', go: 'nat' },
      { id: 'stun', x: 3.2, y: 0, t: L('STUN rendezvous'), s: L('exchanges mappings'), icon: 'radar', go: 'stun', tone: 'violet' },
      { id: 'nb', x: 4.8, y: 1.6, t: L('NAT B'), s: L('home router'), icon: 'wall', go: 'nat' },
      { id: 'b', x: 6.4, y: 1.6, t: L('proton'), s: L('origin'), icon: 'ship', go: 'origin', tone: 'cyan' },
      { id: 'relay', x: 3.2, y: 3.2, t: L('DERP'), s: L('if strict'), icon: 'relay', go: 'derp', tone: 'amber' }
    ],
    edges: [
      { s: 'na', t: 'stun', l: L('who am I?'), tone: 'violet' },
      { s: 'nb', t: 'stun', l: L('who am I?'), tone: 'violet' },
      { s: 'a', t: 'na', tone: 'cyan', pulse: true },
      { s: 'na', t: 'nb', l: L('simultaneous punch'), tone: 'lime', pulse: true },
      { s: 'nb', t: 'b', tone: 'cyan', pulse: true },
      { s: 'na', t: 'relay', tone: 'amber', dashed: true },
      { s: 'relay', t: 'nb', tone: 'amber', dashed: true }
    ] },
  inversion: { h: 300,
    nodes: [
      { id: 'c', x: 0, y: 1.2, t: L('Client'), icon: 'user' },
      { id: 'g', x: 1.7, y: 1.2, t: L('Auth gate'), s: L('401 or pass'), icon: 'shield', go: 'gate', tone: 'lime', pulse: true },
      { id: 'r', x: 3.4, y: 1.2, t: L('Route table'), s: L('the allow-list'), icon: 'route', go: 'reverse-proxy' },
      { id: 'p', x: 5.1, y: 0, t: L('/mcp → proton'), icon: 'ship', go: 'origin', tone: 'cyan' },
      { id: 'f', x: 5.1, y: 2.4, t: L('/api → fleet'), s: L('weighted, health-aware'), icon: 'server', go: 'health', tone: 'cyan' }
    ],
    edges: [
      { s: 'c', t: 'g', tone: 'lime', pulse: true },
      { s: 'g', t: 'r', l: L('authenticated'), tone: 'lime', pulse: true },
      { s: 'r', t: 'p', tone: 'cyan', pulse: true },
      { s: 'r', t: 'f', tone: 'cyan', pulse: true }
    ] },
  threat: { h: 320,
    nodes: [
      { id: 'net', x: 0, y: 1.4, t: L('Open internet'), s: L('untrusted'), icon: 'alert', tone: 'rose' },
      { id: 'strip', x: 1.8, y: 1.4, t: L('Rule 1'), s: L('trust set at the edge'), icon: 'shield', go: 'edge', tone: 'lime' },
      { id: 'grant', x: 3.6, y: 0.2, t: L('Rule 2'), s: L('ACL: origin port only'), icon: 'shield', go: 'acl', tone: 'lime' },
      { id: 'key', x: 3.6, y: 2.6, t: L('Rule 3'), s: L('ephemeral tagged key'), icon: 'key', go: 'authkey', tone: 'lime' },
      { id: 'org', x: 5.4, y: 1.4, t: L('Origin port'), s: L('nothing else reachable'), icon: 'ship', go: 'origin', tone: 'cyan', pulse: true },
      { id: 'vault', x: 7.2, y: 0.2, t: L('Vault, SSH, LAN'), s: L('never granted'), icon: 'lock', tone: 'rose' }
    ],
    edges: [
      { s: 'net', t: 'strip', tone: 'rose', pulse: true },
      { s: 'strip', t: 'grant', tone: 'lime' },
      { s: 'strip', t: 'key', tone: 'lime' },
      { s: 'grant', t: 'org', tone: 'cyan', pulse: true },
      { s: 'key', t: 'org', tone: 'cyan' },
      { s: 'org', t: 'vault', l: L('denied'), tone: 'rose', dashed: true }
    ] },
  implementation: { h: 320,
    nodes: [
      { id: 'obj', x: 0, y: 1.4, t: L('Deployment object'), s: L('edge: block'), icon: 'book', go: 'majordomus', tone: 'violet' },
      { id: 'gen', x: 1.9, y: 1.4, t: L('Generator'), s: L('generate --check'), icon: 'gear', go: 'procfile', tone: 'lime', pulse: true },
      { id: 'proc', x: 3.8, y: 0, t: L('Procfile'), icon: 'file' },
      { id: 'hooks', x: 3.8, y: 1.4, t: L('Buildpack hooks'), icon: 'file' },
      { id: 'img', x: 3.8, y: 2.8, t: L('Dockerfile'), icon: 'file' },
      { id: 'run', x: 5.8, y: 1.4, t: L('Slug runs'), s: L('tailscaled + serve --edge'), icon: 'cpu', go: 'axum', tone: 'cyan', pulse: true }
    ],
    edges: [
      { s: 'obj', t: 'gen', tone: 'violet', pulse: true },
      { s: 'gen', t: 'proc', tone: 'lime' }, { s: 'gen', t: 'hooks', tone: 'lime' }, { s: 'gen', t: 'img', tone: 'lime' },
      { s: 'proc', t: 'run', tone: 'cyan', pulse: true }, { s: 'hooks', t: 'run', tone: 'cyan' }, { s: 'img', t: 'run', tone: 'cyan' }
    ] },
  evaluation: { h: 300,
    nodes: [
      { id: 'h', x: 0, y: 1.2, t: L('Test client'), s: L('anon / token / spoofed'), icon: 'user' },
      { id: 'e', x: 2, y: 1.2, t: L('serve --edge'), icon: 'gate', go: 'axum', tone: 'lime', pulse: true },
      { id: 's1', x: 4, y: 0, t: L('Stub origin A'), s: L('weight 3'), icon: 'server', go: 'health', tone: 'cyan' },
      { id: 's2', x: 4, y: 2.4, t: L('Stub origin B'), s: L('weight 1, then stopped'), icon: 'server', go: 'health', tone: 'amber' },
      { id: 'as', x: 6, y: 1.2, t: L('Assertions'), s: L('401 · forward · ratio · no 5xx'), icon: 'check', tone: 'lime' }
    ],
    edges: [
      { s: 'h', t: 'e', tone: 'lime', pulse: true },
      { s: 'e', t: 's1', l: L('3×'), tone: 'cyan', pulse: true },
      { s: 'e', t: 's2', l: L('1×'), tone: 'amber', pulse: true },
      { s: 's1', t: 'as', tone: 'muted' }, { s: 's2', t: 'as', tone: 'muted' }
    ] },
  system: { h: 340,
    nodes: [
      { id: 'mj', x: 2.4, y: 1.5, t: L('Majordomus'), s: L('one server per checkout'), icon: 'crown', go: 'majordomus', tone: 'lime', pulse: true },
      { id: 'ship', x: 0, y: 0, t: L('Mothership'), s: L('proton'), icon: 'ship', go: 'mothership', tone: 'cyan' },
      { id: 'hub', x: 0, y: 3, t: L('Mesh hub'), icon: 'hub', go: 'mesh-hub' },
      { id: 'disc', x: 4.8, y: 3, t: L('Discovery'), s: L('awareness, not authority'), icon: 'radar', go: 'discovery', tone: 'violet' },
      { id: 'mcp', x: 4.8, y: 0, t: L('MCP'), icon: 'api', go: 'mcp' },
      { id: 'glyph', x: 7, y: 0, t: L('algoglyph'), s: L('WebMCP'), icon: 'glyph', go: 'algoglyph', tone: 'cyan' },
      { id: 'edge', x: 7, y: 3, t: L('The edge'), icon: 'gate', go: 'edge', tone: 'lime' }
    ],
    edges: [
      { s: 'ship', t: 'mj', l: L('hosts'), tone: 'cyan', pulse: true },
      { s: 'hub', t: 'mj', l: L('links'), tone: 'muted' },
      { s: 'mj', t: 'mcp', l: L('serves'), tone: 'lime', pulse: true },
      { s: 'mcp', t: 'glyph', l: L('same pattern'), tone: 'violet', dashed: true },
      { s: 'mj', t: 'disc', tone: 'violet' },
      { s: 'disc', t: 'edge', l: L('found ≠ trusted'), tone: 'rose', dashed: true },
      { s: 'mj', t: 'edge', l: L('declares'), tone: 'lime', pulse: true }
    ] },
  responsibility: { h: 360,
    nodes: [
      { id: 'c', x: 0, y: 0.2, t: L('Public client'), icon: 'user' },
      { id: 'p', x: 1.5, y: 0.2, t: L('PaaS ingress'), s: L('TLS ends here'), icon: 'cloud', go: 'slug' },
      { id: 'e', x: 3.0, y: 0.2, t: L('Edge'), s: L('authenticate, limit'), icon: 'gate', go: 'edge', tone: 'lime', pulse: true },
      { id: 't', x: 1.5, y: 1.8, t: L('Tailnet client'), s: L('private'), icon: 'mesh', go: 'tailnet' },
      { id: 'f', x: 1.5, y: 3.4, t: L('Other public entry'), s: L('same rule, or off'), icon: 'alert', tone: 'rose' },
      { id: 'o', x: 3.0, y: 1.8, t: L('Origin'), s: L('shared authorization'), icon: 'shield', go: 'authz-context', tone: 'cyan', pulse: true },
      { id: 'x', x: 4.5, y: 1.0, t: L('Capability'), s: L('on the named runtime'), icon: 'check', tone: 'lime' },
      { id: 'd', x: 4.5, y: 2.8, t: L('Refusal'), icon: 'alert', tone: 'rose' }
    ],
    edges: [
      { s: 'c', t: 'p', tone: 'muted', pulse: true }, { s: 'p', t: 'e', tone: 'lime', pulse: true },
      { s: 'e', t: 'o', l: L('overlay'), tone: 'cyan', pulse: true },
      { s: 't', t: 'o', tone: 'cyan' }, { s: 'f', t: 'o', tone: 'rose', dashed: true },
      { s: 'o', t: 'x', l: L('allowed'), tone: 'lime', pulse: true }, { s: 'o', t: 'd', l: L('not allowed'), tone: 'rose' }
    ] },
  lifecycle: { h: 260,
    nodes: [
      { id: 'dark', x: 0, y: 0.6, t: L('Dark'), s: L('artifact + local proof'), icon: 'lock', tone: 'violet' },
      { id: 'cand', x: 1.6, y: 0.6, t: L('Candidate'), s: L('real ingress, limited'), icon: 'radar', tone: 'amber', pulse: true },
      { id: 'ver', x: 3.2, y: 0.6, t: L('Verified'), s: L('positive + negative'), icon: 'check', tone: 'cyan' },
      { id: 'pub', x: 4.8, y: 0.6, t: L('Published'), s: L('allowed scope'), icon: 'gate', tone: 'lime', pulse: true },
      { id: 'wd', x: 3.2, y: 2.2, t: L('Withdrawn'), s: L('an assumption broke'), icon: 'alert', tone: 'rose' }
    ],
    edges: [
      { s: 'dark', t: 'cand', tone: 'violet', pulse: true }, { s: 'cand', t: 'ver', tone: 'amber', pulse: true }, { s: 'ver', t: 'pub', tone: 'lime', pulse: true },
      { s: 'pub', t: 'wd', tone: 'rose', dashed: true }, { s: 'cand', t: 'wd', tone: 'rose', dashed: true }
    ] },
  limits: { h: 280,
    nodes: [
      { id: 'c', x: 0, y: 1.2, t: L('Public client'), icon: 'user' },
      { id: 'e', x: 2.2, y: 1.2, t: L('Edge'), s: L('single point'), icon: 'gate', go: 'edge', tone: 'amber', pulse: true },
      { id: 'o', x: 4.4, y: 1.2, t: L('proton'), icon: 'ship', go: 'origin', tone: 'cyan' },
      { id: 'own', x: 2.2, y: 3, t: L('Owner devices'), s: L('direct over tailnet'), icon: 'user', go: 'tailnet', tone: 'lime' }
    ],
    edges: [
      { s: 'c', t: 'e', tone: 'amber', pulse: true },
      { s: 'e', t: 'o', tone: 'cyan', pulse: true },
      { s: 'own', t: 'o', l: L('never needs the edge'), tone: 'lime', pulse: true }
    ] }
};

/* ---------- chapters: ordered; each is a list of blocks ---------- */
const CHAPTERS = [
  { slug: 'problem', e: L('Motivation'), t: L('The problem'),
    lead: L('One box has the name, the other has the power, and neither can be dialed.'),
    rel: ['exposure', 'slug', 'mothership'],
    blocks: [
      { p: L(`On 2026-12-12 the hosted application was <strong>scaled to zero by its platform</strong>: anonymous callers were reading its control surfaces — see ${a('exposure', 'the exposure')}.`) },
      { cards: [
        { t: L('The slug'), d: L('Public name and TLS. Burned for being an open surface. 256 MB, no tunnel device.'), go: 'slug' },
        { t: L('The mothership'), d: L('Compute, disk and the fleet. No public address; reachable only over WireGuard.'), go: 'mothership' }
      ] },
      { flow: 'problem', cap: L('Before and after: the same anonymous call, two outcomes.') },
      { callout: L('<strong>Thesis.</strong> Invert the roles: the public slug becomes a dumb authenticated edge, the home box the origin it proxies to over an outbound WireGuard path. One mechanism gives all five functions, and the move removes the class of exposure.') }
    ] },
  { slug: 'traversal', e: L('Background'), t: L('Why neither box is reachable'),
    lead: L('Both ends dial out; WireGuard meets them in the middle.'),
    rel: ['nat', 'stun', 'holepunch', 'derp', 'userspace'],
    blocks: [
      { steps: [
        L(`A ${a('nat', 'NAT')} drops an unsolicited inbound packet.`),
        L(`Each peer asks a ${a('stun', 'STUN')} rendezvous for its public mapping.`),
        L(`Both send at once: ${a('holepunch', 'hole punching')} opens a direct path.`),
        L(`Strict NATs fall back to a ${a('derp', 'DERP relay')}.`),
        L(`The slug runs it all in ${a('userspace', 'userspace')}, with no TUN device.`)
      ] },
      { flow: 'traversal', cap: L('Hole punching through two NATs, with the relay as the fallback.') },
      { model: 'nat' }
    ] },
  { slug: 'inversion', e: L('Architecture'), t: L('The role inversion'),
    lead: L('The public box holds nothing; it only decides who may pass.'),
    rel: ['edge', 'origin', 'reverse-proxy', 'hats'],
    blocks: [
      { p: L(`The slug is the only box with a public name, so it terminates the request — but holds no surface. It becomes the ${a('edge', 'edge')}: authenticate, then forward through the tunnel to the ${a('origin', 'origin')}.`) },
      { flow: 'inversion', cap: L('One request, from the gate through the route table to the origin or the fleet.') },
      { model: 'hats' }
    ] },
  { slug: 'threat', e: L('Security'), t: L('Threat model'),
    lead: L('No control surface without authentication; no secret on the public box.'),
    rel: ['gate', 'acl', 'authkey', 'exposure'],
    blocks: [
      { p: L('The adversary is the open internet plus a path observer. An independent review (codex, 2026-12-13) sharpened three rules:') },
      { cards: [
        { t: L('1 · Trust is set at the edge'), d: L('Client forwarding and auth headers are stripped; the origin never trusts X-Forwarded-For or a loopback source.'), go: 'edge' },
        { t: L('2 · Only the origin port'), d: L('An ACL grant, not tailnet membership, limits the edge to the proxied port.'), go: 'acl' },
        { t: L('3 · A narrow key'), d: L('Ephemeral, pre-authorized, tagged tag:edge — never a reusable broad key.'), go: 'authkey' },
        { t: L('4 · The edge itself may fall'), d: L('A limited token, a stolen credential, a captured edge process, an untrusted tailnet node: the origin never grants the edge admin authority, and the maximum damage of a captured edge is stated.'), go: 'authz-context' }
      ] },
      { flow: 'threat', cap: L('Trust boundaries: what passes, and what is never granted.') },
      { callout: L(`<strong>The gate.</strong> Zero public replicas until ${a('gate', 'I5155')} is on master, deployed and verified from another host.`) }
    ] },
  { slug: 'implementation', e: L('Implementation'), t: L('Declared, not scripted'),
    lead: L('One object describes the edge; everything the slug runs is rendered from it.'),
    rel: ['procfile', 'axum', 'majordomus', 'userspace'],
    blocks: [
      { flow: 'implementation', cap: L('From the declaration to the running slug; generate --check refuses a hand edit.') },
      { code: `edge:
  backbone: tailscale            # userspace tailscaled, SOCKS5
  auth: { mode: token }          # the I5155 gate
  origin:
    - { host: proton, health: /api/v1/ready, weight: 100 }
    - { host: lundra, health: /api/v1/ready, weight: 20 }
  routes:
    - { match: "/mcp*",  to: proton }
    - { match: "/api/*", to: fleet }
  gate: I5155                    # no public traffic until verified` },
      { plan: true }
    ] },
  { slug: 'evaluation', e: L('Evaluation'), t: L('End to end, and a latency you can drive'),
    lead: L('Six end-to-end cases against stub origins; one measured anchor.'),
    rel: ['latency', 'health', 'derp', 'gate'],
    blocks: [
      { flow: 'evaluation', cap: L('The harness: real HTTP through serve --edge to two stub origins.') },
      { table: 'eval' },
      { model: 'lat' }
    ] },
  { slug: 'system', e: L('Where it lives'), t: L('System context'),
    lead: L('The edge is one organ of a larger body.'),
    rel: ['mothership', 'majordomus', 'discovery', 'algoglyph', 'mesh-hub', 'mcp'],
    blocks: [
      { flow: 'system', cap: L('Majordomus, the mothership, discovery and algoglyph around the edge. Every box opens its page.') },
      { terms: ['mothership', 'majordomus', 'discovery', 'algoglyph', 'mesh-hub', 'mcp'] }
    ] },
  { slug: 'review', e: L('Opposition'), t: L('Review and response'),
    lead: L('Network foundation accepted; the secure public entry returned for completion.'),
    rel: ['authz-context', 'exposure-policy', 'gate-lifecycle', 'unknown-outcome', 'acl', 'authkey'],
    blocks: [
      { p: L(`An independent review (2026-12-13, against the snapshot <code>3332d7b</code>) kept four decisions — a small public entry with compute at home, an off-the-shelf overlay, declared deployment with drift checks, and limited exposure until proven — and found that several properties were stated rather than proven. Its central gap: binding the caller's identity, the permission for a specific capability, the right runtime and evidence of the deployed configuration.`) },
      { flow: 'responsibility', cap: L('The required boundary (a target, not the current deployment): every entry reaches the same authorization at the origin.') },
      { cards: [
        { t: L('P0 · Authorization context'), d: L('A bearer at the edge has no defined meaning at the origin yet; one decision for REST, MCP and executions.'), go: 'authz-context' },
        { t: L('P0 · The owning runtime'), d: L('Weighted fleet routing can double a mutation; one origin first, no blind retry.'), go: 'unknown-outcome' },
        { t: L('P0 · Exposure policy'), d: L('Discovery must not grant public permission; a missing decision is a denial.'), go: 'exposure-policy' },
        { t: L('P0 · Every entry, a captured edge'), d: L('Funnel bypasses the edge; grants add up; the edge itself may be compromised.'), go: 'acl' },
        { t: L('P1 · Restartable identity'), d: L('A single-use key does not survive the second boot.'), go: 'authkey' },
        { t: L('P1 · Real clients, real evidence'), d: L('WebSocket, SSE, MCP revisions; an issue id is not evidence of a deployment.'), go: 'gate-lifecycle' }
      ] },
      { flow: 'lifecycle', cap: L('Exposure as a lifecycle: each arrow needs evidence for the exact artifact and policy.') },
      { matrix: { head: [L('Scenario'), L('Required result')], rows: 'ACCEPT' } },
      { callout: L('<strong>First milestone.</strong> An authorized person or agent on the internet safely calls a named capability on a named runtime; an unauthorized request executes nothing; an outage never doubles a mutation; the deployed artifact and its rules have reproducible evidence.') },
      { plan: true }
    ] },
  { slug: 'limits', e: L('Honesty'), t: L('Limitations and future work'),
    lead: L('Built is not done; done is served and verified.'),
    rel: ['edge', 'latency', 'hats'],
    blocks: [
      { flow: 'limits', cap: L('The edge is a single point for the public path only; owner devices never need it.') },
      { cards: [
        { t: L('Single point of failure'), d: L('Stateless; owner clients reach the fleet directly. A second public entry such as Funnel is not a fallback: it bypasses the edge, so it enforces the same authorization or stays off.'), go: 'authz-context' },
        { t: L('Distance'), d: L('A far edge region pays a long leg; a direct client-to-origin path is deferred.'), go: 'latency' },
        { t: L('Staged hats'), d: L('Proxy, router and balancer first; split DNS and the NAT gateway follow.'), go: 'hats' },
        { t: L('Owed in production'), d: L('Done means on master, deployed and verified from an external host.'), go: 'gate' }
      ] }
    ] }
];

const ACCEPT = [
  [L('Anonymous request to a sensitive operation'), L('Refused; no matching request at the origin')],
  [L('Valid token without the right'), L('Refused over REST, MCP and the execution wrapper')],
  [L('New internal capability'), L('Not published without an exposure policy')],
  [L('Alternative entry'), L('Same protection, or the path is off')],
  [L('Edge probes other internal services'), L('The effective policy refuses')],
  [L('Restart without local state'), L('Controlled join, or fail closed')],
  [L('Node revoked'), L('Access demonstrably ends')],
  [L('Mutation ran, answer lost'), L('No second execution')],
  [L('Wrong repository or runtime'), L('Never used as a substitute')],
  [L('Cockpit and /events on the public domain'), L('Working stream, origin check kept')],
  [L('Slow client, forced relay'), L('Defined behaviour within bounded resources')],
  [L('Artifact or policy changes'), L('The evidence is judged again')]
];

const PLAN = [
  { id: 'I5177', t: L('Authorization context at the origin'), go: 'authz-context' },
  { id: 'I5178', t: L('Exposure policy, deny by default'), go: 'exposure-policy' },
  { id: 'I5179', t: L('Restartable edge identity'), go: 'authkey' },
  { id: 'I5180', t: L('WebSocket, SSE, MCP revisions, browser login'), go: 'mcp' },
  { id: 'I5181', t: L('Gate lifecycle with evidence'), go: 'gate-lifecycle' },
  { id: 'I5182', t: L('Measured latency, memory and cost'), go: 'latency' },
  { id: 'I5172', t: L('edge: block and the generator'), go: 'procfile' },
  { id: 'I5173', t: L('serve --edge: authenticate, then forward'), go: 'axum' },
  { id: 'I5174', t: L('Owning runtime; no blind retry'), go: 'unknown-outcome' },
  { id: 'I5175', t: L('Effective grants, alternative entries, captured edge'), go: 'acl' },
  { id: 'I5176', t: L('This paper, maintained'), go: 'majordomus' }
];

const EVAL = [
  [L('Deny by default'), L('Anonymous request to a sensitive operation'), L('Refused, and the origin\'s correlated log shows no matching request')],
  [L('Forward when authenticated'), L('Request with a valid token'), L('Reaches the stub origin')],
  [L('Header hygiene'), L('Spoofed X-Forwarded-For'), L("Origin sees the edge's value")],
  [L('Token without the right'), L('Valid token, missing capability'), L('Refused over REST, MCP and executions')],
  [L('Lost answer'), L('Mutation ran, response lost'), L('No second execution; unknown_outcome')],
  [L('New internal capability'), L('Added without exposure policy'), L('Not published')]
];

const HATS = {
  proxy: { t: L('Proxy'), d: L('The edge is the reverse proxy; the tunnel is the route. A request no rule names is refused.'), go: 'reverse-proxy' },
  balancer: { t: L('Balancer'), d: L('One public URL fans across proton and the fleet, by weight and health.'), go: 'health' },
  router: { t: L('Router'), d: L('Host and path pick the backend; the route table is also the allow-list.'), go: 'reverse-proxy' },
  dns: { t: L('DNS'), d: L('One public record; the mothership resolves the fleet inside (split horizon).'), go: 'split-dns' },
  nat: { t: L('NAT'), d: L('proton masquerades its subnet; the edge reaches chosen inside services, never the LAN.'), go: 'masquerade' }
};

const UI = {
  title: L('Fronting a Home Origin from a PaaS Edge'),
  sub: L('An authenticated HTTP ingress over an overlay: one exposed slug in front of one home mothership, where neither accepts an inbound connection. Balancing, DNS and NAT are later contracts, each with its own proof.'),
  home: L('Overview'), map: L('Map of the paper'), chapters: L('Chapters'), glossary: L('Technology'),
  read: L('Start reading'), explore: L('Open the map'), related: L('Related'),
  backlinks: L('Mentioned in'), prev: L('Previous'), next: L('Next'), search: L('Search pages'),
  inFigure: L('In this figure'), maximize: L('Maximize'), restore: L('Restore'),
  hint: L('Laid out automatically by ELK from the relations, so edges do not overlap. Pinch or use the buttons to zoom, drag the background to pan, click a box to open its page.'),
  neighbourhood: L('Neighbourhood'), plan: L('The work, planned for the mesh'),
  status: L('Proposed · revised after review 1 · dark · not carrying public traffic'),
  abstract: L('Abstract'),
  abstractBody: L('A PaaS slug and an on-premises server form a lopsided pair. Joined only by an outbound overlay path, the slug becomes an authenticating edge and the home server the origin it forwards to. The first release is deliberately narrow: one origin, an explicit authorization context and exposure policy, real MCP and Cockpit traffic, a restartable identity and evidence for the deployed artifact. An independent review (chapter 8) shaped that scope.'),
  kpi: [[ '1', L('origin in the first release')], ['12', L('acceptance scenarios before going public')], ['0', L('inbound ports on the home NAT')], ['5', L('gate states, dark to withdrawn')]],
  source: L('Source of record: .ai/repo/papers/mj-tr-0257-fronting-a-home-origin.md · ADR 0257 · intent the-public-edge-fronts-the-home-origin')
};
