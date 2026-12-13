/* MJ-TR-0257 content: the network terms, the home-lab terms and the home-lab chapter.
   Every L() string is English; its Czech lives in 10-network-home.cs.json.
   Sources of the lab facts: tailscale status and netcheck (2026-12-13), the measurement file
   data/measurements-2026-12-13.json, .ai/repo/mesh/majordomus.yaml, ADR 0202, 0204, 0251, 0257,
   and the session memory note proton-mothership-server.md. */
'use strict';

/* ------------------------------------------------------------------ network */

TERMS.nat = {
  group: 'network', icon: 'wall', tags: ['nat-traversal', 'addressing', 'udp'],
  t: L(`NAT`),
  s: L(`Network address translation`),
  perex: L(`A NAT lets many private machines share one public address by rewriting their outbound packets and remembering each rewrite. It is the reason nothing at home can be dialed from the internet, and the reason every path in this paper starts with a machine dialing out.`),
  key: [
    L(`A NAT creates a mapping only when an inside host sends first; an unsolicited inbound packet has no mapping and is dropped.`),
    L(`RFC 4787 classifies NATs by how they map (endpoint-independent or dependent) and how they filter; the class decides whether hole punching can work.`),
    L(`The home router measured on 2026-12-13 maps by destination: tailscale netcheck reports MappingVariesByDestIP true, the "hard" kind.`),
    L(`Majordomus implements no NAT traversal of its own; it rides on transports that already solve it (ADR 0202).`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Network address translation, in the form almost every home router runs, is what RFC 3022 calls NAPT: network address and port translation. The machines on the LAN hold private addresses (here 192.168.100.0/24), and the router holds one public address from the provider. When a LAN machine opens a flow, the router replaces the private source address and port with its own public address and a port it chooses, and records the pair in a table.</p><p>The reply comes back to that public port, the router finds the entry, rewrites the destination back to the private host, and delivers it. Nothing else about the packet changes.</p>`) },
    { h: L(`How it behaves`), b: L(`<p>RFC 4787 describes two independent behaviours. <strong>Mapping</strong>: an endpoint-independent NAT reuses the same public port for a given inside socket whatever the destination; an address- or port-dependent NAT allocates a new public port per destination. <strong>Filtering</strong>: the NAT may accept inbound packets on a mapping from anyone, only from the address it sent to, or only from that exact address and port.</p><p>The RFC requires endpoint-independent mapping (REQ-1) and an idle UDP timeout of at least two minutes, five recommended (REQ-5). Many consumer routers meet neither.</p>`) },
    { h: L(`In this design`), b: L(`<p>NAT appears three times. The home router translates the LAN to its one public address, so ${a('origin', 'proton')} has no inbound path. The PaaS platform puts the ${a('slug', 'slug')} behind its own router, which passes HTTP in and lets the slug dial out. And proton itself runs a small NAT of its own, ${a('masquerade', 'proton-nat.service')}, for the NAS subnet behind its second port.</p><p>The first two are why both ends of the edge must dial out to meet. The third is a deliberate translation that makes the NAS answer machines it would otherwise ignore.</p>`) },
    { h: L(`What was measured`), b: L(`<p>On 2026-12-13 <code>tailscale netcheck</code> on a laptop on the home LAN reported UDP open, no port-mapping protocol (UPnP, NAT-PMP or PCP) offered by the router, and <code>MappingVariesByDestIP: true</code>. The last field means two STUN servers saw two different public ports for the same socket: the home NAT maps per destination.</p><p>In Tailscale's vocabulary that is a "hard" NAT. A direct path to a roaming device is still likely when the other side's NAT is endpoint-independent; when both are hard, traffic usually stays on the ${a('derp', 'DERP')} relay.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>Reading NAT as a firewall. It drops unsolicited packets as a side effect of having no mapping, not as a policy; a port forward or UPnP opens it silently.</li><li>Port forwarding on the home router was rejected for this lab (ADR 0204): it would put a listener on the public address.</li><li>Idle mappings expire. A tunnel that sends nothing for a few minutes loses its path; WireGuard's optional keepalive exists for this.</li><li>Carrier-grade NAT can sit in front of the home router, which makes two layers of translation.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>Run <code>tailscale netcheck</code> on any tailnet machine. The lines to read are <code>UDP</code>, <code>MappingVariesByDestIP</code> and <code>PortMapping</code>. The result of 2026-12-13 is stored in <code>data/measurements-2026-12-13.json</code>; the public address it printed is deliberately not reproduced here.</p>`) }
  ],
  fig: 'net-nat',
  wire: [
    { k: 'cli', v: 'tailscale netcheck' },
    { k: 'none', v: L(`Not wired into Majordomus: translation is the router's job, and the mesh implements no traversal (ADR 0202).`) }
  ],
  src: ['RFC 3022', 'RFC 4787 (REQ-1, REQ-5, REQ-8)', 'tailscale netcheck, 2026-12-13', 'data/measurements-2026-12-13.json', 'ADR 0202', 'ADR 0204:47', 'Tailscale, How NAT traversal works'],
  r: ['stun', 'holepunch', 'masquerade', 'derp', 'origin']
};

FLOWS['net-nat'] = {
  alt: L(`A laptop on the LAN sends out through the home router, which rewrites the source and keeps a mapping, so the public server's reply comes back. An unsolicited packet from the internet reaches the router, finds no mapping and is dropped.`),
  nodes: [
    { id: 'lap', kind: 'actor', icon: 'user', t: L(`Laptop`), s: L(`192.168.100.116, private`) },
    { id: 'probe', kind: 'hazard', icon: 'alert', t: L(`Unsolicited packet`), s: L(`from the internet`) },
    { id: 'nat', kind: 'home', icon: 'wall', t: L(`Home router`), s: L(`NAPT, one public address`), go: 'nat' },
    { id: 'srv', kind: 'infra', icon: 'cloud', t: L(`Public server`), s: L(`sees the router only`) },
    { id: 'drop', kind: 'hazard', icon: 'alert', t: L(`Dropped`), s: L(`no mapping exists`) }
  ],
  edges: [
    { s: 'lap', t: 'nat', kind: 'duplex', l: L(`Outbound flow`) },
    { s: 'probe', t: 'nat', kind: 'req', l: L(`Inbound probe`) },
    { s: 'nat', t: 'srv', kind: 'duplex', l: L(`Source rewritten`) },
    { s: 'nat', t: 'drop', kind: 'deny', l: L(`No mapping`) }
  ]
};

TERMS.stun = {
  group: 'network', icon: 'radar', tags: ['nat-traversal', 'protocol', 'udp'],
  t: L(`STUN`),
  s: L(`Learning your public mapping`),
  perex: L(`STUN is a small request-and-response protocol with which a host behind a NAT asks a server on the internet what address and port its packet arrived from. It does not traverse anything by itself; it gives the traversal machinery its first fact.`),
  key: [
    L(`A STUN Binding request goes out; the response carries the source address the server saw, the "server-reflexive" address.`),
    L(`Asking two servers and comparing the answers reveals whether the NAT maps per destination.`),
    L(`Tailscale runs STUN on its DERP servers; the Gigalixir hub cannot, because its router passes no UDP (ADR 0251).`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Session Traversal Utilities for NAT, specified in RFC 8489, is a tool used by other protocols rather than a traversal solution. Its core is one method, Binding. A client sends a Binding request over UDP (port 3478 by default) and the server answers with the transport address it observed as the request's source.</p><p>The answer travels in the XOR-MAPPED-ADDRESS attribute: the address is XORed with a constant so that a helpful middlebox cannot spot an IP address in the payload and rewrite it.</p>`) },
    { h: L(`How it works`), b: L(`<p>The host sends from the same socket it will later use for real traffic. Its NAT creates a mapping, and the STUN server reports the public side of that mapping. The host now knows a candidate address at which the outside world might reach it.</p><p>Whether that address is reachable by anyone else depends on the NAT's filtering, and whether it is the same for every destination depends on its mapping. A second Binding to a second server answers the mapping question; this is exactly what <code>tailscale netcheck</code> does to print <code>MappingVariesByDestIP</code>.</p>`) },
    { h: L(`In this design`), b: L(`<p>Nothing in Majordomus speaks STUN. The tailnet does: every Tailscale client asks the DERP servers' STUN endpoints for its mappings and reports them to the coordination server, which hands them to peers. The edge in ADR 0257 inherits this without new code.</p><p>ADR 0251, the proposal for a browser to join the mesh over WebRTC, takes STUN and TURN from Cloudflare Realtime, because the Gigalixir hub only takes HTTP and WebSockets and has no UDP to answer a Binding on.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>A reflexive address from one server is a guess for every other destination when the NAT maps per destination, as the home router here does.</li><li>STUN says nothing about filtering; a mapped address may still drop everyone but the STUN server.</li><li>Firewalls that block UDP 3478 make the host fall back to relays without an error.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale netcheck</code> runs the probes and prints the latency to each DERP region it reached over STUN; on 2026-12-13 Frankfurt answered first at 27.2 ms. The raw report is in the measurement file.</p>`) }
  ],
  fig: 'net-stun',
  wire: [
    { k: 'cli', v: 'tailscale netcheck' },
    { k: 'none', v: L(`Not wired into Majordomus: STUN runs inside the Tailscale client (ADR 0202, ADR 0251).`) }
  ],
  src: ['RFC 8489', 'RFC 4787', 'ADR 0251:40-44', 'Tailscale, How NAT traversal works', 'tailscale netcheck, 2026-12-13'],
  r: ['nat', 'ice', 'holepunch', 'derp', 'turn']
};

FLOWS['net-stun'] = {
  alt: L(`proton sends a Binding request through the home NAT to a STUN server; the server answers with the public address and port it saw, and proton records that as a candidate.`),
  nodes: [
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`192.168.100.117:41641`), go: 'origin' },
    { id: 'n', kind: 'home', icon: 'wall', t: L(`Home NAT`), s: L(`maps per destination`), go: 'nat' },
    { id: 'c', kind: 'store', icon: 'file', t: L(`Candidate`), s: L(`public address and port`), go: 'ice' },
    { id: 's', kind: 'infra', icon: 'radar', t: L(`STUN server`), s: L(`on a DERP node`), go: 'stun' }
  ],
  edges: [
    { s: 'p', t: 'n', kind: 'duplex', l: L(`Binding request`) },
    { s: 'p', t: 'c', kind: 'req', l: L(`Records it`) },
    { s: 'n', t: 's', kind: 'duplex', l: L(`Mapped address`) }
  ]
};

TERMS.ice = {
  group: 'network', icon: 'route', tags: ['nat-traversal', 'protocol'],
  t: L(`ICE`),
  s: L(`Trying every path, keeping the best`),
  perex: L(`Interactive Connectivity Establishment is the procedure two peers follow to find a working path through whatever NATs separate them: gather every address that might work, exchange the lists, test the pairs, and keep the best pair that answers.`),
  key: [
    L(`Candidates come in four kinds: host, server-reflexive (from STUN), peer-reflexive (learned during checks) and relayed (from TURN).`),
    L(`Connectivity checks are STUN Binding requests sent on every candidate pair, so the checks themselves punch the holes.`),
    L(`Majordomus never re-implements ICE (ADR 0202); a browser path would use the browser's own ICE (ADR 0251).`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>RFC 8445 defines ICE as a framework on top of ${a('stun', 'STUN')} and ${a('turn', 'TURN')}. It does not assume anything about the NATs on the path. Instead it treats each possible address as a hypothesis and tests all of them in an order both sides agree on.</p><p>It came from voice and video calls, where two endpoints behind unknown networks must find each other in a second or two. WebRTC in every browser runs it.</p>`) },
    { h: L(`How it works`), b: L(`<ul><li><strong>Gather.</strong> Each agent lists its host addresses, asks a STUN server for its reflexive address, and may allocate a relayed address on a TURN server.</li><li><strong>Exchange.</strong> The lists travel over a separate signalling channel, which ICE does not define.</li><li><strong>Check.</strong> Each side pairs its candidates with the other's, orders the pairs by a priority formula, and sends STUN Binding requests on each pair. Outbound checks create the NAT mappings that let the other side's checks in.</li><li><strong>Nominate.</strong> The controlling agent picks a pair that succeeded, preferring direct over relayed.</li></ul>`) },
    { h: L(`In this design`), b: L(`<p>The tailnet does something ICE-like without being ICE. Tailscale's clients gather endpoints, publish them through the coordination server, and probe pairs with their own small "disco" messages, sent directly and over ${a('derp', 'DERP')}. The idea is the same: try everything, keep what answers, upgrade from relay to direct when a direct pair starts working.</p><p>ADR 0202 states Majordomus's position: select among proven transports, start relay-first and upgrade, and never re-implement ICE. ADR 0251 would let a browser join through WebRTC, which brings the browser's own ICE with it.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>ICE needs a signalling channel it does not provide. In ADR 0251 that is the hub's WebSocket.</li><li>A pair that worked can stop working when a NAT mapping expires or a laptop changes networks; ICE restarts and consent checks exist for this.</li><li>Writing one's own ICE is how projects lose months; ADR 0202 rejects it explicitly.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>For the tailnet's equivalent, <code>tailscale ping proton</code> prints whether each answer came "via DERP" or via a direct address, and <code>tailscale status</code> shows the path each peer settled on. For WebRTC, a browser's <code>chrome://webrtc-internals</code> page lists the candidate pairs and the nominated one.</p>`) }
  ],
  fig: 'net-ice',
  wire: [
    { k: 'none', v: L(`Not wired: Majordomus never implements ICE (ADR 0202); the browser path of ADR 0251 is proposed, not built.`) }
  ],
  src: ['RFC 8445', 'RFC 8489', 'RFC 8656', 'ADR 0202:51,56', 'ADR 0251:53-63', 'Tailscale, How NAT traversal works'],
  r: ['stun', 'turn', 'holepunch', 'derp']
};

FLOWS['net-ice'] = {
  alt: L(`Agent A sends its candidates to agent B through a signalling channel and B answers the same way. A then runs connectivity checks straight to B; if every direct pair fails, the traffic goes through a TURN relay instead.`),
  nodes: [
    { id: 'a', kind: 'actor', icon: 'user', t: L(`Agent A`), s: L(`controlling, gathers candidates`), go: 'ice' },
    { id: 'sig', kind: 'infra', icon: 'hub', t: L(`Signalling channel`), s: L(`not part of ICE`) },
    { id: 'turn', kind: 'relay', icon: 'relay', t: L(`TURN relay`), s: L(`relayed candidate`), go: 'turn' },
    { id: 'b', kind: 'home', icon: 'server', t: L(`Agent B`), s: L(`controlled, answers checks`) }
  ],
  edges: [
    { s: 'a', t: 'sig', kind: 'ctl', l: L(`Offer`) },
    { s: 'sig', t: 'b', kind: 'ctl', l: L(`Answer`) },
    { s: 'a', t: 'b', kind: 'duplex', l: L(`Connectivity checks`) },
    { s: 'a', t: 'turn', kind: 'fallback', l: L(`If checks fail`) },
    { s: 'turn', t: 'b', kind: 'fallback', l: L(`Relayed data`) }
  ]
};

TERMS.turn = {
  group: 'network', icon: 'relay', tags: ['nat-traversal', 'relay', 'protocol'],
  t: L(`TURN`),
  s: L(`The standard relay of last resort`),
  perex: L(`TURN is the standard way to relay traffic between two peers that cannot reach each other directly: one peer rents an address on a relay server, and everything flows through it. It always works where the relay is reachable, and it always costs a detour.`),
  key: [
    L(`A client sends an Allocate request and receives a relayed transport address on the server, valid for ten minutes unless refreshed.`),
    L(`The relay forwards only to peers the client has granted a permission, and requires credentials, because it spends real bandwidth.`),
    L(`The tailnet uses DERP, not TURN; TURN appears here only in ADR 0251's browser path, from Cloudflare Realtime.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Traversal Using Relays around NAT, RFC 8656, extends ${a('stun', 'STUN')} with methods that turn a server into a relay. It is the last candidate type ${a('ice', 'ICE')} tries, because it is the most expensive: every byte of the session passes through a machine someone has to pay for.</p><p>TURN is necessary because some NAT combinations defeat ${a('holepunch', 'hole punching')} completely, for example two endpoint-dependent NATs with strict filtering.</p>`) },
    { h: L(`How it works`), b: L(`<ul><li><strong>Allocate.</strong> The client authenticates with a long-term or short-lived credential and receives a relayed address on the server. The allocation lives 600 seconds by default and is kept alive by Refresh.</li><li><strong>Permission.</strong> CreatePermission names the peer addresses allowed to send to the relayed address; a permission lasts 300 seconds.</li><li><strong>Data.</strong> The client wraps data in Send indications, or binds a channel number (ChannelBind) to cut the per-packet header to four bytes.</li></ul>`) },
    { h: L(`TURN and DERP`), b: L(`<p>Both are relays of last resort, but they differ in what they carry. TURN relays UDP or TCP between transport addresses and knows nothing about the payload. ${a('derp', 'DERP')} relays already-encrypted WireGuard packets addressed by the recipient's public key, and runs over HTTPS on TCP 443, so it passes networks that block UDP.</p><p>The tailnet in this lab uses DERP only. No TURN server runs at home or on the edge.</p>`) },
    { h: L(`In this design`), b: L(`<p>TURN appears only in the proposed ADR 0251, where a browser joins the mesh through a WebRTC data channel. The Gigalixir hub cannot be a TURN server because its router passes no UDP, so the ADR takes STUN and TURN from Cloudflare Realtime, with each TURN credential minted short-lived by a node or hub that holds the account's key.</p><p>That keeps the credential out of the browser for longer than one session and lets the mesh account for the bytes the relay carries.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>A TURN server with static, reusable credentials is an open relay for whoever reads them.</li><li>Relay bandwidth is billed; ADR 0251 notes the bytes are carried on the Cloudflare account.</li><li>Relaying through a far region adds two long legs; a relay should be near both peers.</li></ul>`) }
  ],
  fig: 'net-turn',
  wire: [
    { k: 'none', v: L(`Not wired: no TURN runs in this lab; ADR 0251 is proposed.`) }
  ],
  src: ['RFC 8656', 'RFC 8445', 'ADR 0251:40-41,44,58-63,75,86', 'Tailscale, DERP servers'],
  r: ['ice', 'stun', 'derp', 'holepunch']
};

