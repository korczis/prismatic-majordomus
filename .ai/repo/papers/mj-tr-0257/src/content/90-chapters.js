/* MJ-TR-0257: the framing chapters (problem, traversal, implementation, evaluation, review,
   limits), the overview figure and the tables the models read. */

FLOWS.hero = {
  alt: L('A client on the internet resolves the one public name, then sends an HTTPS request with a token to the platform router, which hands it to the edge. The edge authenticates and forwards it through userspace tailscaled over WireGuard, through the home NAT, to proton, which serves Majordomus and fans work to the fleet. Each answer returns the same way. DERP relays the tunnel when no direct path exists.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('person or agent'), go: 'authz-context' },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('authenticate, forward'), go: 'edge' },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L('DERP relay'), s: L('only if no direct path'), go: 'derp' },
    { id: 'ts', kind: 'edge', icon: 'chip', t: L('Userspace tailscaled'), s: L('SOCKS5, no TUN'), go: 'userspace' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('origin, mothership'), go: 'origin' },
    { id: 'fleet', kind: 'home', icon: 'server', t: L('Fleet'), s: L('jetson, rpi4, lundra'), go: 'mothership' }
  ],
  edges: [
    { s: 'client', t: 'edge', kind: 'duplex', l: L('HTTPS + token') },
    { s: 'edge', t: 'ts', kind: 'duplex', l: L('dial out') },
    { s: 'ts', t: 'proton', kind: 'duplex', l: L('WireGuard') },
    { s: 'ts', t: 'derp', kind: 'fallback', l: L('if punching fails') },
    { s: 'derp', t: 'proton', kind: 'fallback' },
    { s: 'proton', t: 'fleet', kind: 'duplex', l: L('tailnet') }
  ] };

FLOWS.problem = {
  alt: L('Before: an anonymous caller reached the slug and read its control surfaces. After: the same anonymous caller is refused at the edge with 401, and only an authenticated request is forwarded to the surfaces, which now live on proton.'),
  nodes: [
    { id: 'anon', kind: 'hazard', icon: 'user', t: L('Anonymous caller'), s: L('no token') },
    { id: 'old', kind: 'hazard', icon: 'alert', t: L('Before: the slug'), s: L('/mcp /api /ui open'), go: 'exposure' },
    { id: 'new', kind: 'edge', icon: 'gate', t: L('After: the edge'), s: L('401 without a token'), go: 'edge' },
    { id: 'surf', kind: 'home', icon: 'ship', t: L('Surfaces on proton'), s: L('only after auth'), go: 'origin' }
  ],
  edges: [
    { s: 'anon', t: 'old', kind: 'duplex', l: L('reads everything') },
    { s: 'anon', t: 'new', kind: 'deny', l: L('refused') },
    { s: 'new', t: 'surf', kind: 'duplex', l: L('authenticated only') }
  ] };

FLOWS.traversal = {
  alt: L('The edge and proton each ask a STUN server for their public mapping, exchange the candidates through the coordination plane, then send probes to each other at the same moment. If the probes cross the two NATs a direct WireGuard path forms and carries traffic both ways; if not, both fall back to the DERP relay.'),
  nodes: [
    { id: 'coord', kind: 'infra', icon: 'mesh', t: L('Coordination'), s: L('exchanges candidates'), go: 'tailnet' },
    { id: 'stun', kind: 'infra', icon: 'radar', t: L('STUN'), s: L('your public mapping'), go: 'stun' },
    { id: 'a', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('behind PaaS NAT'), go: 'edge' },
    { id: 'b', kind: 'home', icon: 'ship', t: L('proton'), s: L('behind home NAT'), go: 'origin' },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L('DERP'), s: L('if punching fails'), go: 'derp' }
  ],
  edges: [
    { s: 'a', t: 'coord', kind: 'ctl', l: L('candidates') },
    { s: 'b', t: 'coord', kind: 'ctl' },
    { s: 'a', t: 'stun', kind: 'duplex', l: L('who am I?') },
    { s: 'a', t: 'b', kind: 'duplex', l: L('simultaneous probes') },
    { s: 'a', t: 'derp', kind: 'fallback' },
    { s: 'derp', t: 'b', kind: 'fallback' }
  ] };