FLOWS['net-turn'] = {
  alt: L(`A client behind a strict NAT authenticates to a TURN server with a short-lived credential and allocates a relayed address. Its data then goes to the relay, which forwards it to the permitted peer and carries the replies back.`),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L(`Client`), s: L(`behind a strict NAT`) },
    { id: 'k', kind: 'store', icon: 'key', t: L(`Short-lived credential`), s: L(`minted per session`) },
    { id: 'r', kind: 'relay', icon: 'relay', t: L(`TURN server`), s: L(`relayed transport address`), go: 'turn' },
    { id: 'p', kind: 'home', icon: 'server', t: L(`Peer`), s: L(`holds a permission`) }
  ],
  edges: [
    { s: 'c', t: 'k', kind: 'ctl', l: L(`Obtain`) },
    { s: 'c', t: 'r', kind: 'duplex', l: L(`Allocate, send`) },
    { s: 'r', t: 'p', kind: 'duplex', l: L(`Relayed data`) }
  ]
};

TERMS.holepunch = {
  group: 'network', icon: 'bolt', tags: ['nat-traversal', 'udp'],
  t: L(`Hole punching`),
  s: L(`A direct path through two NATs`),
  perex: L(`Hole punching opens a direct path between two hosts that are both behind NATs, with no port forwarding: each sends to the other at about the same time, so each NAT sees the other's packet as a reply to something it just let out.`),
  key: [
    L(`It needs a third party both sides can reach, to tell each the other's public address and to time the attempt.`),
    L(`It works reliably when at least one NAT maps independently of the destination; two destination-dependent NATs usually defeat it.`),
    L(`UDP makes punching possible, never guaranteed; a relayed path is a normal outcome, not an error.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>RFC 5128 surveys the techniques peers use to talk across NATs, and UDP hole punching is the one that made peer-to-peer practical. It uses only the NAT's ordinary behaviour: a mapping, once created by an outbound packet, admits replies. If both sides create mappings toward each other, both sets of replies get in.</p><p>The "hole" is just a NAT table entry. Nothing is broken or bypassed, and the entry disappears when traffic stops.</p>`) },
    { h: L(`How it works`), b: L(`<ul><li>Both hosts learn their public mappings from ${a('stun', 'STUN')} and publish them through a coordinator.</li><li>The coordinator tells each host the other's mapping.</li><li>Both send UDP to the other's public address. The first packets may be dropped by the far NAT, but each one creates a mapping on the near NAT.</li><li>Once both mappings exist, packets in both directions match them and pass. The path is direct.</li></ul><p>With a destination-dependent NAT on one side, the port the other side learned from STUN is wrong for this destination. The direct path can still form, because the easy side learns the hard side's real port from its first arriving packet.</p>`) },
    { h: L(`In this design`), b: L(`<p>The tailnet punches holes for every pair of machines, with Tailscale's coordination server as the coordinator and ${a('derp', 'DERP')} as both the side channel and the fallback. Inside the home LAN no punching is needed at all: peers find each other's LAN addresses, and <code>tailscale status</code> shows every home node "direct" on 192.168.100.x:41641.</p><p>Punching matters for traffic that crosses the home router: a laptop on the road, and later the PaaS edge. Because the home NAT maps per destination, success depends on the remote side being easier.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>Assuming UDP means a direct path. Review 1 of this paper withdrew exactly that claim.</li><li>Corporate and hotel networks often block outbound UDP, which leaves only the relay.</li><li>A punched path dies with its mapping; keepalives hold it open, at a small cost in traffic.</li><li>Two destination-dependent NATs need port guessing (Tailscale's article describes a birthday-paradox search), which may not finish in useful time.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale ping --c 10 proton</code> prints each pong with the path it took: "via DERP(fra)" while only the relay works, then "via 192.168.100.117:41641" or a public address once a direct path forms. Run it from outside the home network to see punching through the home router; from inside, the LAN path wins.</p>`) }
  ],
  fig: 'net-holepunch',
  wire: [
    { k: 'cli', v: 'tailscale ping --c 10 proton' },
    { k: 'none', v: L(`Not wired into Majordomus: the tailnet punches; Majordomus selects among proven transports (ADR 0202).`) }
  ],
  src: ['RFC 5128, section 3', 'RFC 4787', 'Tailscale, How NAT traversal works', 'tailscale status, 2026-12-13', 'ADR 0257, Review 1'],
  r: ['stun', 'nat', 'derp', 'wireguard', 'ice']
};

FLOWS['net-holepunch'] = {
  alt: L(`A coordinator tells the laptop and proton each other's public mapping. Each sends a probe out through its own NAT; once both NATs hold a mapping toward the other side, the probes meet and a direct UDP path carries traffic both ways.`),
  nodes: [
    { id: 'co', kind: 'infra', icon: 'hub', t: L(`Coordinator`), s: L(`swaps public mappings`), go: 'tailnet' },
    { id: 'a', kind: 'actor', icon: 'user', t: L(`Laptop`), s: L(`on a hotel network`) },
    { id: 'b', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`behind the home router`), go: 'origin' },
    { id: 'na', kind: 'infra', icon: 'wall', t: L(`Remote NAT`), s: L(`maps the probe out`), go: 'nat' },
    { id: 'nb', kind: 'home', icon: 'wall', t: L(`Home NAT`), s: L(`maps the probe out`), go: 'nat' },
    { id: 'path', kind: 'home', icon: 'bolt', t: L(`Direct path`), s: L(`UDP, both mappings open`), go: 'holepunch' }
  ],
  edges: [
    { s: 'co', t: 'a', kind: 'ctl', l: L(`proton's mapping`) },
    { s: 'co', t: 'b', kind: 'ctl', l: L(`Laptop's mapping`) },
    { s: 'a', t: 'na', kind: 'duplex', l: L(`Probe`) },
    { s: 'b', t: 'nb', kind: 'duplex', l: L(`Probe`) },
    { s: 'na', t: 'path', kind: 'duplex' },
    { s: 'nb', t: 'path', kind: 'duplex' }
  ]
};


TERMS.wireguard = {
  group: 'network', icon: 'lock', tags: ['tunnel', 'cryptography', 'udp'],
  t: L(`WireGuard`),
  s: L(`The encrypted UDP tunnel`),
  perex: L(`WireGuard is a small layer-3 tunnel that carries IP packets inside authenticated, encrypted UDP datagrams between peers identified by public keys. Every byte between the machines of this lab, and later between the edge and proton, travels inside it.`),
  key: [
    L(`A peer is its Curve25519 public key; the tunnel accepts a packet only if it decrypts under a known key.`),
    L(`Cryptokey routing binds each key to the inner addresses it may use, so the source address of a decrypted packet is authenticated.`),
    L(`Because it runs over UDP it can be hole-punched, and because it is silent to unauthenticated packets it shows no open port to a scanner.`),
    L(`WireGuard does not distribute keys or find peers; the tailnet's coordination server does.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>WireGuard was presented at NDSS 2017 as a tunnel small enough to audit: under 4,000 lines of kernel code at the time, against hundreds of thousands for IPsec or OpenVPN stacks. It makes few choices available. The cipher suite is fixed (Curve25519, ChaCha20-Poly1305, BLAKE2s), and there is no negotiation to downgrade.</p><p>To the operating system it looks like a network interface. Packets routed into it come out, encrypted, as UDP datagrams to the right peer.</p>`) },
    { h: L(`How it works`), b: L(`<p>Each interface has a key pair and a table of peers. A peer entry holds the peer's public key, its "allowed IPs" and, optionally, its current endpoint. Sending, WireGuard looks up the destination address among the allowed IPs to pick a peer; receiving, it decrypts with that peer's session key and drops the packet if the inner source is not among that peer's allowed IPs.</p><p>Sessions come from a one-round-trip handshake based on the Noise IK pattern and are re-keyed every two minutes. The endpoint updates to wherever the last authenticated packet came from, which is what lets a laptop roam.</p>`) },
    { h: L(`In this design`), b: L(`<p>The lab does not configure WireGuard by hand. Tailscale runs it on every machine, generates the keys, and fills each peer table from the coordination server. Tailscale's clients listen on UDP 41641, which is the port every direct path in <code>tailscale status</code> shows.</p><p>For the edge, ADR 0257 runs the same WireGuard in ${a('userspace', 'userspace')} on the PaaS slug, because the slug cannot create a kernel interface. The packets are the same; only the place the code runs changes.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>WireGuard authenticates machines, not people or requests. A packet from the edge's key proves it came from the edge, not that its caller may call a capability; that is the ${a('authz-context', 'authorization context')}'s job.</li><li>Overlapping allowed IPs between peers make routing ambiguous; Tailscale avoids this by giving every node its own /32.</li><li>Without traffic, NAT mappings expire and the path must be re-established.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale status</code> lists each peer with its path and byte counters; on 2026-12-13 it showed proton, jetson-tx2, rpi4 and lundra direct on the LAN at 192.168.100.x:41641. The peer keys behind those lines are not reproduced in this paper.</p>`) }
  ],
  fig: 'net-wg',
  wire: [
    { k: 'cli', v: 'tailscale status' },
    { k: 'none', v: L(`Not wired into Majordomus: the tunnel is Tailscale's; Majordomus reads the tailnet only to discover peers.`) }
  ],
  src: ['WireGuard: Next Generation Kernel Network Tunnel, NDSS 2017', 'tailscale status, 2026-12-13', 'ADR 0257, Decision 1', 'docs/EDGE.md:60'],
  r: ['tailnet', 'userspace', 'holepunch', 'derp']
};

FLOWS['net-wg'] = {
  alt: L(`An application sends a plain IP packet into the WireGuard interface, which picks the peer by destination address and encrypts the packet into a UDP datagram. The peer decrypts it, checks that the inner source belongs to the sender's key, and the reply travels back the same way.`),
  nodes: [
    { id: 'app', kind: 'actor', icon: 'user', t: L(`Application`), s: L(`ssh to 100.111.146.102`) },
    { id: 'wg', kind: 'home', icon: 'lock', t: L(`WireGuard interface`), s: L(`peer chosen by address`), go: 'wireguard' },
    { id: 'udp', kind: 'infra', icon: 'cloud', t: L(`UDP datagram`), s: L(`ChaCha20-Poly1305 ciphertext`) },
    { id: 'peer', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`accepts known keys only`), go: 'origin' }
  ],
  edges: [
    { s: 'app', t: 'wg', kind: 'duplex', l: L(`Plain packet`) },
    { s: 'wg', t: 'udp', kind: 'duplex', l: L(`Encrypted`) },
    { s: 'udp', t: 'peer', kind: 'duplex', l: L(`Decrypt, verify`) }
  ]
};

TERMS.tailnet = {
  group: 'network', icon: 'mesh', tags: ['tailscale', 'overlay', 'addressing'],
  t: L(`Tailnet`),
  s: L(`The private overlay over every NAT`),
  perex: L(`A tailnet is one Tailscale network: the set of machines that share a coordination server, an address space and an access policy, joined pairwise by WireGuard. In this lab it is the only way into the home network from outside, and the backbone the edge will use.`),
  key: [
    L(`Every node gets a stable address from 100.64.0.0/10, the shared address space of RFC 6598, plus an IPv6 address; proton is 100.111.146.102 wherever it is.`),
    L(`The coordination server distributes keys, endpoints and policy; packets never pass through it.`),
    L(`Membership is not permission: the access policy decides what each node may reach, and its grants add up.`),
    L(`Majordomus reads the tailnet as a discovery source, every 60 seconds, and still trusts only its own signed trust list.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Tailscale separates the control plane from the data plane. The control plane is a hosted coordination server: each node logs in, uploads its public key and the endpoints it discovered, and downloads a "netmap" of every peer it may talk to. The data plane is ${a('wireguard', 'WireGuard')} between each pair of nodes, direct where ${a('holepunch', 'hole punching')} works and through ${a('derp', 'DERP')} where it does not.</p><p>The result behaves like one flat private network spread across homes, offices, phones and clouds.</p>`) },
    { h: L(`Addresses and names`), b: L(`<p>Tailnet IPv4 addresses come from 100.64.0.0/10, which RFC 6598 reserves for carrier-grade NAT and which is therefore unlikely to collide with a LAN; IPv6 addresses come from a unique-local prefix. An address belongs to the node, not to its network, so <code>ssh proton</code> works the same from the sofa and from a train.</p><p>${a('magicdns', 'MagicDNS')} adds names: each node's hostname resolves to its tailnet address on every other node.</p>`) },
    { h: L(`In this design`), b: L(`<p>The whole home fleet is on one tailnet: proton, lundra, jetson-tx2, rpi4 and the Macs. It is how a laptop away from home reaches proton today, and the backbone ADR 0257 chooses for the edge, which would join as a tagged node granted only proton's proxied port.</p><p>Majordomus uses the tailnet for ${a('discovery', 'discovery')}: when <code>tailscale.enabled</code> is on, the server reads <code>tailscale status --json</code> every 60 seconds and asks each online peer for a signed registration on ports 8791 and 8741. The ${a('trust-list', 'trust list')} still decides what links.</p>`) },
    { h: L(`Operating it`), b: L(`<ul><li><code>tailscale status</code>: every peer, online or not, with the path in use.</li><li><code>tailscale ping proton</code>: a round trip over the tunnel, naming the path.</li><li><code>tailscale netcheck</code>: UDP, NAT behaviour and DERP latencies from this machine.</li><li>Routes and exit nodes a node advertises take effect only after approval in the admin console.</li></ul>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>Treating membership as permission. Any node on the tailnet is inside the threat model (review 1).</li><li>Grants are additive: a narrow rule for the edge does not override a broad one elsewhere, so the effective policy must be probed.</li><li>The coordination server is a dependency for new connections and key changes, though existing paths survive its absence for a while.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale status</code> on 2026-12-13 listed 18 nodes; besides the measuring laptop, six were active; the home lab's table is in <a href="#ch-home-lab">the home-lab chapter</a>. The Majordomus side is <code>majordomus mesh doctor</code>, which reports the Tailscale provider as running, stopped or failed.</p>`) }
  ],
  fig: 'net-tailnet',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_peers' },
    { k: 'api', v: 'GET /api/v1/mesh/peers' },
    { k: 'mcp', v: 'majordomus_mesh_doctor' },
    { k: 'cli', v: 'tailscale status --json' },
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml' }
  ],
  src: ['RFC 6598', 'docs/MESH.md:146-157', 'ADR 0234', 'ADR 0257, Decision 1', 'tailscale status, 2026-12-13', 'Tailscale, How NAT traversal works', 'Tailscale, MagicDNS'],
  r: ['wireguard', 'derp', 'magicdns', 'discovery', 'acl', 'subnet-router']
};

FLOWS['net-tailnet'] = {
  alt: L(`The coordination server sends the laptop its netmap of peer keys and endpoints. The laptop resolves the name proton through MagicDNS, then talks to proton directly over WireGuard; no data passes the coordination server.`),
  nodes: [
    { id: 'ctl', kind: 'infra', icon: 'hub', t: L(`Coordination server`), s: L(`keys, endpoints, policy`), go: 'tailnet' },
    { id: 'lap', kind: 'actor', icon: 'user', t: L(`Laptop`), s: L(`100.120.245.51`) },
    { id: 'dns', kind: 'infra', icon: 'book', t: L(`MagicDNS`), s: L(`100.100.100.100, local`), go: 'magicdns' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`100.111.146.102`), go: 'origin' }
  ],
  edges: [
    { s: 'ctl', t: 'lap', kind: 'ctl', l: L(`Netmap`) },
    { s: 'lap', t: 'dns', kind: 'duplex', l: L(`Name lookup`) },
    { s: 'lap', t: 'p', kind: 'duplex', l: L(`WireGuard`) }
  ]
};

TERMS.derp = {
  group: 'network', icon: 'relay', tags: ['relay', 'tailscale', 'nat-traversal'],
  t: L(`DERP`),
  s: L(`The encrypted relay fallback`),
  perex: L(`DERP is Tailscale's relay: a fleet of servers that forward already-encrypted WireGuard packets between two nodes that have no direct path. It is the reason a tailnet connection almost always works, and the reason it is sometimes slower than it should be.`),
  key: [
    L(`DERP servers relay packets addressed by the recipient's WireGuard public key; they cannot decrypt them, but they see who talks to whom and how much.`),
    L(`They run over HTTPS on TCP 443, so a relayed path works even where UDP is blocked.`),
    L(`Every node picks a home region by latency; from the home LAN on 2026-12-13 it was Frankfurt at 27.2 ms; 24 of the 27 listed regions answered.`),
    L(`A path often starts relayed and upgrades to direct; staying relayed is a normal mode, not a fault.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Designated Encrypted Relay for Packets is a protocol and a server Tailscale runs in regions around the world. Each node keeps one long-lived TLS connection to its home DERP region. A packet for a peer with no direct path is sent over HTTPS to the DERP server of the peer's home region, which hands it down the peer's own connection.</p><p>DERP also carries the small "disco" messages with which two nodes discover and test direct paths, so it is the side channel of ${a('holepunch', 'hole punching')} as well as its fallback.</p>`) },
    { h: L(`How it compares`), b: L(`<p>DERP plays the role ${a('turn', 'TURN')} plays in ICE, with two differences that matter. It relays by public key rather than by transport address, so no allocation or permission step is needed. And it speaks HTTPS on port 443, which passes nearly every firewall that lets a browser out.</p><p>The cost is the detour. Both legs, node to relay and relay to node, add to every round trip, and a relay far from both nodes adds most.</p>`) },
    { h: L(`In this design`), b: L(`<p>Every home node lists "fra" as its relay region in <code>tailscale status --json</code>. Inside the LAN the relay is unused because direct LAN paths win. It matters for a laptop on the road behind a strict NAT, because the home router maps per destination, and for the PaaS edge, whose egress the platform controls.</p><p>Review 1 withdrew the claim that UDP makes a direct path certain. The edge design therefore treats a relayed path as normal, measures it (I5182), and bounds what the edge may reach by its grant, not by trust in the relay.</p>`) },
    { h: L(`A finding from 2026-12-13`), b: L(`<p>During the 40-ping measurement run, lundra's last known path was relay "fra" and all 40 pings timed out; <code>tailscale status</code> showed it offline, last seen five minutes earlier. A relay cannot deliver to a node that is not connected to it. A few minutes after the run ended lundra was back, direct on 192.168.100.10, answering in 8 ms.</p><p>The lesson is that "relay" in a status line can name a path that is not carrying anything. Read the ping, not the label.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>Relays see metadata: which keys talk, when and how much.</li><li>A relayed path through a distant region can add tens of milliseconds per leg; the latency model treats it as its own case.</li><li>Throughput on DERP is limited; bulk transfers belong on a direct path.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale netcheck</code> lists the latency to every region and names the nearest. <code>tailscale ping</code> prints "via DERP(fra)" for each relayed pong. Both outputs from 2026-12-13 are in <code>data/measurements-2026-12-13.json</code>.</p>`) }
  ],
  fig: 'net-derp',
  wire: [
    { k: 'cli', v: 'tailscale netcheck' },
    { k: 'cli', v: 'tailscale ping --c 40 lundra' },
    { k: 'file', v: 'data/measurements-2026-12-13.json' }
  ],
  src: ['Tailscale, DERP servers', 'Tailscale, How NAT traversal works', 'tailscale netcheck, 2026-12-13', 'tailscale status --json, 2026-12-13', 'data/measurements-2026-12-13.json', 'ADR 0257, Review 1'],
  r: ['holepunch', 'turn', 'tailnet', 'latency', 'lundra']
};

FLOWS['net-derp'] = {
  alt: L(`A laptop tries a direct WireGuard path to proton. When none forms, it sends the same encrypted packets over HTTPS to the DERP region in Frankfurt, which forwards them to proton's connection and carries the replies back.`),
  nodes: [
    { id: 'lap', kind: 'actor', icon: 'user', t: L(`Laptop`), s: L(`behind a strict NAT`) },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L(`DERP fra`), s: L(`Frankfurt, TCP 443`), go: 'derp' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`home region fra`), go: 'origin' }
  ],
  edges: [
    { s: 'lap', t: 'p', kind: 'duplex', l: L(`Direct, if punched`) },
    { s: 'lap', t: 'derp', kind: 'fallback', l: L(`No direct path`) },
    { s: 'derp', t: 'p', kind: 'fallback', l: L(`Relayed`) }
  ]
};

TERMS['reverse-tunnel'] = {
  group: 'network', icon: 'door', tags: ['tunnel', 'ingress', 'nat-traversal'],
  t: L(`Reverse tunnel`),
  s: L(`Dial out, then be reached`),
  perex: L(`A reverse tunnel lets a machine that cannot accept connections be reached anyway: it dials out to a relay point and holds the channel open, and the relay sends incoming requests back down that channel. The owner's order called it the "back shell"; ssh -R, cloudflared and the tailnet itself are all instances.`),
  key: [
    L(`The direction of the TCP or UDP connection and the direction of the requests are decoupled: the origin connects out, the requests flow in.`),
    L(`Because the origin only ever dials out, the home NAT never has to accept anything and no port is forwarded.`),
    L(`ADR 0204 chose cloudflared, outbound only, as the public ingress for the home hub; ADR 0257 proposes the Gigalixir edge over the tailnet as an alternative.`),
    L(`A tunnel delivers traffic from loopback, so the origin must not treat loopback as trusted.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>An ordinary server listens and waits. A machine behind ${a('nat', 'NAT')} cannot usefully listen, because no inbound packet reaches it. A reverse tunnel turns the problem around: the machine opens an outbound connection to something that is reachable, authenticates, and keeps the connection alive. That reachable thing then accepts public requests and pushes each one back through the open channel.</p><p>To the NAT it is one long outbound flow, which is the one thing a NAT always allows.</p>`) },
    { h: L(`Three instances`), b: L(`<ul><li><strong>ssh -R.</strong> <code>ssh -R 8080:localhost:3000 host</code> asks the SSH server to listen on its port 8080 and forward each connection back through the SSH session to port 3000 on the client. The simplest back shell there is.</li><li><strong>cloudflared.</strong> Cloudflare Tunnel's daemon dials out to Cloudflare's edge and holds several connections; Cloudflare routes requests for a hostname down them. ADR 0204 notes it is outbound only, so a host behind NAT needs no forwarding.</li><li><strong>The tailnet.</strong> Each node dials out to the coordination server and to DERP and keeps those channels; any other node can then reach it, directly or relayed.</li></ul>`) },
    { h: L(`In this design`), b: L(`<p>ADR 0257's "back shell plus mothership" is this pattern. proton dials out to the tailnet; the PaaS ${a('edge', 'edge')} also dials out to the tailnet; the edge then forwards authenticated public requests to proton over the channel both ends hold. Neither box ever accepts an inbound connection from the internet.</p><p>ADR 0204, accepted on 2026-12-05, already chose a reverse tunnel for public ingress: cloudflared with Cloudflare Access in front. The first service published that way is the owner's private research tool on rpi4. ADR 0257 proposes the Gigalixir edge as an alternative and does not supersede 0204 until its first milestone is verified.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li><strong>The loopback trap.</strong> cloudflared and <code>tailscale serve</code> connect to the origin from 127.0.0.1. ADR 0204 records that without I3196 an ingress-proxied caller would count as local and reopen the signing-oracle hole ADR 0126 closed. Majordomus's own server is not exposed through any ingress until then.</li><li>The tunnel is a single path; when the daemon dies, the service disappears from outside.</li><li>The relay point sees every request in clear unless the origin terminates TLS itself.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>On the origin, <code>ss -tnp</code> shows only outbound connections from the tunnel daemon and no public listener. From outside, a port scan of the home address finds nothing open, while the service answers through its public name.</p>`) }
  ],
  fig: 'net-reverse',
  wire: [
    { k: 'doc', v: 'ADR 0204' },
    { k: 'mcp', v: 'majordomus_deployments' },
    { k: 'api', v: 'GET /api/v1/deployments' }
  ],
  src: ['ADR 0204:42,47,64,66', 'ADR 0257, Decision 1', 'OpenSSH ssh(1), -R', 'Cloudflare Tunnel documentation', 'Tailscale, How NAT traversal works'],
  r: ['edge', 'origin', 'tailnet', 'nat', 'exposure-policy']
};

FLOWS['net-reverse'] = {
  alt: L(`A client sends an HTTPS request to the edge, which has a public name. The edge forwards it down a channel the origin opened from inside the home network, and the origin answers the local request; the response returns the same way. No inbound connection reaches the home router.`),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L(`Client`), s: L(`on the internet`) },
    { id: 'e', kind: 'edge', icon: 'gate', t: L(`Edge`), s: L(`public name, holds channel`), go: 'edge' },
    { id: 'ch', kind: 'infra', icon: 'route', t: L(`Held channel`), s: L(`opened from inside`), go: 'reverse-tunnel' },
    { id: 'o', kind: 'home', icon: 'ship', t: L(`Origin`), s: L(`dialed out first`), go: 'origin' }
  ],
  edges: [
    { s: 'c', t: 'e', kind: 'duplex', l: L(`HTTPS request`) },
    { s: 'e', t: 'ch', kind: 'duplex', l: L(`Multiplexed stream`) },
    { s: 'ch', t: 'o', kind: 'duplex', l: L(`Local request`) }
  ]
};

TERMS.userspace = {
  group: 'network', icon: 'chip', tags: ['tailscale', 'tunnel', 'paas'],
  t: L(`Userspace networking`),
  s: L(`A tunnel with no TUN device`),
  perex: L(`Tailscale can run its whole network stack inside its own process instead of the kernel. Applications then reach the tailnet through a local SOCKS5 or HTTP proxy. This mode needs no TUN device and no special privilege, which is exactly what a PaaS container lacks.`),
  key: [
    L(`Started with tailscaled --tun=userspace-networking; a TCP/IP stack in the process terminates tailnet connections.`),
    L(`Outbound connections go through a local proxy port, SOCKS5 or HTTP, that the application must be told to use.`),
    L(`It is the one fact that makes the edge possible on a Gigalixir slug, which has no TUN device and no CAP_NET_ADMIN.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>A normal Tailscale install creates a kernel TUN interface: the operating system routes 100.x packets into it, and <code>tailscaled</code> encrypts them. Creating that interface needs the <code>CAP_NET_ADMIN</code> capability and the <code>/dev/net/tun</code> device. Containers on shared platforms usually have neither.</p><p>In userspace mode <code>tailscaled</code> embeds a TCP/IP stack (gVisor's netstack) and handles tailnet connections itself. The kernel never sees a 100.x address.</p>`) },
    { h: L(`How it works`), b: L(`<p>Inbound, peers' connections to the node arrive over WireGuard and are terminated by the in-process stack, which forwards them to local ports. Outbound is the hard part: an ordinary program's <code>connect()</code> goes to the kernel, which has no route to 100.x. So <code>tailscaled</code> offers a ${a('socks5', 'SOCKS5')} server (<code>--socks5-server</code>) and an HTTP proxy (<code>--outbound-http-proxy-listen</code>) on localhost.</p><p>A program that dials through the proxy reaches any tailnet address, and the WireGuard UDP leaves the container as ordinary outbound traffic.</p>`) },
    { h: L(`In this design`), b: L(`<p>ADR 0257 runs userspace <code>tailscaled</code> beside the Majordomus server on the ${a('slug', 'slug')}, joining with an ephemeral, tagged ${a('authkey', 'auth key')}. The edge's ${a('reverse-proxy', 'reverse proxy')} opens each upstream connection to proton through the local SOCKS5 port. docs/EDGE.md records that the generator will emit the bootstrap into the Procfile and buildpack hooks, so nobody edits them by hand.</p><p>Nothing at home runs in this mode: proton and the fleet use ordinary kernel interfaces.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>A program that ignores the proxy settings silently fails to reach the tailnet.</li><li>The in-process stack costs memory and CPU in a container that has about 256 MB; I5182 measures the whole runtime before that is trusted.</li><li>The proxy port must listen on localhost only, or any process that can reach it rides the tailnet identity.</li><li>An ephemeral node disappears when the container restarts; re-joining is its own contract (I5179).</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>In a container without <code>/dev/net/tun</code>: start <code>tailscaled --tun=userspace-networking --socks5-server=localhost:1055</code>, join, then <code>curl --socks5-hostname localhost:1055 http://proton:8741/api/v1/health</code>. A direct <code>curl http://100.111.146.102:8741</code> without the proxy must fail.</p>`) }
  ],
  fig: 'net-userspace',
  wire: [
    { k: 'doc', v: 'docs/EDGE.md' },
    { k: 'none', v: L(`Planned, not running: the edge bootstrap is rendered by I5172 and ships dark.`) }
  ],
  src: ['Tailscale, Userspace networking mode', 'ADR 0257, Decision 1', 'docs/EDGE.md:60,103-106', 'ADR 0257, Review 1 (I5179, I5182)'],
  r: ['socks5', 'wireguard', 'slug', 'authkey', 'axum']
};

FLOWS['net-userspace'] = {
  alt: L(`The edge process connects to a SOCKS5 port on localhost. The userspace tailscaled behind it opens the connection inside its own network stack and sends it to proton as WireGuard over ordinary outbound UDP; replies return the same way. No kernel interface is involved.`),
  nodes: [
    { id: 'app', kind: 'edge', icon: 'cpu', t: L(`Edge process`), s: L(`serve --edge`), go: 'axum' },
    { id: 's5', kind: 'edge', icon: 'plug', t: L(`SOCKS5 port`), s: L(`localhost only`), go: 'socks5' },
    { id: 'ts', kind: 'edge', icon: 'chip', t: L(`Userspace tailscaled`), s: L(`netstack, no TUN`), go: 'userspace' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`the origin`), go: 'origin' }
  ],
  edges: [
    { s: 'app', t: 's5', kind: 'duplex', l: L(`CONNECT proton`) },
    { s: 's5', t: 'ts', kind: 'duplex', l: L(`In-process stream`) },
    { s: 'ts', t: 'p', kind: 'duplex', l: L(`WireGuard over UDP`) }
  ]
};

TERMS.socks5 = {
  group: 'network', icon: 'plug', tags: ['proxy', 'protocol'],
  t: L(`SOCKS5`),
  s: L(`A proxy that connects for you`),
  perex: L(`SOCKS5 is a small protocol with which a program asks a proxy to open a TCP connection, or relay UDP, on its behalf. In the edge design it is the doorway between the edge process and the userspace tailnet.`),
  key: [
    L(`A client greets the proxy, agrees on an authentication method, then sends CONNECT with a host and port; after the reply, the socket is a plain byte pipe.`),
    L(`With a host name in the request, the proxy resolves the name, which is how a tailnet name like proton works through it.`),
    L(`It works at the connection level and knows nothing of HTTP, so it adds no headers and changes no bytes.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>SOCKS version 5 is specified in RFC 1928. A proxy that speaks it sits between a client and the networks the client cannot reach directly. Unlike an HTTP proxy, it is protocol-agnostic: once it has opened the connection it copies bytes in both directions and does nothing else.</p><p>That makes it the natural interface for a network stack that lives in another process, such as userspace <code>tailscaled</code>.</p>`) },
    { h: L(`How it works`), b: L(`<ul><li><strong>Greeting.</strong> The client lists the authentication methods it supports; the proxy picks one (here, none, on localhost).</li><li><strong>Request.</strong> The client sends CONNECT with an IPv4, IPv6 or domain-name address and a port.</li><li><strong>Reply.</strong> The proxy opens the connection and answers success or an error code.</li><li><strong>Relay.</strong> From then on the socket carries the application's bytes untouched.</li></ul><p>UDP ASSOCIATE and BIND exist for UDP and inbound connections; the edge needs neither.</p>`) },
    { h: L(`In this design`), b: L(`<p>The edge's ${a('reverse-proxy', 'reverse proxy')} opens every upstream connection through the SOCKS5 port of ${a('userspace', 'userspace tailscaled')} on the slug. The request names <code>proton</code> and the Majordomus port; tailscaled resolves the name through ${a('magicdns', 'MagicDNS')} and dials over WireGuard. Nothing but the slug's one HTTP port listens publicly.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>A SOCKS5 port reachable by other processes or hosts is an open door into the tailnet with the edge's identity; bind it to localhost.</li><li>If the client resolves the name itself and sends an IP, it needs MagicDNS locally, which a userspace node does not provide to the kernel; send the host name instead (<code>socks5h</code> in curl).</li><li>Errors from the far side arrive as a generic connection failure; log the reply code.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>curl -v --socks5-hostname localhost:1055 http://proton:8741/api/v1/health</code> shows the SOCKS5 negotiation and then the HTTP exchange. On the slug, <code>ss -ltn</code> must list the SOCKS5 port bound to 127.0.0.1 only.</p>`) }
  ],
  fig: 'net-socks5',
  wire: [
    { k: 'none', v: L(`Planned, not running: part of the dark edge build (I5172, I5173).`) }
  ],
  src: ['RFC 1928', 'Tailscale, Userspace networking mode', 'docs/EDGE.md:60,103-104', 'ADR 0257, Decision 1'],
  r: ['userspace', 'reverse-proxy', 'magicdns']
};