FLOWS.implementation = {
  alt: L('The deployment object holds an edge block. The generator renders it into the Procfile, the buildpack hooks and the Dockerfile, and generate --check refuses a hand edit. The slug runs tailscaled and serve --edge from those files.'),
  nodes: [
    { id: 'obj', kind: 'store', icon: 'book', t: L('Deployment object'), s: L('edge: block'), go: 'procfile' },
    { id: 'gen', kind: 'store', icon: 'gear', t: L('Generator'), s: L('generate --check'), go: 'procfile' },
    { id: 'proc', kind: 'store', icon: 'file', t: L('Procfile'), s: L('and buildpack hooks') },
    { id: 'img', kind: 'store', icon: 'file', t: L('Dockerfile'), s: L('the same image') },
    { id: 'run', kind: 'edge', icon: 'cpu', t: L('The slug runs'), s: L('tailscaled + serve --edge'), go: 'axum' }
  ],
  edges: [
    { s: 'obj', t: 'gen', kind: 'req', l: L('declares') },
    { s: 'gen', t: 'proc', kind: 'req' }, { s: 'gen', t: 'img', kind: 'req' },
    { s: 'proc', t: 'run', kind: 'req' }, { s: 'img', t: 'run', kind: 'req' }
  ] };

FLOWS.evaluation = {
  alt: L('A test client sends anonymous, valid and spoofed requests to serve --edge, which forwards authenticated ones to two stub origins and refuses the rest; the assertions read both the answers and the origins\' logs.'),
  nodes: [
    { id: 'h', kind: 'actor', icon: 'user', t: L('Test client'), s: L('anonymous, token, spoofed') },
    { id: 'e', kind: 'edge', icon: 'gate', t: L('serve --edge'), s: L('under test'), go: 'axum' },
    { id: 's1', kind: 'home', icon: 'server', t: L('Stub origin A'), s: L('records requests'), go: 'origin' },
    { id: 'as', kind: 'store', icon: 'check', t: L('Assertions'), s: L('answers and origin logs') }
  ],
  edges: [
    { s: 'h', t: 'e', kind: 'duplex', l: L('HTTP') },
    { s: 'e', t: 's1', kind: 'duplex', l: L('forward') },
    { s: 's1', t: 'as', kind: 'req', l: L('log') }
  ] };

FLOWS.responsibility = {
  alt: L('Three entries, the public edge, a tailnet client and any other public entry, all reach the same authorization on the origin, which either runs the capability on the named runtime or refuses.'),
  nodes: [
    { id: 'e', kind: 'edge', icon: 'gate', t: L('Public edge'), s: L('authenticate, limit'), go: 'edge' },
    { id: 't', kind: 'actor', icon: 'mesh', t: L('Tailnet client'), s: L('private'), go: 'tailnet' },
    { id: 'f', kind: 'hazard', icon: 'alert', t: L('Other public entry'), s: L('same rule, or off'), go: 'onion-service' },
    { id: 'o', kind: 'home', icon: 'shield', t: L('Origin authorization'), s: L('one decision'), go: 'authz-context' },
    { id: 'x', kind: 'home', icon: 'check', t: L('Capability'), s: L('on the named runtime'), go: 'unknown-outcome' }
  ],
  edges: [
    { s: 'e', t: 'o', kind: 'duplex', l: L('overlay') },
    { s: 't', t: 'o', kind: 'duplex' },
    { s: 'f', t: 'o', kind: 'duplex' },
    { s: 'o', t: 'x', kind: 'duplex', l: L('allowed') }
  ] };

FLOWS.limits = {
  alt: L('A public client depends on the edge, which is a single point for the public path only; the owner\'s devices reach proton directly over the tailnet and never need the edge.'),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L('Public client') },
    { id: 'own', kind: 'actor', icon: 'user', t: L('Owner devices'), s: L('on the tailnet'), go: 'tailnet' },
    { id: 'e', kind: 'relay', icon: 'gate', t: L('Edge'), s: L('single point'), go: 'edge' },
    { id: 'o', kind: 'home', icon: 'ship', t: L('proton'), go: 'origin' }
  ],
  edges: [
    { s: 'c', t: 'e', kind: 'duplex' },
    { s: 'e', t: 'o', kind: 'duplex', l: L('overlay') },
    { s: 'own', t: 'o', kind: 'duplex', l: L('direct') }
  ] };