FLOWS['net-socks5'] = {
  alt: L(`A proxy client greets the SOCKS5 server and asks it to connect to a host and port. The server opens that connection and from then on copies bytes between the client and the target in both directions.`),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L(`Proxy client`), s: L(`the edge's upstream`) },
    { id: 's', kind: 'edge', icon: 'plug', t: L(`SOCKS5 server`), s: L(`greeting, CONNECT, reply`), go: 'socks5' },
    { id: 't', kind: 'home', icon: 'server', t: L(`Target`), s: L(`proton, Majordomus port`), go: 'origin' }
  ],
  edges: [
    { s: 'c', t: 's', kind: 'duplex', l: L(`CONNECT host:port`) },
    { s: 's', t: 't', kind: 'duplex', l: L(`Copied bytes`) }
  ]
};

TERMS.magicdns = {
  group: 'network', icon: 'book', tags: ['dns', 'tailscale', 'addressing'],
  t: L(`MagicDNS`),
  s: L(`Names for every tailnet node`),
  perex: L(`MagicDNS gives every tailnet node a name that resolves to its tailnet address on every other node, with no DNS server to run. It is why ssh proton works from anywhere and why a route can name proton instead of an address.`),
  key: [
    L(`Each client runs a local resolver at 100.100.100.100 that answers tailnet names from the netmap and forwards the rest.`),
    L(`Names follow hostnames: proton, lundra, jetson-tx2 and rpi4 resolve without any record being written by hand.`),
    L(`It is private naming only; nothing in it is published in public DNS.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Tailscale's MagicDNS is a DNS resolver built into each client. When it is enabled for the tailnet, every node's short name and a fully qualified name under the tailnet's own suffix resolve to that node's 100.x and IPv6 addresses. There is no zone file and no server to maintain; the data comes from the same netmap that carries the peers' keys.</p>`) },
    { h: L(`How it works`), b: L(`<p>The client points the operating system's resolver at 100.100.100.100, an address answered inside <code>tailscaled</code>. A query for a tailnet name is answered from the netmap. Other queries go to the DNS servers the tailnet admin configured, or to the system's original resolvers, so ordinary browsing is unaffected.</p><p>A name changes only when the machine's hostname changes, and the address never changes, so a name is safe to write into configuration.</p>`) },
    { h: L(`In this design`), b: L(`<p>The lab uses it daily: <code>ssh proton</code> reaches 100.111.146.102 through MagicDNS, while <code>ssh proton-lan</code> is a separate alias for the LAN address 192.168.100.117. Cockpit on proton serves a certificate issued for its tailnet name, renewed by <code>proton-ts-cert.timer</code>.</p><p>The edge's routes name origins by tailnet name too (docs/EDGE.md). This is private naming; the public side of DNS is a separate contract, described under ${a('split-dns', 'split-horizon DNS')}.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>A userspace node does not install 100.100.100.100 as the kernel's resolver; send names through the proxy instead.</li><li>Two machines with the same hostname get suffixed names (proton-1); rename the old one rather than guess.</li><li>VPN clients and corporate DNS settings can override the resolver and break name lookups while addresses still work.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>dig @100.100.100.100 proton +short</code> prints 100.111.146.102. <code>tailscale status</code> prints the same name and address in its first two columns.</p>`) }
  ],
  fig: 'net-magicdns',
  wire: [
    { k: 'cli', v: 'dig @100.100.100.100 proton +short' },
    { k: 'cli', v: 'ssh proton' }
  ],
  src: ['Tailscale, MagicDNS', 'session memory proton-mothership-server.md:12,15', 'docs/EDGE.md:64-65', 'tailscale status, 2026-12-13'],
  r: ['tailnet', 'split-dns', 'socks5', 'mothership']
};

FLOWS['net-magicdns'] = {
  alt: L(`A program asks the local resolver at 100.100.100.100 for proton. The resolver answers tailnet names from the netmap it already holds and forwards other names to the upstream DNS servers.`),
  nodes: [
    { id: 'app', kind: 'actor', icon: 'user', t: L(`ssh proton`), s: L(`on any tailnet node`) },
    { id: 'r', kind: 'infra', icon: 'book', t: L(`Local resolver`), s: L(`100.100.100.100`), go: 'magicdns' },
    { id: 'nm', kind: 'store', icon: 'file', t: L(`Netmap`), s: L(`names and tailnet addresses`), go: 'tailnet' },
    { id: 'up', kind: 'infra', icon: 'cloud', t: L(`Upstream DNS`), s: L(`every other name`) }
  ],
  edges: [
    { s: 'app', t: 'r', kind: 'duplex', l: L(`Query proton`) },
    { s: 'r', t: 'nm', kind: 'duplex', l: L(`Tailnet name`) },
    { s: 'r', t: 'up', kind: 'duplex', l: L(`Other names`) }
  ]
};

TERMS['subnet-router'] = {
  group: 'network', icon: 'route', tags: ['tailscale', 'routing', 'addressing'],
  t: L(`Subnet router and exit node`),
  s: L(`Reaching what cannot run Tailscale`),
  perex: L(`A subnet router is a tailnet node that advertises a whole LAN prefix, so other nodes can reach devices on it that run no Tailscale client. An exit node advertises the default route, carrying a client's internet traffic. proton advertises both; neither is in effect until approved.`),
  key: [
    L(`A node advertises with tailscale set --advertise-routes=10.19.10.0/24 and --advertise-exit-node; an admin must approve each in the console.`),
    L(`On Linux the router source-NATs forwarded traffic by default, so the LAN device sees the router's address.`),
    L(`On 2026-12-13 tailscale status --json showed no approved route and no exit-node option for proton; LAN clients reached the NAS through a static route instead.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Not every device can run a VPN client. A NAS, a printer or a camera has its own firmware. Tailscale's answer is to let one node act as a router for a prefix: it advertises the prefix to the tailnet, other nodes add a route for it through the advertiser, and the advertiser forwards packets between the tunnel and the LAN.</p><p>An exit node is the same idea with the default route, 0.0.0.0/0: clients that choose it send all their internet traffic out through it.</p>`) },
    { h: L(`How it works`), b: L(`<ul><li>The router needs IP forwarding enabled in the kernel.</li><li>It advertises the prefix; the coordination server holds the advertisement until an admin approves it, or an autoApprovers rule in the policy does.</li><li>After approval the prefix appears in the router's allowed IPs on every peer, and peers route to it through the router.</li><li>By default on Linux the router masquerades forwarded traffic, so LAN devices need no route back to 100.64.0.0/10. <code>--snat-subnet-routes=false</code> turns this off.</li></ul>`) },
    { h: L(`In this design`), b: L(`<p>proton advertises the ${a('nas', 'NAS')} subnet 10.19.10.0/24 behind its eno2 port, and offers itself as an exit node. Both await approval: on 2026-12-13 proton's peer entry showed no primary routes, no subnet in its allowed IPs and no exit-node option.</p><p>The NAS is reachable from the LAN anyway, by a different mechanism: LAN clients carry a NetworkManager route to 10.19.10.0/24 via 192.168.100.117, and ${a('masquerade', 'proton-nat.service')} translates their traffic. Once the subnet route is approved, a laptop on the road would reach the NAS the same way.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>An advertised route is not an active route; check approval before debugging packets.</li><li>Advertising a whole LAN gives every node with a grant to it reach into every device on it; the edge must never be granted the subnet (review 1, rule 2).</li><li>With SNAT on, the LAN device loses the original client address in its logs.</li><li>Two routers advertising one prefix fail over, they do not balance.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale status --json</code> on any peer: proton's <code>PrimaryRoutes</code>, <code>AllowedIPs</code> and <code>ExitNodeOption</code>. Before approval the first is empty, the second holds only proton's own addresses and the third is false, which is what 2026-12-13 showed.</p>`) }
  ],
  fig: 'net-subnet',
  wire: [
    { k: 'cli', v: 'tailscale status --json' },
    { k: 'none', v: L(`Not wired into Majordomus: routes are the tailnet's; the mesh routes work to identities, not subnets (ADR 0202).`) }
  ],
  src: ['Tailscale, Subnet routers', 'Tailscale, Exit nodes', 'session memory proton-mothership-server.md:14,25', 'tailscale status --json, 2026-12-13', 'ADR 0257, Context 2'],
  r: ['masquerade', 'nas', 'tailnet', 'acl', 'mothership']
};

FLOWS['net-subnet'] = {
  alt: L(`An admin approves proton's advertised route. A remote laptop then sends traffic for 10.19.10.24 over WireGuard to proton, which forwards it out of eno2 to the NAS with its own source address, and the replies return the same way.`),
  nodes: [
    { id: 'lap', kind: 'actor', icon: 'user', t: L(`Remote laptop`), s: L(`wants 10.19.10.24`) },
    { id: 'adm', kind: 'infra', icon: 'check', t: L(`Route approval`), s: L(`admin console, pending`) },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`advertises 10.19.10.0/24`), go: 'subnet-router' },
    { id: 'nas', kind: 'home', icon: 'server', t: L(`Synology NAS`), s: L(`10.19.10.24 on eno2`), go: 'nas' }
  ],
  edges: [
    { s: 'adm', t: 'p', kind: 'ctl', l: L(`Route approved`) },
    { s: 'lap', t: 'p', kind: 'duplex', l: L(`WireGuard`) },
    { s: 'p', t: 'nas', kind: 'duplex', l: L(`Forwarded, SNAT`) }
  ]
};

TERMS.latency = {
  group: 'network', icon: 'clock', tags: ['measurement', 'performance'],
  t: L(`Latency path`),
  s: L(`Where the milliseconds go`),
  perex: L(`A request through the edge crosses five legs: client to the platform router, the edge's own work, edge to origin over the tailnet, the origin's service time, and the way back. Only one of them has been measured inside the home, and none from the edge yet.`),
  key: [
    L(`Leg 1, client to platform router, is ordinary internet latency to the PaaS region; TLS ends there.`),
    L(`Leg 3, edge to origin, is the tailnet round trip: direct if punched, two relay legs if not.`),
    L(`Measured on 2026-12-13 from a laptop on the home LAN: proton median 8 ms over 40 pings, jetson-tx2 15 ms, rpi4 13.5 ms, all direct.`),
    L(`One RTT does not determine an HTTP p95; the simulator on this page is illustrative until I5182 records distributions from the edge.`)
  ],
  secs: [
    { h: L(`The five legs`), b: L(`<ul><li><strong>Client to platform router.</strong> DNS, TCP and TLS to the PaaS region. The router terminates TLS.</li><li><strong>Edge work.</strong> Authentication and route matching in the edge process; small, but it includes the SOCKS5 hop into userspace tailscaled.</li><li><strong>Edge to origin.</strong> WireGuard from the PaaS region to proton's home: a direct path or a detour through DERP.</li><li><strong>Origin service.</strong> Majordomus doing the work: from a millisecond for a read to seconds for an execution.</li><li><strong>Return.</strong> The response retraces legs 3 and 1.</li></ul>`) },
    { h: L(`What was measured`), b: L(`<p>On 2026-12-13 at 04:58 UTC, <code>tailscale ping --c 40</code> ran from a laptop on the home LAN to each home node. proton answered all 40, direct on 192.168.100.117, between 4 and 26 ms with a median of 8 ms. jetson-tx2 had a median of 15 ms with one outlier at 102 ms; rpi4 a median of 13.5 ms, maximum 85 ms. lundra timed out 40 times; its last known path was the Frankfurt relay.</p><p>These are LAN round trips through the tunnel. They bound leg 3 from below; an edge in a PaaS region adds the internet distance to the home.</p>`) },
    { h: L(`In this design`), b: L(`<p>The edge adds legs that a tailnet client does not pay: a laptop on the tailnet goes straight to proton, while a public client goes to the PaaS region first and then back to the home. ADR 0257 therefore keeps owner clients on the tailnet and names a direct client-to-origin path as the main deferred optimisation.</p><p>A relayed leg 3 costs roughly the client's distance to the relay plus the relay's distance to proton; from the home, Frankfurt measured 27.2 ms.</p>`) },
    { h: L(`The simulator`), b: L(`<p>The model below stacks the five legs. You set the edge-to-origin round trip, the origin's service time, direct or relayed, and the edge's region. The measured LAN figure is drawn apart from the assumed ones. Every bar is illustrative: it shows how the legs add up, not what production will see.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>Deriving a p95 from one RTT, or from a median. The tails here were 3 to 7 times the median.</li><li>Measuring from inside the LAN and quoting it for the internet.</li><li>Expecting a direct overlay path to remove the PaaS legs; it shortens leg 3 only.</li><li>Reading a timeout as latency; lundra's 40 timeouts were an absent node, not a slow one.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>Repeat with <code>tailscale ping --c 40 proton</code> and compare with <code>data/measurements-2026-12-13.json</code>. For the edge, I5182 records direct and relayed distributions, RSS and CPU from the real slug; until then no number on this page describes the public path.</p>`) }
  ],
  fig: 'net-latency',
  model: 'lat',
  wire: [
    { k: 'cli', v: 'tailscale ping --c 40 proton' },
    { k: 'file', v: 'data/measurements-2026-12-13.json' },
    { k: 'none', v: L(`The edge's latency is not measured yet; I5182 owes it.`) }
  ],
  src: ['data/measurements-2026-12-13.json', 'tailscale ping --c 40, 2026-12-13 04:58Z', 'tailscale netcheck, 2026-12-13', 'ADR 0257, Consequences and Review 1 (I5182)'],
  r: ['derp', 'holepunch', 'edge', 'origin', 'health']
};

FLOWS['net-latency'] = {
  alt: L(`A client's request reaches the platform router, where TLS ends (leg 1). The edge authenticates and proxies it (leg 2), sends it over the tailnet to proton (leg 3), and proton's service does the work (leg 4). The response returns up the same chain (leg 5).`),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L(`Client`), s: L(`anywhere`) },
    { id: 'r', kind: 'infra', icon: 'cloud', t: L(`Platform router`), s: L(`TLS ends here`), go: 'slug' },
    { id: 'e', kind: 'edge', icon: 'gate', t: L(`Edge`), s: L(`leg 2: auth, proxy`), go: 'edge' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`8 ms median on LAN`), go: 'origin' },
    { id: 's', kind: 'home', icon: 'crown', t: L(`Service`), s: L(`Majordomus does work`), go: 'majordomus' }
  ],
  edges: [
    { s: 'c', t: 'r', kind: 'duplex', l: L(`Leg 1, TLS`) },
    { s: 'r', t: 'e', kind: 'duplex', l: L(`Forwarded`) },
    { s: 'e', t: 'p', kind: 'duplex', l: L(`Leg 3, tailnet`) },
    { s: 'p', t: 's', kind: 'duplex', l: L(`Leg 4`) }
  ]
};


/* ------------------------------------------------------------------ home */

TERMS.mothership = {
  group: 'home', icon: 'ship', tags: ['home-lab', 'hardware', 'storage'],
  t: L(`The mothership`),
  s: L(`proton, the always-on home anchor`),
  perex: L(`proton is the owner's on-premises rack server, reinstalled headless on 2026-12-12 as the lab's always-on anchor: mirrored disks, a secrets store, monitoring, package caches and the gateway to the NAS. It has the compute and the disk, and no public address.`),
  key: [
    L(`A Fujitsu RX1330 M3 running Ubuntu 24.04, its root on RAID10 (md0 over four partitions) with LVM on top.`),
    L(`Reached as proton on the tailnet (100.111.146.102) and as proton-lan on the LAN (192.168.100.117, a DHCP lease).`),
    L(`Runs Cockpit, Beszel, Caddy, Vault, a Docker Hub mirror and apt-cacher-ng, and routes the NAS subnet behind its eno2 port.`),
    L(`Its out-of-band controller is not cabled, so a hung reboot needs a hand on the reset button.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>The Fujitsu PRIMERGY RX1330 M3 is a one-unit, single-socket rack server. This one sits at home on the LAN behind the home router. Until 2026-12-12 it ran an older CentOS install, provisioned by an Ansible repository of 2021-22 that no longer describes it. On that day it was reinstalled headless with Ubuntu 24.04, on the owner's order to make it the "ultimate" mothership working in tandem with the hosted hub.</p><p>The sources record neither its CPU nor its memory, so this paper does not state them.</p>`) },
    { h: L(`Disks`), b: L(`<p>The root file system is ext4 on the logical volume <code>vg0/root</code>, in an LVM volume group on <code>md0</code>, a Linux software RAID10 over four partitions: sda2, sdb2, sdc2 and sdd3. RAID10 stripes across mirrored pairs, so it survives one failed disk in each pair and reads fast. The EFI system partitions are sda1 to sdc1.</p><p>sdd also keeps two small partitions from the install (an 8 GB ISO and a cloud-init seed), because the installer could not wipe the disk it was booting from.</p>`) },
    { h: L(`Roles`), b: L(`<ul><li><strong>Gateway to storage.</strong> The ${a('nas', 'NAS')} hangs off eno2; ${a('masquerade', 'proton-nat.service')} lets the LAN reach it.</li><li><strong>Secrets.</strong> ${a('vault', 'Vault')} on port 8200.</li><li><strong>Watchtower.</strong> ${a('monitoring', 'Cockpit and the Beszel hub')} watch every machine.</li><li><strong>Caches.</strong> A Docker Hub ${a('mirror', 'mirror')} and apt-cacher-ng.</li><li><strong>Router.</strong> It advertises the NAS subnet and an exit node to the tailnet (${a('subnet-router', 'awaiting approval')}).</li><li><strong>Future origin.</strong> The ${a('origin', 'origin')} the PaaS edge would front (ADR 0257, proposed).</li></ul>`) },
    { h: L(`How it was installed`), b: L(`<p>The headless reinstall took three physical resets. Network boot with the Ubuntu live image fetched by URL hung without a message. Booting the ISO from a local partition on sdd worked, but the installer cannot wipe the disk holding the ISO, so those partitions were kept and the new one placed by explicit offset and size. The installer also refused RAID10 on three devices, which is why the array uses a fourth partition. The old CentOS hung in shutdown; a forced reboot after <code>sync</code> got past it.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>No out-of-band console: the iRMC has an address but its port is not cabled.</li><li>The LAN address is a DHCP lease; use the tailnet name, whose address does not move.</li><li>After a reboot Vault starts sealed, and anything that needs a secret waits until it is unsealed.</li><li>proton is not yet a trusted mesh node: its key is proposed in PR #3628, and a hub install needs a release that carries it.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>On proton: <code>cat /proc/mdstat</code> shows md0 as raid10 with four members; <code>sudo lvs</code> shows vg0/root; <code>ss -ltn</code> lists the ports named on this page. From any tailnet machine, <code>tailscale ping proton</code> answers; on 2026-12-13 the median over 40 pings from the LAN was 8 ms.</p>`) }
  ],
  fig: 'home-mothership',
  wire: [
    { k: 'cli', v: 'tailscale ping proton' },
    { k: 'ui', v: L(`Cockpit on proton, port 9090`) },
    { k: 'none', v: L(`Not yet a Majordomus mesh node: its trust entry waits in PR #3628.`) }
  ],
  src: ['session memory proton-mothership-server.md:11-23', 'Fujitsu PRIMERGY RX1330 M3 data sheet', 'ADR 0257, Context 2', 'tailscale status, 2026-12-13', 'data/measurements-2026-12-13.json', '~/dev/proton-server (legacy CentOS Ansible, 2021-22)'],
  r: ['origin', 'nas', 'vault', 'monitoring', 'mirror', 'masquerade', 'mesh-hub']
};

FLOWS['home-mothership'] = {
  alt: L(`Owner devices reach proton over the tailnet, and the planned edge would reach it only with authenticated traffic. proton in turn reads secrets from Vault, collects metrics from the fleet through Beszel, and stores data on the NAS behind eno2.`),
  nodes: [
    { id: 'own', kind: 'actor', icon: 'user', t: L(`Owner devices`), s: L(`Macs, on the tailnet`), go: 'tailnet' },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L(`Edge`), s: L(`planned, dark`), go: 'edge' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`RX1330 M3, Ubuntu 24.04`), go: 'mothership' },
    { id: 'v', kind: 'home', icon: 'lock', t: L(`Vault`), s: L(`:8200, raft`), go: 'vault' },
    { id: 'm', kind: 'home', icon: 'pulse', t: L(`Beszel and Cockpit`), s: L(`watch the fleet`), go: 'monitoring' },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`8.2T behind eno2`), go: 'nas' }
  ],
  edges: [
    { s: 'own', t: 'p', kind: 'duplex', l: L(`Tailnet`) },
    { s: 'edge', t: 'p', kind: 'duplex', l: L(`Authenticated only`) },
    { s: 'p', t: 'v', kind: 'duplex', l: L(`Secrets`) },
    { s: 'p', t: 'm', kind: 'duplex', l: L(`Metrics`) },
    { s: 'p', t: 'n', kind: 'duplex', l: L(`NFS`) }
  ]
};

TERMS.origin = {
  group: 'home', icon: 'server', tags: ['home-lab', 'ingress'],
  t: L(`The origin (proton)`),
  s: L(`Where the work would happen`),
  perex: L(`In ADR 0257 proton takes the role of origin: the server behind the edge that holds every real surface and does the work, reached only through the tailnet. The role is proposed; today proton is reached by owner devices on the tailnet and by nothing from the internet.`),
  key: [
    L(`The origin would hold Majordomus's control surfaces, /mcp, /api, /ui and /cockpit, which no longer live on the public box.`),
    L(`Authorization belongs to the origin, for every entry: the edge, a tailnet client and any other public path reach the same decision (I5177).`),
    L(`The first release has one origin; balancing across the fleet waits until reads are proven interchangeable (I5174).`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>In a content-delivery or reverse-proxy design, the origin is the server that owns the content, and the edge is what the public talks to. Here the split is sharper: the ${a('edge', 'edge')} holds nothing worth stealing, and every surface that was anonymously readable on 2026-12-12 moves to the origin, behind authentication and an encrypted tailnet hop.</p><p>proton is the natural origin. It is always on, it has the disk and the fleet behind it, and it can be reached by the tailnet without opening the home router.</p>`) },
    { h: L(`How a request reaches it`), b: L(`<p><strong>Today</strong> only over the tailnet: an owner device resolves <code>proton</code> through ${a('magicdns', 'MagicDNS')}, sends WireGuard to 100.111.146.102, directly or via ${a('derp', 'DERP')}, and talks to the service's port. Nothing from the public internet reaches proton.</p><p><strong>Later</strong>, through the edge: a public client calls the PaaS hostname, the edge authenticates and matches a route, then opens a connection through ${a('socks5', 'SOCKS5')} into ${a('userspace', 'userspace tailscaled')}, and from there over WireGuard to the origin's proxied port. An ACL grant would give the edge that port and nothing else.</p>`) },
    { h: L(`In this design`), b: L(`<p>Review 1 moved the weight of security onto the origin. A token checked at the edge has no meaning at proton by itself, so the origin's shared executor must receive a verified ${a('authz-context', 'authorization context')} and decide each capability the same way over REST, MCP and executions. A captured edge then gains no more than an authenticated caller.</p><p>A mutation whose answer is lost is never retried on another runtime; the honest answer is <code>503</code> or ${a('unknown-outcome', 'unknown outcome')}.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>One origin is one point of failure for the public path; its acceptable outage window is still to be declared (I5179).</li><li>A tunnel delivers from loopback; the origin must not trust a loopback or forwarded source (ADR 0204, review rule 1).</li><li>proton's mesh trust and hub install are pending, so the origin role cannot be exercised end to end yet.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>majordomus_deployments</code> lists the declared deployments and <code>majordomus_served</code> what each was last seen serving; proton appears as an origin only once the <code>edge:</code> block of I5172 lands. Until then, <code>tailscale ping proton</code> and <code>ssh proton</code> are the evidence that the tailnet path exists.</p>`) }
  ],
  fig: 'home-origin',
  wire: [
    { k: 'mcp', v: 'majordomus_deployments' },
    { k: 'api', v: 'GET /api/v1/deployments' },
    { k: 'mcp', v: 'majordomus_served' },
    { k: 'api', v: 'GET /api/v1/served' }
  ],
  src: ['ADR 0257, Decision 1-2 and Review 1', 'ADR 0204:66', 'docs/EDGE.md:64-65', 'tailscale status, 2026-12-13', 'session memory proton-mothership-server.md:17'],
  r: ['mothership', 'edge', 'authz-context', 'unknown-outcome', 'reverse-tunnel']
};

FLOWS['home-origin'] = {
  alt: L(`A tailnet client and the edge both reach proton, the origin. proton decides every request from the same authorization context: an allowed request runs the capability on the named runtime and answers; a request that is not allowed is refused.`),
  nodes: [
    { id: 'tc', kind: 'actor', icon: 'user', t: L(`Tailnet client`), s: L(`owner device`), go: 'tailnet' },
    { id: 'e', kind: 'edge', icon: 'gate', t: L(`Edge`), s: L(`authenticated traffic only`), go: 'edge' },
    { id: 'o', kind: 'home', icon: 'shield', t: L(`proton, origin`), s: L(`one authorization decision`), go: 'origin' },
    { id: 'ok', kind: 'home', icon: 'check', t: L(`Capability`), s: L(`on the named runtime`), go: 'authz-context' },
    { id: 'no', kind: 'hazard', icon: 'alert', t: L(`Refusal`), s: L(`nothing executes`) }
  ],
  edges: [
    { s: 'tc', t: 'o', kind: 'duplex', l: L(`WireGuard`) },
    { s: 'e', t: 'o', kind: 'duplex', l: L(`Proxied port`) },
    { s: 'o', t: 'ok', kind: 'duplex', l: L(`Allowed`) },
    { s: 'o', t: 'no', kind: 'deny', l: L(`Not allowed`) }
  ]
};

TERMS.lundra = {
  group: 'home', icon: 'cpu', tags: ['home-lab', 'mesh', 'ci'],
  t: L(`lundra`),
  s: L(`The always-on hub and worker`),
  perex: L(`lundra is a Linux machine on the home LAN that has served as the mesh's persistent hub and the workhorse for offloaded builds and CI jobs. It is the node whose absence on 2026-12-13 made the clearest measurement finding.`),
  key: [
    L(`LAN 192.168.100.10, tailnet 100.65.22.118; a declared rendezvous hub on port 8791 at both addresses.`),
    L(`ADR 0204 named it the persistent hub; it also hosts the derive offload and two self-hosted GitHub runners.`),
    L(`8 cores and 15 GiB: enough for one heavy job, not a shard matrix.`),
    L(`Mounts the NAS over NFSv4 at /mnt/nas and runs a Beszel agent.`)
  ],
  secs: [
    { h: L(`Role`), b: L(`<p>The owner described lundra on 2026-09-11 as a home machine behind NAT with no public address. ADR 0204 made it the persistent ${a('mesh-hub', 'mesh hub')}: a server of this repository that listens beyond loopback on port 8791, so other machines can register with it when multicast does not reach them. It runs as a systemd user unit and is in the mesh's ${a('trust-list', 'trust list')}.</p><p>It is also the declared host for offloaded derives and runs self-hosted GitHub Actions runners.</p>`) },
    { h: L(`Network`), b: L(`<p>The mesh declaration lists lundra's hub at both <code>http://192.168.100.10:8791</code> and <code>http://100.65.22.118:8791</code>, so it is found on the LAN and over the tailnet. Its GitHub runners dial out to GitHub and wait for jobs, a ${a('reverse-tunnel', 'reverse-tunnel')} pattern of their own: nothing has to reach lundra from the internet for CI to use it.</p>`) },
    { h: L(`The 2026-12-13 finding`), b: L(`<p>In the measurement run that began at 04:58 UTC, all 40 <code>tailscale ping</code> probes to lundra timed out. <code>tailscale status</code> showed it offline, last seen five minutes earlier, its last path relay "fra". A few minutes after the run ended it was online again, direct on 192.168.100.10, answering in 8 ms.</p><p>So the relay label described where lundra had last been reachable, not a working path, and that morning the hub was briefly absent. Rendezvous tolerates this by design: a hub that does not answer is asked less often, and nothing else stops.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>On 2026-12-11 routing every CI shard to lundra pushed its load average to about 67 on 8 cores; both runners lost contact with GitHub for about 20 minutes. It holds one heavy job at a time.</li><li>On 2026-10-08 its firewall ran default-deny with no rule for port 8791 or the multicast group, and dropped every registration.</li><li>Its addresses belong to discovery; reach it by identity, not by a typed address.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>majordomus_mesh_peers</code> shows lundra's runtime when it is linked; <code>majordomus mesh doctor</code> reports its hub among the rendezvous endpoints. <code>tailscale ping --c 40 lundra</code> repeats the measurement.</p>`) }
  ],
  fig: 'home-lundra',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_peers' },
    { k: 'mcp', v: 'majordomus_mesh_hub' },
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml:78-80' },
    { k: 'cli', v: 'tailscale ping --c 40 lundra' }
  ],
  src: ['.ai/repo/knowledge/curated/lundra-is-the-always-on-hub.md:36', 'ADR 0204:38,42', '.ai/repo/mesh/majordomus.yaml:21-34,78-80', 'session memory mj-shard-runner-on-lundra-starves-it.md:3,11-17', 'session memory proton-mothership-server.md:25', 'data/measurements-2026-12-13.json', 'tailscale status, 2026-12-13', 'GitHub Docs, About self-hosted runners'],
  r: ['mesh-hub', 'derp', 'nas', 'jetson', 'rpi4']
};

FLOWS['home-lundra'] = {
  alt: L(`Mac sessions register with lundra's hub on port 8791 and send it offloaded derives. lundra's runners poll GitHub for jobs over an outbound connection, and lundra mounts the NAS over NFSv4.`),
  nodes: [
    { id: 'm', kind: 'actor', icon: 'user', t: L(`Mac sessions`), s: L(`mesh and offload`) },
    { id: 'l', kind: 'home', icon: 'cpu', t: L(`lundra`), s: L(`192.168.100.10, 8 cores`), go: 'lundra' },
    { id: 'g', kind: 'infra', icon: 'cloud', t: L(`GitHub Actions`), s: L(`jobs for two runners`) },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`/mnt/nas via proton`), go: 'nas' }
  ],
  edges: [
    { s: 'm', t: 'l', kind: 'duplex', l: L(`Hub :8791`) },
    { s: 'l', t: 'g', kind: 'duplex', l: L(`Runner polls out`) },
    { s: 'l', t: 'n', kind: 'duplex', l: L(`NFSv4`) }
  ]
};