var ACCEPT = [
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

var PLAN = [
  ['I5172', L('edge: block and the generator'), 'procfile'],
  ['I5173', L('serve --edge: authenticate, then forward'), 'axum'],
  ['I5174', L('Owning runtime; no blind retry'), 'unknown-outcome'],
  ['I5175', L('Effective grants, alternative entries, captured edge'), 'acl'],
  ['I5176', L('This paper, maintained'), 'majordomus'],
  ['I5177', L('Authorization context at the origin'), 'authz-context'],
  ['I5178', L('Exposure policy, deny by default'), 'exposure-policy'],
  ['I5179', L('Restartable edge identity'), 'authkey'],
  ['I5180', L('WebSocket, SSE, MCP revisions, browser login'), 'mcp-surface'],
  ['I5181', L('Gate lifecycle with evidence'), 'gate-lifecycle'],
  ['I5182', L('Measured latency, memory and cost'), 'latency']
];

var EVAL = [
  [L('Deny by default'), L('Anonymous request to a sensitive operation'), L('Refused, and the origin\'s correlated log shows no matching request')],
  [L('Forward when authenticated'), L('Request with a valid token'), L('Reaches the stub origin')],
  [L('Header hygiene'), L('Spoofed X-Forwarded-For'), L('The origin sees the edge\'s value')],
  [L('Token without the right'), L('Valid token, missing capability'), L('Refused over REST, MCP and executions')],
  [L('Lost answer'), L('Mutation ran, response lost'), L('No second execution; unknown_outcome')],
  [L('New internal capability'), L('Added without an exposure policy'), L('Not published')]
];

var HATS = {
  proxy: { t: L('Proxy'), d: L('The edge is a reverse proxy and the tunnel is its route. A request no rule names is refused, so the route table is also the allow-list.'), go: 'reverse-proxy', when: L('First release') },
  router: { t: L('Router'), d: L('Host and path choose the origin service. The matcher has exact semantics and every hop normalises paths the same way.'), go: 'router', when: L('First release') },
  balancer: { t: L('Balancer'), d: L('Only reads proven interchangeable are spread across origins; a mutation stays on its owning runtime and a lost answer is reported, not retried.'), go: 'balancer', when: L('After the first release') },
  dns: { t: L('DNS'), d: L('One public record points at the edge; inside, the tailnet and dnsmasq resolve the fleet (split horizon). An authoritative DNS service is a separate contract.'), go: 'split-dns', when: L('Separate contract') },
  nat: { t: L('NAT'), d: L('proton already masquerades its NAS subnet. Reaching a chosen inside service through the edge is a separate contract with its own grants.'), go: 'masquerade', when: L('Separate contract') }
};

CHAPTERS.push(
  { slug: 'problem', ord: 1, part: 'motivation', e: L('Motivation'), t: L('The problem'),
    lead: L('One box has the public name, the other has the power, and neither can be dialed from the internet.'),
    key: [L('On 2026-12-12 the platform scaled the hosted application to zero because anonymous callers read its control surfaces.'),
      L('proton, reinstalled the same week as the home mothership, has the compute and the fleet but no public address.'),
      L('The thesis: invert the roles, so the public box holds nothing and only decides who may pass.')],
    src: ['ADR 0257 Context', 'I5155', 'memory: proton-mothership-server'], rel: ['exposure', 'slug', 'mothership'],
    blocks: [
      { h: L('Two machines, a lopsided pair') },
      { p: L(`<p>The hosted slug on Gigalixir has what a public service needs: a stable hostname and TLS terminated by the platform's router. On 2026-12-12 the platform scaled it to zero replicas, because anonymous callers were reading its control surfaces, <code>/mcp</code>, <code>/api</code>, <code>/ui</code> and <code>/cockpit</code>; the only guard was a deny-list that an audit defeated five ways. That is ${a('exposure', 'the exposure')}.</p><p>The same week ${a('mothership', 'proton')}, a Fujitsu RX1330 M3 in the owner's home, was reinstalled headless with Ubuntu 24.04 as the mothership. It has RAID10 storage, a secrets vault, monitoring, package mirrors and the fleet behind it, but it sits behind the home router's ${a('nat', 'NAT')} and has no public address.</p>`) },
      { cards: [
        { t: L('The slug'), d: L('Public name and platform TLS. Burned for being an open surface. About 256 MB, no tunnel device, no raw ports.'), go: 'slug' },
        { t: L('The mothership'), d: L('Compute, disk and the fleet. No public address; reachable only over the tailnet.'), go: 'mothership' }
      ] },
      { h: L('Before and after') },
      { flow: 'problem', cap: L('The same anonymous call has two outcomes: before, it read everything; after, it is refused at the edge and never reaches proton.') },
      { h: L('The question') },
      { p: L(`<p>The owner asked what layer the two boxes can form between them, the layer a commercial tunnel would otherwise be: something between a balancer, a proxy, a router, DNS and NAT. The answer this paper develops is narrower and more honest: an <strong>authenticated HTTP ingress over an overlay</strong>. Balancing, DNS and NAT are real, but each is a later contract with its own proof (<a href="#ch-inversion">chapter 5</a>).</p>`) },
      { callout: L('<strong>Thesis.</strong> Invert the roles: the public slug becomes an authenticating edge and the home box the origin it forwards to, over a path that only ever dials out. Authorization stays on the origin for every entry, so the move removes the class of exposure instead of relocating it.') },
      { h: L('The obvious answers, and why they were set aside') },
      { p: L(`<p><strong>Open a port at home.</strong> A port forward on the home router would give proton an inbound path in one line of configuration. ADR 0204 rejected it for this lab: it puts a listener on the household's public address, and every scanner on the internet finds it within hours. Whatever stands behind such a port must then be perfect on its own.</p><p><strong>Rent a tunnel.</strong> Commercial ${a('reverse-tunnel', 'reverse tunnels')} solve the reachability problem well, and one already serves a research tool from rpi4. They do not solve the part that failed on 2026-12-12: who may call which capability, decided in one place. A tunnel forwards; it does not authorize.</p><p><strong>Keep the slug, add a deny-list.</strong> That was the state that failed. A deny-list names what is forbidden and lets everything else through, so every new route is public until somebody remembers it.</p>`) },
      { h: L('What this paper covers') },
      { steps: [
        L(`Why two boxes behind NAT cannot dial each other, and how an overlay meets them anyway (<a href="#ch-traversal">chapter 2</a>).`),
        L(`The home lab as it runs today, with real addresses and measured round trips (<a href="#ch-home-lab">chapter 3</a>), and the mesh that coordinates its machines (<a href="#ch-mesh">chapter 4</a>).`),
        L(`The proposed edge, its five roles and its threat model (<a href="#ch-inversion">chapters 5</a> and <a href="#ch-threat">6</a>), and how it is declared rather than scripted (<a href="#ch-implementation">chapter 7</a>).`),
        L(`What is measured and what is still a model (<a href="#ch-evaluation">chapter 8</a>), and the resilient-ingress patterns a later stage could add (<a href="#ch-resilience">chapter 9</a>).`),
        L(`A system that needs no origin at all (<a href="#ch-algoglyph">chapter 10</a>), two independent reviews (<a href="#ch-review">chapters 11</a> and <a href="#ch-owner-review">12</a>), and the limits (<a href="#ch-limits">chapter 13</a>).`)
      ] }
    ] },

  { slug: 'traversal', ord: 2, part: 'network', e: L('Background'), t: L('Why neither box is reachable'),
    lead: L('Both ends sit behind NAT and both dial out; the overlay meets them in the middle, directly when it can and through a relay when it cannot.'),
    key: [L('A NAT drops an unsolicited inbound packet, so two NATed hosts cannot simply dial each other.'),
      L('STUN tells each side its public mapping; ICE-style probing then tries to open a direct path through both NATs.'),
      L('The home NAT measured on 2026-12-13 varies its mapping by destination, the hard case; a relay is then a normal mode, not a failure.'),
      L('The slug cannot create a TUN device, so the overlay runs in userspace behind a SOCKS5 port.')],
    src: ['RFC 3022', 'RFC 4787', 'RFC 8489', 'RFC 8445', 'RFC 8656', 'data/measurements-2026-12-13.json', 'ADR 0202'], rel: ['nat', 'stun', 'ice', 'holepunch', 'derp', 'userspace'],
    blocks: [
      { h: L('Five steps to a path') },
      { steps: [
        L(`A ${a('nat', 'NAT')} keeps a mapping for each outbound flow and drops a packet that matches none.`),
        L(`Each peer asks a ${a('stun', 'STUN')} server which public address and port its NAT gave it.`),
        L(`The peers exchange those candidates through the coordination plane and probe each other at once (${a('ice', 'ICE')}).`),
        L(`If the probes cross, ${a('holepunch', 'hole punching')} has opened a direct ${a('wireguard', 'WireGuard')} path.`),
        L(`If not, both keep talking through a ${a('derp', 'DERP relay')}, which sees only encrypted packets.`)
      ] },
      { flow: 'traversal', cap: L('Candidates travel through the coordination plane, probes cross the two NATs, and the relay carries the tunnel when they do not.') },
      { h: L('Try it') },
      { p: L(`<p>The simulator below lets you choose how each NAT behaves, after the vocabulary of RFC 4787. An endpoint-independent mapping (an "easy" NAT) keeps one public port for every destination; an endpoint-dependent one (a "hard" NAT) gives each destination a new port, so the port STUN reported is not the one the peer must aim at. The owner's home NAT reported <code>MappingVariesByDestIP: true</code> in <code>tailscale netcheck</code> on 2026-12-13: it is the hard kind.</p>`) },
      { model: 'nat' },
      { h: L('Easy and hard, in RFC 4787 terms') },
      { p: L(`<p>Two independent properties decide whether a direct path can form. <strong>Mapping</strong> says whether the NAT reuses one public port for an inside socket whatever the destination. <strong>Filtering</strong> says from whom it accepts packets on that mapping. Hole punching needs the port a peer learned from STUN to be the port it will meet, so mapping matters most.</p>`) },
      { table: { head: [L('NAT behaviour'), L('Mapping'), L('Filtering'), L('Direct path')], rows: [
        [L('No NAT'), L('none'), L('none'), L('always')],
        [L('Easy, open'), L('endpoint-independent'), L('endpoint-independent'), L('always')],
        [L('Easy, port-restricted'), L('endpoint-independent'), L('address and port'), L('when both probe at once')],
        [L('Hard'), L('varies by destination'), L('address and port'), L('only against an easy peer, by port guessing')],
        [L('Hard on both sides'), L('varies by destination'), L('address and port'), L('no: relay')]
      ] } },
      { h: L('A relay is a normal mode') },
      { p: L(`<p>Because the home NAT is the hard kind, a roaming laptop behind another hard NAT, a hotel or a mobile carrier, will often stay on a ${a('derp', 'DERP')} relay. That is not a failure. The tunnel stays end-to-end encrypted, and the relay adds the distance to the relay region: the nearest one, Frankfurt, answered the laptop in 27.2 ms on 2026-12-13, the next, Nuremberg, in 33.2 ms. The design therefore treats a relayed path as a supported mode with a known cost, and the latency model of <a href="#ch-evaluation">chapter 8</a> lets the reader switch it on.</p>`) },
      { h: L('What the slug can run') },
      { p: L(`<p>A PaaS container has no <code>CAP_NET_ADMIN</code> and no <code>/dev/net/tun</code>. The overlay client therefore runs in ${a('userspace', 'userspace')} and exposes a ${a('socks5', 'SOCKS5')} port; the edge opens every upstream connection through it. Nothing about this needs an inbound port on either side, which is the whole point.</p>`) }
    ] },

  { slug: 'implementation', ord: 7, part: 'edge', e: L('Implementation'), t: L('Declared, not scripted'),
    lead: L('One object describes the edge; everything the slug runs is rendered from it, and a check refuses a hand edit.'),
    key: [L('The edge block on the deployment object names the backbone, the auth gate, the origin and the routes.'),
      L('The generator renders the Procfile, the buildpack hooks and the Dockerfile from it.'),
      L('The first release has one origin; balancing waits for operations proven interchangeable.')],
    src: ['ADR 0257 Decision 4', 'I5172', 'I5173', 'docs/EDGE.md'], rel: ['procfile', 'axum', 'majordomus', 'userspace'],
    blocks: [
      { h: L('From declaration to running slug') },
      { flow: 'implementation', cap: L('One declaration, three rendered files, one running slug; generate --check keeps them in step.') },
      { h: L('The declaration') },
      { p: L(`<p>The block below is the shape I5172 adds to <code>.ai/repo/deployments/majordomus.yaml</code>, narrowed after review 1 to one origin. The ${a('procfile', 'generator')} renders the userspace <code>tailscaled</code> bootstrap and the <code>serve --edge</code> flags; ${a('axum', 'serve --edge')} is the same Majordomus executable on its async path, not a sidecar.</p>`) },
      { code: `edge:
  backbone: tailscale            # userspace tailscaled, SOCKS5
  auth: { mode: token }          # the I5155 gate
  origin:
    - { host: proton, health: /api/v1/ready }
  routes:
    - { match: "/mcp",    to: proton }
    - { match: "/api/v1", to: proton }
  gate: I5155                    # dark until the lifecycle says otherwise` },
      { h: L('The work, planned for the mesh') },
      { h: L('What the generator owns') },
      { steps: [
        L(`The deployment object, <code>.ai/repo/deployments/majordomus.yaml</code>, gains an <code>edge</code> block (I5172).`),
        L(`<code>majordomus generate</code> renders the slug's start command, its buildpack hooks and its container file from that block (I5173).`),
        L(`<code>majordomus generate --check</code> in CI refuses any rendered file that differs from its regeneration, so a hand edit cannot ship.`),
        L(`The slug starts userspace <code>tailscaled</code>, then <code>majordomus serve --edge</code> with the flags the block implies, and nothing else.`)
      ] },
      { p: L(`<p>This is the repository's general rule applied to one more surface: a fact is declared once and every projection is derived from it (ADR 0004). A Procfile typed by hand would be a second source for the same decision, and the first time the two disagreed the running edge would be the one that was wrong.</p>`) },
      { h: L('Why one origin first') },
      { p: L(`<p>Review 1 asked for the first release to have exactly one origin. With several, a request that times out leaves its outcome unknown, and a balancer that retries elsewhere can run a mutation twice (${a('unknown-outcome', 'the unknown outcome')}). Spreading only the reads proven interchangeable is a later, separate contract for the ${a('balancer', 'balancer')}.</p>`) },
      { plan: true }
    ] },

  { slug: 'evaluation', ord: 8, part: 'evaluation', e: L('Evaluation'), t: L('Measured, and what is still a model'),
    lead: L('Real round trips across the home tailnet, six end-to-end cases against a stub origin, and a latency model clearly marked as one.'),
    key: [L('On 2026-12-13, 40 tailnet pings each: proton answered directly with a median of 8 ms, jetson-tx2 15 ms, rpi4 14 ms.'),
      L('lundra answered none of 40 pings through the Frankfurt relay: an honest finding, not a smoothed one.'),
      L('The edge-to-origin latency on the public path is not measured yet; the simulator is illustrative until I5182 records distributions.')],
    src: ['data/measurements-2026-12-13.json', 'tailscale ping --c 40', 'tailscale netcheck', 'I5182', 'review 1 §9'], rel: ['latency', 'health', 'derp', 'gate', 'tailnet'],
    blocks: [
      { h: L('Measured round trips') },
      { p: L(`<p>The chart reads the recorded file <code>data/measurements-2026-12-13.json</code>: 40 runs of <code>tailscale ping</code> from the owner's laptop on the home LAN to each fleet node. It measures the ${a('tailnet', 'tailnet')} layer, WireGuard included, and reports the path each answer took.</p>`) },
      { model: 'rtt' },
      { h: L('Reading the numbers') },
      { p: L(`<p>The three nodes that answered did so directly, over the LAN, with medians between 8 and 15 ms. The spread is wider than the medians suggest: jetson-tx2 peaked at 102 ms and rpi4 at 85 ms, the small boards answering slowly when busy. These are LAN round trips through WireGuard, measured from inside the house; they say how quickly the overlay answers at home and nothing about the internet path an edge would use.</p><p>lundra answered none of its 40 pings while its path showed the Frankfurt relay. Minutes later the same node appeared direct on the LAN and answered in 8 ms. The relay label named a path that carried nothing, which is why the paper reports what was measured rather than what a status line claimed.</p>`) },
      { h: L('How to reproduce it') },
      { steps: [
        L(`On a machine of the tailnet, run <code>tailscale ping --c 40 --until-direct=false proton</code> and the same for each node.`),
        L(`Run <code>tailscale netcheck</code> for UDP, the mapping behaviour and the latency to every relay region.`),
        L(`Record the output with the time and the command in a file like <code>data/measurements-2026-12-13.json</code>, leaving out the public address.`),
        L(`Rebuild the paper; the chart and the table read the file.`)
      ] },
      { h: L('The end-to-end harness') },
      { flow: 'evaluation', cap: L('Real HTTP through serve --edge to a stub origin; an assertion reads the origin\'s own log, because a 401 alone does not prove nothing was forwarded.') },
      { table: { head: [L('Property'), L('Test'), L('Pass condition')], rows: 'EVAL' } },
      { h: L('A latency model, marked as one') },
      { p: L(`<p>One round-trip time does not determine an HTTP p95 (review 1, §9). The model below adds the five legs of a public request so a reader can see which one dominates when the edge's region moves away from home, or when the tunnel is relayed. Only the tailnet leg rests on a measurement; the rest are stated assumptions.</p>`) },
      { model: 'lat' },
      { h: L('What was not measured') },
      { p: L(`<ul><li>The public path: client to edge, edge to origin and back. No edge runs yet; I5182 owes these distributions, cold and warm, direct and relayed.</li><li>Throughput and the cost of large responses through userspace networking.</li><li>Behaviour under load, and the time a health check needs to notice a dead origin.</li><li>Any network but the owner's home LAN on one day.</li></ul>`) }
    ] },

  { slug: 'review', ord: 11, part: 'review', e: L('Opposition'), t: L('Review 1 and the response'),
    lead: L('The network foundation was accepted; the secure public entry was returned for completion, and every finding became an issue.'),
    key: [L('Four decisions were kept: a small public entry with compute at home, an off-the-shelf overlay, a declared deployment with drift checks, and narrow exposure until proven.'),
      L('The central gap: binding the caller, the permission for one capability, the right runtime and evidence of the deployed configuration.'),
      L('Every P0 and P1 finding is carried by an issue of the milestone, I5174 to I5182.')],
    src: ['.ai/repo/papers/mj-tr-0257-review-1.md'], rel: ['authz-context', 'exposure-policy', 'gate-lifecycle', 'unknown-outcome', 'acl', 'authkey'],
    blocks: [
      { h: L('The verdict') },
      { p: L(`<p>An independent review on 2026-12-13, read against the snapshot <code>3332d7b</code>, found the topology sound and several properties stated as if they were proven. Its required boundary is drawn below: every entry, the edge, a tailnet client and any other public entry, reaches the same authorization on the origin. The owner's own review of the earlier ADR 0256 reached the same findings independently (<a href="#ch-owner-review">chapter 12</a>).</p>`) },
      { flow: 'responsibility', cap: L('The required boundary, a target and not the current deployment: one authorization decision on the origin for every entry.') },
      { h: L('The findings') },
      { p: L(`<p>The review graded its findings by priority. A P0 finding blocks any public launch; a P1 finding blocks calling the design finished. None of them disputed the topology. They disputed the claims made about it: that a token checked at the edge means something at the origin, that a retry is harmless, that a discovered service may be exposed, and that an issue number is evidence of a deployed configuration.</p>`) },
      { cards: [
        { t: L('P0: authorization context'), d: L('A bearer checked at the edge has no defined meaning at the origin yet; one decision for REST, MCP and executions.'), go: 'authz-context' },
        { t: L('P0: the owning runtime'), d: L('Weighted fleet routing can double a mutation; one origin first, and no blind retry.'), go: 'unknown-outcome' },
        { t: L('P0: exposure policy'), d: L('Discovery must not grant public permission; a missing decision is a denial.'), go: 'exposure-policy' },
        { t: L('P0: every entry, a captured edge'), d: L('Another public entry bypasses the edge, grants add up, and the edge itself may be compromised.'), go: 'acl' },
        { t: L('P1: restartable identity'), d: L('A single-use key does not survive the second boot.'), go: 'authkey' },
        { t: L('P1: real clients, real evidence'), d: L('WebSocket, SSE and MCP revisions; an issue id is not evidence of a deployment.'), go: 'gate-lifecycle' }
      ] },
      { h: L('The acceptance set before any public launch') },
      { table: { head: [L('Scenario'), L('Required result')], rows: 'ACCEPT' } },
      { callout: L('<strong>First milestone.</strong> An authorized person or agent on the internet safely calls a named capability on a named runtime; an unauthorized request executes nothing; an outage never doubles a mutation; the deployed artifact and its rules have reproducible evidence.') },
      { h: L('What was kept') },
      { cards: [
        { t: L('A small public entry'), d: L('The slug stays small and stateless; compute and data stay at home.'), go: 'slug' },
        { t: L('An off-the-shelf overlay'), d: L('The tailnet carries the tunnel; nothing new is built for NAT traversal.'), go: 'tailnet' },
        { t: L('A declared deployment'), d: L('The edge is generated from the deployment object and checked for drift.'), go: 'procfile' },
        { t: L('Narrow until proven'), d: L('Nothing is exposed until the acceptance set holds with evidence.'), go: 'gate-lifecycle' }
      ] }
    ] },

  { slug: 'limits', ord: 13, part: 'close', e: L('Honesty'), t: L('Limitations and future work'),
    lead: L('Built is not done: done is on the trunk, served and verified from another host.'),
    key: [L('The edge is a single point of failure for the public path only; the owner\'s devices reach the fleet directly.'),
      L('A distant edge region pays a long edge-to-origin leg; a direct client-to-origin path is deferred.'),
      L('DNS, NAT and fleet balancing are separate contracts, staged after the first release.')],
    src: ['ADR 0257 Consequences', 'review 1 §9, §11', 'ADR 0251'], rel: ['edge', 'latency', 'hats', 'gate'],
    blocks: [
      { flow: 'limits', cap: L('The edge is a single point for the public path only; owner devices never need it.') },
      { h: L('What is not solved') },
      { cards: [
        { t: L('Single point of failure'), d: L('The edge is stateless and owner clients bypass it. A second public entry is not a fallback unless it enforces the same authorization.'), go: 'clustering' },
        { t: L('Distance'), d: L('A far edge region pays a long leg on every request; a direct browser path (ADR 0251) is deferred.'), go: 'latency' },
        { t: L('Staged roles'), d: L('Proxy and router first; balancing, split DNS and a NAT gateway follow as their own contracts.'), go: 'hats' },
        { t: L('Owed in production'), d: L('Done means on master, deployed and verified from an external host, with evidence for the exact artifact.'), go: 'gate-lifecycle' }
      ] },
      { h: L('Future work') },
      { h: L('Threats to validity') },
      { p: L(`<ul><li><strong>One vantage point.</strong> Every round trip was measured from one laptop on the home LAN, on one morning. A different hour, a busy NAS or another client would give other numbers.</li><li><strong>A model is not a measurement.</strong> The latency and DNS models state their assumptions; they show which leg dominates, not how fast the system is.</li><li><strong>The record disagrees with itself.</strong> Several decisions the paper relies on are still <code>proposed</code> while the manuals describe them as in force (<a href="#ch-mesh">chapter 4</a>). The paper cites both and says which it follows.</li><li><strong>Nothing public runs.</strong> Every claim about the edge describes a design and its tests, not a deployment.</li></ul>`) },
      { h: L('What would change the design') },
      { p: L(`<p>If the platform allowed a TUN device, the userspace SOCKS5 hop would go. If the home NAT became endpoint-independent, most roaming clients would reach proton directly and the relay would become rare. If measured distributions showed the edge-to-origin leg dominating, a direct client-to-origin path (ADR 0251) would move from deferred to next. Each of these is a measurement away, and the paper will say so when it is taken.</p>`) },
      { p: L(`<p>Measured distributions for every leg (I5182), cold and warm, direct and relayed; the restartable identity (I5179); the authorization context (I5177); and the resilient-ingress options of <a href="#ch-resilience">chapter 9</a>, each only when its own evidence exists.</p>`) }
    ] }
);