TERMS.jetson = {
  group: 'home', icon: 'chip', tags: ['home-lab', 'mesh', 'hardware'],
  t: L(`jetson-tx2`),
  s: L(`An old board, a mesh hub`),
  perex: L(`jetson-tx2 is an NVIDIA Jetson TX2 board on the home LAN. Its old userland makes it a poor build host, but it is always on, so it serves as a mesh rendezvous hub and an NFS client of the NAS.`),
  key: [
    L(`LAN 192.168.100.30, tailnet 100.92.246.32; a declared hub on port 8791 at both.`),
    L(`Ubuntu 18.04 with glibc 2.27 and git 2.17: it runs the static musl build of Majordomus and cannot run an offloaded derive.`),
    L(`Mounts the NAS over NFSv3, because its Tegra 4.9 kernel has no NFSv4.`),
    L(`Median tailnet RTT from the LAN on 2026-12-13: 15 ms, with a single outlier at 102 ms.`)
  ],
  secs: [
    { h: L(`Role`), b: L(`<p>The mesh declaration names jetson and lundra as the hubs listening beyond loopback on 8791, each listed by LAN and tailnet address, so that the Macs, whose firewall drops inbound multicast, still find each other. A ${a('mesh-hub', 'hub')} does not decide trust; it is a rendezvous where servers register and learn of each other, and the ${a('trust-list', 'trust list')} decides what links.</p>`) },
    { h: L(`An old userland`), b: L(`<p>Measured on 2026-10-13: Ubuntu 18.04, git 2.17.1 (an offloaded derive needs <code>git worktree add -q</code>, from git 2.19), jq 1.5, and 787 GiB free. The GNU build of Majordomus needs glibc 2.32 and jetson has 2.27, so it runs the statically linked musl archive.</p><p>On 2026-10-25 its hub had sat on an old release speaking mesh protocol 1 while every Mac spoke protocol 2, so it linked to nobody until it was upgraded.</p>`) },
    { h: L(`Storage`), b: L(`<p>jetson mounts <code>/mnt/nas</code> by automount over NFSv3, since the Tegra 4.9 kernel has no NFSv4 client. Its packets for 10.19.10.0/24 take the LAN route through proton, which ${a('masquerade', 'masquerades')} them onto the NAS subnet.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>The installer picks the GNU archive on any glibc; on jetson the musl archive must be chosen.</li><li>Not a derive host: offloading there fails at once with exit 12.</li><li>Its round-trip tail is long: the 95th percentile of 40 pings was 37 ms against a 15 ms median.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale ping --c 40 jetson-tx2</code> and <code>majordomus_mesh_hub</code>, which reports the declared hubs and their answers. On the board, <code>findmnt /mnt/nas</code> shows the NFS version.</p>`) }
  ],
  fig: 'home-jetson',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_hub' },
    { k: 'mcp', v: 'majordomus_mesh_peers' },
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml:75-77' },
    { k: 'cli', v: 'tailscale ping --c 40 jetson-tx2' }
  ],
  src: ['.ai/repo/mesh/majordomus.yaml:21-28,75-77,99', 'session memory jetson-is-not-a-derive-host.md:11-40', 'session memory proton-mothership-server.md:25', 'data/measurements-2026-12-13.json'],
  r: ['mesh-hub', 'lundra', 'rpi4', 'nas', 'masquerade']
};

FLOWS['home-jetson'] = {
  alt: L(`Mac sessions register with jetson's hub on port 8791. jetson reaches the NAS by sending NFSv3 traffic along the LAN route to proton, which masquerades it onto the NAS subnet.`),
  nodes: [
    { id: 'm', kind: 'actor', icon: 'user', t: L(`Mac sessions`), s: L(`find peers here`) },
    { id: 'j', kind: 'home', icon: 'chip', t: L(`jetson-tx2`), s: L(`192.168.100.30, musl build`), go: 'jetson' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`route and masquerade`), go: 'masquerade' },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`10.19.10.24`), go: 'nas' }
  ],
  edges: [
    { s: 'm', t: 'j', kind: 'duplex', l: L(`Hub :8791`) },
    { s: 'j', t: 'p', kind: 'duplex', l: L(`NFSv3 via .117`) },
    { s: 'p', t: 'n', kind: 'duplex', l: L(`Out of eno2`) }
  ]
};

TERMS.rpi4 = {
  group: 'home', icon: 'chip', tags: ['home-lab', 'mesh', 'ingress'],
  t: L(`rpi4`),
  s: L(`Hub and tunnel host`),
  perex: L(`rpi4 is the owner's Raspberry Pi 4: a small, always-on aarch64 machine that serves as a mesh hub reached over the tailnet and hosts the one service in the lab already published through a reverse tunnel.`),
  key: [
    L(`Tailnet 100.122.140.61; LAN 192.168.100.103, a DHCP lease, which is why the hub is declared by tailnet address only.`),
    L(`Made a trusted hub by the owner's order of 2026-12-04.`),
    L(`Serves the owner's private research tool through a Cloudflare Tunnel with Access in front, the first service published that way (ADR 0204).`),
    L(`Median tailnet RTT from the LAN on 2026-12-13: 13.5 ms.`)
  ],
  secs: [
    { h: L(`Role`), b: L(`<p>rpi4 is one of the hubs the Macs reach when jetson and lundra are off. The declaration lists it by tailnet address alone, <code>http://100.122.140.61:8791</code>, because its LAN address is a DHCP lease that can move while its tailnet address does not. It is in the ${a('trust-list', 'trust list')} as a Linux aarch64 hub.</p>`) },
    { h: L(`A reverse tunnel already in use`), b: L(`<p>ADR 0204's acceptance records that the first service published through its chosen ingress is the owner's private research tool, served from rpi4. <code>cloudflared</code> on rpi4 dials out to Cloudflare; Cloudflare Access asks a visitor for a one-time code by e-mail; the tool then applies its own sign-in. Nothing listens on the home router.</p><p>It is the working example of the ${a('reverse-tunnel', 'reverse tunnel')} pattern the edge design generalises.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>The tunnel delivers from 127.0.0.1; a service behind it must not treat loopback as trusted (ADR 0204).</li><li>A Pi that boots from an SD card wears it out; logs and caches belong on the NAS or in memory.</li><li>Its RTT tail is long: a maximum of 85 ms against a 13.5 ms median.</li></ul>`) },
    { h: L(`Operating it`), b: L(`<p>rpi4 runs a Beszel agent under systemd like proton, lundra and jetson, so its load, temperature and disk appear in the hub on proton. A Majordomus hub installed with <code>majordomus mesh hub install</code> runs as a user service and checks the stable release channel for updates (docs/MESH.md).</p>`) },
    { h: L(`Evidence`), b: L(`<p><code>tailscale ping --c 40 rpi4</code>; <code>majordomus_mesh_hub</code> for its hub; on the Pi, <code>systemctl status cloudflared</code> shows the tunnel connected outbound.</p>`) }
  ],
  fig: 'home-rpi4',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_hub' },
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml:85-86' },
    { k: 'cli', v: 'tailscale ping --c 40 rpi4' }
  ],
  src: ['.ai/repo/mesh/majordomus.yaml:21-28,85-86,103', 'ADR 0204:64-66', 'session memory proton-mothership-server.md:23', 'docs/MESH.md:1032-1071', 'data/measurements-2026-12-13.json'],
  r: ['reverse-tunnel', 'mesh-hub', 'jetson', 'lundra']
};

FLOWS['home-rpi4'] = {
  alt: L(`A remote visitor reaches the research tool through Cloudflare Access, which forwards down the tunnel cloudflared opened from rpi4. Separately, Mac sessions register with rpi4's mesh hub over the tailnet.`),
  nodes: [
    { id: 'v', kind: 'actor', icon: 'user', t: L(`Remote visitor`), s: L(`browser, one-time code`) },
    { id: 'm', kind: 'actor', icon: 'user', t: L(`Mac sessions`), s: L(`on the tailnet`) },
    { id: 'cf', kind: 'infra', icon: 'cloud', t: L(`Cloudflare Access`), s: L(`holds the tunnel`), go: 'reverse-tunnel' },
    { id: 'r', kind: 'home', icon: 'chip', t: L(`rpi4`), s: L(`100.122.140.61`), go: 'rpi4' }
  ],
  edges: [
    { s: 'v', t: 'cf', kind: 'duplex', l: L(`HTTPS`) },
    { s: 'cf', t: 'r', kind: 'duplex', l: L(`cloudflared tunnel`) },
    { s: 'm', t: 'r', kind: 'duplex', l: L(`Hub :8791`) }
  ]
};

TERMS.nas = {
  group: 'home', icon: 'server', tags: ['home-lab', 'storage', 'nfs'],
  t: L(`The NAS`),
  s: L(`8.2 TB behind proton's second port`),
  perex: L(`The lab's bulk storage is a Synology NAS cabled directly to proton's eno2 port, on its own subnet. Its NFS export is mounted at /mnt/nas on proton, lundra and jetson, and it holds shared data, derived output, host backups and an archive.`),
  key: [
    L(`Address 10.19.10.24, handed out by dnsmasq on proton's eno2; subnet 10.19.10.0/24.`),
    L(`Export /volume1/nfs, 8.2T, mounted by automount at /mnt/nas: NFSv4 on proton and lundra, NFSv3 on jetson.`),
    L(`The NAS ignores sources that are not on its own subnet, so proton masquerades the LAN and the tailnet out of eno2.`),
    L(`The export squashes every user to uid 1024 with mode 0777, so nothing on it is private yet.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>A network-attached storage appliance, here a Synology running its DSM system, exporting one volume over NFS. It is not on the home LAN. It hangs off proton's second Ethernet port, eno2, where dnsmasq on proton gives it the address 10.19.10.24. To every other machine it is reachable only through proton.</p>`) },
    { h: L(`Layout`), b: L(`<ul><li><code>shared/</code>: data meant for every host.</li><li><code>derived/</code>: output that can be regenerated.</li><li><code>personal/</code>: the owner's files (see the squash caveat).</li><li><code>hosts/</code>: per-host areas, including Beszel's 14-day backups.</li><li><code>archive/</code>: legacy data moved aside, among it 724G of an old PostgreSQL 13 database.</li></ul><p><code>/mnt/nas/README.md</code> is the canonical description of this layout.</p>`) },
    { h: L(`How it is reached`), b: L(`<p>proton mounts it directly over eno2. Every LAN client carries a NetworkManager route that sends 10.19.10.0/24 via proton's LAN address, 192.168.100.117; proton forwards the packets and ${a('masquerade', 'masquerades')} them so they arrive with a source on the NAS's own subnet, the only kind it answers. lundra mounts over NFSv4; jetson over NFSv3, because its kernel lacks v4.</p><p>A tailnet path would use proton's ${a('subnet-router', 'subnet route')}, which is advertised but not yet approved.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li><strong>The squash.</strong> The export maps every client user to uid 1024 and creates files 0777. Any host that mounts it can read and change everything, including <code>personal/</code>, until the export settings in DSM change.</li><li>Backups that write to an unmounted <code>/mnt/nas</code> fill the local disk; Beszel's backup timer writes there only when a real NFS mount is present.</li><li>Without proton the NAS is unreachable; proton is a single point of failure for storage.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>findmnt /mnt/nas</code> on proton, lundra or jetson shows the source <code>10.19.10.24:/volume1/nfs</code> and the NFS version; <code>df -h /mnt/nas</code> shows 8.2T; <code>route get 10.19.10.24</code> on a Mac shows the hop via 192.168.100.117.</p>`) }
  ],
  fig: 'home-nas',
  wire: [
    { k: 'cli', v: 'findmnt /mnt/nas' },
    { k: 'file', v: '/mnt/nas/README.md' },
    { k: 'none', v: L(`Not wired into Majordomus: storage is host configuration.`) }
  ],
  src: ['session memory proton-mothership-server.md:14,23,25', 'ADR 0257, Context 2'],
  r: ['masquerade', 'mothership', 'subnet-router', 'lundra', 'jetson', 'monitoring']
};

FLOWS['home-nas'] = {
  alt: L(`lundra and jetson send NFS traffic for 10.19.10.24 to proton along the LAN route. proton forwards it out of eno2 with a source on the NAS subnet, and the NAS answers back through proton.`),
  nodes: [
    { id: 'l', kind: 'home', icon: 'cpu', t: L(`lundra`), s: L(`NFSv4 client`), go: 'lundra' },
    { id: 'j', kind: 'home', icon: 'chip', t: L(`jetson-tx2`), s: L(`NFSv3 client`), go: 'jetson' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`forwards and masquerades`), go: 'masquerade' },
    { id: 'n', kind: 'home', icon: 'server', t: L(`Synology NAS`), s: L(`/volume1/nfs, 8.2T`), go: 'nas' }
  ],
  edges: [
    { s: 'l', t: 'p', kind: 'duplex', l: L(`Via .117`) },
    { s: 'j', t: 'p', kind: 'duplex', l: L(`Via .117`) },
    { s: 'p', t: 'n', kind: 'duplex', l: L(`eno2, local source`) }
  ]
};

TERMS.vault = {
  group: 'home', icon: 'lock', tags: ['home-lab', 'secrets', 'security'],
  t: L(`Vault`),
  s: L(`The lab's secrets store`),
  perex: L(`HashiCorp Vault on proton is where the lab's secrets live, so that no service keeps one in a file. It starts sealed after every reboot and serves nothing until an operator unseals it from outside the box.`),
  key: [
    L(`Listens on port 8200 with integrated Raft storage, in proton's mothership compose stack beside Caddy and the Docker mirror.`),
    L(`Sealed means the data on disk is encrypted and the key to read it is not in memory; unsealing needs a threshold of key shares.`),
    L(`The shares are kept off proton; after a reboot an operator workstation unseals Vault over the network.`),
    L(`The edge is never granted Vault: its ACL reaches the origin's proxied port only.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Vault is a server that stores secrets, issues short-lived credentials and keeps an audit trail of who read what. Clients authenticate to Vault, receive a token with policies attached, and read only the paths those policies allow. Secrets therefore stay in one place, and a leaked client credential can be revoked without rotating every secret it could reach.</p>`) },
    { h: L(`Seal and unseal`), b: L(`<p>Vault encrypts everything it writes to storage. The encryption keyring is itself encrypted by a root key, and the root key is split with Shamir's secret sharing into key shares; Vault's default is five shares with a threshold of three. When Vault starts it is <em>sealed</em>: it knows where its data is but cannot decrypt it. Operators submit shares one by one until the threshold is reached, Vault reconstructs the root key in memory, and it is <em>unsealed</em>.</p><p>A restart forgets the key, so every reboot of proton needs the unseal step again.</p>`) },
    { h: L(`In this design`), b: L(`<p>Vault on proton uses integrated Raft storage on the RAID10 volume. The unseal shares are not stored on proton, so a stolen disk or a compromised service on proton does not hand over the secrets. After a reboot the owner's workstation unseals it over the network. This paper deliberately names neither where the shares are kept nor how they are submitted.</p><p>In the threat model of ADR 0257, Vault is one of the services the edge is never granted. A captured edge reaches the origin's proxied port and nothing else.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>After an unattended reboot every service that reads a secret waits; plan the unseal into the restart.</li><li>A single Raft node has no high availability; it needs snapshots, not just RAID.</li><li>Keeping the unseal shares on the same machine as the data defeats the seal.</li><li>The initial administrative token should be revoked after setup; day-to-day access goes through scoped policies.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>vault status</code> against proton's port 8200 prints <code>Sealed</code> (true or false), the share count and threshold, and <code>Storage Type raft</code>. It reveals no secret and needs no token.</p>`) }
  ],
  fig: 'home-vault',
  wire: [
    { k: 'cli', v: 'vault status' },
    { k: 'none', v: L(`Not wired into Majordomus: Vault is host infrastructure, and no secret appears in the repository.`) }
  ],
  src: ['session memory proton-mothership-server.md:15-16', 'ADR 0257, Context 2', 'HashiCorp Vault documentation, Seal/Unseal', 'HashiCorp Vault documentation, Integrated storage (Raft)'],
  r: ['mothership', 'acl', 'authkey', 'monitoring']
};

FLOWS['home-vault'] = {
  alt: L(`After a reboot an operator workstation submits unseal shares to Vault over the network. Once unsealed, a service on proton reads its secret from Vault, which decrypts it from Raft storage and answers.`),
  nodes: [
    { id: 'w', kind: 'actor', icon: 'user', t: L(`Operator workstation`), s: L(`holds shares off-box`) },
    { id: 's', kind: 'home', icon: 'gear', t: L(`Service on proton`), s: L(`needs a secret`) },
    { id: 'v', kind: 'home', icon: 'lock', t: L(`Vault :8200`), s: L(`sealed after reboot`), go: 'vault' },
    { id: 'r', kind: 'store', icon: 'file', t: L(`Raft storage`), s: L(`encrypted at rest`) }
  ],
  edges: [
    { s: 'w', t: 'v', kind: 'ctl', l: L(`Unseal shares`) },
    { s: 's', t: 'v', kind: 'duplex', l: L(`Read secret`) },
    { s: 'v', t: 'r', kind: 'duplex', l: L(`Encrypted data`) }
  ]
};

TERMS.monitoring = {
  group: 'home', icon: 'pulse', tags: ['home-lab', 'monitoring', 'operations'],
  t: L(`Monitoring`),
  s: L(`Cockpit, Beszel, SMART and RAID alerts`),
  perex: L(`Two web consoles watch the lab from proton: Cockpit, for administering proton itself, and Beszel, a small hub that collects metrics from agents on every machine. Disk health and RAID events feed the same picture.`),
  key: [
    L(`Cockpit on port 9090 serves a tailnet certificate, renewed by proton-ts-cert.timer.`),
    L(`The Beszel hub (0.21.2) listens only on 127.0.0.1:8090; Caddy is its one door. Agents listen on 45876.`),
    L(`Agents run on proton, lundra, jetson-tx2 and rpi4 under systemd and on the Macs as launch agents.`),
    L(`Backups: 7 days local and 14 days on the NAS; RAID events go to the journal through an mdadm hook.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p><strong>Cockpit</strong> is a web console for one Linux server: services, logs, storage, networking and a terminal, using the system's own accounts. <strong>Beszel</strong> is a lightweight monitoring hub with an agent per machine; the hub stores history and alert rules, and each agent reports CPU, memory, disk, network, temperatures and, where allowed, SMART data.</p>`) },
    { h: L(`How it is wired`), b: L(`<p>The Beszel hub lives in <code>/opt/beszel</code>, pinned to image 0.21.2, with host networking and <code>serve --http=127.0.0.1:8090</code>, so only Caddy on proton can reach it and Caddy terminates TLS. Cockpit stands on its own on port 9090 with a certificate for its tailnet name. Both are reached from owner devices over the tailnet; nothing is exposed to the internet.</p><p>SMART data needs raw disk access. The agent gets <code>CAP_SYS_RAWIO</code> and a udev rule grants it read access to the disks, rather than membership of the <code>disk</code> group, which would allow writes.</p>`) },
    { h: L(`Backups and alerts`), b: L(`<ul><li><code>beszel-backup.timer</code> keeps 7 days of hub backups on proton and 14 days on the NAS, and writes to the NAS only when a real NFS mount is present.</li><li>Alert rules allow one threshold per metric per system: the hub's database enforces a unique user, system and name.</li><li>mdadm calls a small notifier, <code>proton-notify</code>, on every RAID event; it writes to the journal. An outside notification channel is not chosen yet.</li></ul>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>In Docker bridge mode the hub's "localhost" was the container, so proton's own agent showed as down; host networking fixed it.</li><li>RAID alerts that only reach the journal are read by nobody until a channel is configured.</li><li>Granting the <code>disk</code> group for SMART would give write access to raw disks.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>On proton: <code>systemctl list-timers beszel-backup.timer proton-ts-cert.timer</code>; <code>ss -ltn</code> lists port 8090 bound to 127.0.0.1 only, and ports 9090 and 45876; <code>journalctl -t proton-notify</code> lists RAID events. On a fleet node, <code>systemctl status beszel-agent</code>.</p>`) }
  ],
  fig: 'home-monitoring',
  wire: [
    { k: 'ui', v: L(`Cockpit on proton, port 9090 (tailnet only)`) },
    { k: 'ui', v: L(`Beszel hub on proton, behind Caddy (tailnet only)`) },
    { k: 'cli', v: 'systemctl list-timers beszel-backup.timer' }
  ],
  src: ['session memory proton-mothership-server.md:15,23', 'Beszel documentation', 'Cockpit project documentation', 'mdadm(8), PROGRAM in mdadm.conf(5)'],
  r: ['mothership', 'nas', 'lundra', 'jetson', 'rpi4']
};

FLOWS['home-monitoring'] = {
  alt: L(`An operator on the tailnet opens Cockpit on port 9090 directly, or the Beszel hub through Caddy, which forwards to 127.0.0.1:8090. The hub collects metrics and SMART data from the agents on every machine, and writes its backups to the NAS.`),
  nodes: [
    { id: 'op', kind: 'actor', icon: 'user', t: L(`Operator`), s: L(`browser over the tailnet`) },
    { id: 'ck', kind: 'home', icon: 'gear', t: L(`Cockpit :9090`), s: L(`tailnet certificate`), go: 'monitoring' },
    { id: 'cd', kind: 'home', icon: 'shield', t: L(`Caddy`), s: L(`TLS, the only door`), go: 'monitoring' },
    { id: 'bz', kind: 'home', icon: 'pulse', t: L(`Beszel hub`), s: L(`127.0.0.1:8090`), go: 'monitoring' },
    { id: 'ag', kind: 'home', icon: 'server', t: L(`Agents :45876`), s: L(`every machine, SMART`), go: 'lundra' },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`14-day backups`), go: 'nas' }
  ],
  edges: [
    { s: 'op', t: 'ck', kind: 'duplex', l: L(`HTTPS`) },
    { s: 'op', t: 'cd', kind: 'duplex', l: L(`HTTPS`) },
    { s: 'cd', t: 'bz', kind: 'duplex', l: L(`Loopback`) },
    { s: 'bz', t: 'ag', kind: 'duplex', l: L(`Metrics`) },
    { s: 'bz', t: 'n', kind: 'req', l: L(`Backups`) }
  ]
};

TERMS.mirror = {
  group: 'home', icon: 'file', tags: ['home-lab', 'caching', 'containers'],
  t: L(`Package mirrors`),
  s: L(`Docker and apt, cached at home`),
  perex: L(`proton caches what the fleet downloads: a pull-through mirror of Docker Hub on port 5443 and apt-cacher-ng for Debian and Ubuntu packages on port 3142. A second pull of the same image or package is served from the LAN instead of the internet.`),
  key: [
    L(`A pull-through registry fetches an image from Docker Hub on the first request and serves its layers from disk afterwards.`),
    L(`apt-cacher-ng is an HTTP proxy for package repositories that keeps every .deb it has passed on.`),
    L(`Both run on proton's RAID10 volume; the registry mirror is part of the mothership compose stack.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>A <strong>pull-through cache</strong> is a container registry configured as a proxy for another registry. Docker's own registry supports this mode: on a request it serves a layer it already has, and otherwise fetches it from upstream, stores it and serves it. Docker clients use it through the <code>registry-mirrors</code> setting, which applies to Docker Hub images.</p><p><strong>apt-cacher-ng</strong> does the same for APT: clients set it as their HTTP proxy, and it fetches each package once.</p>`) },
    { h: L(`How it works`), b: L(`<p>A Docker client asks the mirror for an image manifest. The mirror checks its storage; on a miss it requests the manifest and the layers from Docker Hub, writes them to disk and streams them on. Later pulls of the same digest never leave the LAN. Tags are re-checked against upstream, so a moved tag still resolves to the new image.</p><p>apt-cacher-ng works at the file level: the client's request for a package URL goes to the proxy, which serves the stored <code>.deb</code> or fetches it once, and refreshes index files on every update.</p>`) },
    { h: L(`Why it is here`), b: L(`<p>The fleet pulls the same images and packages many times: builds on lundra, upgrades on jetson and rpi4, containers on proton itself. A cache on the LAN turns repeated internet downloads into local reads, reduces anonymous pull counts against Docker Hub's rate limit, and keeps installs working briefly when the upstream is slow. The sources do not record which clients are configured to use the caches, so this paper does not claim any.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>The Docker daemon falls back to Docker Hub silently when the mirror is down, so a broken mirror looks like a slow network.</li><li>A registry on 5443 serves TLS; clients must trust its certificate or the pull fails.</li><li>apt over HTTPS passes through apt-cacher-ng without caching unless the repository is remapped.</li><li>A cache grows without bound unless it is pruned; it shares the disk with Vault and the hub.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p><code>docker info</code> on a client lists its <code>Registry Mirrors</code>; <code>curl https://proton:5443/v2/_catalog</code> lists cached repositories; <code>http://proton:3142/acng-report.html</code> shows apt-cacher-ng's hit statistics.</p>`) }
  ],
  fig: 'home-mirror',
  wire: [
    { k: 'cli', v: 'docker info' },
    { k: 'none', v: L(`Not wired into Majordomus: the caches are host services.`) }
  ],
  src: ['session memory proton-mothership-server.md:15', 'Docker documentation, Registry as a pull through cache', 'apt-cacher-ng user manual'],
  r: ['mothership', 'lundra', 'jetson', 'rpi4']
};

FLOWS['home-mirror'] = {
  alt: L(`A docker pull goes to the registry mirror on proton, which fetches from Docker Hub only on a cache miss. An apt download goes to apt-cacher-ng on proton, which fetches from the distribution mirror only on a miss. Both return the content to the client.`),
  nodes: [
    { id: 'd', kind: 'actor', icon: 'user', t: L(`docker pull`), s: L(`any fleet node`) },
    { id: 'a', kind: 'actor', icon: 'user', t: L(`apt-get`), s: L(`any fleet node`) },
    { id: 'rm', kind: 'home', icon: 'file', t: L(`Registry mirror`), s: L(`proton :5443`), go: 'mirror' },
    { id: 'ac', kind: 'home', icon: 'file', t: L(`apt-cacher-ng`), s: L(`proton :3142`), go: 'mirror' },
    { id: 'dh', kind: 'infra', icon: 'cloud', t: L(`Docker Hub`), s: L(`rate-limited upstream`) },
    { id: 'dm', kind: 'infra', icon: 'cloud', t: L(`Distribution mirror`), s: L(`Ubuntu archive`) }
  ],
  edges: [
    { s: 'd', t: 'rm', kind: 'duplex', l: L(`Pull image`) },
    { s: 'a', t: 'ac', kind: 'duplex', l: L(`Fetch package`) },
    { s: 'rm', t: 'dh', kind: 'duplex', l: L(`On a miss`) },
    { s: 'ac', t: 'dm', kind: 'duplex', l: L(`On a miss`) }
  ]
};

TERMS.masquerade = {
  group: 'home', icon: 'door', tags: ['home-lab', 'nat-traversal', 'routing'],
  t: L(`Masquerade NAT (proton-nat.service)`),
  s: L(`Making the NAS answer the LAN`),
  perex: L(`proton-nat.service is a small NAT on proton: traffic from the LAN and the tailnet that leaves through eno2 toward the NAS subnet is rewritten to carry proton's own address on that subnet. Without it the NAS would ignore every machine but proton.`),
  key: [
    L(`Masquerade is source NAT that takes the outgoing interface's current address, so no address is hard-coded.`),
    L(`The NAS answers only sources on its own subnet; masquerading makes every client look local to it.`),
    L(`LAN clients send 10.19.10.0/24 to proton by a NetworkManager route via 192.168.100.117.`),
    L(`It is proton's own NAT, separate from the home router's, and separate from the NAT "hat" ADR 0257 stages for later.`)
  ],
  secs: [
    { h: L(`What it is`), b: L(`<p>Linux's netfilter offers source NAT in two forms: SNAT to a fixed address, and MASQUERADE, which uses whatever address the outgoing interface has at that moment and forgets its mappings when the interface goes down. It is the same translation a home router does, applied here between proton's two networks rather than between a LAN and the internet. Forwarding must be enabled in the kernel for proton to pass packets between interfaces at all.</p>`) },
    { h: L(`Why it exists`), b: L(`<p>The NAS sits alone on 10.19.10.0/24 behind eno2 and ignores packets whose source is not on that subnet. A Mac at 192.168.100.110 that sends straight to 10.19.10.24 through proton would be ignored. Masquerading rewrites the source to proton's eno2 address, so the NAS answers proton, and proton's connection tracking sends the reply back to the Mac.</p><p>The same holds for tailnet sources, which is why the service masquerades both the LAN and the tailnet.</p>`) },
    { h: L(`The routes around it`), b: L(`<ul><li>dnsmasq on proton hands the NAS its address on eno2.</li><li>LAN clients carry a NetworkManager route: 10.19.10.0/24 via 192.168.100.117.</li><li>For the tailnet, proton advertises 10.19.10.0/24 as a ${a('subnet-router', 'subnet route')}, pending approval.</li><li>The home router knows nothing of 10.19.10.0/24; nothing outside the house can reach the NAS.</li></ul>`) },
    { h: L(`In this design`), b: L(`<p>ADR 0257 lists a NAT gateway under "Considered, deferred": the edge could one day become a public gateway into selected inside services through proton, never the whole LAN. It is not part of the first release, which is an authenticated HTTP ingress to one origin; it would be a separate contract with its own proof. proton-nat.service is the existing, private piece of that picture: it gives LAN and tailnet machines, never the internet, a way to the NAS.</p>`) },
    { h: L(`Pitfalls`), b: L(`<ul><li>The NAS sees only proton's address, so its logs cannot tell clients apart.</li><li>Masquerading everything that leaves eno2 includes the tailnet; once the subnet route is approved, any node granted it reaches the NAS.</li><li>A client without the route sends 10.19.10.x to the home router, which drops it.</li></ul>`) },
    { h: L(`Evidence`), b: L(`<p>On proton: <code>systemctl status proton-nat.service</code>; <code>sysctl net.ipv4.ip_forward</code> prints 1; <code>sudo nft list ruleset</code> or <code>sudo iptables -t nat -S</code> shows the masquerade on eno2. On a Mac, <code>route get 10.19.10.24</code> names 192.168.100.117 as the gateway.</p>`) }
  ],
  fig: 'home-masquerade',
  wire: [
    { k: 'cli', v: 'systemctl status proton-nat.service' },
    { k: 'none', v: L(`Not wired into Majordomus: host networking on proton.`) }
  ],
  src: ['session memory proton-mothership-server.md:14,25', 'ADR 0257, Context 2 and Decision 3', 'ADR 0257, Review 1 (claims withdrawn)', 'iptables-extensions(8), MASQUERADE', 'RFC 3022'],
  r: ['nat', 'nas', 'subnet-router', 'mothership', 'hats']
};

FLOWS['home-masquerade'] = {
  alt: L(`A Mac on the LAN sends NAS traffic to proton along its static route. proton forwards it to proton-nat.service, which rewrites the source to proton's eno2 address so the NAS answers. Without the masquerade the NAS ignores the packet.`),
  nodes: [
    { id: 'm', kind: 'actor', icon: 'user', t: L(`LAN Mac`), s: L(`192.168.100.110`) },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`192.168.100.117, forwards`), go: 'mothership' },
    { id: 'nt', kind: 'home', icon: 'door', t: L(`proton-nat.service`), s: L(`masquerade out eno2`), go: 'masquerade' },
    { id: 'raw', kind: 'hazard', icon: 'alert', t: L(`Ignored`), s: L(`non-local source`) },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`10.19.10.24`), go: 'nas' }
  ],
  edges: [
    { s: 'm', t: 'p', kind: 'duplex', l: L(`Route via .117`) },
    { s: 'p', t: 'nt', kind: 'duplex', l: L(`Forward`) },
    { s: 'p', t: 'raw', kind: 'deny', l: L(`Without masquerade`) },
    { s: 'nt', t: 'n', kind: 'duplex', l: L(`Local source`) }
  ]
};


/* ------------------------------------------------------------------ chapter: the home lab */

FLOWS['home-topology'] = {
  alt: L(`The internet reaches the house only through the home router, which translates the LAN 192.168.100.0/24 to one public address. The Macs, proton, jetson-tx2, rpi4 and lundra sit on that LAN. The Synology NAS hangs off proton's second port on 10.19.10.0/24. During the measurement lundra's last known path was the Frankfurt DERP relay, which could not deliver to it.`),
  nodes: [
    { id: 'macs', kind: 'actor', icon: 'user', t: L(`Macs`), s: L(`.110, .116 and .50`), go: 'tailnet' },
    { id: 'net', kind: 'infra', icon: 'cloud', t: L(`Internet`), s: L(`no inbound path`) },
    { id: 'rt', kind: 'home', icon: 'wall', t: L(`Home router`), s: L(`NAT, gateway 192.168.100.1`), go: 'nat' },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L(`DERP fra`), s: L(`relay in Frankfurt`), go: 'derp' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`.117, two ports`), go: 'mothership' },
    { id: 'jr', kind: 'home', icon: 'chip', t: L(`jetson-tx2 and rpi4`), s: L(`.30 and .103, direct`), go: 'jetson' },
    { id: 'l', kind: 'home', icon: 'cpu', t: L(`lundra`), s: L(`.10, path varied`), go: 'lundra' },
    { id: 'nas', kind: 'home', icon: 'server', t: L(`Synology NAS`), s: L(`10.19.10.24 on eno2`), go: 'nas' }
  ],
  edges: [
    { s: 'macs', t: 'rt', kind: 'duplex', l: L(`LAN`) },
    { s: 'net', t: 'rt', kind: 'duplex', l: L(`One public address`) },
    { s: 'net', t: 'derp', kind: 'fallback', l: L(`Relay path`) },
    { s: 'rt', t: 'p', kind: 'duplex', l: L(`LAN`) },
    { s: 'rt', t: 'jr', kind: 'duplex', l: L(`LAN`) },
    { s: 'rt', t: 'l', kind: 'duplex', l: L(`LAN`) },
    { s: 'derp', t: 'l', kind: 'fallback', l: L(`Timed out`) },
    { s: 'p', t: 'nas', kind: 'duplex', l: L(`eno2, masqueraded`) }
  ]
};

FLOWS['home-road'] = {
  alt: L(`A laptop away from home learns proton's endpoints and key from the coordination server. It first tries a direct WireGuard path through the home router; if no direct path forms, the same packets go through the DERP relay in Frankfurt. Either way proton answers over the path that worked.`),
  nodes: [
    { id: 'lap', kind: 'actor', icon: 'user', t: L(`Roaming laptop`), s: L(`hotel or mobile NAT`) },
    { id: 'ctl', kind: 'infra', icon: 'hub', t: L(`Coordination server`), s: L(`keys and endpoints`), go: 'tailnet' },
    { id: 'rt', kind: 'home', icon: 'wall', t: L(`Home router`), s: L(`maps per destination`), go: 'nat' },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L(`DERP fra`), s: L(`27 ms from home`), go: 'derp' },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`100.111.146.102`), go: 'origin' }
  ],
  edges: [
    { s: 'lap', t: 'ctl', kind: 'ctl', l: L(`Netmap`) },
    { s: 'lap', t: 'rt', kind: 'duplex', l: L(`Direct, if punched`) },
    { s: 'lap', t: 'derp', kind: 'fallback', l: L(`No direct path`) },
    { s: 'rt', t: 'p', kind: 'duplex', l: L(`WireGuard :41641`) },
    { s: 'derp', t: 'p', kind: 'fallback', l: L(`Relayed`) }
  ]
};

FLOWS['home-services'] = {
  alt: L(`A client on the tailnet or LAN reaches proton. proton runs Cockpit on 9090, Caddy as the TLS front for the Beszel hub, and Vault on 8200; the Beszel hub keeps its backups on the NAS. The same client can use the package caches on proton directly.`),
  nodes: [
    { id: 'c', kind: 'actor', icon: 'user', t: L(`Tailnet client`), s: L(`browser, ssh, docker, apt`) },
    { id: 'p', kind: 'home', icon: 'ship', t: L(`proton`), s: L(`Ubuntu 24.04, RAID10`), go: 'mothership' },
    { id: 'mir', kind: 'home', icon: 'file', t: L(`Package caches`), s: L(`on proton, :5443 and :3142`), go: 'mirror' },
    { id: 'ck', kind: 'home', icon: 'gear', t: L(`Cockpit`), s: L(`:9090, tailnet certificate`), go: 'monitoring' },
    { id: 'cd', kind: 'home', icon: 'shield', t: L(`Caddy`), s: L(`TLS front door`), go: 'monitoring' },
    { id: 'v', kind: 'home', icon: 'lock', t: L(`Vault`), s: L(`:8200, raft`), go: 'vault' },
    { id: 'bz', kind: 'home', icon: 'pulse', t: L(`Beszel hub`), s: L(`127.0.0.1:8090`), go: 'monitoring' },
    { id: 'n', kind: 'home', icon: 'server', t: L(`NAS`), s: L(`/mnt/nas, 8.2T`), go: 'nas' }
  ],
  edges: [
    { s: 'c', t: 'p', kind: 'duplex', l: L(`Tailnet`) },
    { s: 'c', t: 'mir', kind: 'duplex', l: L(`Pull, fetch`) },
    { s: 'p', t: 'ck', kind: 'duplex' },
    { s: 'p', t: 'cd', kind: 'duplex' },
    { s: 'p', t: 'v', kind: 'duplex' },
    { s: 'cd', t: 'bz', kind: 'duplex', l: L(`Loopback`) },
    { s: 'bz', t: 'n', kind: 'req', l: L(`Backups`) }
  ]
};

CHAPTERS.push({
  slug: 'home-lab', part: 'system', ord: 3,
  e: L(`The home lab`),
  t: L(`The tailnet mesh behind the NAT`),
  lead: L(`What runs at home, how the pieces fit, and how a packet from the internet gets to proton: today only over the tailnet, later through the edge. Names and internal addresses are real; every number was measured or read from a declaration.`),
  key: [
    L(`One home router translates the LAN 192.168.100.0/24 to one public address and accepts nothing inbound; measured on 2026-12-13, it maps per destination.`),
    L(`proton, the mothership, carries the services and is the only way to the NAS on its private 10.19.10.0/24 subnet.`),
    L(`A tailnet overlays all of it: every machine has a stable 100.x address, and the home nodes talk directly on the LAN.`),
    L(`From the LAN, proton answers in a median of 8 ms; lundra was offline during the run, and its relay could not reach it.`),
    L(`From the internet, nothing reaches the house today except through the tailnet; the edge of ADR 0257 is the proposed second way in.`)
  ],
  src: ['tailscale status and tailscale status --json, 2026-12-13', 'tailscale netcheck, 2026-12-13', 'data/measurements-2026-12-13.json', '.ai/repo/mesh/majordomus.yaml:21-34,65-106', 'session memory proton-mothership-server.md', 'ADR 0204', 'ADR 0257', 'docs/MESH.md:146-157', 'RFC 4787', 'RFC 6598'],
  rel: ['mothership', 'origin', 'tailnet', 'nas', 'masquerade', 'lundra', 'jetson', 'rpi4', 'derp', 'latency'],
  blocks: [
    { h: L(`What runs at home`) },
    { p: L(`<p>The lab is a handful of machines in one house. At its centre is ${a('mothership', 'proton')}, a rack server reinstalled on 2026-12-12 as the always-on anchor. Around it are three small Linux machines that serve as Majordomus ${a('mesh-hub', 'mesh hubs')}, ${a('lundra', 'lundra')}, ${a('jetson', 'jetson-tx2')} and ${a('rpi4', 'rpi4')}, the owner's Macs, and a ${a('nas', 'Synology NAS')} that only proton can reach directly.</p><p>The table lists each node as <code>tailscale status</code> showed it on the morning of 2026-12-13.</p>`) },
    { table: {
      head: [L(`Name`), L(`Role`), L(`Tailnet IP`), L(`LAN IP`), L(`Path`)],
      rows: [
        [L(`proton`), L(`Mothership; Vault, Beszel hub, caches; proposed origin`), L(`100.111.146.102`), L(`192.168.100.117 (DHCP); gateway to 10.19.10.0/24`), L(`direct`)],
        [L(`lundra`), L(`Mesh hub (LAN and tailnet); derive offload; two CI runners`), L(`100.65.22.118`), L(`192.168.100.10`), L(`relay "fra" and offline during the run; direct minutes later`)],
        [L(`jetson-tx2`), L(`Mesh hub (LAN and tailnet); NFSv3 client`), L(`100.92.246.32`), L(`192.168.100.30`), L(`direct`)],
        [L(`rpi4`), L(`Mesh hub (tailnet); cloudflared tunnel host`), L(`100.122.140.61`), L(`192.168.100.103 (DHCP)`), L(`direct`)],
        [L(`MacBook Pro, first`), L(`Owner laptop; mesh hub; ran the measurements`), L(`100.120.245.51`), L(`192.168.100.116 (DHCP)`), L(`this machine`)],
        [L(`MacBook Pro, second`), L(`Owner laptop; mesh hub`), L(`100.108.237.68`), L(`192.168.100.110`), L(`direct`)],
        [L(`imac-4`), L(`Mac on the LAN`), L(`100.122.86.48`), L(`192.168.100.50`), L(`direct`)],
        [L(`Synology NAS`), L(`Bulk storage over NFS, 8.2T`), L(`none`), L(`10.19.10.24, behind proton's eno2`), L(`via proton only`)],
        [L(`Home router`), L(`NAT gateway for the LAN`), L(`none`), L(`192.168.100.1`), L(`not applicable`)]
      ] } },
    { callout: L(`<strong>Security note.</strong> Hostnames, LAN addresses and tailnet addresses of the lab are shown on purpose: they are reachable only from inside the house or the tailnet. No credential, key, token, seed or secret-store path appears anywhere in this paper, and the home router's public address is not reproduced.`) },

    { h: L(`The shape of the network`) },
    { p: L(`<p>There are three networks, nested. The <strong>LAN</strong>, 192.168.100.0/24, is the house: the home router at 192.168.100.1 is its gateway and its ${a('nat', 'NAT')}, and every machine but the NAS has an address here. The <strong>NAS subnet</strong>, 10.19.10.0/24, is a single cable from proton's second port, eno2, to the NAS. The <strong>tailnet</strong> is an overlay that spans the LAN and the internet, giving every machine an address in 100.64.0.0/10.</p><p>The figure draws the first two. Requests come from the top, the machines that answer are below.</p>`) },
    { flow: 'home-topology', cap: L(`The home topology: one NAT in front of the LAN, proton as the only door to the NAS, and lundra briefly reachable only through a relay that could not deliver.`) },
    { p: L(`<p>The home router is the reason nothing at home can be dialed. It translates every outbound flow and keeps a mapping; an inbound packet without a mapping is dropped. No port is forwarded, by decision: ADR 0204 rejected router port forwarding. Inside the LAN the router plays no part in the tailnet's paths, because peers find each other's LAN addresses and talk directly.</p>`) },

    { h: L(`proton at the centre`) },
    { p: L(`<p>proton is a Fujitsu RX1330 M3 with its root on software RAID10 and LVM, running Ubuntu 24.04 without a monitor. It carries the lab's shared services, each on its own port, and all of them reachable only from the LAN or the tailnet. The figure shows which service sits behind which.</p>`) },
    { flow: 'home-services', cap: L(`The services on proton: Cockpit stands alone, Caddy is the only door to the Beszel hub, Vault and the package caches answer on their own ports, and the hub keeps its backups on the NAS.`) },
    { cards: [
      { t: L(`Vault`), d: L(`Secrets on port 8200, Raft storage; sealed after every reboot until an operator unseals it from off the box.`), go: 'vault' },
      { t: L(`Cockpit and Beszel`), d: L(`Cockpit on 9090 for proton itself; the Beszel hub collects metrics and SMART data from every machine.`), go: 'monitoring' },
      { t: L(`Package mirrors`), d: L(`A Docker Hub pull-through mirror on 5443 and apt-cacher-ng on 3142.`), go: 'mirror' },
      { t: L(`The NAS gateway`), d: L(`proton-nat.service masquerades the LAN and the tailnet out of eno2, so the NAS answers them.`), go: 'masquerade' }
    ] },

    { h: L(`The storage leg`) },
    { p: L(`<p>The NAS is the one machine in the house that is not on the LAN, and the path to it shows how the pieces cooperate. It ignores any packet whose source is not on its own subnet, so a straightforward route through proton is not enough.</p>`) },
    { steps: [
      L(`dnsmasq on proton gives the NAS 10.19.10.24 on eno2.`),
      L(`A LAN client looks up its route for 10.19.10.24: a NetworkManager route sends the subnet via 192.168.100.117, proton.`),
      L(`proton forwards the packet toward eno2, and proton-nat.service rewrites its source to proton's own eno2 address.`),
      L(`The NAS sees a local source and answers; proton's connection tracking returns the reply to the client.`),
      L(`proton, lundra (NFSv4) and jetson (NFSv3) automount the export at /mnt/nas; every user is squashed to uid 1024, so nothing on it is private yet.`)
    ] },

    { h: L(`One overlay over all of it`) },
    { p: L(`<p>The ${a('tailnet', 'tailnet')} ties the machines together whether they are at home or not. Each has a stable address from 100.64.0.0/10, the shared address space RFC 6598 set aside for carrier-grade NAT, and a name through ${a('magicdns', 'MagicDNS')}: <code>ssh proton</code> reaches 100.111.146.102 from anywhere. Between home nodes the tunnels run directly on the LAN, which is why every home peer shows a 192.168.100.x:41641 endpoint.</p><p>Majordomus reads the same tailnet to find peers: its ${a('discovery', 'discovery')} reads <code>tailscale status --json</code> every 60 seconds and asks each online peer on ports 8791 and 8741. Multicast cannot cross the tailnet, and the macOS firewall drops it inbound, which is why the hubs on lundra, jetson and rpi4 exist.</p>`) },
    { p: L(`<p>proton also advertises the NAS subnet and itself as an exit node to the tailnet. Neither is active: on 2026-12-13 proton's peer entry carried no primary routes and no exit-node option, because an advertised ${a('subnet-router', 'route')} waits for approval in the admin console. Until then the NAS is reachable from the LAN only.</p>`) },

    { h: L(`From the road to proton`) },
    { p: L(`<p>Today the only way into the house from the internet is the tailnet. A laptop in a hotel reaches proton like this:</p>`) },
    { flow: 'home-road', cap: L(`A packet from the road: the coordination server only introduces the peers; the data goes direct through the home router when hole punching succeeds, and through DERP when it does not.`) },
    { steps: [
      L(`The laptop's tailscaled already holds a netmap from the coordination server: proton's key, its 100.x address and the endpoints proton reported, including the public mapping the home router gave it.`),
      L(`ssh proton resolves through MagicDNS to 100.111.146.102, and the kernel routes it into the WireGuard interface.`),
      L(`Both sides send probes at once. If the hotel's NAT maps independently of destination, the home router's per-destination mapping is learned from the first packet that arrives, and a direct path forms on UDP 41641.`),
      L(`If both NATs map per destination, or UDP is blocked, the packets go over HTTPS to proton's home DERP region, Frankfurt, which hands them down proton's own connection.`),
      L(`proton decrypts, checks the sender's key against its allowed IPs, and answers along the same path.`)
    ] },

    { h: L(`What the measurements say`) },
    { p: L(`<p>On 2026-12-13 at 04:58 UTC the first MacBook Pro, on the home LAN, ran <code>tailscale ping --c 40</code> against each home node, and at 05:04 UTC <code>tailscale netcheck</code>. The chart and the table show the round trips. All of them are LAN round trips through the tunnel: they describe the home, not the internet.</p>`) },
    { model: 'rtt' },
    { table: {
      head: [L(`Host`), L(`Path`), L(`Answered`), L(`Min`), L(`Median`), L(`95th pct.`), L(`Max`)],
      rows: [
        [L(`proton`), L(`direct, 192.168.100.117`), L(`40 of 40`), L(`4 ms`), L(`8 ms`), L(`18 ms`), L(`26 ms`)],
        [L(`jetson-tx2`), L(`direct, 192.168.100.30`), L(`40 of 40`), L(`7 ms`), L(`15 ms`), L(`37 ms`), L(`102 ms`)],
        [L(`rpi4`), L(`direct, 192.168.100.103`), L(`40 of 40`), L(`6 ms`), L(`13.5 ms`), L(`29 ms`), L(`85 ms`)],
        [L(`lundra`), L(`relay "fra", node offline`), L(`0 of 40`), L(`-`), L(`-`), L(`-`), L(`-`)]
      ] } },
    { p: L(`<p>Three findings. First, the LAN path is fast but not tight: the 95th percentile is two to three times the median, and single pings reach 85 and 102 ms on the boards. A p95 cannot be read off a median. Second, <code>netcheck</code> reported UDP open, no port-mapping protocol on the router, and <code>MappingVariesByDestIP: true</code>: the home NAT maps per destination, the "hard" kind in ${a('nat', 'RFC 4787')} terms, so a direct path from the road depends on the far side being easier. The nearest ${a('derp', 'DERP')} region was Frankfurt at 27.2 ms; 24 of 27 regions answered.</p><p>Third, lundra answered none of 40 pings. Its status line said relay "fra", but the node was offline, last seen five minutes before; a relay cannot deliver to a node that is not connected to it. A few minutes after the run ended lundra was back, direct on 192.168.100.10, answering in 8 ms. A path label is not evidence of a path.</p>`) },

    { h: L(`Watching the lab`) },
    { p: L(`<p>Every machine runs a Beszel agent, under systemd on the Linux nodes and as a launch agent on the Macs, and the hub on proton keeps their history and alert thresholds. SMART data reaches the agents through a narrow capability rather than the <code>disk</code> group. RAID events from mdadm go to proton's journal through a small notifier; an outside channel for them is not yet chosen. The hub backs itself up for 7 days locally and 14 days on the NAS. Details are on the ${a('monitoring', 'monitoring')} page.</p>`) },

    { h: L(`Where the edge plugs in`) },
    { p: L(`<p>Today an owner device on the tailnet reaches proton directly, and nobody else reaches it at all. ADR 0257 proposes a second way in for authorized callers on the public internet: the PaaS ${a('edge', 'edge')} joins the same tailnet from ${a('userspace', 'userspace')}, authenticates each request, and forwards it to the ${a('origin', 'origin')} port on proton. Both ends dial out, so this is a ${a('reverse-tunnel', 'reverse tunnel')} in the sense of the owner's "back shell", and the home router still accepts nothing inbound.</p><p>The edge adds legs an owner device does not pay: client to the PaaS region, then the region back to the house. The ${a('latency', 'latency')} page stacks those legs; until I5182 measures them from the real slug, they are illustrative.</p>`) },
    { cards: [
      { t: L(`The origin`), d: L(`proton in the role the edge would front; authorization stays here for every entry.`), go: 'origin' },
      { t: L(`Reverse tunnel`), d: L(`Dial out, be reached: ssh -R, cloudflared on rpi4, and the tailnet itself.`), go: 'reverse-tunnel' },
      { t: L(`DERP`), d: L(`The relay a path falls back to; a normal mode, measured separately.`), go: 'derp' },
      { t: L(`Latency path`), d: L(`Five legs, one measured at home; the rest illustrative until I5182.`), go: 'latency' }
    ] }
  ]
});
