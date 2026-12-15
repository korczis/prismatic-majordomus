---
id: mj-tr-0257-fronting-a-home-origin
title: Fronting a Home Origin from a PaaS Edge
report_id: MJ-TR-0257
status: proposed, revised after two reviews, dark, not carrying public traffic
version: 3
languages: [en, cs]
artifact: https://claude.ai/artifact/QFMZamMjpRhMiCj6wsfooY
artifact_v2: https://claude.ai/artifact/XovcF5DQEB9Wz2FahWzjTK
related:
  - adr:0257-the-gigalixir-edge-fronts-the-proton-origin
  - intent:the-public-edge-fronts-the-home-origin
  - milestone:the-edge-is-declared-and-generated
  - doc:docs/EDGE.md
  - adr:0234-an-enrolled-machine-is-a-mesh-node-out-of-the-box
  - adr:0204-the-hub-is-reached-privately-over-the-tailnet-first-a-public-ing
  - review:mj-tr-0257-review-1
  - review:mj-tr-0256-owner-review
---

# Fronting a Home Origin from a PaaS Edge

An authenticated HTTP ingress over an overlay: one exposed hosted slug in front of one home
server, where neither box accepts an inbound connection. Balancing, DNS and NAT are later
contracts, each with its own proof (chapter 8).

## How this file and the artifact are made

Everything below the marker comment is derived from the paper's data under
`.ai/repo/papers/mj-tr-0257/src/` by `prose.mjs`. The artifact is built from the same data. Edit the
data, never the derived text: `npm run check` in `mj-tr-0257/` refuses a stale copy of this file.

- **Pages.** There are 13 chapters and one page per piece of technology (the glossary). Each has
  a perex, key points, sections, figures, where it is wired into the running system, and its
  sources.
- **Derived structure.** Navigation, breadcrumbs, tables of contents, backlinks, tag pages, the
  map and each term's neighbourhood graph are all derived.
- **Languages.** The artifact is in English and Czech. The Czech comes from the translation
  memory `site/i18n/cs/papers/mj-tr-0257.json`, and `typo.mjs` typesets both languages at build
  time.
- **Figures.** Flowcharts are drawn with React Flow and laid out by ELK, in the house style of
  `mj-tr-0257/STYLE.md`. The models use p5.js (NAT traversal) and ECharts (measured round
  trips, latency, DNS resilience). Every figure can be maximised, has a deep link and a text
  description.
- **The bar.** The rule `project.a-paper-meets-the-reading-bar` (owner order 2026-12-13,
  I5176) holds the paper to a reading bar: a build, a walk at 1280 and 390 px, a geometry
  check and a typography check. It also keeps the paper current with the files its `related`
  list names (`freshness.mjs`).
- **Secrets.** No credential, key, token, seed or secret-store path appears here, and no person
  is named. Hostnames and internal and tailnet addresses of the owner's lab are shown on
  purpose.

<!-- derived from .ai/repo/papers/mj-tr-0257/src by prose.mjs: edit the data, not the text below -->

## 1. The problem

*One box has the public name, the other has the power, and neither can be dialed from the internet.*

- On 2026-12-12 the platform scaled the hosted application to zero because anonymous callers read its control surfaces.
- proton, reinstalled the same week as the home mothership, has the compute and the fleet but no public address.
- The thesis: invert the roles, so the public box holds nothing and only decides who may pass.

### Two machines, a lopsided pair

The hosted slug on Gigalixir has what a public service needs: a stable hostname and TLS terminated by the platform's router. On 2026-12-12 the platform scaled it to zero replicas, because anonymous callers were reading its control surfaces, `/mcp`, `/api`, `/ui` and `/cockpit`; the only guard was a deny-list that an audit defeated five ways. That is the exposure.

The same week proton, a Fujitsu RX1330 M3 in the owner's home, was reinstalled headless with Ubuntu 24.04 as the mothership. It has RAID10 storage, a secrets vault, monitoring, package mirrors and the fleet behind it, but it sits behind the home router's NAT and has no public address.

- **The slug**: Public name and platform TLS. Burned for being an open surface. About 256 MB, no tunnel device, no raw ports.
- **The mothership**: Compute, disk and the fleet. No public address; reachable only over the tailnet.

### Before and after

*Figure (problem).* The same anonymous call has two outcomes: before, it read everything; after, it is refused at the edge and never reaches proton.

> Before: an anonymous caller reached the slug and read its control surfaces. After: the same anonymous caller is refused at the edge with 401, and only an authenticated request is forwarded to the surfaces, which now live on proton.

### The question

The owner asked what layer the two boxes can form between them, the layer a commercial tunnel would otherwise be: something between a balancer, a proxy, a router, DNS and NAT. The answer this paper develops is narrower and more honest: an **authenticated HTTP ingress over an overlay**. Balancing, DNS and NAT are real, but each is a later contract with its own proof (chapter 5).

> **Thesis.** Invert the roles: the public slug becomes an authenticating edge and the home box the origin it forwards to, over a path that only ever dials out. Authorization stays on the origin for every entry, so the move removes the class of exposure instead of relocating it.

### The obvious answers, and why they were set aside

**Open a port at home.** A port forward on the home router would give proton an inbound path in one line of configuration. ADR 0204 rejected it for this lab: it puts a listener on the household's public address, and every scanner on the internet finds it within hours. Whatever stands behind such a port must then be perfect on its own.

**Rent a tunnel.** Commercial reverse tunnels solve the reachability problem well, and one already serves a research tool from rpi4. They do not solve the part that failed on 2026-12-12: who may call which capability, decided in one place. A tunnel forwards; it does not authorize.

**Keep the slug, add a deny-list.** That was the state that failed. A deny-list names what is forbidden and lets everything else through, so every new route is public until somebody remembers it.

### What this paper covers

1. Why two boxes behind NAT cannot dial each other, and how an overlay meets them anyway (chapter 2).
2. The home lab as it runs today, with real addresses and measured round trips (chapter 3), and the mesh that coordinates its machines (chapter 4).
3. The proposed edge, an authenticated ingress to one origin, and its threat model (chapters 5 and 6), and how it is declared rather than scripted (chapter 7).
4. What is measured and what is still a model (chapter 8), and the resilient-ingress patterns a later stage could add (chapter 9).
5. A system that needs no origin at all (chapter 10), two independent reviews (chapters 11 and 12), and the limits (chapter 13).

Sources: `ADR 0257 Context`, `I5155`, `memory: proton-mothership-server`.

## 2. Why neither box is reachable

*Both ends sit behind NAT and both dial out; the overlay meets them in the middle, directly when it can and through a relay when it cannot.*

- A NAT drops an unsolicited inbound packet, so two NATed hosts cannot simply dial each other.
- STUN tells each side its public mapping; ICE-style probing then tries to open a direct path through both NATs.
- The home NAT measured on 2026-12-13 varies its mapping by destination, the hard case; a relay is then a normal mode, not a failure.
- The slug cannot create a TUN device, so the overlay runs in userspace behind a SOCKS5 port.

### Five steps to a path

1. A NAT keeps a mapping for each outbound flow and drops a packet that matches none.
2. Each peer asks a STUN server which public address and port its NAT gave it.
3. The peers exchange those candidates through the coordination plane and probe each other at once (ICE).
4. If the probes cross, hole punching has opened a direct WireGuard path.
5. If not, both keep talking through a DERP relay, which sees only encrypted packets.

*Figure (traversal).* Candidates travel through the coordination plane, probes cross the two NATs, and the relay carries the tunnel when they do not.

> The edge and proton each ask a STUN server for their public mapping, exchange the candidates through the coordination plane, then send probes to each other at the same moment. If the probes cross the two NATs a direct WireGuard path forms and carries traffic both ways; if not, both fall back to the DERP relay.

### Try it

The simulator below lets you choose how each NAT behaves, after the vocabulary of RFC 4787. An endpoint-independent mapping (an "easy" NAT) keeps one public port for every destination; an endpoint-dependent one (a "hard" NAT) gives each destination a new port, so the port STUN reported is not the one the peer must aim at. The owner's home NAT reported `MappingVariesByDestIP: true` in `tailscale netcheck` on 2026-12-13: it is the hard kind.

*Model: NAT traversal simulator.* Choose how each NAT maps and filters, then run: STUN, the candidate exchange and the simultaneous probes either open a direct path or leave the tunnel on the relay.

### Easy and hard, in RFC 4787 terms

Two independent properties decide whether a direct path can form. **Mapping** says whether the NAT reuses one public port for an inside socket whatever the destination. **Filtering** says from whom it accepts packets on that mapping. Hole punching needs the port a peer learned from STUN to be the port it will meet, so mapping matters most.

| NAT behaviour | Mapping | Filtering | Direct path |
| --- | --- | --- | --- |
| No NAT | none | none | always |
| Easy, open | endpoint-independent | endpoint-independent | always |
| Easy, port-restricted | endpoint-independent | address and port | when both probe at once |
| Hard | varies by destination | address and port | only against an easy peer, by port guessing |
| Hard on both sides | varies by destination | address and port | no: relay |

### A relay is a normal mode

Because the home NAT is the hard kind, a roaming laptop behind another hard NAT, a hotel or a mobile carrier, will often stay on a DERP relay. That is not a failure. The tunnel stays end-to-end encrypted, and the relay adds the distance to the relay region: the nearest one, Frankfurt, answered the laptop in 27.2 ms on 2026-12-13, the next, Nuremberg, in 33.2 ms. The design therefore treats a relayed path as a supported mode with a known cost, and the latency model of chapter 8 lets the reader switch it on.

### What the slug can run

A PaaS container has no `CAP_NET_ADMIN` and no `/dev/net/tun`. The overlay client therefore runs in userspace and exposes a SOCKS5 port; the edge opens every upstream connection through it. Nothing about this needs an inbound port on either side, which is the whole point.

Sources: `RFC 3022`, `RFC 4787`, `RFC 8489`, `RFC 8445`, `RFC 8656`, `data/measurements-2026-12-13.json`, `ADR 0202`.

## 3. The tailnet mesh behind the NAT

*What runs at home, how the pieces fit, and how a packet from the internet gets to proton: today only over the tailnet, later through the edge. Names and internal addresses are real; every number was measured or read from a declaration.*

- One home router translates the LAN 192.168.100.0/24 to one public address and accepts nothing inbound; measured on 2026-12-13, it maps per destination.
- proton, the mothership, carries the services and is the only way to the NAS on its private 10.19.10.0/24 subnet.
- A tailnet overlays all of it: every machine has a stable 100.x address, and the home nodes talk directly on the LAN.
- From the LAN, proton answers in a median of 8 ms; lundra was offline during the run, and its relay could not reach it.
- From the internet, nothing reaches the house today except through the tailnet; the edge of ADR 0257 is the proposed second way in.

### What runs at home

The lab is a handful of machines in one house. At its centre is proton, a rack server reinstalled on 2026-12-12 as the always-on anchor. Around it are three small Linux machines that serve as Majordomus mesh hubs, lundra, jetson-tx2 and rpi4, the owner's Macs, and a Synology NAS that only proton can reach directly.

The table lists each node as `tailscale status` showed it on the morning of 2026-12-13.

| Name | Role | Tailnet IP | LAN IP | Path |
| --- | --- | --- | --- | --- |
| proton | Mothership; Vault, Beszel hub, caches; proposed origin | 100.111.146.102 | 192.168.100.117 (DHCP); gateway to 10.19.10.0/24 | direct |
| lundra | Mesh hub (LAN and tailnet); derive offload; two CI runners | 100.65.22.118 | 192.168.100.10 | relay "fra" and offline during the run; direct minutes later |
| jetson-tx2 | Mesh hub (LAN and tailnet); NFSv3 client | 100.92.246.32 | 192.168.100.30 | direct |
| rpi4 | Mesh hub (tailnet); cloudflared tunnel host | 100.122.140.61 | 192.168.100.103 (DHCP) | direct |
| MacBook Pro, first | Owner laptop; mesh hub; ran the measurements | 100.120.245.51 | 192.168.100.116 (DHCP) | this machine |
| MacBook Pro, second | Owner laptop; mesh hub | 100.108.237.68 | 192.168.100.110 | direct |
| imac-4 | Mac on the LAN | 100.122.86.48 | 192.168.100.50 | direct |
| Synology NAS | Bulk storage over NFS, 8.2T | none | 10.19.10.24, behind proton's eno2 | via proton only |
| Home router | NAT gateway for the LAN | none | 192.168.100.1 | not applicable |

> **Security note.** Hostnames, LAN addresses and tailnet addresses of the lab are shown on purpose: they are reachable only from inside the house or the tailnet. No credential, key, token, seed or secret-store path appears anywhere in this paper, and the home router's public address is not reproduced.

### The shape of the network

There are three networks, nested. The **LAN**, 192.168.100.0/24, is the house: the home router at 192.168.100.1 is its gateway and its NAT, and every machine but the NAS has an address here. The **NAS subnet**, 10.19.10.0/24, is a single cable from proton's second port, eno2, to the NAS. The **tailnet** is an overlay that spans the LAN and the internet, giving every machine an address in 100.64.0.0/10.

The figure draws the first two. Requests come from the top, the machines that answer are below.

*Figure (home-topology).* The home topology: one NAT in front of the LAN, proton as the only door to the NAS, and lundra briefly reachable only through a relay that could not deliver.

> The internet reaches the house only through the home router, which translates the LAN 192.168.100.0/24 to one public address. The Macs, proton, jetson-tx2, rpi4 and lundra sit on that LAN. The Synology NAS hangs off proton's second port on 10.19.10.0/24. During the measurement lundra's last known path was the Frankfurt DERP relay, which could not deliver to it.

The home router is the reason nothing at home can be dialed. It translates every outbound flow and keeps a mapping; an inbound packet without a mapping is dropped. No port is forwarded, by decision: ADR 0204 rejected router port forwarding. Inside the LAN the router plays no part in the tailnet's paths, because peers find each other's LAN addresses and talk directly.

### proton at the centre

proton is a Fujitsu RX1330 M3 with its root on software RAID10 and LVM, running Ubuntu 24.04 without a monitor. It carries the lab's shared services, each on its own port, and all of them reachable only from the LAN or the tailnet. The figure shows which service sits behind which.

*Figure (home-services).* The services on proton: Cockpit stands alone, Caddy is the only door to the Beszel hub, Vault and the package caches answer on their own ports, and the hub keeps its backups on the NAS.

> A client on the tailnet or LAN reaches proton. proton runs Cockpit on 9090, Caddy as the TLS front for the Beszel hub, and Vault on 8200; the Beszel hub keeps its backups on the NAS. The same client can use the package caches on proton directly.

- **Vault**: Secrets on port 8200, Raft storage; sealed after every reboot until an operator unseals it from off the box.
- **Cockpit and Beszel**: Cockpit on 9090 for proton itself; the Beszel hub collects metrics and SMART data from every machine.
- **Package mirrors**: A Docker Hub pull-through mirror on 5443 and apt-cacher-ng on 3142.
- **The NAS gateway**: proton-nat.service masquerades the LAN and the tailnet out of eno2, so the NAS answers them.

### The storage leg

The NAS is the one machine in the house that is not on the LAN, and the path to it shows how the pieces cooperate. It ignores any packet whose source is not on its own subnet, so a straightforward route through proton is not enough.

1. dnsmasq on proton gives the NAS 10.19.10.24 on eno2.
2. A LAN client looks up its route for 10.19.10.24: a NetworkManager route sends the subnet via 192.168.100.117, proton.
3. proton forwards the packet toward eno2, and proton-nat.service rewrites its source to proton's own eno2 address.
4. The NAS sees a local source and answers; proton's connection tracking returns the reply to the client.
5. proton, lundra (NFSv4) and jetson (NFSv3) automount the export at /mnt/nas; every user is squashed to uid 1024, so nothing on it is private yet.

### One overlay over all of it

The tailnet ties the machines together whether they are at home or not. Each has a stable address from 100.64.0.0/10, the shared address space RFC 6598 set aside for carrier-grade NAT, and a name through MagicDNS: `ssh proton` reaches 100.111.146.102 from anywhere. Between home nodes the tunnels run directly on the LAN, which is why every home peer shows a 192.168.100.x:41641 endpoint.

Majordomus reads the same tailnet to find peers: its discovery reads `tailscale status --json` every 60 seconds and asks each online peer on ports 8791 and 8741. Multicast cannot cross the tailnet, and the macOS firewall drops it inbound, which is why the hubs on lundra, jetson and rpi4 exist.

proton also advertises the NAS subnet and itself as an exit node to the tailnet. Neither is active: on 2026-12-13 proton's peer entry carried no primary routes and no exit-node option, because an advertised route waits for approval in the admin console. Until then the NAS is reachable from the LAN only.

### From the road to proton

Today the only way into the house from the internet is the tailnet. A laptop in a hotel reaches proton like this:

*Figure (home-road).* A packet from the road: the coordination server only introduces the peers; the data goes direct through the home router when hole punching succeeds, and through DERP when it does not.

> A laptop away from home learns proton's endpoints and key from the coordination server. It first tries a direct WireGuard path through the home router; if no direct path forms, the same packets go through the DERP relay in Frankfurt. Either way proton answers over the path that worked.

1. The laptop's tailscaled already holds a netmap from the coordination server: proton's key, its 100.x address and the endpoints proton reported, including the public mapping the home router gave it.
2. ssh proton resolves through MagicDNS to 100.111.146.102, and the kernel routes it into the WireGuard interface.
3. Both sides send probes at once. If the hotel's NAT maps independently of destination, the home router's per-destination mapping is learned from the first packet that arrives, and a direct path forms on UDP 41641.
4. If both NATs map per destination, or UDP is blocked, the packets go over HTTPS to proton's home DERP region, Frankfurt, which hands them down proton's own connection.
5. proton decrypts, checks the sender's key against its allowed IPs, and answers along the same path.

### What the measurements say

On 2026-12-13 at 04:58 UTC the first MacBook Pro, on the home LAN, ran `tailscale ping --c 40` against each home node, and at 05:04 UTC `tailscale netcheck`. The chart and the table show the round trips. All of them are LAN round trips through the tunnel: they describe the home, not the internet.

*Model: Measured round trips on the home tailnet.* **proton answers in a median of 8 ms**, directly over the LAN; lundra answered none of 40 pings through the relay that day. Each dot is one ping.

| Host | Path | Answered | Min | Median | 95th pct. | Max |
| --- | --- | --- | --- | --- | --- | --- |
| proton | direct, 192.168.100.117 | 40 of 40 | 4 ms | 8 ms | 18 ms | 26 ms |
| jetson-tx2 | direct, 192.168.100.30 | 40 of 40 | 7 ms | 15 ms | 37 ms | 102 ms |
| rpi4 | direct, 192.168.100.103 | 40 of 40 | 6 ms | 13.5 ms | 29 ms | 85 ms |
| lundra | relay "fra", node offline | 0 of 40 | - | - | - | - |

Three findings. First, the LAN path is fast but not tight: the 95th percentile is two to three times the median, and single pings reach 85 and 102 ms on the boards. A p95 cannot be read off a median. Second, `netcheck` reported UDP open, no port-mapping protocol on the router, and `MappingVariesByDestIP: true`: the home NAT maps per destination, the "hard" kind in RFC 4787 terms, so a direct path from the road depends on the far side being easier. The nearest DERP region was Frankfurt at 27.2 ms; 24 of 27 regions answered.

Third, lundra answered none of 40 pings. Its status line said relay "fra", but the node was offline, last seen five minutes before; a relay cannot deliver to a node that is not connected to it. A few minutes after the run ended lundra was back, direct on 192.168.100.10, answering in 8 ms. A path label is not evidence of a path.

### Watching the lab

Every machine runs a Beszel agent, under systemd on the Linux nodes and as a launch agent on the Macs, and the hub on proton keeps their history and alert thresholds. SMART data reaches the agents through a narrow capability rather than the `disk` group. RAID events from mdadm go to proton's journal through a small notifier; an outside channel for them is not yet chosen. The hub backs itself up for 7 days locally and 14 days on the NAS. Details are on the monitoring page.

### Where the edge plugs in

Today an owner device on the tailnet reaches proton directly, and nobody else reaches it at all. ADR 0257 proposes a second way in for authorized callers on the public internet: the PaaS edge joins the same tailnet from userspace, authenticates each request, and forwards it to the origin port on proton. Both ends dial out, so this is a reverse tunnel in the sense of the owner's "back shell", and the home router still accepts nothing inbound.

The edge adds legs an owner device does not pay: client to the PaaS region, then the region back to the house. The latency page stacks those legs; until I5182 measures them from the real slug, they are illustrative.

- **The origin**: proton in the role the edge would front; authorization stays here for every entry.
- **Reverse tunnel**: Dial out, be reached: ssh -R, cloudflared on rpi4, and the tailnet itself.
- **DERP**: The relay a path falls back to; a normal mode, measured separately.
- **Latency path**: Five legs, one measured at home; the rest illustrative until I5182.

Sources: `tailscale status and tailscale status --json, 2026-12-13`, `tailscale netcheck, 2026-12-13`, `data/measurements-2026-12-13.json`, `.ai/repo/mesh/majordomus.yaml:21-34,65-106`, `session memory proton-mothership-server.md`, `ADR 0204`, `ADR 0257`, `docs/MESH.md:146-157`, `RFC 4787`, `RFC 6598`.

## 4. The mesh: Majordomus, MCP and discovery

*The owner's machines already cooperate without a public entry. Each checkout runs one shared Majordomus server; machines find each other by multicast, hubs and the tailnet; they trust only keys committed in git; and linked runtimes replicate one signed journal. This chapter explains that system and why the edge must stay outside it: being found is not being trusted, and the edge does not become a peer by being reachable.*

- One shared server per checkout serves MCP, HTTP and the Cockpit from one capability registry and one executor.
- Discovery creates awareness, not authority: every source yields candidates, and only the trust list and the handshake admit a peer.
- Trust is a list of keys on the trunk; a branch can narrow it but never widen it.
- Linked runtimes replicate signed events by comparing marks; a relay can withhold but not forge.
- The mesh is not a WAN overlay and does no NAT traversal; the edge is not a mesh peer and holds no mesh key.

### Why the paper needs the mesh

The edge in this paper fronts a home server, proton, that runs Majordomus. That server is not alone. The owner works with several AI coding sessions at once, in several terminals, worktrees and machines: two MacBook Pros, an iMac, lundra, jetson and rpi4. They already find each other, divide work and hand it over, through the Majordomus mesh, and none of that needs a public address.

A public edge changes the reachability of one server. It must not change who the mesh trusts. To see where that line runs, the reader needs the mesh's own model: how a server is formed, how it is found, how it is trusted and what it replicates.

### One checkout, one server

Every MCP client in a checkout (Claude Code, Codex, Gemini CLI) starts the same launcher. The first process to create the lease file `.ai/local/state/mcp/server.json` atomically becomes the shared server; the rest bridge their stdio to its `/mcp` route. A primary checkout asks for port 8741, a linked worktree for a stable port in 8742-9740. The server ends when its last client leaves; it is not a daemon.

Behind the transports sits one executor, `Context::execute`, and one capability registry: at generation 1.5.0, 241 capabilities in 63 modules, 220 of them MCP tools.

*Figure (mesh-checkout).* One checkout: three agent clients share one server, which hands every call to one executor over one registry. The lease file decides which process is the server.

> Claude Code, Codex and Gemini CLI each start the same launcher. The first process to create the lease file atomically becomes the shared server of the checkout and answers its own client over stdio. The later ones bridge their stdio to the server's /mcp route, one HTTP request per message. The server hands every call to one executor, which looks the capability up in the registry and returns its result along the same path.

Two properties of this server matter for the edge. First, a sent call without an answer is reported as `outcome unknown` and never sent again, the behaviour the edge must copy as its unknown outcome rule. Second, a caller from another host may only read and send signed mesh messages; every write is refused with 403. That rule protected writes, not reads, and the hosted deployment showed what an open read surface costs.

### Finding each other

The mesh's first sentence is "Discovery creates awareness, not authority" (ADR 0050). A machine is identified by an Ed25519 key, never by its address. Runtimes learn about each other from several sources: multicast on the local segment (239.255.77.77:7741, TTL 1, every 15 s), declared hubs on port 8791, the tailnet provider that asks every online peer, and optionally seeds and a broadcast fallback, both unused here.

Every envelope, whatever its source, passes one verification path into one bounded registry. Nothing on that path admits a peer.

*Figure (mesh-discovery).* Discovery: three sources feed one verification path; the trust policy splits verified envelopes into candidates and refused unknowns; only the handshake links.

> Three discovery sources feed one verification path: multicast datagrams on the local segment, signed answers from hubs on port 8791, and answers from tailnet peers. Every envelope passes the checks of size, shape, version, bounds, staleness and signature. The trust policy then decides: an unknown key is observed and refused, a listed key becomes a candidate in the registry. Only the link handshake, a signed hello and welcome, turns a candidate into a linked peer.

Multicast cannot cross a router or the tailnet, which is why hubs exist. A hub is a Majordomus server kept running as a service with nobody working, answering `mesh.register` with the signed envelopes it holds. Because every envelope is signed by its own node, a poisoned hub can hide nodes but cannot invent one. A hub that does not answer is asked less often, up to eight times the 30-second interval, and blocks nothing else.

### Trust is declared in git

The trust list is part of the committed mesh declaration. Its policy is `deny_unknown` and it lists seven keys: six machines and the hosted hub. A valid but unknown key is observed, listed and trusted for nothing. A machine whose own key is not listed keeps its mesh closed altogether: it sends no multicast, registers with no hub and dials nobody.

The trunk is the authority. A working tree may narrow trust and never widen it, so a branch under review cannot make the reviewer's runtime trust its author. Enrolment is the one step that adds a machine: `majordomus mesh enrol`, then a commit.

> Since ADR 0234 an enrolled machine's servers bind 0.0.0.0 by default so that peers can dial them, and MAJORDOMUS_HTTP_HOST=127.0.0.1 opts out. That widens reachability on the owner's LAN and tailnet. It is not publication: nothing reaches the public internet without the edge, and the edge waits on the gate.

### Linking and replicating

A link starts with a signed hello posted to `/api/v1/mesh/link/hello`. The answerer applies fourteen checks in a fixed order, from size and signature through repository identity and trust to replay and capacity, and answers with a signed welcome that the dialer checks the same way. Each refusal is typed and counted.

Linked runtimes then cooperate through the journal: sessions, claims, handovers and reviews as signed events. Each heartbeat, a sync round exchanges marks and only the events the other side lacks, in both directions. Delivery is at-least-once and application idempotent, so every runtime folds the same state.

*Figure (mesh-journal).* Linked runtimes replicate one signed journal by comparing marks. A hub relays events but cannot forge one, and every runtime folds the same state.

> A runtime on a MacBook links to the hub on lundra, and the hub links to a runtime on jetson. Each link runs one sync round per heartbeat: both sides send their marks and receive the events their marks lack, so one round replicates both ways. The hub stores and relays the signed events but cannot forge one, because every reader checks the origin's signature. Every runtime folds the same events into the same state with the same digest.

### The hubs, and the one that was public

The private hubs run on jetson, lundra, rpi4 and the two MacBook Pros, each installed as a launchd or systemd service by `majordomus mesh hub install` and moved to each new release by an hourly agent. The hosted hub on Gigalixir was the path from anywhere: reached only over TLS, its key derived from a seed held as the platform secret `MAJORDOMUS_MESH_NODE_SEED`, its public URL announced with `--advertise`.

It also served the rest of the read surface to anonymous callers. On 2026-12-12 the provider scaled it to zero after the exposure, and revoking its key from the trust list is an open pull request.

### What the mesh is not

The documentation is explicit. The mesh is not a lock service with strong consistency, not a file synchroniser, not a remote execution facility, not an encrypted transport except toward an `https://` hub, and not a WAN federation: it does no NAT traversal, and rendezvous and seeds need reachable addresses. ADR 0202 keeps it that way on purpose: Majordomus selects among proven transports instead of implementing ICE or hole punching.

It is also not a service mesh in the data-centre sense: no sidecar proxies, no traffic routing between services. It is an overlay of coordination records running on networks that already connect.

### Where the edge stands

The edge is reachable, and it reaches the origin over the tailnet. Neither fact makes it a mesh peer. It holds no node key, is not in the trust list, folds no journal and cannot claim, publish or review. If a mesh runtime ever heard of it, discovery would list it and trust it for nothing.

The one overlap is narrow. Signed mesh routes (`link.hello`, `link.sync`, `register`) may pass the gate without a bearer token, because their signature is their authentication and the origin checks it against the trust list before anything else. The edge forwards those bytes; it does not vouch for them.

| Question | The mesh | The edge |
| --- | --- | --- |
| Who is admitted | Keys committed on the trunk | Callers with a valid token, per route |
| How it is found | Multicast, hubs, tailnet | A public name on the platform |
| What it holds | A node key and the journal | Nothing worth stealing |
| What crosses the internet | Only TLS to a hub, now none | Authenticated HTTP to one origin |

### Contradictions in the record

The sources disagree in places, and the reader should know where:

- ADR 0234 (enrolled machines bind all interfaces) and ADR 0050 (discovery) are still `proposed`, while `docs/MESH.md` and `docs/MCP.md` describe both as how the product works. ADR 0067 (cooperation) is also `proposed`.
- `docs/HOW_IT_WORKS.md` lists the Tailscale discovery provider as not built; `docs/MESH.md` documents it as shipped, with its interval and ports.
- ADR 0050 said the mesh client has no TLS; ADR 0220 added it.
- The trunk still lists the hosted hub's key and describes the hub as live, although the hub has run zero replicas since 2026-12-12.

Sources: `docs/MESH.md:1-66`, `docs/MCP.md:10-58`, `README.md:438-455`, `ADR 0050`, `ADR 0067`, `ADR 0220`, `ADR 0234`, `ADR 0202`, `.ai/repo/mesh/majordomus.yaml`.

## 5. The role inversion: one ingress, one origin

*The public machine holds nothing and only decides who may pass; the home machine holds everything and is never dialed from outside.*

- The edge authenticates each request, then forwards it over the tailnet to one origin, which decides it again.
- Every hop is a round trip: the answer comes back up the same path the request went down.
- The first release is an authenticated HTTP ingress to one origin; balancer, DNS and NAT were considered and deferred.
- DNS is split: one public record for the edge, the tailnet and dnsmasq for the fleet.

### Who holds what

Before the inversion, the slug was the application: it held every surface and answered every request. proton had the compute, the disk and the fleet, but no public address. ADR 0257 swaps their roles. The slug becomes the edge, a machine that holds no capability of its own, and proton becomes the origin, the only place where work is done.

The two are joined by a WireGuard path inside the tailnet. Both ends dial out to the coordination and relay plane, so neither the platform nor the home NAT is asked to accept an inbound connection.

### One request, there and back

A client opens HTTPS to the platform router, which ends TLS and passes plain HTTP to the edge. The edge checks the credential at the gate; without one the answer is `401` and nothing goes further. With one, the edge strips what the client may not assert, matches the path against routes derived from the exposure policy, and sends the request through the local SOCKS5 port of userspace tailscaled, over the tailnet, to proton.

proton does not trust the edge's verdict. It receives a verified authorization context and decides the request again, so an entry that bypassed the edge would meet the same rule. The answer then travels back up the same chain.

*Figure (inversionRoundTrip).* The whole request and response path: every link is a round trip, and the only refusal on the way in is the edge's 401; the origin decides again.

> A client sends HTTPS to the platform router, which ends TLS and passes plain HTTP to the edge. The edge refuses a request without a valid credential with 401 and forwards nothing. An authenticated request goes through the local SOCKS5 port into the tailnet and over WireGuard to proton, which decides it again. Each answer returns up the same path.

### What ships, and what was considered and deferred

The owner asked for "something between a balancer, proxy, router, DNS and NAT". ADR 0257 Decision 3 ships two of them: the first release is an authenticated HTTP ingress to one origin, and its proxy and router are the reverse proxy itself. The other three are listed under "Considered, deferred", each a separate contract with its own proof. The cards say which is which.

- **Proxy: the edge itself**: Accepts, authenticates and forwards; the tunnel is the route. First release.
- **Router: the route table**: Host and path pick the service on the origin; the table is also the allow-list. First release.
- **Balancer: considered, deferred**: Not in the first release. Only reads proven interchangeable could ever be spread; mutations stay on their owning runtime (I5174).
- **DNS: considered, deferred**: Today one public record points at the edge and the tailnet and dnsmasq resolve names inside. An authoritative DNS service would be its own contract.
- **NAT: considered, deferred**: proton masquerades its subnet privately; a public gateway to chosen inside services would be its own contract.

*Model: Five functions: two ship, three are deferred.* Each role is the same reverse proxy configured differently, or a separate contract; choose one to read what it really is and when it ships.

> **Staged on purpose.** DNS and NAT are separate contracts with their own semantics, grants and evidence (review 1, §9). The first release is named for what it is: an authenticated HTTP ingress over an overlay, to one origin.

### The DNS role, drawn as a round trip

A DNS lookup is not one arrow. The client asks its recursive resolver and waits; the resolver asks the authoritative servers, receives the record and its TTL, caches it and answers. Every query has a reply, and the TTL in the reply decides when the next query is needed.

In this design the two views of the name space never meet. Outside, the public zone holds one record that leads to the edge. Inside, a laptop on the tailnet asks MagicDNS, which answers tailnet machine names itself and forwards the home domain to dnsmasq on proton. See split-horizon DNS.

*Figure (dnsRoundTrip).* Two lookups, each a round trip: the public one ends at a single record for the edge, the private one at dnsmasq on proton. No record crosses between them.

> Outside: a client sends a query to its recursive resolver, which asks the public authoritative zone, receives the one record for the edge with its TTL, caches it and returns the answer to the client. Inside: a laptop on the tailnet asks MagicDNS, which answers tailnet names itself and forwards the home domain to dnsmasq on proton; each answer returns the same way. The two views share no record.

Sources: `ADR 0257 Decision 1-3, "Considered, deferred"`, `docs/EDGE.md "The shape"`, `review 1 P0-1, P0-2, §9`, `tailscale.com/kb/1081/magicdns`, `RFC 1034 §4.3.1`.

## 6. Threat model

*No control surface without authentication, no secret on the public machine, and a stated limit on what a captured edge can do.*

- Six adversaries: the open internet, a path observer, a limited token, a stolen credential, a captured edge and an untrusted tailnet node.
- Tailnet grants add up; the effective policy is checked by probing from the edge.
- A signed mesh message is another authentication, with replay protection, not an exemption.
- A captured edge reaches one port on the origin and acts at most as the callers passing through it.

### What is protected

The assets are the origin's control surfaces, `/mcp`, `/api`, `/ui` and `/cockpit`, which can read and change repositories and start work on the owner's machines; the rest of the home network behind proton; and the credentials that open both. The exposure of 2026-12-12 showed what happens when the first are reachable without authentication.

### The adversaries

The v2 model had two: the open internet and an observer on the path. Review 1 (P0-4) added four that hold some legitimate access, because a design that only stops strangers fails the day one credential leaks.

| Adversary | What it has | What stops it |
| --- | --- | --- |
| Open internet | Any request to the public name | The gate at the edge; the same rule again at the origin |
| Path observer | Sight of traffic, including relayed traffic | TLS to the router, WireGuard to the origin; DERP sees metadata only |
| Limited token | A valid credential with few rights | One decision per capability on every projection (I5177) |
| Stolen credential | A real caller's credential | Expiry and revocation in the authorization context |
| Captured edge | The edge process or its node key | Effective grants limit it to one port; no local authority (I5175) |
| Untrusted tailnet node | Membership in the overlay | Grants, and the origin's own authorization |

*Figure (threatBoundaries).* Trust boundaries: the edge reaches one port and is refused elsewhere; every path into the origin, the edge's or a tailnet node's, meets the same decision.

> An adversary on the internet reaches the edge, which may itself be captured. From the edge, probes to the vault, SSH or the LAN are refused by the effective grants; only the overlay path to the origin is allowed. An untrusted tailnet node also reaches the origin. The origin decides every request: an allowed one runs a capability on its named runtime, anything else is refused and runs nothing. Answers return the way they came.

### Rules the edge keeps

- **Trust is set at the edge**: Client forwarding and authorization headers are stripped; the origin never trusts X-Forwarded-For or a loopback source.
- **Grants add up**: A narrow grant does not cancel a broader rule; the effective policy is computed and probed from the edge.
- **A narrow, spent key**: One-off, pre-approved, ephemeral, tagged tag:edge; the restart is its own contract.
- **Signed mesh is authentication**: A signature contract, signer permissions and replay protection; liveness may be public, diagnostics may not.

### The blast radius of a captured edge

Assume an attacker controls the edge process and its node key. With the intended grant, the effective policy lets that node reach proton's proxied port and nothing else: not SSH, not the vault, not the LAN. Through that port the origin applies the authorization context, and the edge's own service identity carries no user's authority, so it cannot act as a local caller.

What remains is real: the platform router ends TLS before the slug, so a captured edge sees the credentials of callers passing through it and can act as them, within their rights, until those credentials expire or are revoked. Short lifetimes, audience-bound tokens and fast revocation bound this. I5175 owes the authoritative statement of this limit in `docs/EDGE.md`.

> **Every entry, one rule.** A second public entry, such as Tailscale Funnel on proton, is not a fallback: it bypasses the edge. It stays off unless it meets the same authorization at the origin (review 1, P0-4; chapter 9 applies the same rule to onion services and every other ingress).

Sources: `review 1 P0-1, P0-4`, `docs/EDGE.md "Hardening"`, `ADR 0257 Consequences`, `docs/MCP.md:437-451`, `ADR 0126`, `tailscale.com/kb/1018/acls`, `I5175`, `I5177`.

## 7. Declared, not scripted

*One object describes the edge; everything the slug runs is rendered from it, and a check refuses a hand edit.*

- The edge block on the deployment object names the backbone, the auth gate, the origin and the routes.
- The generator renders the Procfile, the buildpack hooks and the Dockerfile from it.
- The first release has one origin; balancing waits for operations proven interchangeable.

### From declaration to running slug

*Figure (implementation).* One declaration, three rendered files, one running slug; generate --check keeps them in step.

> The deployment object holds an edge block. The generator renders it into the Procfile, the buildpack hooks and the Dockerfile, and generate --check refuses a hand edit. The slug runs tailscaled and serve --edge from those files.

### The declaration

The block below is the shape I5172 adds to `.ai/repo/deployments/majordomus.yaml`, narrowed after review 1 to one origin. The generator renders the userspace `tailscaled` bootstrap and the `serve --edge` flags; serve --edge is the same Majordomus executable on its async path, not a sidecar.

```text
edge:
  backbone: tailscale            # userspace tailscaled, SOCKS5
  auth: { mode: token }          # the I5155 gate
  origin:
    - { host: proton, health: /api/v1/ready }
  routes:
    - { match: "/mcp",    to: proton }
    - { match: "/api/v1", to: proton }
  gate: I5155                    # dark until the lifecycle says otherwise
```

### The work, planned for the mesh

### What the generator owns

1. The deployment object, `.ai/repo/deployments/majordomus.yaml`, gains an `edge` block (I5172).
2. `majordomus generate` renders the slug's start command, its buildpack hooks and its container file from that block (I5173).
3. `majordomus generate --check` in CI refuses any rendered file that differs from its regeneration, so a hand edit cannot ship.
4. The slug starts userspace `tailscaled`, then `majordomus serve --edge` with the flags the block implies, and nothing else.

This is the repository's general rule applied to one more surface: a fact is declared once and every projection is derived from it (ADR 0004). A Procfile typed by hand would be a second source for the same decision, and the first time the two disagreed the running edge would be the one that was wrong.

### Why one origin first

Review 1 asked for the first release to have exactly one origin. With several, a request that times out leaves its outcome unknown, and a balancer that retries elsewhere can run a mutation twice (the unknown outcome). Spreading only the reads proven interchangeable is a later, separate contract for the balancer.

- I5172: edge: block and the generator
- I5173: serve --edge: authenticate, then forward
- I5174: Owning runtime; no blind retry
- I5175: Effective grants, alternative entries, captured edge
- I5176: This paper, maintained
- I5177: Authorization context at the origin
- I5178: Exposure policy, deny by default
- I5179: Restartable edge identity
- I5180: WebSocket, SSE, MCP revisions, browser login
- I5181: Gate lifecycle with evidence
- I5182: Measured latency, memory and cost

Sources: `ADR 0257 Decision 4`, `I5172`, `I5173`, `docs/EDGE.md`.

## 8. Measured, and what is still a model

*Real round trips across the home tailnet, six end-to-end cases against a stub origin, and a latency model clearly marked as one.*

- On 2026-12-13, 40 tailnet pings each: proton answered directly with a median of 8 ms, jetson-tx2 15 ms, rpi4 14 ms.
- lundra answered none of 40 pings through the Frankfurt relay: an honest finding, not a smoothed one.
- The edge-to-origin latency on the public path is not measured yet; the simulator is illustrative until I5182 records distributions.

### Measured round trips

The chart reads the recorded file `data/measurements-2026-12-13.json`: 40 runs of `tailscale ping` from the owner's laptop on the home LAN to each fleet node. It measures the tailnet layer, WireGuard included, and reports the path each answer took.

*Model: Measured round trips on the home tailnet.* **proton answers in a median of 8 ms**, directly over the LAN; lundra answered none of 40 pings through the relay that day. Each dot is one ping.

### Reading the numbers

The three nodes that answered did so directly, over the LAN, with medians between 8 and 15 ms. The spread is wider than the medians suggest: jetson-tx2 peaked at 102 ms and rpi4 at 85 ms, the small boards answering slowly when busy. These are LAN round trips through WireGuard, measured from inside the house; they say how quickly the overlay answers at home and nothing about the internet path an edge would use.

lundra answered none of its 40 pings while its path showed the Frankfurt relay. Minutes later the same node appeared direct on the LAN and answered in 8 ms. The relay label named a path that carried nothing, which is why the paper reports what was measured rather than what a status line claimed.

### How to reproduce it

1. On a machine of the tailnet, run `tailscale ping --c 40 --until-direct=false proton` and the same for each node.
2. Run `tailscale netcheck` for UDP, the mapping behaviour and the latency to every relay region.
3. Record the output with the time and the command in a file like `data/measurements-2026-12-13.json`, leaving out the public address.
4. Rebuild the paper; the chart and the table read the file.

### The end-to-end harness

*Figure (evaluation).* Real HTTP through serve --edge to a stub origin; an assertion reads the origin's own log, because a 401 alone does not prove nothing was forwarded.

> A test client sends anonymous, valid and spoofed requests to serve --edge, which forwards authenticated ones to two stub origins and refuses the rest; the assertions read both the answers and the origins' logs.

| Property | Test | Pass condition |
| --- | --- | --- |
| Deny by default | Anonymous request to a sensitive operation | Refused, and the origin's correlated log shows no matching request |
| Forward when authenticated | Request with a valid token | Reaches the stub origin |
| Header hygiene | Spoofed X-Forwarded-For | The origin sees the edge's value |
| Token without the right | Valid token, missing capability | Refused over REST, MCP and executions |
| Lost answer | Mutation ran, response lost | No second execution; unknown_outcome |
| New internal capability | Added without an exposure policy | Not published |

### A latency model, marked as one

One round-trip time does not determine an HTTP p95 (review 1, §9). The model below adds the five legs of a public request so a reader can see which one dominates when the edge's region moves away from home, or when the tunnel is relayed. Only the tailnet leg rests on a measurement; the rest are stated assumptions.

*Model: Latency model of a public request.* An illustrative model, not a measurement: only the tailnet leg rests on a recorded round trip; the other legs are stated assumptions until I5182 records distributions.

### What was not measured

- The public path: client to edge, edge to origin and back. No edge runs yet; I5182 owes these distributions, cold and warm, direct and relayed.
- Throughput and the cost of large responses through userspace networking.
- Behaviour under load, and the time a health check needs to notice a dead origin.
- Any network but the owner's home LAN on one day.

Sources: `data/measurements-2026-12-13.json`, `tailscale ping --c 40`, `tailscale netcheck`, `I5182`, `review 1 §9`.

## 9. Resilient ingress: onion services, clustering and DNS

*How a self-hosted service stays reachable when a machine, a path or a site fails: the techniques, what each needs, and how fast each recovers.*

- Every technique here is a legitimate availability tool for one's own infrastructure; each has costs.
- DNS-based methods recover within a TTL at best; anycast within BGP convergence; connection-level methods within a request.
- Several origins help only when they are interchangeable for the request in hand.
- None of these is deployed today, and nothing is exposed until the acceptance matrix holds.

> **Status.** None of the techniques in this chapter is deployed. The hosted edge stays at zero replicas, and nothing is exposed, until the acceptance set of review 1 §11 holds with evidence from the gate lifecycle. This chapter is a reference for choosing later, not a description of what runs.

### Three questions

Resilient ingress is three separate problems that are easy to blur. First: how does traffic reach a machine that has no public address? Second: when there are several machines, which one gets a given request, and what happens when it fails? Third: how quickly do clients learn that something changed? Each technique below answers one of these, and its limits come from the others.

### Reaching a home machine at all

A home server behind NAT can be reached without a port forward only if it dials out first. This design uses an overlay: the tailnet joins the edge and proton, with DERP as the fallback. An onion service achieves the same through the Tor network, at a large cost in latency, and is a fit for a private administration path. Whatever the path, review 1 (P0-4) applies: each public entry must meet the same authorization at the origin.

### Several origins

Clustering keeps a service alive when a machine dies, but only if the state is placed so that another member can serve. Load- and latency-aware routing picks the best member for each request, and draining takes one out without breaking its requests. All three assume interchangeable members. Majordomus servers are not, which is why the first release has one origin and why the Majordomus mesh coordinates machines rather than balancing them.

### Telling clients where to go

DNS round robin spreads clients with no health awareness. Health-checked failover removes failed targets, and rapid DNS record rotation serves a rotating subset of a healthy pool under a short TTL; both are bounded by resolver caches. Anycast moves traffic by routing instead, within BGP convergence, and needs a provider for a home lab. QUIC adds resilience inside one connection, surviving a change of client address.

### Try it

The model below runs a pool of origins behind one name. Pick round robin, health-checked failover, rotation or anycast, set the TTL, then kill an origin and watch the share of failed requests over time. The curves are a model with stated assumptions, not a measurement.

*Model: DNS resilience simulator.* A model: an origin dies at 60 s; the curves show what share of requests still go to it under each strategy. A shorter TTL heals faster and costs more DNS queries.

### Compared

| Technique | Needs | Failover time | Fits a home lab |
| --- | --- | --- | --- |
| Onion service | Tor on the origin; Tor-capable clients | None built in; a restarted service is reachable again once its descriptor is republished | Yes, for a private admin path |
| Overlay (tailnet) | A client on every machine; a coordination plane | Automatic switch between direct and relayed paths | Yes; this design's backbone |
| Clustering | Three or more members, or a witness; placed state | Detection plus promotion, typically seconds | Only for interchangeable services |
| Load- and latency-aware routing | Interchangeable upstreams; fresh signals | The next request | Only with several equal origins |
| Draining | Readiness checks; reconnecting clients | Planned: no failed requests if the grace period suffices | Yes; needed for any redeploy |
| DNS round robin | Several public addresses | Until the record is removed and caches expire; clients may try the next address | Rarely; the origin has no public address |
| Health-checked DNS failover | An authoritative zone with health checks | Check interval times threshold, plus the TTL | Yes, with a managed DNS provider |
| Rapid DNS record rotation | An authoritative zone you control; a health-checked pool | About one TTL after removal, longer where resolvers clamp | Yes, with several public entries |
| Anycast | Address space and an AS, or a provider | BGP convergence, seconds to minutes | Only through a provider |
| QUIC and HTTP/3 | UDP end to end; a TCP fallback | Survives a client address change in place | Not needed; the platform ends TLS |
| Service mesh | A proxy per service; a control plane | Per request: retries and outlier ejection | Usually more machinery than problem |

### A note on reputation

Some of these techniques have a dual-use reputation: onion services are associated with hidden hosting, and very short DNS TTLs over changing addresses with abusive hosting. Used on infrastructure one owns, under one's own names and with the platforms' terms respected, they are ordinary availability engineering. This paper documents them for that purpose and deploys none of them.

*Figure (rotationPool).* Rotation from a healthy pool: the checker decides who is in the pool, the zone draws a subset per answer, and the TTL bounds how long a resolver keeps an old answer.

> A health checker keeps a pool of origins that pass their probes. The authoritative zone draws a subset from the pool for each answer, with a short TTL. A client asks its resolver; the resolver asks the zone again once per TTL and returns the current subset to the client.

Sources: `RFC 1794`, `RFC 8305`, `RFC 2181 §8`, `RFC 8767`, `RFC 4786`, `RFC 7094`, `RFC 9000`, `spec.torproject.org/rend-spec`, `review 1 P0-2, P0-4, §11`, `docs/EDGE.md`.

## 10. Computation without an origin: algoglyph WebMCP

*algoglyph is the owner's other MCP server, and it needs no home origin at all. Its tools are Rust compiled to WebAssembly and run in the visitor's browser or in a local process; GitHub Pages only delivers the files. This chapter explains how, and sets out what the edge would and would not add to it.*

- algoglyph is static: GitHub Pages serves files, and every computation runs in the browser or a local process.
- One Rust function answers MCP on four paths: WebMCP in the page, the service worker, a Node host over stdio and the native binary.
- Tests compare every path with the native server, byte for byte, in CI and on production.
- Review 1: "AlgoGlyph is static + local WASM and must not depend on the home origin".
- The edge adds nothing to its computation; it could later front private data, under the same exposure policy.

### A server that is not a server

algoglyph is a gallery of algorithms and physical systems, 447 live plates at the time of writing, drawn live in the browser. Its computations are also tools an agent can call: 52 of them, derived from one capability registry in Rust. Yet nothing about it runs on a server the owner operates. The site is a set of static files on GitHub Pages, and the computation is two WebAssembly modules the page loads.

That makes it the natural control case for this paper. Majordomus needs a home origin because its state lives in a repository on a machine. algoglyph's state is the input of one call.

### One server, four ways in

The native MCP server is one Rust function, `algoglyph_runtime::mcp::reply`, which answers one stdio line with one line. The lab module is the same registry compiled to wasm, and `src/core/capability-host.ts` wraps it with no protocol code of its own. Every path below runs that one function, so names, schemas, results and refusals are identical bytes.

| Path | Who calls it | What answers |
| --- | --- | --- |
| WebMCP in the page | An agent in Chrome with WebMCP | The lab module in a Web Worker |
| POST mcp on the site | A page the service worker controls | The lab module in the service worker |
| stdio, installed host | Claude Code on the owner's machine | The lab module in Node |
| Native binary | Any local MCP client | algoglyph capabilities mcp |

### The WebMCP path

WebMCP is Chrome's proposed API for pages that offer tools to agents. When the browser exposes `document.modelContext`, the page imports its WebMCP module and calls `registerTool` once per entry of the native `tools/list`, with an `execute` function that hands the input, unvalidated, to a Web Worker. The worker runs the lab module and returns the native result; the kernel does the validation, on the path every interface shares.

Visitors whose browser lacks the API load none of this. Today that is most of them: the origin trial token in `config/webmcp.yaml` is still empty.

*Figure (algoglyph-webmcp).* Computation without an origin: every path ends in the same lab module, in the browser or a local process. No arrow leaves the machine the agent runs on.

> A browser agent calls a tool the page registered on document.modelContext. The page passes the input to a Web Worker, which runs the lab module, the native MCP server compiled to WebAssembly, and the result travels back to the agent. The same lab module answers POST mcp in the service worker and, outside the browser, the Node host that Claude Code starts over stdio, so all paths return the same bytes.

### Why it needs no origin

Follow a call to the end. The agent runs in the browser; the page, worker and module run in the same browser; the result returns to the agent. GitHub Pages took part only when the files were first fetched, and the service worker caches them for offline use. The README states the consequence: nothing leaves the browser, and a client outside the browser uses the install line, which runs the same module in Node.

So the home origin can be down, slow or unreachable with no effect on any algoglyph tool. That independence is a property worth keeping, and review 1 makes it a requirement.

> Review 1, section 10: "AlgoGlyph is static + local WASM and must not depend on the home origin". This paper adopts it as a design constraint: no algoglyph tool may need the edge or the home origin to answer.

### What the edge would and would not add

The edge would add nothing to the computation. A call answered in the visitor's browser would only get slower and more fragile through a PaaS hop and a home server. Nor would the edge make algoglyph reachable by clients outside the browser: the install line already does that, locally, with every file checked against its SHA-256.

What it could add, later and optionally, is an authenticated route from algoglyph to something that genuinely lives at home: a private dataset or a Majordomus capability. Such a route would be one more published surface, admitted only by the exposure policy and the gate, and no plate would stop working if it failed.

| Concern | With the edge | Without it |
| --- | --- | --- |
| Tool computation | No change; must not route through it | In the browser or a local process |
| Delivery of the site | Not involved | GitHub Pages |
| Clients outside the browser | Not needed | Install line, local Node host |
| Private data, later | Possible, behind gate and policy | Not available |

### How it is proved

1. `algoglyph/test/webmcp.test.ts` (vitest) loads the lab module in Node and checks that the registered tools are the manifest's and that the reference requests return their committed fixtures.
2. `algoglyph/scripts/webmcp-check.mjs` drives Chromium with `--enable-features=WebMCP` through Playwright on the built site in CI, and requires every example of every tool to return the native server's text byte for byte.
3. The same script runs against production after every deploy, from the Verify production job.
4. `algoglyph/scripts/mcp-proof.mjs` checks the stdio server with the official MCP SDK against an independent oracle.

Majordomus does not yet list algoglyph's tools. Its architecture notes record the integration as blocked on Majordomus 1.5.0, which cannot register a repository's executable capability. That is a gap in Majordomus, not a dependency of algoglyph on it.

Sources: `algoglyph/README.md:32-152`, `algoglyph/docs/ARCHITECTURE.md:9-41`, `algoglyph/docs/ARCHITECTURE.md:270-300`, `algoglyph/docs/ARCHITECTURE.md:456-535`, `algoglyph/.ai/repo/adrs/0016-webmcp-the-page-is-an-mcp-server-for-browser-agents.md`, `MJ-TR-0257 review 1, section 10`.

## 11. Review 1 and the response

*The network foundation was accepted; the secure public entry was returned for completion, and every finding became an issue.*

- Four decisions were kept: a small public entry with compute at home, an off-the-shelf overlay, a declared deployment with drift checks, and narrow exposure until proven.
- The central gap: binding the caller, the permission for one capability, the right runtime and evidence of the deployed configuration.
- Every P0 and P1 finding is carried by an issue of the milestone, I5174 to I5182.

### The verdict

An independent review on 2026-12-13, read against the snapshot `3332d7b`, found the topology sound and several properties stated as if they were proven. Its required boundary is drawn below: every entry, the edge, a tailnet client and any other public entry, reaches the same authorization on the origin. The owner's own review of the earlier ADR 0256 reached the same findings independently (chapter 12).

*Figure (responsibility).* The required boundary, a target and not the current deployment: one authorization decision on the origin for every entry.

> Three entries, the public edge, a tailnet client and any other public entry, all reach the same authorization on the origin, which either runs the capability on the named runtime or refuses.

### The findings

The review graded its findings by priority. A P0 finding blocks any public launch; a P1 finding blocks calling the design finished. None of them disputed the topology. They disputed the claims made about it: that a token checked at the edge means something at the origin, that a retry is harmless, that a discovered service may be exposed, and that an issue number is evidence of a deployed configuration.

- **P0: authorization context**: A bearer checked at the edge has no defined meaning at the origin yet; one decision for REST, MCP and executions.
- **P0: the owning runtime**: Weighted fleet routing can double a mutation; one origin first, and no blind retry.
- **P0: exposure policy**: Discovery must not grant public permission; a missing decision is a denial.
- **P0: every entry, a captured edge**: Another public entry bypasses the edge, grants add up, and the edge itself may be compromised.
- **P1: restartable identity**: A single-use key does not survive the second boot.
- **P1: real clients, real evidence**: WebSocket, SSE and MCP revisions; an issue id is not evidence of a deployment.

### The acceptance set before any public launch

| Scenario | Required result |
| --- | --- |
| Anonymous request to a sensitive operation | Refused; no matching request at the origin |
| Valid token without the right | Refused over REST, MCP and the execution wrapper |
| New internal capability | Not published without an exposure policy |
| Alternative entry | Same protection, or the path is off |
| Edge probes other internal services | The effective policy refuses |
| Restart without local state | Controlled join, or fail closed |
| Node revoked | Access demonstrably ends |
| Mutation ran, answer lost | No second execution |
| Wrong repository or runtime | Never used as a substitute |
| Cockpit and /events on the public domain | Working stream, origin check kept |
| Slow client, forced relay | Defined behaviour within bounded resources |
| Artifact or policy changes | The evidence is judged again |

> **First milestone.** An authorized person or agent on the internet safely calls a named capability on a named runtime; an unauthorized request executes nothing; an outage never doubles a mutation; the deployed artifact and its rules have reproducible evidence.

### What was kept

- **A small public entry**: The slug stays small and stateless; compute and data stay at home.
- **An off-the-shelf overlay**: The tailnet carries the tunnel; nothing new is built for NAT traversal.
- **A declared deployment**: The edge is generated from the deployment object and checked for drift.
- **Narrow until proven**: Nothing is exposed until the acceptance set holds with evidence.

Sources: `.ai/repo/papers/mj-tr-0257-review-1.md`.

## 12. The owner's review of ADR 0256

*The owner accepted the network foundation and returned the secure public entry for rework. Every finding became an issue, and the review is enforced doctrine on the authorization milestone.*

- Central gap: binding the caller's identity, the permission for one capability, the right runtime and proof of the deployed configuration.
- Four blocking findings (P0) and three more (P1), each mapped to an issue from I5174 to I5182.
- The §9 corrections withdrew five claims; §10 requires the relation to ADRs 0202, 0204 and 0251 to be explicit.
- The §11 acceptance set must hold before any public launch, with evidence from the gate lifecycle.

### The verdict

The owner's review was written against the snapshot `3332d7b`, when this design still carried the number 0256. It accepts the network foundation: a small public entry, compute at home, an off-the-shelf overlay, a declared deployment with drift checks. It returns the secure public entry for rework, because several properties were asserted as if proven. The central gap is a binding: **caller identity, permission for a capability, the correct runtime, and proof of the configuration actually deployed**.

It reached the same findings as review 1 independently, and adds a rule of its own: it is the owner's word and is applied as enforced doctrine on the authorization milestone.

### Blocking findings (P0)

- **P0-1: a bearer means nothing at the origin**: A verified context reaches the shared executor; one capability, one decision over REST, MCP and executions.start. Carried by I5177.
- **P0-2: weighted fleet routing**: Backends are not interchangeable; one origin first, balance only proven reads, and a truthful 503 or unknown_outcome. Carried by I5174.
- **P0-3: discovery is not publication**: visibility: public is presentation; an explicit policy decides, a missing decision denies, matchers are pinned. Carried by I5178.
- **P0-4: not a single auth point**: Another entry bypasses the edge; grants add up; signed mesh is authentication; state the blast radius. Carried by I5175.

### Further findings (P1)

- **P1-5: survive the second start**: Restart without state, replica overlap, per-instance identity, real node removal, a declared outage window. Carried by I5179.
- **P1-6: serve the real clients**: TLS ends at the router; WebSocket with its Origin check, SSE, cancellation, draining, listed MCP revisions. Carried by I5180.
- **P1-7: an issue id is not evidence**: Dark, candidate, verified, published, withdrawn, each with digest and policy revision; consensus of AI advisors is design review only. Carried by I5181.

*Figure (gateLifecycle).* P1-7 as a lifecycle: each forward step needs evidence for the exact artifact and policy; a failed check or broken assumption withdraws the exposure.

> Dark: the artifact is built with local proof. Candidate: the same artifact runs on the real ingress with limited verification traffic. Verified: the acceptance set passes, positive and negative. Published: the allowed scope opens. From the candidate or the published state, a failed check or a broken assumption leads to Withdrawn. A changed artifact or policy starts again from Dark.

### The §9 corrections

- The first release is **an authenticated HTTP ingress to one origin**; balancing, DNS, subnet routing, exit nodes and masquerade were considered and deferred, each needing its own semantics and evidence (five functions, two shipped).
- "UDP, therefore punchable" is wrong; a relayed path is a supported mode (DERP).
- The slug runs the application and `tailscaled`, not one process; 256 MB is a hypothesis, and the YAML's region and resources are not read by generated files (the slug).
- A direct overlay does not remove the PaaS hop.
- One 61 ms round trip does not give an HTTP p95; cold and warm, direct and relayed, concurrency, streams, errors, throughput and memory must be measured (latency, I5182).

### The §10 cross-references

| ADR | What it decided | Relation to this design |
| --- | --- | --- |
| ADR 0202 | The mesh routes work to an identity, never an address | Backends are bound to service and runtime identity; the edge keeps the rule (I5174) |
| ADR 0204 | Tailnet first; public ingress by Cloudflare Tunnel with Access, gated by I3196 | The PaaS edge is an alternative; it neither supersedes nor amends 0204 until its first milestone is verified |
| ADR 0251 | A browser joins the mesh over WebRTC through a trusted hub (proposed) | The only browser direct path this design would use, under its own acceptance contract |

### The §11 acceptance set

Twelve scenarios must pass, each with evidence from the gate lifecycle, before any public launch. The owner's standing order keeps the hosted hub at zero replicas until they do.

| Scenario | Required result |
| --- | --- |
| Anonymous request to a sensitive operation | Refused; no matching request at the origin |
| Valid token without the right | Refused over REST, MCP and the execution wrapper |
| New internal capability | Not published without an exposure policy |
| Alternative entry | Same protection, or the path is off |
| Edge probes other internal services | The effective policy refuses |
| Restart without local state | Controlled join, or fail closed |
| Node revoked | Access demonstrably ends |
| Mutation ran, answer lost | No second execution |
| Wrong repository or runtime | Never used as a substitute |
| Cockpit and /events on the public domain | Working stream, origin check kept |
| Slow client, forced relay | Defined behaviour within bounded resources |
| Artifact or policy changes | The evidence is judged again |

### From finding to issue

| Finding | Issue | What closes it |
| --- | --- | --- |
| P0-1 authorization context | I5177 | A limited client reads but cannot mutate through any projection |
| P0-2 owning runtime | I5174 | A lost answer never produces a second execution |
| P0-3 exposure policy | I5178 | An undeclared surface stays unreachable |
| P0-4 every entry, captured edge | I5175 | Negative probes fail; a second entry meets the same rule |
| P1-5 restartable identity | I5179 | A stateless restart joins under control or fails closed |
| P1-6 real clients | I5180 | The Cockpit streams through the edge in a real browser |
| P1-7 evidence of deployment | I5181 | The matrix runs against the candidate with digest and policy revision |
| §9 measurement and cost | I5182 | Distributions, memory and cost recorded from the real slug |

> **Scope of the first release, in the review's words.** One origin, explicit permissions, real MCP and Cockpit traffic, a restartable identity and a verified deployment. DNS, NAT, general fleet balancing and the browser direct path are separate, later contracts.

Sources: `owner's review of ADR 0256 (2026-12-13, against 3332d7b)`, `review 1, "Disposition"`, `ADR 0257 "Review 1"`, `I5174`, `I5175`, `I5177`, `I5178`, `I5179`, `I5180`, `I5181`, `I5182`.

## 13. Limitations and future work

*Built is not done: done is on the trunk, served and verified from another host.*

- The edge is a single point of failure for the public path only; the owner's devices reach the fleet directly.
- A distant edge region pays a long edge-to-origin leg; a direct client-to-origin path is deferred.
- DNS, NAT and fleet balancing are separate contracts, staged after the first release.

*Figure (limits).* The edge is a single point for the public path only; owner devices never need it.

> A public client depends on the edge, which is a single point for the public path only; the owner's devices reach proton directly over the tailnet and never need the edge.

### What is not solved

- **Single point of failure**: The edge is stateless and owner clients bypass it. A second public entry is not a fallback unless it enforces the same authorization.
- **Distance**: A far edge region pays a long leg on every request; a direct browser path (ADR 0251) is deferred.
- **Considered, deferred**: The first release is an authenticated ingress to one origin. Balancing, split DNS and a NAT gateway were considered and deferred, each to its own contract.
- **Owed in production**: Done means on master, deployed and verified from an external host, with evidence for the exact artifact.

### Future work

### Threats to validity

- **One vantage point.** Every round trip was measured from one laptop on the home LAN, on one morning. A different hour, a busy NAS or another client would give other numbers.
- **A model is not a measurement.** The latency and DNS models state their assumptions; they show which leg dominates, not how fast the system is.
- **The record disagrees with itself.** Several decisions the paper relies on are still `proposed` while the manuals describe them as in force (chapter 4). The paper cites both and says which it follows.
- **Nothing public runs.** Every claim about the edge describes a design and its tests, not a deployment.

### What would change the design

If the platform allowed a TUN device, the userspace SOCKS5 hop would go. If the home NAT became endpoint-independent, most roaming clients would reach proton directly and the relay would become rare. If measured distributions showed the edge-to-origin leg dominating, a direct client-to-origin path (ADR 0251) would move from deferred to next. Each of these is a measurement away, and the paper will say so when it is taken.

Measured distributions for every leg (I5182), cold and warm, direct and relayed; the restartable identity (I5179); the authorization context (I5177); and the resilient-ingress options of chapter 9, each only when its own evidence exists.

Sources: `ADR 0257 Consequences`, `review 1 §9, §11`, `ADR 0251`.

## Glossary

### Networking

#### NAT

*A NAT lets many private machines share one public address by rewriting their outbound packets and remembering each rewrite. It is the reason nothing at home can be dialed from the internet, and the reason every path in this paper starts with a machine dialing out.*

- A NAT creates a mapping only when an inside host sends first; an unsolicited inbound packet has no mapping and is dropped.
- RFC 4787 classifies NATs by how they map (endpoint-independent or dependent) and how they filter; the class decides whether hole punching can work.
- The home router measured on 2026-12-13 maps by destination: tailscale netcheck reports MappingVariesByDestIP true, the "hard" kind.
- Majordomus implements no NAT traversal of its own; it rides on transports that already solve it (ADR 0202).

**What it is.** Network address translation, in the form almost every home router runs, is what RFC 3022 calls NAPT: network address and port translation. The machines on the LAN hold private addresses (here 192.168.100.0/24), and the router holds one public address from the provider. When a LAN machine opens a flow, the router replaces the private source address and port with its own public address and a port it chooses, and records the pair in a table.

The reply comes back to that public port, the router finds the entry, rewrites the destination back to the private host, and delivers it. Nothing else about the packet changes.

**How it behaves.** RFC 4787 describes two independent behaviours. **Mapping**: an endpoint-independent NAT reuses the same public port for a given inside socket whatever the destination; an address- or port-dependent NAT allocates a new public port per destination. **Filtering**: the NAT may accept inbound packets on a mapping from anyone, only from the address it sent to, or only from that exact address and port.

The RFC requires endpoint-independent mapping (REQ-1) and an idle UDP timeout of at least two minutes, five recommended (REQ-5). Many consumer routers meet neither.

**In this design.** NAT appears three times. The home router translates the LAN to its one public address, so proton has no inbound path. The PaaS platform puts the slug behind its own router, which passes HTTP in and lets the slug dial out. And proton itself runs a small NAT of its own, proton-nat.service, for the NAS subnet behind its second port.

The first two are why both ends of the edge must dial out to meet. The third is a deliberate translation that makes the NAS answer machines it would otherwise ignore.

**What was measured.** On 2026-12-13 `tailscale netcheck` on a laptop on the home LAN reported UDP open, no port-mapping protocol (UPnP, NAT-PMP or PCP) offered by the router, and `MappingVariesByDestIP: true`. The last field means two STUN servers saw two different public ports for the same socket: the home NAT maps per destination.

In Tailscale's vocabulary that is a "hard" NAT. A direct path to a roaming device is still likely when the other side's NAT is endpoint-independent; when both are hard, traffic usually stays on the DERP relay.

**Pitfalls.** - Reading NAT as a firewall. It drops unsolicited packets as a side effect of having no mapping, not as a policy; a port forward or UPnP opens it silently.
- Port forwarding on the home router was rejected for this lab (ADR 0204): it would put a listener on the public address.
- Idle mappings expire. A tunnel that sends nothing for a few minutes loses its path; WireGuard's optional keepalive exists for this.
- Carrier-grade NAT can sit in front of the home router, which makes two layers of translation.

**Evidence.** Run `tailscale netcheck` on any tailnet machine. The lines to read are `UDP`, `MappingVariesByDestIP` and `PortMapping`. The result of 2026-12-13 is stored in `data/measurements-2026-12-13.json`; the public address it printed is deliberately not reproduced here.

Sources: `RFC 3022`, `RFC 4787 (REQ-1, REQ-5, REQ-8)`, `tailscale netcheck, 2026-12-13`, `data/measurements-2026-12-13.json`, `ADR 0202`, `ADR 0204:47`, `Tailscale, How NAT traversal works`.

#### STUN

*STUN is a small request-and-response protocol with which a host behind a NAT asks a server on the internet what address and port its packet arrived from. It does not traverse anything by itself; it gives the traversal machinery its first fact.*

- A STUN Binding request goes out; the response carries the source address the server saw, the "server-reflexive" address.
- Asking two servers and comparing the answers reveals whether the NAT maps per destination.
- Tailscale runs STUN on its DERP servers; the Gigalixir hub cannot, because its router passes no UDP (ADR 0251).

**What it is.** Session Traversal Utilities for NAT, specified in RFC 8489, is a tool used by other protocols rather than a traversal solution. Its core is one method, Binding. A client sends a Binding request over UDP (port 3478 by default) and the server answers with the transport address it observed as the request's source.

The answer travels in the XOR-MAPPED-ADDRESS attribute: the address is XORed with a constant so that a helpful middlebox cannot spot an IP address in the payload and rewrite it.

**How it works.** The host sends from the same socket it will later use for real traffic. Its NAT creates a mapping, and the STUN server reports the public side of that mapping. The host now knows a candidate address at which the outside world might reach it.

Whether that address is reachable by anyone else depends on the NAT's filtering, and whether it is the same for every destination depends on its mapping. A second Binding to a second server answers the mapping question; this is exactly what `tailscale netcheck` does to print `MappingVariesByDestIP`.

**In this design.** Nothing in Majordomus speaks STUN. The tailnet does: every Tailscale client asks the DERP servers' STUN endpoints for its mappings and reports them to the coordination server, which hands them to peers. The edge in ADR 0257 inherits this without new code.

ADR 0251, the proposal for a browser to join the mesh over WebRTC, takes STUN and TURN from Cloudflare Realtime, because the Gigalixir hub only takes HTTP and WebSockets and has no UDP to answer a Binding on.

**Pitfalls.** - A reflexive address from one server is a guess for every other destination when the NAT maps per destination, as the home router here does.
- STUN says nothing about filtering; a mapped address may still drop everyone but the STUN server.
- Firewalls that block UDP 3478 make the host fall back to relays without an error.

**Evidence.** `tailscale netcheck` runs the probes and prints the latency to each DERP region it reached over STUN; on 2026-12-13 Frankfurt answered first at 27.2 ms. The raw report is in the measurement file.

Sources: `RFC 8489`, `RFC 4787`, `ADR 0251:40-44`, `Tailscale, How NAT traversal works`, `tailscale netcheck, 2026-12-13`.

#### ICE

*Interactive Connectivity Establishment is the procedure two peers follow to find a working path through whatever NATs separate them: gather every address that might work, exchange the lists, test the pairs, and keep the best pair that answers.*

- Candidates come in four kinds: host, server-reflexive (from STUN), peer-reflexive (learned during checks) and relayed (from TURN).
- Connectivity checks are STUN Binding requests sent on every candidate pair, so the checks themselves punch the holes.
- Majordomus never re-implements ICE (ADR 0202); a browser path would use the browser's own ICE (ADR 0251).

**What it is.** RFC 8445 defines ICE as a framework on top of STUN and TURN. It does not assume anything about the NATs on the path. Instead it treats each possible address as a hypothesis and tests all of them in an order both sides agree on.

It came from voice and video calls, where two endpoints behind unknown networks must find each other in a second or two. WebRTC in every browser runs it.

**How it works.** - **Gather.** Each agent lists its host addresses, asks a STUN server for its reflexive address, and may allocate a relayed address on a TURN server.
- **Exchange.** The lists travel over a separate signalling channel, which ICE does not define.
- **Check.** Each side pairs its candidates with the other's, orders the pairs by a priority formula, and sends STUN Binding requests on each pair. Outbound checks create the NAT mappings that let the other side's checks in.
- **Nominate.** The controlling agent picks a pair that succeeded, preferring direct over relayed.

**In this design.** The tailnet does something ICE-like without being ICE. Tailscale's clients gather endpoints, publish them through the coordination server, and probe pairs with their own small "disco" messages, sent directly and over DERP. The idea is the same: try everything, keep what answers, upgrade from relay to direct when a direct pair starts working.

ADR 0202 states Majordomus's position: select among proven transports, start relay-first and upgrade, and never re-implement ICE. ADR 0251 would let a browser join through WebRTC, which brings the browser's own ICE with it.

**Pitfalls.** - ICE needs a signalling channel it does not provide. In ADR 0251 that is the hub's WebSocket.
- A pair that worked can stop working when a NAT mapping expires or a laptop changes networks; ICE restarts and consent checks exist for this.
- Writing one's own ICE is how projects lose months; ADR 0202 rejects it explicitly.

**Evidence.** For the tailnet's equivalent, `tailscale ping proton` prints whether each answer came "via DERP" or via a direct address, and `tailscale status` shows the path each peer settled on. For WebRTC, a browser's `chrome://webrtc-internals` page lists the candidate pairs and the nominated one.

Sources: `RFC 8445`, `RFC 8489`, `RFC 8656`, `ADR 0202:51,56`, `ADR 0251:53-63`, `Tailscale, How NAT traversal works`.

#### TURN

*TURN is the standard way to relay traffic between two peers that cannot reach each other directly: one peer rents an address on a relay server, and everything flows through it. It always works where the relay is reachable, and it always costs a detour.*

- A client sends an Allocate request and receives a relayed transport address on the server, valid for ten minutes unless refreshed.
- The relay forwards only to peers the client has granted a permission, and requires credentials, because it spends real bandwidth.
- The tailnet uses DERP, not TURN; TURN appears here only in ADR 0251's browser path, from Cloudflare Realtime.

**What it is.** Traversal Using Relays around NAT, RFC 8656, extends STUN with methods that turn a server into a relay. It is the last candidate type ICE tries, because it is the most expensive: every byte of the session passes through a machine someone has to pay for.

TURN is necessary because some NAT combinations defeat hole punching completely, for example two endpoint-dependent NATs with strict filtering.

**How it works.** - **Allocate.** The client authenticates with a long-term or short-lived credential and receives a relayed address on the server. The allocation lives 600 seconds by default and is kept alive by Refresh.
- **Permission.** CreatePermission names the peer addresses allowed to send to the relayed address; a permission lasts 300 seconds.
- **Data.** The client wraps data in Send indications, or binds a channel number (ChannelBind) to cut the per-packet header to four bytes.

**TURN and DERP.** Both are relays of last resort, but they differ in what they carry. TURN relays UDP or TCP between transport addresses and knows nothing about the payload. DERP relays already-encrypted WireGuard packets addressed by the recipient's public key, and runs over HTTPS on TCP 443, so it passes networks that block UDP.

The tailnet in this lab uses DERP only. No TURN server runs at home or on the edge.

**In this design.** TURN appears only in the proposed ADR 0251, where a browser joins the mesh through a WebRTC data channel. The Gigalixir hub cannot be a TURN server because its router passes no UDP, so the ADR takes STUN and TURN from Cloudflare Realtime, with each TURN credential minted short-lived by a node or hub that holds the account's key.

That keeps the credential out of the browser for longer than one session and lets the mesh account for the bytes the relay carries.

**Pitfalls.** - A TURN server with static, reusable credentials is an open relay for whoever reads them.
- Relay bandwidth is billed; ADR 0251 notes the bytes are carried on the Cloudflare account.
- Relaying through a far region adds two long legs; a relay should be near both peers.

Sources: `RFC 8656`, `RFC 8445`, `ADR 0251:40-41,44,58-63,75,86`, `Tailscale, DERP servers`.

#### Hole punching

*Hole punching opens a direct path between two hosts that are both behind NATs, with no port forwarding: each sends to the other at about the same time, so each NAT sees the other's packet as a reply to something it just let out.*

- It needs a third party both sides can reach, to tell each the other's public address and to time the attempt.
- It works reliably when at least one NAT maps independently of the destination; two destination-dependent NATs usually defeat it.
- UDP makes punching possible, never guaranteed; a relayed path is a normal outcome, not an error.

**What it is.** RFC 5128 surveys the techniques peers use to talk across NATs, and UDP hole punching is the one that made peer-to-peer practical. It uses only the NAT's ordinary behaviour: a mapping, once created by an outbound packet, admits replies. If both sides create mappings toward each other, both sets of replies get in.

The "hole" is just a NAT table entry. Nothing is broken or bypassed, and the entry disappears when traffic stops.

**How it works.** - Both hosts learn their public mappings from STUN and publish them through a coordinator.
- The coordinator tells each host the other's mapping.
- Both send UDP to the other's public address. The first packets may be dropped by the far NAT, but each one creates a mapping on the near NAT.
- Once both mappings exist, packets in both directions match them and pass. The path is direct.

With a destination-dependent NAT on one side, the port the other side learned from STUN is wrong for this destination. The direct path can still form, because the easy side learns the hard side's real port from its first arriving packet.

**In this design.** The tailnet punches holes for every pair of machines, with Tailscale's coordination server as the coordinator and DERP as both the side channel and the fallback. Inside the home LAN no punching is needed at all: peers find each other's LAN addresses, and `tailscale status` shows every home node "direct" on 192.168.100.x:41641.

Punching matters for traffic that crosses the home router: a laptop on the road, and later the PaaS edge. Because the home NAT maps per destination, success depends on the remote side being easier.

**Pitfalls.** - Assuming UDP means a direct path. Review 1 of this paper withdrew exactly that claim.
- Corporate and hotel networks often block outbound UDP, which leaves only the relay.
- A punched path dies with its mapping; keepalives hold it open, at a small cost in traffic.
- Two destination-dependent NATs need port guessing (Tailscale's article describes a birthday-paradox search), which may not finish in useful time.

**Evidence.** `tailscale ping --c 10 proton` prints each pong with the path it took: "via DERP(fra)" while only the relay works, then "via 192.168.100.117:41641" or a public address once a direct path forms. Run it from outside the home network to see punching through the home router; from inside, the LAN path wins.

Sources: `RFC 5128, section 3`, `RFC 4787`, `Tailscale, How NAT traversal works`, `tailscale status, 2026-12-13`, `ADR 0257, Review 1`.

#### WireGuard

*WireGuard is a small layer-3 tunnel that carries IP packets inside authenticated, encrypted UDP datagrams between peers identified by public keys. Every byte between the machines of this lab, and later between the edge and proton, travels inside it.*

- A peer is its Curve25519 public key; the tunnel accepts a packet only if it decrypts under a known key.
- Cryptokey routing binds each key to the inner addresses it may use, so the source address of a decrypted packet is authenticated.
- Because it runs over UDP it can be hole-punched, and because it is silent to unauthenticated packets it shows no open port to a scanner.
- WireGuard does not distribute keys or find peers; the tailnet's coordination server does.

**What it is.** WireGuard was presented at NDSS 2017 as a tunnel small enough to audit: under 4,000 lines of kernel code at the time, against hundreds of thousands for IPsec or OpenVPN stacks. It makes few choices available. The cipher suite is fixed (Curve25519, ChaCha20-Poly1305, BLAKE2s), and there is no negotiation to downgrade.

To the operating system it looks like a network interface. Packets routed into it come out, encrypted, as UDP datagrams to the right peer.

**How it works.** Each interface has a key pair and a table of peers. A peer entry holds the peer's public key, its "allowed IPs" and, optionally, its current endpoint. Sending, WireGuard looks up the destination address among the allowed IPs to pick a peer; receiving, it decrypts with that peer's session key and drops the packet if the inner source is not among that peer's allowed IPs.

Sessions come from a one-round-trip handshake based on the Noise IK pattern and are re-keyed every two minutes. The endpoint updates to wherever the last authenticated packet came from, which is what lets a laptop roam.

**In this design.** The lab does not configure WireGuard by hand. Tailscale runs it on every machine, generates the keys, and fills each peer table from the coordination server. Tailscale's clients listen on UDP 41641, which is the port every direct path in `tailscale status` shows.

For the edge, ADR 0257 runs the same WireGuard in userspace on the PaaS slug, because the slug cannot create a kernel interface. The packets are the same; only the place the code runs changes.

**Pitfalls.** - WireGuard authenticates machines, not people or requests. A packet from the edge's key proves it came from the edge, not that its caller may call a capability; that is the authorization context's job.
- Overlapping allowed IPs between peers make routing ambiguous; Tailscale avoids this by giving every node its own /32.
- Without traffic, NAT mappings expire and the path must be re-established.

**Evidence.** `tailscale status` lists each peer with its path and byte counters; on 2026-12-13 it showed proton, jetson-tx2, rpi4 and lundra direct on the LAN at 192.168.100.x:41641. The peer keys behind those lines are not reproduced in this paper.

Sources: `WireGuard: Next Generation Kernel Network Tunnel, NDSS 2017`, `tailscale status, 2026-12-13`, `ADR 0257, Decision 1`, `docs/EDGE.md:60`.

#### Tailnet

*A tailnet is one Tailscale network: the set of machines that share a coordination server, an address space and an access policy, joined pairwise by WireGuard. In this lab it is the only way into the home network from outside, and the backbone the edge will use.*

- Every node gets a stable address from 100.64.0.0/10, the shared address space of RFC 6598, plus an IPv6 address; proton is 100.111.146.102 wherever it is.
- The coordination server distributes keys, endpoints and policy; packets never pass through it.
- Membership is not permission: the access policy decides what each node may reach, and its grants add up.
- Majordomus reads the tailnet as a discovery source, every 60 seconds, and still trusts only its own signed trust list.

**What it is.** Tailscale separates the control plane from the data plane. The control plane is a hosted coordination server: each node logs in, uploads its public key and the endpoints it discovered, and downloads a "netmap" of every peer it may talk to. The data plane is WireGuard between each pair of nodes, direct where hole punching works and through DERP where it does not.

The result behaves like one flat private network spread across homes, offices, phones and clouds.

**Addresses and names.** Tailnet IPv4 addresses come from 100.64.0.0/10, which RFC 6598 reserves for carrier-grade NAT and which is therefore unlikely to collide with a LAN; IPv6 addresses come from a unique-local prefix. An address belongs to the node, not to its network, so `ssh proton` works the same from the sofa and from a train.

MagicDNS adds names: each node's hostname resolves to its tailnet address on every other node.

**In this design.** The whole home fleet is on one tailnet: proton, lundra, jetson-tx2, rpi4 and the Macs. It is how a laptop away from home reaches proton today, and the backbone ADR 0257 chooses for the edge, which would join as a tagged node granted only proton's proxied port.

Majordomus uses the tailnet for discovery: when `tailscale.enabled` is on, the server reads `tailscale status --json` every 60 seconds and asks each online peer for a signed registration on ports 8791 and 8741. The trust list still decides what links.

**Operating it.** - `tailscale status`: every peer, online or not, with the path in use.
- `tailscale ping proton`: a round trip over the tunnel, naming the path.
- `tailscale netcheck`: UDP, NAT behaviour and DERP latencies from this machine.
- Routes and exit nodes a node advertises take effect only after approval in the admin console.

**Pitfalls.** - Treating membership as permission. Any node on the tailnet is inside the threat model (review 1).
- Grants are additive: a narrow rule for the edge does not override a broad one elsewhere, so the effective policy must be probed.
- The coordination server is a dependency for new connections and key changes, though existing paths survive its absence for a while.

**Evidence.** `tailscale status` on 2026-12-13 listed 18 nodes; besides the measuring laptop, six were active; the home lab's table is in the home-lab chapter. The Majordomus side is `majordomus mesh doctor`, which reports the Tailscale provider as running, stopped or failed.

Sources: `RFC 6598`, `docs/MESH.md:146-157`, `ADR 0234`, `ADR 0257, Decision 1`, `tailscale status, 2026-12-13`, `Tailscale, How NAT traversal works`, `Tailscale, MagicDNS`.

#### DERP

*DERP is Tailscale's relay: a fleet of servers that forward already-encrypted WireGuard packets between two nodes that have no direct path. It is the reason a tailnet connection almost always works, and the reason it is sometimes slower than it should be.*

- DERP servers relay packets addressed by the recipient's WireGuard public key; they cannot decrypt them, but they see who talks to whom and how much.
- They run over HTTPS on TCP 443, so a relayed path works even where UDP is blocked.
- Every node picks a home region by latency; from the home LAN on 2026-12-13 it was Frankfurt at 27.2 ms; 24 of the 27 listed regions answered.
- A path often starts relayed and upgrades to direct; staying relayed is a normal mode, not a fault.

**What it is.** Designated Encrypted Relay for Packets is a protocol and a server Tailscale runs in regions around the world. Each node keeps one long-lived TLS connection to its home DERP region. A packet for a peer with no direct path is sent over HTTPS to the DERP server of the peer's home region, which hands it down the peer's own connection.

DERP also carries the small "disco" messages with which two nodes discover and test direct paths, so it is the side channel of hole punching as well as its fallback.

**How it compares.** DERP plays the role TURN plays in ICE, with two differences that matter. It relays by public key rather than by transport address, so no allocation or permission step is needed. And it speaks HTTPS on port 443, which passes nearly every firewall that lets a browser out.

The cost is the detour. Both legs, node to relay and relay to node, add to every round trip, and a relay far from both nodes adds most.

**In this design.** Every home node lists "fra" as its relay region in `tailscale status --json`. Inside the LAN the relay is unused because direct LAN paths win. It matters for a laptop on the road behind a strict NAT, because the home router maps per destination, and for the PaaS edge, whose egress the platform controls.

Review 1 withdrew the claim that UDP makes a direct path certain. The edge design therefore treats a relayed path as normal, measures it (I5182), and bounds what the edge may reach by its grant, not by trust in the relay.

**A finding from 2026-12-13.** During the 40-ping measurement run, lundra's last known path was relay "fra" and all 40 pings timed out; `tailscale status` showed it offline, last seen five minutes earlier. A relay cannot deliver to a node that is not connected to it. A few minutes after the run ended lundra was back, direct on 192.168.100.10, answering in 8 ms.

The lesson is that "relay" in a status line can name a path that is not carrying anything. Read the ping, not the label.

**Pitfalls.** - Relays see metadata: which keys talk, when and how much.
- A relayed path through a distant region can add tens of milliseconds per leg; the latency model treats it as its own case.
- Throughput on DERP is limited; bulk transfers belong on a direct path.

**Evidence.** `tailscale netcheck` lists the latency to every region and names the nearest. `tailscale ping` prints "via DERP(fra)" for each relayed pong. Both outputs from 2026-12-13 are in `data/measurements-2026-12-13.json`.

Sources: `Tailscale, DERP servers`, `Tailscale, How NAT traversal works`, `tailscale netcheck, 2026-12-13`, `tailscale status --json, 2026-12-13`, `data/measurements-2026-12-13.json`, `ADR 0257, Review 1`.

#### Reverse tunnel

*A reverse tunnel lets a machine that cannot accept connections be reached anyway: it dials out to a relay point and holds the channel open, and the relay sends incoming requests back down that channel. The owner's order called it the "back shell"; ssh -R, cloudflared and the tailnet itself are all instances.*

- The direction of the TCP or UDP connection and the direction of the requests are decoupled: the origin connects out, the requests flow in.
- Because the origin only ever dials out, the home NAT never has to accept anything and no port is forwarded.
- ADR 0204 chose cloudflared, outbound only, as the public ingress for the home hub; ADR 0257 proposes the Gigalixir edge over the tailnet as an alternative.
- A tunnel delivers traffic from loopback, so the origin must not treat loopback as trusted.

**What it is.** An ordinary server listens and waits. A machine behind NAT cannot usefully listen, because no inbound packet reaches it. A reverse tunnel turns the problem around: the machine opens an outbound connection to something that is reachable, authenticates, and keeps the connection alive. That reachable thing then accepts public requests and pushes each one back through the open channel.

To the NAT it is one long outbound flow, which is the one thing a NAT always allows.

**Three instances.** - **ssh -R.** `ssh -R 8080:localhost:3000 host` asks the SSH server to listen on its port 8080 and forward each connection back through the SSH session to port 3000 on the client. The simplest back shell there is.
- **cloudflared.** Cloudflare Tunnel's daemon dials out to Cloudflare's edge and holds several connections; Cloudflare routes requests for a hostname down them. ADR 0204 notes it is outbound only, so a host behind NAT needs no forwarding.
- **The tailnet.** Each node dials out to the coordination server and to DERP and keeps those channels; any other node can then reach it, directly or relayed.

**In this design.** ADR 0257's "back shell plus mothership" is this pattern. proton dials out to the tailnet; the PaaS edge also dials out to the tailnet; the edge then forwards authenticated public requests to proton over the channel both ends hold. Neither box ever accepts an inbound connection from the internet.

ADR 0204, accepted on 2026-12-05, already chose a reverse tunnel for public ingress: cloudflared with Cloudflare Access in front. The first service published that way is the owner's private research tool on rpi4. ADR 0257 proposes the Gigalixir edge as an alternative and does not supersede 0204 until its first milestone is verified.

**Pitfalls.** - **The loopback trap.** cloudflared and `tailscale serve` connect to the origin from 127.0.0.1. ADR 0204 records that without I3196 an ingress-proxied caller would count as local and reopen the signing-oracle hole ADR 0126 closed. Majordomus's own server is not exposed through any ingress until then.
- The tunnel is a single path; when the daemon dies, the service disappears from outside.
- The relay point sees every request in clear unless the origin terminates TLS itself.

**Evidence.** On the origin, `ss -tnp` shows only outbound connections from the tunnel daemon and no public listener. From outside, a port scan of the home address finds nothing open, while the service answers through its public name.

Sources: `ADR 0204:42,47,64,66`, `ADR 0257, Decision 1`, `OpenSSH ssh(1), -R`, `Cloudflare Tunnel documentation`, `Tailscale, How NAT traversal works`.

#### Userspace networking

*Tailscale can run its whole network stack inside its own process instead of the kernel. Applications then reach the tailnet through a local SOCKS5 or HTTP proxy. This mode needs no TUN device and no special privilege, which is exactly what a PaaS container lacks.*

- Started with tailscaled --tun=userspace-networking; a TCP/IP stack in the process terminates tailnet connections.
- Outbound connections go through a local proxy port, SOCKS5 or HTTP, that the application must be told to use.
- It is the one fact that makes the edge possible on a Gigalixir slug, which has no TUN device and no CAP_NET_ADMIN.

**What it is.** A normal Tailscale install creates a kernel TUN interface: the operating system routes 100.x packets into it, and `tailscaled` encrypts them. Creating that interface needs the `CAP_NET_ADMIN` capability and the `/dev/net/tun` device. Containers on shared platforms usually have neither.

In userspace mode `tailscaled` embeds a TCP/IP stack (gVisor's netstack) and handles tailnet connections itself. The kernel never sees a 100.x address.

**How it works.** Inbound, peers' connections to the node arrive over WireGuard and are terminated by the in-process stack, which forwards them to local ports. Outbound is the hard part: an ordinary program's `connect()` goes to the kernel, which has no route to 100.x. So `tailscaled` offers a SOCKS5 server (`--socks5-server`) and an HTTP proxy (`--outbound-http-proxy-listen`) on localhost.

A program that dials through the proxy reaches any tailnet address, and the WireGuard UDP leaves the container as ordinary outbound traffic.

**In this design.** ADR 0257 runs userspace `tailscaled` beside the Majordomus server on the slug, joining with an ephemeral, tagged auth key. The edge's reverse proxy opens each upstream connection to proton through the local SOCKS5 port. docs/EDGE.md records that the generator will emit the bootstrap into the Procfile and buildpack hooks, so nobody edits them by hand.

Nothing at home runs in this mode: proton and the fleet use ordinary kernel interfaces.

**Pitfalls.** - A program that ignores the proxy settings silently fails to reach the tailnet.
- The in-process stack costs memory and CPU in a container that has about 256 MB; I5182 measures the whole runtime before that is trusted.
- The proxy port must listen on localhost only, or any process that can reach it rides the tailnet identity.
- An ephemeral node disappears when the container restarts; re-joining is its own contract (I5179).

**Evidence.** In a container without `/dev/net/tun`: start `tailscaled --tun=userspace-networking --socks5-server=localhost:1055`, join, then `curl --socks5-hostname localhost:1055 http://proton:8741/api/v1/health`. A direct `curl http://100.111.146.102:8741` without the proxy must fail.

Sources: `Tailscale, Userspace networking mode`, `ADR 0257, Decision 1`, `docs/EDGE.md:60,103-106`, `ADR 0257, Review 1 (I5179, I5182)`.

#### SOCKS5

*SOCKS5 is a small protocol with which a program asks a proxy to open a TCP connection, or relay UDP, on its behalf. In the edge design it is the doorway between the edge process and the userspace tailnet.*

- A client greets the proxy, agrees on an authentication method, then sends CONNECT with a host and port; after the reply, the socket is a plain byte pipe.
- With a host name in the request, the proxy resolves the name, which is how a tailnet name like proton works through it.
- It works at the connection level and knows nothing of HTTP, so it adds no headers and changes no bytes.

**What it is.** SOCKS version 5 is specified in RFC 1928. A proxy that speaks it sits between a client and the networks the client cannot reach directly. Unlike an HTTP proxy, it is protocol-agnostic: once it has opened the connection it copies bytes in both directions and does nothing else.

That makes it the natural interface for a network stack that lives in another process, such as userspace `tailscaled`.

**How it works.** - **Greeting.** The client lists the authentication methods it supports; the proxy picks one (here, none, on localhost).
- **Request.** The client sends CONNECT with an IPv4, IPv6 or domain-name address and a port.
- **Reply.** The proxy opens the connection and answers success or an error code.
- **Relay.** From then on the socket carries the application's bytes untouched.

UDP ASSOCIATE and BIND exist for UDP and inbound connections; the edge needs neither.

**In this design.** The edge's reverse proxy opens every upstream connection through the SOCKS5 port of userspace tailscaled on the slug. The request names `proton` and the Majordomus port; tailscaled resolves the name through MagicDNS and dials over WireGuard. Nothing but the slug's one HTTP port listens publicly.

**Pitfalls.** - A SOCKS5 port reachable by other processes or hosts is an open door into the tailnet with the edge's identity; bind it to localhost.
- If the client resolves the name itself and sends an IP, it needs MagicDNS locally, which a userspace node does not provide to the kernel; send the host name instead (`socks5h` in curl).
- Errors from the far side arrive as a generic connection failure; log the reply code.

**Evidence.** `curl -v --socks5-hostname localhost:1055 http://proton:8741/api/v1/health` shows the SOCKS5 negotiation and then the HTTP exchange. On the slug, `ss -ltn` must list the SOCKS5 port bound to 127.0.0.1 only.

Sources: `RFC 1928`, `Tailscale, Userspace networking mode`, `docs/EDGE.md:60,103-104`, `ADR 0257, Decision 1`.

#### MagicDNS

*MagicDNS gives every tailnet node a name that resolves to its tailnet address on every other node, with no DNS server to run. It is why ssh proton works from anywhere and why a route can name proton instead of an address.*

- Each client runs a local resolver at 100.100.100.100 that answers tailnet names from the netmap and forwards the rest.
- Names follow hostnames: proton, lundra, jetson-tx2 and rpi4 resolve without any record being written by hand.
- It is private naming only; nothing in it is published in public DNS.

**What it is.** Tailscale's MagicDNS is a DNS resolver built into each client. When it is enabled for the tailnet, every node's short name and a fully qualified name under the tailnet's own suffix resolve to that node's 100.x and IPv6 addresses. There is no zone file and no server to maintain; the data comes from the same netmap that carries the peers' keys.

**How it works.** The client points the operating system's resolver at 100.100.100.100, an address answered inside `tailscaled`. A query for a tailnet name is answered from the netmap. Other queries go to the DNS servers the tailnet admin configured, or to the system's original resolvers, so ordinary browsing is unaffected.

A name changes only when the machine's hostname changes, and the address never changes, so a name is safe to write into configuration.

**In this design.** The lab uses it daily: `ssh proton` reaches 100.111.146.102 through MagicDNS, while `ssh proton-lan` is a separate alias for the LAN address 192.168.100.117. Cockpit on proton serves a certificate issued for its tailnet name, renewed by `proton-ts-cert.timer`.

The edge's routes name origins by tailnet name too (docs/EDGE.md). This is private naming; the public side of DNS is a separate contract, described under split-horizon DNS.

**Pitfalls.** - A userspace node does not install 100.100.100.100 as the kernel's resolver; send names through the proxy instead.
- Two machines with the same hostname get suffixed names (proton-1); rename the old one rather than guess.
- VPN clients and corporate DNS settings can override the resolver and break name lookups while addresses still work.

**Evidence.** `dig @100.100.100.100 proton +short` prints 100.111.146.102. `tailscale status` prints the same name and address in its first two columns.

Sources: `Tailscale, MagicDNS`, `session memory proton-mothership-server.md:12,15`, `docs/EDGE.md:64-65`, `tailscale status, 2026-12-13`.

#### Subnet router and exit node

*A subnet router is a tailnet node that advertises a whole LAN prefix, so other nodes can reach devices on it that run no Tailscale client. An exit node advertises the default route, carrying a client's internet traffic. proton advertises both; neither is in effect until approved.*

- A node advertises with tailscale set --advertise-routes=10.19.10.0/24 and --advertise-exit-node; an admin must approve each in the console.
- On Linux the router source-NATs forwarded traffic by default, so the LAN device sees the router's address.
- On 2026-12-13 tailscale status --json showed no approved route and no exit-node option for proton; LAN clients reached the NAS through a static route instead.

**What it is.** Not every device can run a VPN client. A NAS, a printer or a camera has its own firmware. Tailscale's answer is to let one node act as a router for a prefix: it advertises the prefix to the tailnet, other nodes add a route for it through the advertiser, and the advertiser forwards packets between the tunnel and the LAN.

An exit node is the same idea with the default route, 0.0.0.0/0: clients that choose it send all their internet traffic out through it.

**How it works.** - The router needs IP forwarding enabled in the kernel.
- It advertises the prefix; the coordination server holds the advertisement until an admin approves it, or an autoApprovers rule in the policy does.
- After approval the prefix appears in the router's allowed IPs on every peer, and peers route to it through the router.
- By default on Linux the router masquerades forwarded traffic, so LAN devices need no route back to 100.64.0.0/10. `--snat-subnet-routes=false` turns this off.

**In this design.** proton advertises the NAS subnet 10.19.10.0/24 behind its eno2 port, and offers itself as an exit node. Both await approval: on 2026-12-13 proton's peer entry showed no primary routes, no subnet in its allowed IPs and no exit-node option.

The NAS is reachable from the LAN anyway, by a different mechanism: LAN clients carry a NetworkManager route to 10.19.10.0/24 via 192.168.100.117, and proton-nat.service translates their traffic. Once the subnet route is approved, a laptop on the road would reach the NAS the same way.

**Pitfalls.** - An advertised route is not an active route; check approval before debugging packets.
- Advertising a whole LAN gives every node with a grant to it reach into every device on it; the edge must never be granted the subnet (review 1, rule 2).
- With SNAT on, the LAN device loses the original client address in its logs.
- Two routers advertising one prefix fail over, they do not balance.

**Evidence.** `tailscale status --json` on any peer: proton's `PrimaryRoutes`, `AllowedIPs` and `ExitNodeOption`. Before approval the first is empty, the second holds only proton's own addresses and the third is false, which is what 2026-12-13 showed.

Sources: `Tailscale, Subnet routers`, `Tailscale, Exit nodes`, `session memory proton-mothership-server.md:14,25`, `tailscale status --json, 2026-12-13`, `ADR 0257, Context 2`.

#### Latency path

*A request through the edge crosses five legs: client to the platform router, the edge's own work, edge to origin over the tailnet, the origin's service time, and the way back. Only one of them has been measured inside the home, and none from the edge yet.*

- Leg 1, client to platform router, is ordinary internet latency to the PaaS region; TLS ends there.
- Leg 3, edge to origin, is the tailnet round trip: direct if punched, two relay legs if not.
- Measured on 2026-12-13 from a laptop on the home LAN: proton median 8 ms over 40 pings, jetson-tx2 15 ms, rpi4 13.5 ms, all direct.
- One RTT does not determine an HTTP p95; the simulator on this page is illustrative until I5182 records distributions from the edge.

**The five legs.** - **Client to platform router.** DNS, TCP and TLS to the PaaS region. The router terminates TLS.
- **Edge work.** Authentication and route matching in the edge process; small, but it includes the SOCKS5 hop into userspace tailscaled.
- **Edge to origin.** WireGuard from the PaaS region to proton's home: a direct path or a detour through DERP.
- **Origin service.** Majordomus doing the work: from a millisecond for a read to seconds for an execution.
- **Return.** The response retraces legs 3 and 1.

**What was measured.** On 2026-12-13 at 04:58 UTC, `tailscale ping --c 40` ran from a laptop on the home LAN to each home node. proton answered all 40, direct on 192.168.100.117, between 4 and 26 ms with a median of 8 ms. jetson-tx2 had a median of 15 ms with one outlier at 102 ms; rpi4 a median of 13.5 ms, maximum 85 ms. lundra timed out 40 times; its last known path was the Frankfurt relay.

These are LAN round trips through the tunnel. They bound leg 3 from below; an edge in a PaaS region adds the internet distance to the home.

**In this design.** The edge adds legs that a tailnet client does not pay: a laptop on the tailnet goes straight to proton, while a public client goes to the PaaS region first and then back to the home. ADR 0257 therefore keeps owner clients on the tailnet and names a direct client-to-origin path as the main deferred optimisation.

A relayed leg 3 costs roughly the client's distance to the relay plus the relay's distance to proton; from the home, Frankfurt measured 27.2 ms.

**The simulator.** The model below stacks the five legs. You set the edge-to-origin round trip, the origin's service time, direct or relayed, and the edge's region. The measured LAN figure is drawn apart from the assumed ones. Every bar is illustrative: it shows how the legs add up, not what production will see.

**Pitfalls.** - Deriving a p95 from one RTT, or from a median. The tails here were 3 to 7 times the median.
- Measuring from inside the LAN and quoting it for the internet.
- Expecting a direct overlay path to remove the PaaS legs; it shortens leg 3 only.
- Reading a timeout as latency; lundra's 40 timeouts were an absent node, not a slow one.

**Evidence.** Repeat with `tailscale ping --c 40 proton` and compare with `data/measurements-2026-12-13.json`. For the edge, I5182 records direct and relayed distributions, RSS and CPU from the real slug; until then no number on this page describes the public path.

Sources: `data/measurements-2026-12-13.json`, `tailscale ping --c 40, 2026-12-13 04:58Z`, `tailscale netcheck, 2026-12-13`, `ADR 0257, Consequences and Review 1 (I5182)`.

### The home lab

#### The mothership

*proton is the owner's on-premises rack server, reinstalled headless on 2026-12-12 as the lab's always-on anchor: mirrored disks, a secrets store, monitoring, package caches and the gateway to the NAS. It has the compute and the disk, and no public address.*

- A Fujitsu RX1330 M3 running Ubuntu 24.04, its root on RAID10 (md0 over four partitions) with LVM on top.
- Reached as proton on the tailnet (100.111.146.102) and as proton-lan on the LAN (192.168.100.117, a DHCP lease).
- Runs Cockpit, Beszel, Caddy, Vault, a Docker Hub mirror and apt-cacher-ng, and routes the NAS subnet behind its eno2 port.
- Its out-of-band controller is not cabled, so a hung reboot needs a hand on the reset button.

**What it is.** The Fujitsu PRIMERGY RX1330 M3 is a one-unit, single-socket rack server. This one sits at home on the LAN behind the home router. Until 2026-12-12 it ran an older CentOS install, provisioned by an Ansible repository of 2021-22 that no longer describes it. On that day it was reinstalled headless with Ubuntu 24.04, on the owner's order to make it the "ultimate" mothership working in tandem with the hosted hub.

The sources record neither its CPU nor its memory, so this paper does not state them.

**Disks.** The root file system is ext4 on the logical volume `vg0/root`, in an LVM volume group on `md0`, a Linux software RAID10 over four partitions: sda2, sdb2, sdc2 and sdd3. RAID10 stripes across mirrored pairs, so it survives one failed disk in each pair and reads fast. The EFI system partitions are sda1 to sdc1.

sdd also keeps two small partitions from the install (an 8 GB ISO and a cloud-init seed), because the installer could not wipe the disk it was booting from.

**Roles.** - **Gateway to storage.** The NAS hangs off eno2; proton-nat.service lets the LAN reach it.
- **Secrets.** Vault on port 8200.
- **Watchtower.** Cockpit and the Beszel hub watch every machine.
- **Caches.** A Docker Hub mirror and apt-cacher-ng.
- **Router.** It advertises the NAS subnet and an exit node to the tailnet (awaiting approval).
- **Future origin.** The origin the PaaS edge would front (ADR 0257, proposed).

**How it was installed.** The headless reinstall took three physical resets. Network boot with the Ubuntu live image fetched by URL hung without a message. Booting the ISO from a local partition on sdd worked, but the installer cannot wipe the disk holding the ISO, so those partitions were kept and the new one placed by explicit offset and size. The installer also refused RAID10 on three devices, which is why the array uses a fourth partition. The old CentOS hung in shutdown; a forced reboot after `sync` got past it.

**Pitfalls.** - No out-of-band console: the iRMC has an address but its port is not cabled.
- The LAN address is a DHCP lease; use the tailnet name, whose address does not move.
- After a reboot Vault starts sealed, and anything that needs a secret waits until it is unsealed.
- proton is not yet a trusted mesh node: its key is proposed in PR #3628, and a hub install needs a release that carries it.

**Evidence.** On proton: `cat /proc/mdstat` shows md0 as raid10 with four members; `sudo lvs` shows vg0/root; `ss -ltn` lists the ports named on this page. From any tailnet machine, `tailscale ping proton` answers; on 2026-12-13 the median over 40 pings from the LAN was 8 ms.

Sources: `session memory proton-mothership-server.md:11-23`, `Fujitsu PRIMERGY RX1330 M3 data sheet`, `ADR 0257, Context 2`, `tailscale status, 2026-12-13`, `data/measurements-2026-12-13.json`, `~/dev/proton-server (legacy CentOS Ansible, 2021-22)`.

#### The origin (proton)

*In ADR 0257 proton takes the role of origin: the server behind the edge that holds every real surface and does the work, reached only through the tailnet. The role is proposed; today proton is reached by owner devices on the tailnet and by nothing from the internet.*

- The origin would hold Majordomus's control surfaces, /mcp, /api, /ui and /cockpit, which no longer live on the public box.
- Authorization belongs to the origin, for every entry: the edge, a tailnet client and any other public path reach the same decision (I5177).
- The first release has one origin; balancing across the fleet waits until reads are proven interchangeable (I5174).

**What it is.** In a content-delivery or reverse-proxy design, the origin is the server that owns the content, and the edge is what the public talks to. Here the split is sharper: the edge holds nothing worth stealing, and every surface that was anonymously readable on 2026-12-12 moves to the origin, behind authentication and an encrypted tailnet hop.

proton is the natural origin. It is always on, it has the disk and the fleet behind it, and it can be reached by the tailnet without opening the home router.

**How a request reaches it.** **Today** only over the tailnet: an owner device resolves `proton` through MagicDNS, sends WireGuard to 100.111.146.102, directly or via DERP, and talks to the service's port. Nothing from the public internet reaches proton.

**Later**, through the edge: a public client calls the PaaS hostname, the edge authenticates and matches a route, then opens a connection through SOCKS5 into userspace tailscaled, and from there over WireGuard to the origin's proxied port. An ACL grant would give the edge that port and nothing else.

**In this design.** Review 1 moved the weight of security onto the origin. A token checked at the edge has no meaning at proton by itself, so the origin's shared executor must receive a verified authorization context and decide each capability the same way over REST, MCP and executions. A captured edge then gains no more than an authenticated caller.

A mutation whose answer is lost is never retried on another runtime; the honest answer is `503` or unknown outcome.

**Pitfalls.** - One origin is one point of failure for the public path; its acceptable outage window is still to be declared (I5179).
- A tunnel delivers from loopback; the origin must not trust a loopback or forwarded source (ADR 0204, review rule 1).
- proton's mesh trust and hub install are pending, so the origin role cannot be exercised end to end yet.

**Evidence.** `majordomus_deployments` lists the declared deployments and `majordomus_served` what each was last seen serving; proton appears as an origin only once the `edge:` block of I5172 lands. Until then, `tailscale ping proton` and `ssh proton` are the evidence that the tailnet path exists.

Sources: `ADR 0257, Decision 1-2 and Review 1`, `ADR 0204:66`, `docs/EDGE.md:64-65`, `tailscale status, 2026-12-13`, `session memory proton-mothership-server.md:17`.

#### lundra

*lundra is a Linux machine on the home LAN that has served as the mesh's persistent hub and the workhorse for offloaded builds and CI jobs. It is the node whose absence on 2026-12-13 made the clearest measurement finding.*

- LAN 192.168.100.10, tailnet 100.65.22.118; a declared rendezvous hub on port 8791 at both addresses.
- ADR 0204 named it the persistent hub; it also hosts the derive offload and two self-hosted GitHub runners.
- 8 cores and 15 GiB: enough for one heavy job, not a shard matrix.
- Mounts the NAS over NFSv4 at /mnt/nas and runs a Beszel agent.

**Role.** The owner described lundra on 2026-09-11 as a home machine behind NAT with no public address. ADR 0204 made it the persistent mesh hub: a server of this repository that listens beyond loopback on port 8791, so other machines can register with it when multicast does not reach them. It runs as a systemd user unit and is in the mesh's trust list.

It is also the declared host for offloaded derives and runs self-hosted GitHub Actions runners.

**Network.** The mesh declaration lists lundra's hub at both `http://192.168.100.10:8791` and `http://100.65.22.118:8791`, so it is found on the LAN and over the tailnet. Its GitHub runners dial out to GitHub and wait for jobs, a reverse-tunnel pattern of their own: nothing has to reach lundra from the internet for CI to use it.

**The 2026-12-13 finding.** In the measurement run that began at 04:58 UTC, all 40 `tailscale ping` probes to lundra timed out. `tailscale status` showed it offline, last seen five minutes earlier, its last path relay "fra". A few minutes after the run ended it was online again, direct on 192.168.100.10, answering in 8 ms.

So the relay label described where lundra had last been reachable, not a working path, and that morning the hub was briefly absent. Rendezvous tolerates this by design: a hub that does not answer is asked less often, and nothing else stops.

**Pitfalls.** - On 2026-12-11 routing every CI shard to lundra pushed its load average to about 67 on 8 cores; both runners lost contact with GitHub for about 20 minutes. It holds one heavy job at a time.
- On 2026-10-08 its firewall ran default-deny with no rule for port 8791 or the multicast group, and dropped every registration.
- Its addresses belong to discovery; reach it by identity, not by a typed address.

**Evidence.** `majordomus_mesh_peers` shows lundra's runtime when it is linked; `majordomus mesh doctor` reports its hub among the rendezvous endpoints. `tailscale ping --c 40 lundra` repeats the measurement.

Sources: `.ai/repo/knowledge/curated/lundra-is-the-always-on-hub.md:36`, `ADR 0204:38,42`, `.ai/repo/mesh/majordomus.yaml:21-34,78-80`, `session memory mj-shard-runner-on-lundra-starves-it.md:3,11-17`, `session memory proton-mothership-server.md:25`, `data/measurements-2026-12-13.json`, `tailscale status, 2026-12-13`, `GitHub Docs, About self-hosted runners`.

#### jetson-tx2

*jetson-tx2 is an NVIDIA Jetson TX2 board on the home LAN. Its old userland makes it a poor build host, but it is always on, so it serves as a mesh rendezvous hub and an NFS client of the NAS.*

- LAN 192.168.100.30, tailnet 100.92.246.32; a declared hub on port 8791 at both.
- Ubuntu 18.04 with glibc 2.27 and git 2.17: it runs the static musl build of Majordomus and cannot run an offloaded derive.
- Mounts the NAS over NFSv3, because its Tegra 4.9 kernel has no NFSv4.
- Median tailnet RTT from the LAN on 2026-12-13: 15 ms, with a single outlier at 102 ms.

**Role.** The mesh declaration names jetson and lundra as the hubs listening beyond loopback on 8791, each listed by LAN and tailnet address, so that the Macs, whose firewall drops inbound multicast, still find each other. A hub does not decide trust; it is a rendezvous where servers register and learn of each other, and the trust list decides what links.

**An old userland.** Measured on 2026-10-13: Ubuntu 18.04, git 2.17.1 (an offloaded derive needs `git worktree add -q`, from git 2.19), jq 1.5, and 787 GiB free. The GNU build of Majordomus needs glibc 2.32 and jetson has 2.27, so it runs the statically linked musl archive.

On 2026-10-25 its hub had sat on an old release speaking mesh protocol 1 while every Mac spoke protocol 2, so it linked to nobody until it was upgraded.

**Storage.** jetson mounts `/mnt/nas` by automount over NFSv3, since the Tegra 4.9 kernel has no NFSv4 client. Its packets for 10.19.10.0/24 take the LAN route through proton, which masquerades them onto the NAS subnet.

**Pitfalls.** - The installer picks the GNU archive on any glibc; on jetson the musl archive must be chosen.
- Not a derive host: offloading there fails at once with exit 12.
- Its round-trip tail is long: the 95th percentile of 40 pings was 37 ms against a 15 ms median.

**Evidence.** `tailscale ping --c 40 jetson-tx2` and `majordomus_mesh_hub`, which reports the declared hubs and their answers. On the board, `findmnt /mnt/nas` shows the NFS version.

Sources: `.ai/repo/mesh/majordomus.yaml:21-28,75-77,99`, `session memory jetson-is-not-a-derive-host.md:11-40`, `session memory proton-mothership-server.md:25`, `data/measurements-2026-12-13.json`.

#### rpi4

*rpi4 is the owner's Raspberry Pi 4: a small, always-on aarch64 machine that serves as a mesh hub reached over the tailnet and hosts the one service in the lab already published through a reverse tunnel.*

- Tailnet 100.122.140.61; LAN 192.168.100.103, a DHCP lease, which is why the hub is declared by tailnet address only.
- Made a trusted hub by the owner's order of 2026-12-04.
- Serves the owner's private research tool through a Cloudflare Tunnel with Access in front, the first service published that way (ADR 0204).
- Median tailnet RTT from the LAN on 2026-12-13: 13.5 ms.

**Role.** rpi4 is one of the hubs the Macs reach when jetson and lundra are off. The declaration lists it by tailnet address alone, `http://100.122.140.61:8791`, because its LAN address is a DHCP lease that can move while its tailnet address does not. It is in the trust list as a Linux aarch64 hub.

**A reverse tunnel already in use.** ADR 0204's acceptance records that the first service published through its chosen ingress is the owner's private research tool, served from rpi4. `cloudflared` on rpi4 dials out to Cloudflare; Cloudflare Access asks a visitor for a one-time code by e-mail; the tool then applies its own sign-in. Nothing listens on the home router.

It is the working example of the reverse tunnel pattern the edge design generalises.

**Pitfalls.** - The tunnel delivers from 127.0.0.1; a service behind it must not treat loopback as trusted (ADR 0204).
- A Pi that boots from an SD card wears it out; logs and caches belong on the NAS or in memory.
- Its RTT tail is long: a maximum of 85 ms against a 13.5 ms median.

**Operating it.** rpi4 runs a Beszel agent under systemd like proton, lundra and jetson, so its load, temperature and disk appear in the hub on proton. A Majordomus hub installed with `majordomus mesh hub install` runs as a user service and checks the stable release channel for updates (docs/MESH.md).

**Evidence.** `tailscale ping --c 40 rpi4`; `majordomus_mesh_hub` for its hub; on the Pi, `systemctl status cloudflared` shows the tunnel connected outbound.

Sources: `.ai/repo/mesh/majordomus.yaml:21-28,85-86,103`, `ADR 0204:64-66`, `session memory proton-mothership-server.md:23`, `docs/MESH.md:1032-1071`, `data/measurements-2026-12-13.json`.

#### The NAS

*The lab's bulk storage is a Synology NAS cabled directly to proton's eno2 port, on its own subnet. Its NFS export is mounted at /mnt/nas on proton, lundra and jetson, and it holds shared data, derived output, host backups and an archive.*

- Address 10.19.10.24, handed out by dnsmasq on proton's eno2; subnet 10.19.10.0/24.
- Export /volume1/nfs, 8.2T, mounted by automount at /mnt/nas: NFSv4 on proton and lundra, NFSv3 on jetson.
- The NAS ignores sources that are not on its own subnet, so proton masquerades the LAN and the tailnet out of eno2.
- The export squashes every user to uid 1024 with mode 0777, so nothing on it is private yet.

**What it is.** A network-attached storage appliance, here a Synology running its DSM system, exporting one volume over NFS. It is not on the home LAN. It hangs off proton's second Ethernet port, eno2, where dnsmasq on proton gives it the address 10.19.10.24. To every other machine it is reachable only through proton.

**Layout.** - `shared/`: data meant for every host.
- `derived/`: output that can be regenerated.
- `personal/`: the owner's files (see the squash caveat).
- `hosts/`: per-host areas, including Beszel's 14-day backups.
- `archive/`: legacy data moved aside, among it 724G of an old PostgreSQL 13 database.

`/mnt/nas/README.md` is the canonical description of this layout.

**How it is reached.** proton mounts it directly over eno2. Every LAN client carries a NetworkManager route that sends 10.19.10.0/24 via proton's LAN address, 192.168.100.117; proton forwards the packets and masquerades them so they arrive with a source on the NAS's own subnet, the only kind it answers. lundra mounts over NFSv4; jetson over NFSv3, because its kernel lacks v4.

A tailnet path would use proton's subnet route, which is advertised but not yet approved.

**Pitfalls.** - **The squash.** The export maps every client user to uid 1024 and creates files 0777. Any host that mounts it can read and change everything, including `personal/`, until the export settings in DSM change.
- Backups that write to an unmounted `/mnt/nas` fill the local disk; Beszel's backup timer writes there only when a real NFS mount is present.
- Without proton the NAS is unreachable; proton is a single point of failure for storage.

**Evidence.** `findmnt /mnt/nas` on proton, lundra or jetson shows the source `10.19.10.24:/volume1/nfs` and the NFS version; `df -h /mnt/nas` shows 8.2T; `route get 10.19.10.24` on a Mac shows the hop via 192.168.100.117.

Sources: `session memory proton-mothership-server.md:14,23,25`, `ADR 0257, Context 2`.

#### Vault

*HashiCorp Vault on proton is where the lab's secrets live, so that no service keeps one in a file. It starts sealed after every reboot and serves nothing until an operator unseals it from outside the box.*

- Listens on port 8200 with integrated Raft storage, in proton's mothership compose stack beside Caddy and the Docker mirror.
- Sealed means the data on disk is encrypted and the key to read it is not in memory; unsealing needs a threshold of key shares.
- The shares are kept off proton; after a reboot an operator workstation unseals Vault over the network.
- The edge is never granted Vault: its ACL reaches the origin's proxied port only.

**What it is.** Vault is a server that stores secrets, issues short-lived credentials and keeps an audit trail of who read what. Clients authenticate to Vault, receive a token with policies attached, and read only the paths those policies allow. Secrets therefore stay in one place, and a leaked client credential can be revoked without rotating every secret it could reach.

**Seal and unseal.** Vault encrypts everything it writes to storage. The encryption keyring is itself encrypted by a root key, and the root key is split with Shamir's secret sharing into key shares; Vault's default is five shares with a threshold of three. When Vault starts it is *sealed*: it knows where its data is but cannot decrypt it. Operators submit shares one by one until the threshold is reached, Vault reconstructs the root key in memory, and it is *unsealed*.

A restart forgets the key, so every reboot of proton needs the unseal step again.

**In this design.** Vault on proton uses integrated Raft storage on the RAID10 volume. The unseal shares are not stored on proton, so a stolen disk or a compromised service on proton does not hand over the secrets. After a reboot the owner's workstation unseals it over the network. This paper deliberately names neither where the shares are kept nor how they are submitted.

In the threat model of ADR 0257, Vault is one of the services the edge is never granted. A captured edge reaches the origin's proxied port and nothing else.

**Pitfalls.** - After an unattended reboot every service that reads a secret waits; plan the unseal into the restart.
- A single Raft node has no high availability; it needs snapshots, not just RAID.
- Keeping the unseal shares on the same machine as the data defeats the seal.
- The initial administrative token should be revoked after setup; day-to-day access goes through scoped policies.

**Evidence.** `vault status` against proton's port 8200 prints `Sealed` (true or false), the share count and threshold, and `Storage Type raft`. It reveals no secret and needs no token.

Sources: `session memory proton-mothership-server.md:15-16`, `ADR 0257, Context 2`, `HashiCorp Vault documentation, Seal/Unseal`, `HashiCorp Vault documentation, Integrated storage (Raft)`.

#### Monitoring

*Two web consoles watch the lab from proton: Cockpit, for administering proton itself, and Beszel, a small hub that collects metrics from agents on every machine. Disk health and RAID events feed the same picture.*

- Cockpit on port 9090 serves a tailnet certificate, renewed by proton-ts-cert.timer.
- The Beszel hub (0.21.2) listens only on 127.0.0.1:8090; Caddy is its one door. Agents listen on 45876.
- Agents run on proton, lundra, jetson-tx2 and rpi4 under systemd and on the Macs as launch agents.
- Backups: 7 days local and 14 days on the NAS; RAID events go to the journal through an mdadm hook.

**What it is.** **Cockpit** is a web console for one Linux server: services, logs, storage, networking and a terminal, using the system's own accounts. **Beszel** is a lightweight monitoring hub with an agent per machine; the hub stores history and alert rules, and each agent reports CPU, memory, disk, network, temperatures and, where allowed, SMART data.

**How it is wired.** The Beszel hub lives in `/opt/beszel`, pinned to image 0.21.2, with host networking and `serve --http=127.0.0.1:8090`, so only Caddy on proton can reach it and Caddy terminates TLS. Cockpit stands on its own on port 9090 with a certificate for its tailnet name. Both are reached from owner devices over the tailnet; nothing is exposed to the internet.

SMART data needs raw disk access. The agent gets `CAP_SYS_RAWIO` and a udev rule grants it read access to the disks, rather than membership of the `disk` group, which would allow writes.

**Backups and alerts.** - `beszel-backup.timer` keeps 7 days of hub backups on proton and 14 days on the NAS, and writes to the NAS only when a real NFS mount is present.
- Alert rules allow one threshold per metric per system: the hub's database enforces a unique user, system and name.
- mdadm calls a small notifier, `proton-notify`, on every RAID event; it writes to the journal. An outside notification channel is not chosen yet.

**Pitfalls.** - In Docker bridge mode the hub's "localhost" was the container, so proton's own agent showed as down; host networking fixed it.
- RAID alerts that only reach the journal are read by nobody until a channel is configured.
- Granting the `disk` group for SMART would give write access to raw disks.

**Evidence.** On proton: `systemctl list-timers beszel-backup.timer proton-ts-cert.timer`; `ss -ltn` lists port 8090 bound to 127.0.0.1 only, and ports 9090 and 45876; `journalctl -t proton-notify` lists RAID events. On a fleet node, `systemctl status beszel-agent`.

Sources: `session memory proton-mothership-server.md:15,23`, `Beszel documentation`, `Cockpit project documentation`, `mdadm(8), PROGRAM in mdadm.conf(5)`.

#### Package mirrors

*proton caches what the fleet downloads: a pull-through mirror of Docker Hub on port 5443 and apt-cacher-ng for Debian and Ubuntu packages on port 3142. A second pull of the same image or package is served from the LAN instead of the internet.*

- A pull-through registry fetches an image from Docker Hub on the first request and serves its layers from disk afterwards.
- apt-cacher-ng is an HTTP proxy for package repositories that keeps every .deb it has passed on.
- Both run on proton's RAID10 volume; the registry mirror is part of the mothership compose stack.

**What it is.** A **pull-through cache** is a container registry configured as a proxy for another registry. Docker's own registry supports this mode: on a request it serves a layer it already has, and otherwise fetches it from upstream, stores it and serves it. Docker clients use it through the `registry-mirrors` setting, which applies to Docker Hub images.

**apt-cacher-ng** does the same for APT: clients set it as their HTTP proxy, and it fetches each package once.

**How it works.** A Docker client asks the mirror for an image manifest. The mirror checks its storage; on a miss it requests the manifest and the layers from Docker Hub, writes them to disk and streams them on. Later pulls of the same digest never leave the LAN. Tags are re-checked against upstream, so a moved tag still resolves to the new image.

apt-cacher-ng works at the file level: the client's request for a package URL goes to the proxy, which serves the stored `.deb` or fetches it once, and refreshes index files on every update.

**Why it is here.** The fleet pulls the same images and packages many times: builds on lundra, upgrades on jetson and rpi4, containers on proton itself. A cache on the LAN turns repeated internet downloads into local reads, reduces anonymous pull counts against Docker Hub's rate limit, and keeps installs working briefly when the upstream is slow. The sources do not record which clients are configured to use the caches, so this paper does not claim any.

**Pitfalls.** - The Docker daemon falls back to Docker Hub silently when the mirror is down, so a broken mirror looks like a slow network.
- A registry on 5443 serves TLS; clients must trust its certificate or the pull fails.
- apt over HTTPS passes through apt-cacher-ng without caching unless the repository is remapped.
- A cache grows without bound unless it is pruned; it shares the disk with Vault and the hub.

**Evidence.** `docker info` on a client lists its `Registry Mirrors`; `curl https://proton:5443/v2/_catalog` lists cached repositories; `http://proton:3142/acng-report.html` shows apt-cacher-ng's hit statistics.

Sources: `session memory proton-mothership-server.md:15`, `Docker documentation, Registry as a pull through cache`, `apt-cacher-ng user manual`.

#### Masquerade NAT (proton-nat.service)

*proton-nat.service is a small NAT on proton: traffic from the LAN and the tailnet that leaves through eno2 toward the NAS subnet is rewritten to carry proton's own address on that subnet. Without it the NAS would ignore every machine but proton.*

- Masquerade is source NAT that takes the outgoing interface's current address, so no address is hard-coded.
- The NAS answers only sources on its own subnet; masquerading makes every client look local to it.
- LAN clients send 10.19.10.0/24 to proton by a NetworkManager route via 192.168.100.117.
- It is proton's own NAT, separate from the home router's, and separate from the NAT "hat" ADR 0257 stages for later.

**What it is.** Linux's netfilter offers source NAT in two forms: SNAT to a fixed address, and MASQUERADE, which uses whatever address the outgoing interface has at that moment and forgets its mappings when the interface goes down. It is the same translation a home router does, applied here between proton's two networks rather than between a LAN and the internet. Forwarding must be enabled in the kernel for proton to pass packets between interfaces at all.

**Why it exists.** The NAS sits alone on 10.19.10.0/24 behind eno2 and ignores packets whose source is not on that subnet. A Mac at 192.168.100.110 that sends straight to 10.19.10.24 through proton would be ignored. Masquerading rewrites the source to proton's eno2 address, so the NAS answers proton, and proton's connection tracking sends the reply back to the Mac.

The same holds for tailnet sources, which is why the service masquerades both the LAN and the tailnet.

**The routes around it.** - dnsmasq on proton hands the NAS its address on eno2.
- LAN clients carry a NetworkManager route: 10.19.10.0/24 via 192.168.100.117.
- For the tailnet, proton advertises 10.19.10.0/24 as a subnet route, pending approval.
- The home router knows nothing of 10.19.10.0/24; nothing outside the house can reach the NAS.

**In this design.** ADR 0257 lists a NAT gateway under "Considered, deferred": the edge could one day become a public gateway into selected inside services through proton, never the whole LAN. It is not part of the first release, which is an authenticated HTTP ingress to one origin; it would be a separate contract with its own proof. proton-nat.service is the existing, private piece of that picture: it gives LAN and tailnet machines, never the internet, a way to the NAS.

**Pitfalls.** - The NAS sees only proton's address, so its logs cannot tell clients apart.
- Masquerading everything that leaves eno2 includes the tailnet; once the subnet route is approved, any node granted it reaches the NAS.
- A client without the route sends 10.19.10.x to the home router, which drops it.

**Evidence.** On proton: `systemctl status proton-nat.service`; `sysctl net.ipv4.ip_forward` prints 1; `sudo nft list ruleset` or `sudo iptables -t nat -S` shows the masquerade on eno2. On a Mac, `route get 10.19.10.24` names 192.168.100.117 as the gateway.

Sources: `session memory proton-mothership-server.md:14,25`, `ADR 0257, Context 2 and Decision 3`, `ADR 0257, Review 1 (claims withdrawn)`, `iptables-extensions(8), MASQUERADE`, `RFC 3022`.

### Majordomus and the mesh

#### Majordomus

*The owner's supervisory layer for AI coding agents: one canonical policy in the repository, a task and its scope kept in files rather than a conversation, and a refusal to call work finished until a contract is met. Its server is the origin this paper fronts.*

- Its stated purpose is "Your AI agents say the work is done. Majordomus makes them prove it."
- It is two programs: a small portable shell tool for the task cycle and a Rust executable for the server, MCP, the Cockpit, the mesh and the generators.
- Everything it serves is a projection of one capability registry, and every generated file is refused when edited by hand.
- Two principles run through it: git is the authority, and numbers in prose are computed or forbidden.
- It runs on the owner's machines and never invokes a model.

**What it is.** Majordomus is a supervisory layer for repositories that AI coding agents work in. The README states the problem it addresses in one line: "Your AI agents say the work is done. Majordomus makes them prove it." It holds one canonical policy for how AI workers operate in a repository, generates the instruction file each tool reads (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), keeps the task, its paths and its handover in the repository, reports when two workers are about to collide, and refuses "finished" until a contract is met.

It decides; it does not do the work. An agent remains the worker, and Majordomus never invokes a model of its own.

**The .ai layer.** The state Majordomus governs lives in one portable directory, `.ai/`, that can be read without the tool. `.ai/repo/` is tracked and canonical: the policy, rules, decisions (ADRs), issues, the mesh declaration and the deployment objects. `.ai/local/` belongs to one checkout and is ignored by git: the active task, session state and the server's lease.

The policy file, `policy.yaml`, is provider-neutral, and an unknown key in it is an error rather than a silently ignored setting. `majordomus update` regenerates the provider files and stamps each with the policy hash, so a hand edit is detected.

**Two programs.** The shell tool, `bin/majordomus`, needs bash 3.2 or newer, git and a SHA-256 tool, so it runs on a stock macOS or Linux. It answers `init`, `start`, `check`, `finish` and the rest of the task cycle by itself.

Every command it does not know it hands to the Rust executable shipped beside it as `libexec/majordomus-cli`. That is where `mcp`, `serve`, `generate`, `worktree` and the whole mesh live. The server this paper calls the origin is that executable started with `serve`.

**Two principles.** **Git is the authority; everything else is an aid.** Identity fields of a record (branch, head, the state of the working tree) are computed from git, and a record body that tries to set them is rejected.

**Numbers in prose are computed or forbidden.** `doctor` fails on a hardcoded count in the always-loaded instruction file. This paper follows the same rule where it can: the capability counts on these pages are read from `docs/generated/registry.json` and labelled with the generation they came from.

**In this design.** Three roles of Majordomus meet in the edge design. The home server runs a Majordomus server and holds every real surface: `/mcp`, `/api/v1`, `/ui` and `/cockpit`. The public slug is the same executable, declared on a deployment object and rendered by its generator. And the owner's machines cooperate through the mesh, which is a separate trust domain from the public edge.

The edge therefore adds no new product; it changes where one existing executable listens and what it forwards.

**Pitfalls.** - Reading `visibility: public` on a web surface as an internet exposure decision. It means offered to a person, not exposed to the internet; the exposure policy is the decision.
- Treating the shell tool and the Rust executable as one program: a command missing from one is not missing from the product.
- Quoting a count without its generation. The registry changes with every release.

**Evidence.** Every capability, with its MCP tool, HTTP route and command, is listed by `majordomus capabilities list`, or over MCP by `majordomus_capabilities`. `majordomus doctor` proves the manifest resolves and that nothing under `.ai/local/` is tracked.

Sources: `README.md:16`, `README.md:26-33`, `README.md:169-171`, `README.md:219-234`, `README.md:262-265`, `README.md:767-776`.

#### Capability registry

*The single table of operations the Majordomus executable can perform. Each operation is declared once in Rust, and the MCP tools, HTTP routes, OpenAPI document, command line, Cockpit and reference pages are all generated from that declaration.*

- A capability is one capability! block with a typed input, a typed output, an exposure and a handler.
- module! groups capabilities, and compose_modules! groups modules into the registry.
- Every call, from any transport, passes through one executor, Context::execute.
- At generation 1.5.0 the registry holds 241 executable capabilities in 63 modules, 220 of them exposed as MCP tools.
- majordomus generate --check refuses any committed projection that no longer matches the registry.

**What it is.** A capability is one operation of the Majordomus executable, such as listing the mesh peers or enrolling a machine. Each is declared exactly once, in a `capability!` block in its module's Rust file. The block names an id, a kind (query or command), a title and description, typed input and output, a stability level, its exposure (an MCP tool or resource, an HTTP method and path, a command), tags, an optional cache policy and benchmark cases, and the handler.

Nothing else declares the operation. There is no MCP tool list, router table or OpenAPI file written by hand.

**How it works.** Modules compose their capabilities with `module!`, and the root composes the modules with `compose_modules!`. The result is the registry the executable builds at start.

Every call goes through one path: `Context::execute`, then `CapabilityExecutor::execute`, then the handler. The stdio session, `/mcp`, the HTTP routes, the command line and the benchmark runners convert protocols and do nothing else. That is why instrumentation, caching and, in this design, the authorization decision apply to every transport at once.

**Generation and the check.** `majordomus generate` writes `docs/generated/` (the registry manifest, the capability reference, the OpenAPI document), `share/allow/`, the provider bootstraps and the site's data. `majordomus generate --check` says which of those files is stale, and CI refuses a merge or a deploy from a stale one.

Adding a capability is therefore: define the types, write the handler, add the block, run the derive. The MCP tool, the route, the Swagger entry and the reference page follow from the same run.

**The counts.** Read from `docs/generated/registry.json`, whose generator line names `majordomus-cli 1.5.0`:

- 241 executable capabilities: 195 queries and 46 commands;
- 63 modules, the largest being `mesh` with 37 capabilities;
- 220 capabilities exposed as MCP tools.

A running server adds one resource capability per object of the repository's layer, so its live totals are far higher and change with every commit. Quote a count only with its generation.

**In this design.** The one-executor property is what makes a public edge tractable. If REST, MCP and `executions.start` each had their own code path, each would need its own guard, and the weakest would decide. With one executor, one authorization context can be checked once for every projection.

The same property has a cost: adding a capability adds it to every transport, so publishing must be an explicit exposure decision, never a side effect of the registry growing.

**Pitfalls.** - Editing a generated file. `generate --check` refuses it; change the declaration and regenerate.
- Taking the registry's offer as what is safe to publish. The registry says what exists; the exposure policy says what is reachable.
- Comparing a live server's capability total with the executable count: the first includes one resource per repository object.

**Evidence.** `majordomus capabilities list` prints every capability with its projections; `majordomus generate --check` exits non-zero naming each stale file. The counts above can be recomputed from the committed manifest with any JSON reader: count `capabilities`, group them by `kind`, and count those whose `exposure.mcp.tool` is set.

Sources: `README.md:630-658`, `README.md:696-707`, `docs/CAPABILITIES.md:21-30`, `docs/CAPABILITIES.md:164-172`, `docs/generated/registry.json`, `docs/generated/capabilities.md:85`, `docs/generated/capabilities.md:195`.

#### Model Context Protocol

*An open protocol through which an AI application (the host) asks a server to list and call tools and to read resources. Messages are JSON-RPC 2.0; the standard transports are stdio and Streamable HTTP.*

- A server offers tools (operations an agent may call) and resources (content addressed by a URI).
- Every message is a JSON-RPC 2.0 request, response or notification, opened by an initialize handshake.
- Over stdio the client starts the server as a child process and exchanges one JSON message per line.
- Over Streamable HTTP the client POSTs messages to one endpoint and carries an Mcp-Session-Id after initialize.
- Tool annotations such as readOnlyHint and destructiveHint are hints for the client, not enforcement.

**What it is.** The Model Context Protocol (MCP) standardises how an AI application connects to the programs that give it abilities. The application is the host; it runs one client per server it talks to. A server describes what it offers and answers calls; it does not run a model.

This paper uses two MCP servers. Majordomus serves its capability registry as MCP tools and resources, and algoglyph serves algorithms the same way. Both name the revision they speak; algoglyph's stdio server declares `2025-06-18`.

**How it works.** A session opens with `initialize`: the client names itself and the revision it speaks, and the server answers with its own capabilities and, optionally, instructions. Then the client may call:

- `tools/list` for each tool's name, description, input and output JSON Schemas and annotations;
- `tools/call` with a name and arguments, answered by content and, when the tool declares an output schema, structured content;
- `resources/list` and `resources/read`, which return content by URI.

A failed call is either a JSON-RPC error or a tool result with `isError: true`.

**The two transports.** **stdio**: the host starts the server as a child process and writes one JSON-RPC message per line to its standard input, reading answers from its standard output. Nothing listens on a port. This is how `.mcp.json` starts Majordomus for Claude Code.

**Streamable HTTP**: the client POSTs each message to one endpoint, such as `/mcp`. The `initialize` answer carries an `Mcp-Session-Id` that later requests repeat; `DELETE` ends the session, and a client re-initialises when an expired session is answered 404.

**In this design.** An MCP endpoint is a control surface. On Majordomus it carries writing tools, such as `majordomus_mesh_enrol`, beside the reads. That is why `/mcp` lives on the origin behind the gate, and why the edge forwards it only after authentication.

It is also why the edge never retries a `tools/call` it sent without getting an answer: a write may already have run. The paper calls that state an unknown outcome.

**Pitfalls.** - Treating annotations as security. `readOnlyHint` tells a client what to expect; only the server can refuse a write.
- Saying "supports MCP" without naming the revisions and transports. Sessions and cancellation differ between revisions.
- Passing a client's token through to a different service the server calls.
- Assuming a session id proves identity. Majordomus judges each request by where it came from, not by the session it names.

**Evidence.** `majordomus mcp --inspect` prints what would be served and every diagnostic. Over MCP, `majordomus_mcp` (HTTP `GET /api/v1/mcp`) describes the projection: every tool and resource and the capability it comes from.

Sources: `MCP specification, revision 2025-06-18 (modelcontextprotocol.io)`, `docs/MCP.md:10-16`, `docs/MCP.md:497`, `docs/MCP.md:811-821`, `docs/MCP.md:912-920`, `algoglyph/crates/algoglyph-runtime/src/mcp.rs:1-14`.

#### The Majordomus MCP surface

*How Majordomus serves MCP: every client in a checkout joins one shared server, elected through a lease file, which also serves HTTP, Swagger and the Cockpit. A caller from another host may read and may send signed mesh messages; everything else is refused with 403.*

- The first process to create the lease file atomically becomes the server; later clients bridge their stdio to its /mcp route.
- A primary checkout asks for port 8741; a linked worktree derives a stable port in 8742-9740.
- It is not a daemon: it ends when its last client leaves, and its only file is the lease.
- A call that was sent and never answered is reported as outcome unknown and never sent again.
- A remote caller gets reads and signed mesh input only; any write is answered 403 before its handler runs.

**What it is.** `majordomus mcp` is a process the MCP client starts. It speaks MCP on stdin and stdout and joins the repository's one shared server for this checkout. The first such process binds the HTTP projection beside its stdio session: a home page listing every surface, the documentation, `/swagger`, `/openapi.json`, every capability route under `/api/v1`, `/ui`, `/cockpit` and `/mcp`.

Claude Code, Codex and Gemini CLI all name the same launcher, `bin/majordomus-mcp`, so whichever opens the repository first becomes the server and the others attach.

**How it works.** - **Election**: the first process to create `.ai/local/state/mcp/server.json` atomically is the server; it binds, writes its URL into the file and logs it.
- **Port**: 8741 for a primary checkout; for a linked worktree, a port in 8742-9740 derived from the worktree's identity, the same on every start. A taken port is replaced by a free one and both are logged.
- **Attaching**: a later process reads the lease, checks the server answers for this root and bridges its stdio to `/mcp`, one HTTP request per message and a ping every 20 seconds.
- **Lifetime**: the server ends when its own client and the last peer have gone, and removes the lease.

**Failure and retries.** If a bridged peer's server dies, the peer elects again on its next message and carries its client's `initialize` across. It re-sends the failed message only when the server provably did not run it (no connection, 404 for a lost session, 409 for a lost lease) or when the message is idempotent.

A `tools/call` that was sent and never answered is not sent again: the client gets JSON-RPC error -32603 saying `outcome unknown`, so a writing tool never runs twice. Messages are bounded at 1 MiB on either transport.

**Callers from another host.** The surface has no accounts or tokens, so a request is judged by where it came from. From an address that is not loopback, a capability runs only when its effect is `read` or when its input is a signed mesh message the handler verifies against the trust policy: `link.hello`, `link.sync` and `register`. Every other route and every writing tool answers HTTP 403 before the handler runs. The decision is per request; a session id is a name, not a proof.

To write from another machine, the documented path is an SSH tunnel (`ssh -L 8741:127.0.0.1:8741`), whose requests arrive from loopback. A loopback request that names another host is refused, which blocks DNS rebinding.

**The peers board.** Every session is a peer, named from the client's `initialize` (`claude-code`, `codex`, `gemini-cli`) and numbered `p1`, `p2` in attachment order. A worker announces its intent and paths with `majordomus_announce`; `majordomus_peers` gathers the boards of every checkout of the repository. A peer id is a position on one board and is reused after a reconnect, so it is never an identity.

On a mesh-enabled repository each announcement also travels to other machines as an advisory claim in the journal.

**In this design.** The remote-caller rule is the reason the hosted deployment was exposed: a server bound to `0.0.0.0` on the public internet handed every caller the read surface. The fail-closed gate (I5155) changes the rule for remote callers to "no valid token, nothing but health and signed mesh routes". The edge then forwards to the origin's loopback-equivalent surface only what that gate admits.

**Evidence.** `majordomus serve status` (MCP `majordomus_server`, `GET /api/v1/server`) reports the desired and bound address and port. `majordomus runtimes --host` lists every runtime on the machine from their leases. The log line `shared server listening on http://127.0.0.1:8741` names every surface the moment the server is up.

Sources: `docs/MCP.md:10-36`, `docs/MCP.md:42-58`, `docs/MCP.md:437-454`, `docs/MCP.md:485-497`, `docs/MCP.md:596-612`, `docs/MESH.md:698-705`, `ADR 0003`.

#### Discovery

*How Majordomus runtimes of one repository learn that others exist: from multicast, hubs, seeds and tailnet peers. Its governing sentence is "Discovery creates awareness, not authority": a runtime that is found is listed, and nothing more.*

- Every source produces candidates; none of them admits a peer.
- Every envelope passes one verification path: size, shape, version, bounds, staleness, signature, own-runtime skip, then the trust policy.
- Envelopes are at most 1200 bytes, signed, and carry no secret, path or repository content.
- The registry is bounded: 256 nodes, presence decays after 60 s, records expire after 15 min.
- A poisoned rendezvous can withhold nodes but cannot invent one, because every envelope carries its own signature.

**What it is.** Discovery is the first of three steps by which machines start to cooperate: they are found, then trusted, then linked. ADR 0050 sets its rule: providers observe and one manager decides. A provider hears bytes and passes them up; it parses nothing and holds no peers. The manager owns the one verification path and the one registry, keyed by node and runtime.

Identity is a key, not an address. A node is an Ed25519 key pair; a hostname, IP address, port or PID is an attribute that may change.

**How it works.** Every datagram heard, and every answer from a rendezvous, passes the same checks in order: size, shape, version, bounds, staleness and signature, then a skip of its own runtime, then the trust policy. The parser refuses before it trusts and is property-tested never to panic on any input.

An envelope carries public facts only: the key, runtime, instance, endpoints, transports, repository identities and version. The repository identity is a digest of its root commits, so two clones of one repository match and an unrelated one does not.

**The sources.** - Multicast on the local segment, the preferred source.
- Broadcast, a declared fallback, off by default and disabled in this repository.
- Rendezvous: every Majordomus server answers `mesh.register`, so any declared hub hands back the envelopes it holds.
- Seeds: endpoints dialed directly; this repository declares none.
- The tailnet: a provider reads `tailscale status --json` every 60 s and asks each online peer on 8791 and 8741.

**The registry.** One registry deduplicates by node id across sources: a node heard on multicast and returned by a hub is one record with two sightings. It holds at most 256 nodes, never evicts a trusted record for space, protects against replay per instance, lets presence decay after 60 seconds and expires a record after 15 minutes. It is in memory and gone with the process.

The command line, HTTP, MCP and the Cockpit are projections of the registry and hold nothing of their own.

**In this design.** The edge design borrows the principle, not the mechanism. Being found on a network does not make the edge a trusted peer, and a surface the registry discovers is not thereby published: the exposure policy decides. Conversely, the edge does not need discovery at all; it is configured with one declared origin.

**Pitfalls.** - Turning automatic discovery into automatic permission. A found node under `deny_unknown` is listed and trusted for nothing.
- Treating an address as identity. A DHCP lease moves; a key does not.
- Reading "no nodes" as "no peers". Multicast does not cross the router or the tailnet; check the hubs and the tailnet provider.

**Evidence.** `majordomus mesh status` lists the providers, their tallies and the refusals by reason (`signature`, `version`, ...); `majordomus mesh nodes` lists one row per node and runtime. A rising `signature` count points at a broken or hostile sender.

Sources: `docs/MESH.md:13`, `docs/MESH.md:137-157`, `ADR 0050:44-92`, `docs/MESH.md:1424-1430`, `.ai/repo/mesh/majordomus.yaml:65-74`.

#### Multicast discovery

*The preferred discovery source: every runtime sends a signed envelope to the UDP group 239.255.77.77, port 7741, every 15 seconds, with a TTL of 1. It finds runtimes on the same machine and the same LAN segment, and nothing beyond.*

- Group 239.255.77.77, port 7741, TTL 1, interval 15 s, as committed in the mesh declaration.
- Each envelope is signed and at most 1200 bytes.
- Sockets bind with SO_REUSEADDR and SO_REUSEPORT, so every runtime on one machine hears the group.
- TTL 1 keeps it on one segment; it does not cross a router or the tailnet.

**What it is.** IP multicast sends one datagram to a group address, and the network delivers a copy to every host that has joined the group. Addresses in 239.0.0.0/8 are administratively scoped, meant for use inside one organisation. Majordomus uses the group 239.255.77.77 on UDP port 7741 as a shared notice board for runtimes of the same repository.

**How it works.** Every 15 seconds each runtime sends its signed envelope to the group. Every runtime that receives one passes it through the verification path and, if it survives, records or refreshes the sender in its registry.

The sockets are bound with `SO_REUSEADDR` and `SO_REUSEPORT`, so several runtimes on one machine (the primary checkout and each linked worktree) can all bind port 7741 and all hear the group. A server bound to `0.0.0.0` advertises its interfaces' addresses; one bound to loopback advertises an address no other machine can dial.

**Why it stays on one segment.** The TTL of 1 means the first router discards the datagram, which is the point: the mesh is not meant to announce itself beyond the local network. Two further limits apply in practice. The tailnet carries unicast traffic between its peers and does not route this multicast, and the macOS firewall drops it inbound unless the executable is admitted.

So multicast finds the worktrees of one machine and the machines on one LAN. Everything else is found through hubs and the tailnet provider.

**In this design.** The edge runs on a PaaS slug, on a network the owner does not control, so it never hears or sends this group. That is intended: an edge that announced itself on the platform's network, or listened for announcements there, would widen the surface the design tries to shrink.

**Pitfalls.** - Expecting multicast to find a machine on another segment or across the tailnet.
- A runtime on loopback: it is heard but cannot be dialed back.
- A firewall that admits the installed release but not a build under a worktree's `target/`: that build is heard only outbound.

**Evidence.** `majordomus mesh doctor` runs its `udp`, `multicast` and `firewall` checks and exits 10 when one fails, naming the remedy. The group, port, TTL and interval are read from `.ai/repo/mesh/majordomus.yaml`.

Sources: `.ai/repo/mesh/majordomus.yaml:65-70`, `docs/MESH.md:139-144`, `docs/MESH.md:171-178`, `docs/MESH.md:942`, `docs/MESH.md:961-962`, `docs/MESH.md:36-41`, `RFC 2365 (administratively scoped IP multicast)`.

#### Mesh hub

*A Majordomus server that runs with nobody working, on port 8791, so that machines on different segments can find each other through it. The repository declares hubs on jetson, lundra, rpi4 and the owner's two MacBook Pros, each installed and updated as a service.*

- Every Majordomus server is a rendezvous: mesh.register verifies a signed envelope and answers with the envelopes it holds.
- Declared hubs: jetson and lundra by LAN and tailnet address, rpi4 and two MacBook Pros by tailnet address, all on port 8791, asked every 30 s.
- A hub that does not answer is asked less often, the interval doubling per failure up to eight times, and delays nothing else.
- majordomus mesh hub install writes the launchd or systemd units; an hourly agent follows the release.

**What it is.** A session's server ends when its last client leaves, so a machine is reachable on the mesh only while someone works on it. A hub is a server started with `serve --host 0.0.0.0 --port 8791 --idle 0` in a dedicated checkout, kept running by the host's service manager. Machines that cannot hear each other's multicast register with it and learn about each other.

A hub is a meeting point, not an authority. It hands out signed envelopes; each receiver verifies them and applies its own trust list.

**How it works.** Every server registers with every declared hub it can reach, one thread per hub with a 5-second bound per request. `mesh.register` accepts a signed envelope, verifies it exactly as a datagram, and answers with the envelopes it holds. Each of those carries its own signature, so a poisoned hub can withhold nodes but cannot invent one.

A hub that does not answer is asked less and less often: the 30-second interval doubles per failure, up to eight times. A server whose every hub is unreachable still starts, discovers and links over multicast exactly as one with none.

**The declared hubs.** - jetson: LAN 192.168.100.30 and its tailnet address.
- lundra: LAN 192.168.100.10 and its tailnet address.
- rpi4 and the owner's two MacBook Pros: tailnet address only, because their LAN addresses are DHCP leases that move.
- The hosted hub on Gigalixir, over HTTPS, now scaled to zero.

All private hubs listen on port 8791 and are asked every 30 seconds.

**Operating it.** A hub is written by `majordomus mesh hub install`, never by hand: a launchd agent on macOS (`RunAtLoad`, `KeepAlive`) or a systemd user unit on Linux (`Restart=always`). Install refuses a checkout on a branch, a machine the declaration does not name as a hub, and an executable that is not the installer's launcher.

Every hour an update agent runs `mesh hub update --apply`: it installs a newer release with provenance verified, restarts the hub onto it, and puts the previous release back if the hub does not answer with the new version within 90 seconds.

**In this design.** The mothership, proton, is meant to be such a meeting point, one that needs no interactive session. It has a node identity, but its key is not yet on the trunk's list: the pull request that adds it (#3628) is open. The public edge is a different thing: it forwards authenticated HTTP to one origin and is not listed as a hub. Signed mesh routes may pass the gate because the signature is their authentication, not because the edge trusts them.

**Pitfalls.** - Hand-written units. Before 2026-11-28 they drifted: one pointed at a deleted checkout and the hub was dead for eleven days.
- A host firewall that drops port 8791, which makes a hub nobody can register with.
- On Linux, a user unit without lingering starts at login, not at boot.

**Evidence.** `majordomus mesh hub` reads the units, the service state and `~/.local/state/majordomus/hub-update.json`, and exits 10 when no update has run within two hours or the hub serves an older release than is published.

Sources: `.ai/repo/mesh/majordomus.yaml:73-89`, `docs/MESH.md:957-968`, `docs/MESH.md:996-1075`, `ADR 0050:85-92`, `ADR 0199`, `docs/MESH.md:1080-1085`, `PR #3628`.

#### The hosted hub

*A Majordomus server on Gigalixir that served as the one public mesh hub, reached only over TLS, with its node key held as a platform secret. On 2026-12-12 the provider scaled it to zero after unauthenticated internet callers read its surface; it is the slug this paper turns into an edge.*

- ADR 0220 made it a rendezvous only over TLS, with the key held as a secret and the mesh readable only by trusted callers.
- The seed is read from the platform variable MAJORDOMUS_MESH_NODE_SEED; the value never appears in the tree, a log or an answer.
- --advertise makes it announce its public URL instead of internal pod addresses.
- It was optional by design: a node that cannot reach it backs off and keeps every other path.
- Since 2026-12-12 it runs zero replicas, and a pull request to revoke its key is open.

**What it is.** Two of the owner's machines with no network path between them can still meet through a server both can reach. ADR 0220 (accepted) made the Gigalixir deployment of Majordomus that server: `https://prismatic-majordomus.gigalixirapp.com`, on the free tier, listed in the mesh declaration as the one public hub.

It was declared optional and never a dependency: one instance on a platform that can restart it.

**How it works.** - **TLS first.** An `https://` endpoint is reached over TLS with the certificate verified against compiled-in Mozilla roots; an `http://` endpoint with a public address is refused before connecting.
- **The key is a secret.** A dyno has no disk that outlives a boot, so `serve --node-seed-env MAJORDOMUS_MESH_NODE_SEED` derives the key from a seed in that variable and keeps one node id across boots. With the variable missing or malformed the mesh stays off.
- **It says where it is.** `--advertise` announces the public URL, not internal addresses.
- **The mesh is read by the trusted.** Mesh reads answer a remote caller only with a request signed by a listed key.

**The exposure.** Decision 4 of ADR 0220 protected the mesh reads, but the rest of the read surface stayed open to any caller, as ADR 0126 allows beyond loopback, and the Procfile started `serve --host 0.0.0.0` with no authentication. On 2026-12-12 Gigalixir reported unauthenticated requests from the internet, including crawlers, reaching `/mcp`, `/api/v1/*`, `/ui` and `/cockpit` with successful responses, and scaled the application to zero replicas. The paper treats this as the exposure.

**What followed.** The incident record names the response: revoke the hub's key from `trust.allow` (pull request #3619), and add a fail-closed rule that a caller from another host without a valid token reaches nothing but health and signed mesh routes (I5155, pull request #3621). As of 2026-12-13 both pull requests are open, so the trunk's declaration still lists the hub's key and `docs/MESH.md` still describes the hub as live. The record says the application is not to be scaled up before the gate is verified from another host.

**In this design.** The same slug is the candidate edge. The lesson carried over is direct: a public process must authenticate before it forwards or answers, and the slug must hold nothing worth stealing. In the new role it would not be a mesh hub at all; the private mesh keeps its own paths through the home hubs and the tailnet.

**Pitfalls.** - Scaling the application up because "hosting exists" before the gate is on the trunk, deployed and verified.
- Treating a leaked seed as anything but a key compromise. Rotation is a new seed, a new listed key, and the old one removed.
- Reading the documentation of the hub as its current state.

**Evidence.** The Procfile line that started it is generated: `deploy/gigalixir/Procfile` passes `--advertise` and `--node-seed-env` from the deployment object. `majordomus_deployments_observed` reports what each deployment was last seen serving.

Sources: `ADR 0220:32-110`, `docs/MESH.md:112-117`, `docs/MESH.md:174-178`, `docs/MESH.md:281-296`, `docs/MESH.md:970-978`, `deploy/gigalixir/Procfile:7`, `commit c5fac20cb6be: .ai/repo/knowledge/curated/the-hosted-hub-was-exposed-and-its-key-revoked.md`, `PR #3619`, `PR #3621`.

#### Trust list

*The list of Ed25519 public keys a repository's mesh trusts, committed in its mesh declaration under deny_unknown. A key that is not listed is observed and trusted for nothing, and a machine whose own key is unlisted keeps its mesh closed.*

- The policy is deny_unknown: a valid unknown key is recorded, listed and refused at the handshake.
- The trunk's declaration lists seven keys: six of the owner's machines and the hosted hub.
- A working tree may narrow trust and never widen it; tofu is honoured only from the trunk, and CI refuses a committed tofu.
- A key withdrawn from the list loses its links when the server reads the change, with no restart.
- A machine whose own key is unlisted binds no multicast socket, registers with no hub and opens no link.

**What it is.** The `trust` section of `.ai/repo/mesh/majordomus.yaml` names a policy and, under `allow`, a list of public keys, each with a comment naming the machine. Three policies exist: `deny_unknown` (the default), `allowlist` (the same plus the list) and `tofu` (trust on first use, a development convenience that every listing names as such).

This repository uses `deny_unknown` with seven keys: two MacBook Pros, the iMac, jetson, lundra, rpi4 and the hosted hub. This paper gives the count only, never a key or fingerprint.

**How it works.** Trust is a precondition of a link, not a link. A key in the list may complete the handshake; an unknown key is observed, listed and refused `untrusted` if it dials. A node id reappearing under a different key is rejected under every policy.

The list is read with every new generation of the repository. A key withdrawn from it loses its links at once and its next hello is refused, with no restart. The machine's own key is trusted as itself, which is what lets two worktrees of one machine link.

**Which copy is obeyed.** When the trunk holds a committed copy of the declaration, a checkout obeys its working tree's copy with every widening removed: the mesh is on only if the trunk's is, the policy is no looser, and every key, endpoint and seed must also be in the trunk's copy. A contributor's branch checked out for review therefore cannot make the reviewer's runtime trust the author's key.

`mesh doctor` fails its `trust-root` check naming each ignored line, and `scripts/ci/mesh-check` refuses a committed `tofu`.

**A closed mesh.** Under `deny_unknown`, a machine whose own key is not in the list keeps the mesh closed: no multicast socket, no hub registration, no seed dialed, no link. Without that rule, a contributor's clone of a public repository would announce itself and dial every endpoint the repository commits, while every peer refused it.

`mesh status` gives the reason with the key to list, and the session briefing says `Mesh: CLOSED`. Listing the key and committing it opens the mesh with no restart.

**In this design.** The edge is not on the list and does not need to be. It forwards HTTP; it does not link, claim or publish. Even if it were found on a network, discovery would only list it. The hosted hub's key is the cautionary case: a key held on a public platform is a key whose compromise is a mesh compromise, which is why its revocation is the first act of the incident response.

**Pitfalls.** - Editing the list on a branch and expecting it to take effect. Only the trunk widens trust.
- A `tofu` policy on a shared network: every key on the segment that knows the repository identity can link.
- Printing keys in documents. A key is public, but this paper names none, by house rule.

**Evidence.** `majordomus mesh identity` prints this machine's key for the list. `majordomus mesh doctor` fails its `trust` check with the key and the remedy when it is unlisted, and its `runtime` check reads `closed`.

Sources: `.ai/repo/mesh/majordomus.yaml:90-106`, `docs/MESH.md:180-230`, `docs/MESH.md:949-955`, `ADR 0050:44-77`.

#### Enrolment

*The one step that joins a machine to a repository's mesh: majordomus mesh enrol lists the machine's public key in the trust list, and the change is committed on the trunk. On an enrolled machine every server a session starts binds all interfaces, so peers can dial it.*

- mesh enrol creates the node identity if needed, adds its key to trust.allow and refuses an edit that would not parse back.
- A machine is enrolled when the trunk commits an enabled declaration that lists its existing key.
- An enrolled machine's servers bind 0.0.0.0 when no flag or variable names an interface.
- MAJORDOMUS_HTTP_HOST=127.0.0.1 keeps an enrolled machine on loopback.
- ADR 0234, which introduced this, is still marked proposed although the documentation describes it as in force.

**What it is.** Enrolment is the act by which a repository says "this machine is one of ours". It names a machine by its key, not by its address or its clone. Running `majordomus mesh enrol` on the machine adds the public key to `trust.allow` under a comment naming the machine, creating the node identity first when there is none. It is idempotent: a listed key changes nothing. The comments and other lines stay as they were.

Then the file is committed. Until it reaches the trunk, nothing opens.

**What "enrolled" means.** ADR 0234 defines it precisely. A machine is enrolled when all of these hold:

- the trunk holds a committed copy of the mesh declaration;
- the declaration in force (the working tree's, narrowed to the trunk's) is enabled;
- this machine's identity file already exists;
- its public key is listed literally in `trust.allow`. A `tofu` policy enrols nobody.

**Binding all interfaces.** Before ADR 0234, a session's server bound loopback and advertised `127.0.0.1`, which nobody could dial. On 2026-11-22 the four machines of the fleet were linked only because a person had started a hub by hand on each one.

Now, on an enrolled machine, a server that no flag and no `MAJORDOMUS_HTTP_HOST` places binds `0.0.0.0`, in the primary checkout and in linked worktrees alike, and logs which key and declaration made it do so. A machine nobody listed stays on loopback.

**The opt-out.** `MAJORDOMUS_HTTP_HOST=127.0.0.1` keeps an enrolled machine on loopback, and an explicit `--host` still binds where it says. The variable belongs to the machine and nothing tracked can set it. The earlier rule "no tracked file can move the bind" became "no tracked file alone can move it": the file lists keys, and only the machine holding a listed private key answers yes.

**In this design.** Binding `0.0.0.0` on the home LAN puts the read surface in reach of every host on that LAN, unencrypted; ADR 0234 accepts that for enrolled machines on the owner's networks. It must never be confused with publication. The edge reaches the origin over the tailnet, and the public flip waits on the gate, not on enrolment.

**Pitfalls.** - Enrolling on a branch and waiting for it to work. The trunk's copy decides.
- A macOS firewall that does not admit the executable: the server binds every interface but can only dial out. `sudo majordomus mesh firewall apply` admits the installed releases.
- Relying on the record status: ADR 0234 still says `proposed` while `docs/MESH.md` and `docs/MCP.md` describe it as how the product works.

**Evidence.** `majordomus serve status` reports the resolved bind as `desired.host`. `majordomus mesh doctor` passes its `trust` check once the key is listed and names the remedy until then.

Sources: `ADR 0234:30-95`, `docs/MESH.md:18-50`, `docs/MCP.md:361-430`, `docs/generated/modules/mesh.md:202-216`, `docs/MESH.md:908-925`.

#### The mesh journal

*The replicated log through which linked runtimes cooperate: every session, claim, handover and review is a signed event, and every runtime folds the same events into the same state. Links are admitted by a 14-check handshake, and replication compares marks instead of flooding.*

- A link is admitted only by a signed hello and welcome that pass fourteen ordered checks.
- Events are signed by their origin's key; a relay can withhold an event but cannot forge or alter one.
- Delivery is at-least-once and application is idempotent; exactly-once is not promised.
- Each sync round exchanges marks and only the events the other side lacks, in both directions.
- Only session metadata, claims, handovers, reviews and a few typed records travel; source code never does.

**What it is.** Once two runtimes trust each other, they cooperate through one journal of signed events. The event kinds are `session_opened`, `session_closed`, `claim_acquired`, `claim_released`, `handover_published`, `handover_consumed`, `review_requested`, `review_answered`, `review_withdrawn`, `session_beat`, `build_cache_offered`, `build_cache_withdrawn` and `record_written`.

Each event carries its stream, a dense sequence number, a Lamport stamp, the repository identity, the origin's key, a body and an Ed25519 signature over all of it.

**The handshake.** A dialer posts a signed hello to `POST /api/v1/mesh/link/hello`. The answerer checks, in a fixed order, that cooperation is running, the message is within 900 KiB, it is well formed, the signature verifies, the timestamp is within 300 seconds, the nonce is well formed, the protocol ranges meet, it is not a self-link, it is addressed to this runtime, the repository matches, the key is trusted, the hello is not older than the live link, the nonce is new, and the peer table has room.

The replay checks come after trust, so a stranger cannot fill the nonce cache.

**Replication by marks.** A sync request carries the dialer's marks (for each stream, the highest sequence it holds and its beat) and the events the answerer lacks; the answer does the same the other way. One round replicates both ways, and once marks agree, rounds carry no events. A runtime joining late gets exactly what its marks lack.

Within a stream events apply in sequence order; across streams the fold orders by Lamport stamp, stream and sequence, so arrival order never changes the state. Every runtime with the same events computes the same digest.

**What it guarantees.** - Authenticity end to end: a consumer verifies the origin's key, so a relay can withhold but not forge.
- At-least-once delivery with idempotent application.
- Bounds: 48 KiB per event, 32 KiB per handover body, 1 to 64 paths per claim.

Not guaranteed: exactly-once delivery, strong consistency or linearisable claims, confidentiality on the wire, operation across a WAN or through NAT. A claim is admission on one runtime plus a deterministic winner when two meet, not a lock across machines.

**In this design.** The journal is the reason signed mesh routes may pass the gate without a bearer token: a hello or sync is authenticated by its signature and checked against the trust list before anything else. The edge never becomes a party to the journal. It holds no key and folds no events, so a captured edge cannot claim, publish or answer a review.

**Pitfalls.** - Treating a claim as a lock. A partition lets both sides claim; the conflict is named after healing.
- Reading `mesh state` digests across runtimes at different compaction points; compare live claims instead.
- Assuming the link is encrypted. Only an `https://` hub is; links to advertised addresses are cleartext and kept to private networks and the tailnet.

**Evidence.** `majordomus mesh peers` lists machines, runtimes, sessions and each link's state; `majordomus mesh events` pages the journal; `majordomus mesh state` prints the folded counts and the digest. `majordomus monitor --follow` shows sessions, claims, handovers and reviews from every machine in one stream.

Sources: `docs/MESH.md:232-279`, `docs/MESH.md:281-296`, `docs/MESH.md:378-421`, `docs/MESH.md:1504-1513`, `README.md:438-449`, `ADR 0067`.

#### The generator

*The deployment object .ai/repo/deployments/majordomus.yaml is the only description of the slug. majordomus generate renders it into the Gigalixir Procfile, the buildpack hooks and the Dockerfile, and generate --check refuses a hand edit to any of them.*

- One declaration, several rendered files: deploy/gigalixir/Procfile, the compile, detect and release hooks, and deploy/Dockerfile.
- Each rendered file opens with a banner naming its source and the command that regenerates it.
- generate --check compares the committed files with a fresh render and fails on any difference.
- A clean check proves the files match the declaration; it does not prove the declaration or the running deployment is right.

**What it is.** A deployment object is a typed YAML record (`schema: deployment/v1`) that describes how this repository's executable is built and served: the package and binary, the build inputs, the listen block, the provider and its URL. For the Gigalixir application it is `.ai/repo/deployments/majordomus.yaml`.

The generator, `majordomus generate deployment`, is the only writer of the files the platform reads.

**How it works.** The generator renders three kinds of file from the one object:

- `deploy/gigalixir/Procfile`, whose `web` line starts `majordomus serve` on the platform's `PORT`, with `--advertise` and `--node-seed-env` taken from the object;
- the inline buildpack's hooks under `deploy/gigalixir/bin/`: `compile`, `detect` and `release`;
- `deploy/Dockerfile`, which builds the GHCR container image.

What is pushed to the platform is assembled from the object's build inputs at one commit, never the whole repository.

**The check.** `majordomus generate --check` renders again in memory and compares byte for byte with what is committed. A hand edit, or a change to the object without regenerating, fails the check, and CI refuses the merge or deploy. The rendered files say so in their banner: "Do not edit: `majordomus generate --check` refuses a hand edit."

**In this design.** The edge is to be declared on the same object: an `edge:` block naming the overlay bootstrap and the `serve --edge` flags (I5172). Without that block the rendered files stay byte-identical to today's, which is the test that adding the feature changes nothing for a deployment that does not use it.

This also answers who may change the public surface: only a reviewed commit to the object, not a hand edit on the platform.

**Pitfalls.** - Taking a clean `generate --check` as proof of a correct deployment. It proves consistency, not correctness.
- Reading fields the generator ignores as running settings. The object itself says `region`, `machines` and `resources` are required by the schema and read by no generated file.
- Changing platform configuration by hand, outside the object.

**Evidence.** `majordomus generate --check` exits non-zero naming each stale file. `majordomus_deploy_check` (`GET /api/v1/deployments/check`) says whether the declared deployments would work, and `majordomus_deployments_observed` what each was last seen serving.

Sources: `.ai/repo/deployments/majordomus.yaml:1-20`, `deploy/gigalixir/Procfile:1-7`, `deploy/Dockerfile:1-5`, `README.md:654-658`, `docs/generated/capabilities.md:107-111`.

#### algoglyph

*A sibling project of the owner's: a static gallery of algorithms and physical systems drawn live in the browser, whose computations are also offered as MCP tools. Everything runs from Rust compiled to WebAssembly, served by GitHub Pages with no server behind it.*

- At the time of writing the gallery has 447 live plates, 1773 planned, and 21 comparison labs.
- Four Rust crates hold 13 kernels, 39 Rhai packages and one capability registry.
- Two WebAssembly modules run in the page; the lab module is the native MCP server compiled to wasm.
- The site derives 52 MCP tools and their files at build time and is deployed to GitHub Pages.
- No tool call reaches a remote server: the computation happens in the visitor's browser or a local process.

**What it is.** algoglyph is a gallery of plates. Each plate is one algorithm or physical system running live in the browser, with its parameters as controls and its state as readouts: comparisons and writes for a sort, frontier size for a search, energy drift for an integrator. The README counts are derived from the catalogue: 447 live plates and 1773 planned, 21 comparison labs, in 14 wings.

It is a static site: Vite, TypeScript, p5.js, Alpine.js and Flowbite Pro, with nothing loaded from a CDN.

**How it works.** The delivery chain runs in one direction:

- **Rust**: four crates (cli, kernels, lab, runtime) with 13 kernels and 39 Rhai packages, validated by one capability registry.
- **WebAssembly**: `algoglyph_kernels.wasm` and `algoglyph_lab.wasm`, built for `wasm32-unknown-unknown`.
- **Derived pages**: the build writes `capabilities.json`, `.well-known/mcp.json`, `mcp/tools.json` and one file per tool.
- **GitHub Pages**: two workflows deploy; production serves `revision.txt` and is verified in a real browser after every deploy.

**Its MCP server.** Every registered capability is one MCP tool, named from its id with dots made underscores. The native server speaks JSON-RPC 2.0 on stdio, revision `2025-06-18`, and marks every tool read-only, idempotent and closed-world. The same function, `algoglyph_runtime::mcp::reply`, answers in four places: the native binary, the lab module in a WebMCP worker, the service worker behind `POST mcp`, and the Node host Claude Code installs.

Seven tools return answers that carry a certificate a short checker verifies.

**In this design.** algoglyph is the counterexample that keeps the edge honest. Its ordinary computation never needs the home origin, and review 1 states that it must not depend on it. The algoglyph chapter sets out what the edge would and would not add. In short: nothing for the computation, possibly an authenticated route to private data later, under the same exposure policy.

**Pitfalls.** - Making a static, local tool depend on the availability of a home server.
- Assuming the site can serve MCP to a client outside the browser. GitHub Pages runs no server; such a client uses the install line, which runs the same module locally.
- Expecting Majordomus to list algoglyph's tools: that integration is blocked on Majordomus 1.5.0, which cannot register a repository's executable capability.

**Evidence.** The live site is `https://korczis.github.io/algoglyph/`; its server card is `.well-known/mcp.json` and its tool list `mcp/tools.json`. Locally, `algoglyph capabilities mcp` starts the native stdio server, and `curl -fsSL https://korczis.github.io/algoglyph/install.sh | sh` installs the Node host after checking every file's SHA-256.

Sources: `algoglyph/README.md:32-40`, `algoglyph/README.md:86-98`, `algoglyph/README.md:123-152`, `algoglyph/docs/ARCHITECTURE.md:9-41`, `algoglyph/docs/ARCHITECTURE.md:279`, `algoglyph/crates/algoglyph-runtime/src/mcp.rs:1-28`, `MJ-TR-0257 review 1, section 10`.

#### WebMCP

*A browser API, proposed by Chrome, through which a web page registers tools that an AI agent in the browser can call. algoglyph registers every tool of its native MCP server on document.modelContext and answers each call from WebAssembly in a Web Worker, byte for byte as the native server would.*

- The page calls document.modelContext.registerTool once per tool, with the native name, schemas, annotations and an execute function.
- The module loads only when the browser offers modelContext; other visitors load nothing more.
- MCP annotations are translated: openWorldHint becomes untrustedContentHint, a destructive write becomes consequentialHint.
- It runs in Chrome 149 and Edge 150 under an origin trial, or in any Chromium started with --enable-features=WebMCP.
- Playwright checks in CI and after every deploy compare every call with the native server, byte for byte.

**What it is.** MCP normally connects an agent host to a server process. WebMCP moves the server into the page: a site registers tools on `document.modelContext`, and an agent running in the browser lists and calls them. Chrome runs it as an origin trial from version 149 and Edge from 150; Firefox and Safari have none.

algoglyph adopted it in its ADR 0016 because its production is a static site that cannot host a server.

**How it works.** One line in `src/main.ts` imports `src/webmcp/` only when `'modelContext' in document`. `registerTools` asks the host for the native `tools/list` and calls `registerTool` once per entry with its name, title, description, input and output schemas, annotations and an `execute` function, all under one `AbortSignal`.

`execute` passes the input unchanged to a Web Worker, which runs the lab module through `CapabilityHost`. The browser validates nothing and fills no default; the kernel validates, on the path every interface shares.

**Annotations.** WebMCP's tool annotations are not MCP's. The browser keeps `readOnlyHint`, `untrustedContentHint`, `consequentialHint` and `debugging` and drops the rest. `webmcpAnnotations` therefore derives the browser's hints from MCP's: `openWorldHint` (default true) becomes `untrustedContentHint`, and a tool that is not read-only and is destructive becomes `consequentialHint`. MCP's `idempotentHint` has no counterpart.

**One answer on every path.** The same lab module answers four ways in: WebMCP in the page, the service worker behind `POST mcp`, the Node host that Claude Code starts over stdio, and the native binary. Because each wraps the one Rust function, `algoglyph_runtime::mcp::reply`, names, schemas, results and refusals are the same bytes on every path.

That is why the tests compare against the native server and never against the page's own code.

**Operating it.** A visitor's Chrome offers the API to the origin only when the page carries a valid trial token. The token's single home is `config/webmcp.yaml`; the build writes the `origin-trial` meta tag only when it is set. At the time of writing it is empty, so the live tools answer only a browser started with the feature flag.

**In this design.** WebMCP is the clearest case of computation without an origin. The agent, the page, the worker and the module all run in the visitor's browser; GitHub Pages only delivered the files. No request reaches any server of the owner's, so the edge and the home origin have nothing to add to a call and nothing to lose if they are down.

**Evidence.** `algoglyph/test/webmcp.test.ts` (vitest) checks the registered tools against the manifest and the reference fixtures. `algoglyph/scripts/webmcp-check.mjs` drives Chromium with `--enable-features=WebMCP` through Playwright, on the built site in CI and on production after every deploy, and requires every example of every tool to return the server's text byte for byte.

Sources: `algoglyph/src/webmcp/index.ts:1-17`, `algoglyph/src/webmcp/index.ts:33-89`, `algoglyph/src/webmcp/index.ts:129-135`, `algoglyph/src/main.ts:1468`, `algoglyph/docs/ARCHITECTURE.md:456-497`, `algoglyph/.ai/repo/adrs/0016-webmcp-the-page-is-an-mcp-server-for-browser-agents.md`, `algoglyph/config/webmcp.yaml:1-20`, `algoglyph/.github/workflows/ci.yml:222-229`, `algoglyph/.github/workflows/verify.yml:79-87`.

### The edge

#### The slug (Gigalixir)

*A small container on a platform-as-a-service, behind the platform router. It is the only machine in this design with a public name, and for that reason alone it becomes the edge.*

- The platform router terminates public TLS and forwards plain HTTP to the slug on one port.
- The slug has no raw listening ports, no TUN device and no CAP_NET_ADMIN.
- Its 256 MB of memory is a declared hypothesis, not a measurement.
- It was scaled to zero on 2026-12-12 and stays dark until the acceptance set holds.

**What it is.** "Slug" is the platform's word for a built, runnable copy of an application. On Gigalixir it runs as a container behind the platform's own router. The router owns the public hostname, terminates TLS and passes each request to the container's single HTTP port, named by the `PORT` variable. The container sees only what the router forwards: it cannot listen on another port and cannot create network devices.

**How it works.** Three connections are involved, and they are easy to conflate. The client speaks TLS to the platform router. The router speaks to the slug inside the platform's network. The slug, in this design, speaks to the origin over the tailnet. Only the first is public. Review 1 corrected the earlier claim that TLS ends in the slug: it ends at the router, so the slug never holds a public certificate.

**In this design.** The deployment object `.ai/repo/deployments/majordomus.yaml` describes the slug, and the generator renders its Procfile. Today that Procfile starts the whole Majordomus server. Under ADR 0257 it would start userspace tailscaled and `serve --edge` instead, and the slug would hold no capability of its own. That is the edge.

**Operating it.** - Replicas are set on the platform, not in the repository; the slug is at zero today.
- Secrets such as the overlay join key live in the platform configuration, never in a tracked file.
- What the platform actually serves is read back with `majordomus served show`, not assumed from the YAML.

**Pitfalls.** - Reading `region`, `machines` or `resources` in the YAML as facts about the running replica: the generated files do not read them (review 1, §9).
- Treating 256 MB as enough for the application plus `tailscaled` before I5182 measures both.
- Assuming a generic "metered" cost instead of the actual tier.

**Evidence.** The current Procfile line and the declared memory are in the repository (`deploy/gigalixir/Procfile:7`, `majordomus.yaml:73`). The scale-to-zero is recorded in ADR 0257's context. Runtime memory, CPU and cost are owed by I5182; which artifact runs where is owed by I5181.

Sources: `deploy/gigalixir/Procfile:7`, `.ai/repo/deployments/majordomus.yaml:73,81,94-98`, `ADR 0257 Context`, `review 1 P1-6, §9`, `docs.gigalixir.com/concepts`, `I5182`.

#### The edge

*The public slug in its new role. It authenticates each request, removes what the client may not assert, and forwards only what the exposure policy publishes, over the tailnet, to one origin.*

- The edge holds no capability of its own beyond liveness, readiness and the signed mesh routes.
- It is a chokepoint, not the only guard: the origin decides every request again.
- It never retries a request whose outcome is uncertain.
- A captured edge is part of the threat model, with a stated blast radius.

**What it is.** An edge is the first machine a public request reaches that belongs to the service operator. Here it is the slug, running the Majordomus binary in an edge mode. It sits between the platform router and the home origin, and its job is narrow: decide whether a request may pass, and if so, carry it to the origin and carry the answer back.

**How it works.** For each request the edge checks the credential at the gate. It strips client-supplied forwarding and authorization headers, sets the trusted ones itself, and matches the path against the routes derived from the exposure policy. A request no route names is refused. A matched request goes through the local SOCKS5 port of userspace `tailscaled` to the origin, and the response streams back on the same connection.

**In this design.** The edge closes the 2026-12-12 exposure by construction: the surfaces that were anonymously readable no longer live on the public machine at all. But review 1 (P0-1) showed that authentication at the edge is not authorization at the origin. The origin therefore receives a verified authorization context and decides each request itself; the edge's own credential never carries the authority of a local caller.

**Operating it.** The edge is stateless, so scaling it to zero loses nothing and is the rollback. It moves through the gate lifecycle: dark today, a candidate only with limited verification traffic, published only after positive and negative evidence. Owner devices never need it: they reach the fleet directly over the tailnet.

**Pitfalls.** - Treating a request forwarded by the edge as a loopback caller, which reopens the bypass ADR 0126 closed.
- Taking a `401` as proof that nothing was forwarded; only the origin's correlated log proves that.
- Leaving a second public entry, such as Funnel, enabled without the same origin-side rule.

**Evidence.** Nothing is built yet. I5173 owes the end-to-end tests (anonymous refused, authenticated forwarded, spoofed header replaced); I5175 owes the negative probes and the blast radius; I5181 owes the lifecycle evidence for the deployed artifact.

Sources: `ADR 0257 Decision 2`, `docs/EDGE.md "Hardening"`, `review 1 P0-1, P0-4`, `ADR 0126`, `I5173`, `I5175`.

#### Reverse proxy

*A server that accepts requests on behalf of another server, forwards them and returns the answers. The edge's first release is one: an authenticated reverse proxy in front of one origin.*

- HTTP calls it a gateway: an intermediary acting as the origin server for the client.
- It sets the forwarding headers itself and never trusts the ones the client sent.
- It gives routing and balancing; it does not by itself give DNS or a NAT gateway.
- Streams (WebSocket, SSE) must pass through it unbuffered.

**What it is.** RFC 9110 names three kinds of HTTP intermediary: a proxy chosen by the client, a gateway that the client takes for the origin, and a tunnel. A reverse proxy is the gateway. The client addresses a public name, and the proxy, not the client, decides which upstream server answers. The client does not see the upstream and cannot address it.

**How it works.** The proxy terminates the client's HTTP request, chooses an upstream, opens or reuses a connection to it, forwards the request and streams the response back. It adds `Forwarded` or `X-Forwarded-For` so the upstream knows who asked. Because any client can send those headers too, a correct proxy removes the incoming values first and writes its own (RFC 7239, §8).

**In this design.** The edge is this proxy. Its upstream is one origin, reached through userspace `tailscaled`. The first release ships two of the five functions, proxy and router, and both come from it directly. A balancer (only ever for interchangeable reads), DNS and NAT were considered and deferred; none is part of the first release.

**Operating it.** - Bound every buffer and timeout, so a slow client cannot hold memory without limit.
- Pass WebSocket upgrades in both directions and keep the `Origin` header the Cockpit checks.
- Flush server-sent events as they are written.
- Drain in-flight requests before a replica stops (see draining).

**Pitfalls.** - Forwarding the client's `X-Forwarded-For`, so the origin trusts an address the client chose.
- Stripping `Origin` to "fix" a WebSocket refusal, which removes the protection instead.
- Retrying a non-idempotent request on another upstream after its answer was lost.

**Evidence.** I5173 owes the header test (a spoofed `X-Forwarded-For` is replaced by the edge's value); I5180 owes the streaming tests in a real browser. RFC 9110 §3.7 and RFC 7239 are the definitions used here.

Sources: `RFC 9110 §3.7`, `RFC 7239 §8`, `docs/EDGE.md "Hardening" rule 1`, `review 1 P1-6, §9`, `I5173`, `I5180`.

#### Health checks

*A health check asks a server whether it is alive and whether it is ready to take work. Readiness tells the edge when to answer with an honest 503; it never proves that a server is the right one for a request.*

- Liveness asks "is the process running"; readiness asks "may it take traffic now".
- Majordomus serves both, at /api/v1/live and /api/v1/ready, and a richer report at /api/v1/health.
- A 200 from /ready says nothing about the repository, runtime, session or execution a request needs.
- With one origin, readiness decides only between forwarding and a truthful 503.

**What it is.** A health check is a small request a proxy or orchestrator sends on a schedule to an upstream, and a rule for what to do with the answer. Two questions are usually separated. Liveness: is the process alive at all, or should it be restarted? Readiness: should it receive traffic right now, or is it starting, draining or overloaded? Mixing the two restarts servers that were only busy.

**How it works.** The checker calls a path such as `/api/v1/ready` every few seconds with a short timeout. After a number of failures it marks the upstream down; after a number of successes, up again. The thresholds trade detection speed against flapping. A passive variant watches real responses instead and ejects an upstream after repeated errors, which is what service meshes call outlier detection.

**In this design.** The first release has **one origin**. Readiness therefore chooses only between forwarding and answering `503`. Spreading work across the fleet by readiness alone was withdrawn after review 1 (P0-2), because proton and lundra hold different repositories, runtimes and executions. Suitability is a property of the request, and the balancer page explains which reads may later be spread.

**Operating it.** - Probe from the edge, through the same tunnel requests take, so a broken path shows as not ready.
- Keep the readiness path cheap and free of authorization, but free of detail too: liveness may be public, diagnostics may not.
- Turn readiness off first when stopping a replica, so new work stops arriving before in-flight work ends.

**Pitfalls.** - Treating `/ready = 200` as permission to send any request to that server.
- Promising "no 5xx": when the only origin is down, `503` is the correct answer.
- Exposing topology or version detail on a public health route.

**Evidence.** The routes exist and are registered capabilities (`health.live`, `health.ready`, `health.report`). The edge's behaviour on an unready or absent origin is owed by I5174, which requires a defined answer for new reads, unsent requests, executed mutations, broken streams and an all-down fleet.

Sources: `docs/generated/capabilities.md:166-168`, `review 1 P0-2`, `I5174`, `ADR 0202`.

#### serve --edge (axum)

*The edge is not a separate proxy product. It is the Majordomus binary started in an edge mode on its asynchronous HTTP path, so authentication and forwarding live in the same tested code as the rest of the server.*

- axum is a Rust web framework built on the tokio runtime and the hyper HTTP library.
- One binary means one set of tests and one release, not a Caddy sidecar beside the server.
- The slug still runs two processes: the application and tailscaled.
- Memory and CPU are measured for both together (I5182).

**What it is.** axum is a routing and middleware layer over hyper, the HTTP implementation, running on the tokio asynchronous runtime. The edge would be one of the server's modes:`majordomus serve --edge` with the declared origin and routes as flags rendered from the deployment object.

**How it works.** Each request passes a chain of middleware: authenticate, normalise the path, match a route, rewrite headers. The proxy handler then opens an upstream connection through the SOCKS5 port and copies bytes both ways. In an asynchronous server a slow client does not hold a thread, but it can still hold buffers, so each copy needs a bound and backpressure.

**In this design.** An independent consultation on 2026-12-13 preferred the single binary over a Caddy sidecar: fewer moving parts, and the trust rules are tested where they are written. The generator would put the flags into the Procfile, so the edge's configuration cannot drift from its declaration without `generate --check` refusing it.

**Operating it.** The process handles `SIGTERM` by stopping in order: it records the request, closes sessions and listeners and releases its lease, and ends at once if that has not finished within eight seconds. For the edge, that ordered stop is where draining belongs. If `tailscaled` dies while the application lives, the edge must report itself not ready rather than accept requests it cannot carry (I5179).

**Pitfalls.** - Calling the slug "one process" when it runs two.
- Buffering the Cockpit's stream in a middleware that waits for a complete body.
- Letting the edge mode inherit routes the full server would serve.

**Evidence.** Behaviour is owed by I5173, streams by I5180, RSS and CPU of the whole runtime by I5182. The ordered stop is documented for the existing server in `docs/MCP.md:52`.

Sources: `ADR 0257 Consequences (independent review)`, `docs/EDGE.md "Hardening"`, `docs/MCP.md:52`, `docs.rs/axum`, `I5173`, `I5182`.

#### Five functions, two shipped

*The owner asked for something between a balancer, proxy, router, DNS and NAT. The first release is an authenticated HTTP ingress to one origin: proxy and router ship from the reverse proxy, and the other three were considered and deferred, each to its own contract.*

- Proxy and router: the first release, from the reverse proxy itself.
- Balancer: considered, deferred; only reads proven interchangeable could ever be spread.
- DNS: considered, deferred; today one public record outside, the tailnet and dnsmasq inside.
- NAT: considered, deferred; proton masquerades its subnet privately, and nothing of it is reachable through the edge.

**What it is.** ADR 0257 Decision 3: the first release is an authenticated HTTP ingress to **one** origin, proton. Of the five functions the owner named, proxy and router ship, and both come from the reverse proxy. Balancer, DNS and NAT are listed in the ADR under "Considered, deferred": each would be its own contract with its own proof, and none is part of the shipped design. A reverse proxy is not an authoritative DNS server and not a NAT gateway.

**How it works.** - Proxy: the edge accepts and forwards; the tunnel is the route.
- Router: host and path pick the origin service; the route table is the allow-list.
- Balancer (deferred): several origins for one route, only for reads proven interchangeable.
- DNS (deferred): different answers inside and outside.
- NAT (deferred): a gateway that rewrites addresses for chosen inside services.

**In this design.** The first release is named for what it is: an authenticated HTTP ingress over an overlay, to one origin. Proxy and router ship with it. Balancing is deferred to I5174's rules on which reads are interchangeable; a mutation is never balanced. DNS and NAT already exist at home as dnsmasq and proton's masquerade, but neither is reachable through the edge, and each would need its own policy, grants and tests.

**Operating it.** Try the five functions in the interactive model below: each one names where it lives and whether it ships or is deferred. A role that is not in the first release has no route at the edge, so it cannot be reached by accident. Adding one is a change to the exposure policy, reviewed like any other widening of the public surface.

**Pitfalls.** - Advertising five functions when one ships.
- Assuming a balancer is safe because every backend answers `/ready`.
- Publishing internal names in public DNS while "adding DNS".

**Evidence.** The milestone `the-edge-is-declared-and-generated` covers proxy and routing only (I5172, I5173, I5178). The deferral of balancer, DNS and NAT is recorded in ADR 0257, "Considered, deferred".

Sources: `ADR 0257 Decision 3, "Considered, deferred"`, `review 1 §9`, `docs/EDGE.md`, `I5174`, `I5178`.

#### Load balancer

*A balancer spreads requests for one name across several upstreams. It is safe only when any of them would give the same answer; in this design that means some reads, later, and never a mutation.*

- Balancing assumes the upstreams are interchangeable for the request in hand.
- proton and lundra are not interchangeable: repository, runtime, session and execution differ.
- The first release has one origin, so it balances nothing.
- A lost answer to a mutation is reported, never retried on another upstream.

**What it is.** A load balancer keeps a pool of upstreams for one service and picks one per request or per connection. Picking can be round robin, weighted, by fewest outstanding requests, or by measured latency (see latency-aware routing). Health checks remove upstreams that stop answering. The balancer may work at layer 4, moving TCP connections, or at layer 7, reading HTTP.

**How it works.** The hidden assumption is that every upstream in the pool can serve every request routed to it. Stateless web servers in front of one shared database meet it. Majordomus servers do not: each serves its own checkout, keeps its own executions, and holds an execution's idempotency key only while it retains that execution (`docs/EXECUTIONS.md`). A retry that lands elsewhere is new work.

**In this design.** The v2 design weighted `/api/*` across proton and lundra. Review 1 (P0-2) returned it: a lost answer retried on lundra starts a second execution. The first release therefore has one origin. A later pool may serve only reads declared interchangeable, chosen by service and repository identity, protocol compatibility and the owner of the session, following ADR 0202's rule to route to an identity, never an address.

**Operating it.** - Declare, per operation, whether it is interchangeable; default to "not".
- Keep stateful continuations (an MCP session, an execution's events) on their owning runtime.
- Give every failure a defined answer: new read, unsent request, executed mutation, broken stream, all upstreams down.

**Pitfalls.** - Balancing by `/ready` alone.
- Automatic retry of a POST after a timeout (RFC 9110 §9.2.2 forbids it for non-idempotent methods unless the client knows better).
- Sticky sessions as a substitute for knowing who owns the state.

**Evidence.** I5174 owes the tests: no second execution after a lost answer, no substitute runtime, only declared reads spread. Until then the balancer is a planned role, not a feature.

Sources: `review 1 P0-2`, `docs/EXECUTIONS.md:163-178`, `ADR 0202`, `RFC 9110 §9.2.2`, `I5174`.

#### HTTP router

*The router maps a public host and path to an origin service. At the edge the same table is the allow-list: a request no route names is refused, not forwarded.*

- Routes are derived from the exposure policy, not written by hand beside the registry.
- The matcher has exact semantics; a prefix like /mcp* must not match more than intended.
- Paths are normalised the same way by the platform router, the edge and the origin.
- An unmatched path gets a refusal, and nothing reaches the origin.

**What it is.** An HTTP router chooses a handler or upstream from parts of the request: the host, the path, sometimes the method or a header. Inside an application this is ordinary request routing. At an edge it doubles as access control, because whatever the table does not mention cannot be reached from outside. That double use is why its semantics must be exact.

**How it works.** The router first normalises the path: it decodes percent-encoding once, resolves `.` and `..` segments and collapses repeated slashes, then compares against the routes. If the platform router, the edge and the origin normalise differently, a path such as `/mcp/%2e%2e/api/v1/...` can mean one thing at the edge and another at the origin. RFC 3986 §5.2.4 defines dot-segment removal.

**In this design.** The v2 sketch named routes by prefix, `/mcp*` and `/api/*`. Review 1 (P0-3) asked for exact matcher semantics and for routes derived from an explicit exposure policy, so that a new capability or `surface.json` never becomes public by being discovered. The first release routes to one origin; the router chooses the service on it, not a machine.

**Operating it.** - Test every route with encoded, dot-segment and double-slash variants.
- Log the matched route with each forwarded request, so the origin's log can be correlated.
- Treat a route change as a policy change: it re-opens verification in the gate lifecycle.

**Pitfalls.** - A catch-all prefix that silently publishes every future route under it.
- Normalising at the edge but forwarding the raw path.
- Routing by `Host` without checking it against the declared names.

**Evidence.** I5178 owes the tests: an undeclared surface stays unreachable, and encoded and dot-segment paths resolve identically at every hop. I5173 owes the refusal of an undeclared path.

Sources: `review 1 P0-3`, `RFC 3986 §5.2.4`, `I5173`, `I5178`, `docs/EDGE.md "How it is declared and generated"`.

#### Split-horizon DNS

*The same question gets different answers depending on who asks. The internet resolves one record that points at the edge; inside the tailnet, MagicDNS and proton's dnsmasq resolve the fleet.*

- A DNS lookup is a round trip: client to resolver, resolver to authority, and the answers back.
- Public DNS holds one record for the edge and nothing internal.
- On the tailnet, MagicDNS answers machine names and can forward a home domain to dnsmasq.
- An authoritative DNS service run by the edge is a separate contract, not part of the first release.

**What it is.** Split-horizon DNS, or split DNS, serves different data for the same names inside and outside a network (RFC 9499 lists both terms). It keeps internal names and addresses out of public view while letting internal clients use the same names. The cost is two views of the truth, which must not leak into each other.

**How it works.** A lookup is a round trip in two legs. The client sends a recursive query to its resolver and waits. The resolver, if it has no cached answer, asks the authoritative servers iteratively, gets the record with its TTL, caches it and returns it. Nothing in this is one-way: every query has an answer, and the TTL in that answer decides how long the next query is avoided.

**In this design.** Outside, a client resolves the edge's public name through its own resolver; the authoritative zone holds one record that points at the platform hostname. Inside, a laptop on the tailnet asks MagicDNS at `100.100.100.100`, which answers tailnet machine names and forwards the home domain to dnsmasq on proton. The two views never share a record.

**Operating it.** - Keep the public zone to the edge's record; review every addition as a publication.
- Configure the home domain as a restricted nameserver on the tailnet, so only tailnet clients ask dnsmasq.
- Choose TTLs knowingly: the public record's TTL bounds how quickly a change of edge reaches clients (see DNS failover).

**Pitfalls.** - An internal name or `100.x` address copied into the public zone.
- Calling the edge a DNS server: it serves no DNS.
- Drawing a lookup as one arrow; the answer and its TTL are half the protocol.

**Evidence.** dnsmasq on proton and the tailnet's MagicDNS exist today (ADR 0257 Context). The public side is the platform's hostname. Running DNS from the edge is not planned in the milestone and would need its own issue and tests.

Sources: `RFC 9499 (split DNS, split-horizon)`, `RFC 1034 §2.4, §4.3.1`, `tailscale.com/kb/1081/magicdns`, `tailscale.com/kb/1054/dns`, `ADR 0257 Context, Decision 3`.

### Security

#### The auth gate (I5155)

*The fail-closed check that refuses a caller from another host without a valid credential. It was opened the day of the exposure, and the edge stays dark until it is proven on the deployed artifact.*

- A caller from another host without a valid credential gets 401.
- Liveness may stay public; detailed diagnostics and topology may not.
- A signed mesh message is another authentication, with its own contract, not an exemption.
- A closed issue is not evidence of the deployed state.

**What it is.** The gate is the authentication step at the front of the server's HTTP surface. "Fail closed" means that when the check cannot decide, because the credential is missing, malformed or unknown, the answer is a refusal. I5155 opened it on 2026-12-12 after the exposure, and the standing order is that the hosted app is not scaled up until it is on master, deployed and verified from another host.

**How it works.** Before this gate the server judged a request only by where it came from: a caller beyond loopback could run reads and verified signed mesh input, and everything else was refused `403` (`docs/MCP.md`, ADR 0126). The gate adds a credential to that judgment. Three classes of request remain distinct: liveness, which may answer anyone; signed mesh messages, verified against the trust list with replay protection; and everything else, which needs the credential.

**In this design.** The edge enforces the gate before it forwards, and the origin enforces it again, because a request that reaches the origin by another entry must meet the same rule (review 1, P0-4). The edge's own service credential is not a user's credential: it proves the request came through the edge, and the authorization context carries who asked.

**Operating it.** The credential lives in the platform configuration, never in the repository. Exposure moves through the gate lifecycle, and each step records the artifact digest and policy revision it was proven for. A change to either re-opens verification, so "the gate passed" is always a statement about one artifact and one configuration.

**Pitfalls.** - Proving denial by the `401` alone instead of the origin's correlated log.
- Letting a health exemption grow into a diagnostics exemption.
- Accepting a replayed signed message because its signature is valid.

**Evidence.** I5181 owes lifecycle evidence; I5173 owes denial proven at the origin; I5175 owes the replay test. The remote-caller rule the gate builds on is in `docs/MCP.md:437-451`.

Sources: `ADR 0257 Context, Decision 5`, `docs/MCP.md:437-451`, `ADR 0126`, `review 1 P0-4, P1-7`, `I5181`, `I5175`.

#### Authorization context

*The verified facts the origin needs to decide one request: who asks, through which entry, for which capability and effect, on which data, and until when. One capability gets one decision over every projection.*

- A token checked at the edge has no meaning at the origin by itself.
- The shared executor decides, so REST, MCP and executions.start cannot disagree.
- The first version supports the owner only, and says so.
- No token is passed through to another service.

**What it is.** Authentication says who the caller is; authorization says what that caller may do here, now. The context is the bundle of facts an authorization decision needs: the person or agent, the edge service that delivered the request, the resource and project, the capability and its effect, the data scope, and when the grant expires or is revoked. Without all of them, a decision is a guess.

**How it works.** Majordomus serves every capability over REST, MCP and the command line from one registry and one executor. The decision belongs in that executor, not in a transport, so that one capability gets the same answer however it is called. `executions.start` matters most: it runs any capability by name, so a check in the REST handler alone would be bypassed through it.

**In this design.** Review 1 (P0-1) found the gap. Under today's rules a remote caller only reads or sends signed mesh messages. So a request forwarded by the edge either stays remote and the token enables nothing, or is treated as local and the bypass returns. I5177 closes it with a verified context, building on ADR 0256 (I5159), which denies a caller on another host by default.

**Operating it.** Version one is the owner alone, declared as such rather than sold as a general permission model. For remote MCP the design must say whether the edge and origin are one resource server or exchange a downstream credential, following the MCP authorization specification; in neither case is the client's token passed through. Expiry and revocation are part of the context, so a revoked grant fails the next request.

**Pitfalls.** - Treating a request forwarded by the edge as a local caller.
- Checking permission in one projection and not the others.
- Passing the client's token on to another service.

**Evidence.** I5177's test: a limited client's permitted read succeeds, the same capability's mutation is refused over REST, MCP and `executions.start` alike, and the client cannot read another project.

Sources: `review 1 P0-1`, `docs/MCP.md:437-447`, `I5177`, `ADR 0257 "Review 1"`, `modelcontextprotocol.io/specification (authorization)`.

#### Exposure policy

*Discovery says what exists. An explicit policy says what the internet may reach, and by whom. A missing decision is a denial, so adding a capability never widens the public surface by itself.*

- visibility: public on a web surface means offered to a person, not exposed to the internet.
- Routes, offered capabilities, tailnet grants and the test matrix are derived from the policy and the registry.
- Deny by default: what the policy does not name is unreachable through the edge.
- It is one canonical fact, not a hand list kept beside the registry.

**What it is.** An exposure policy is a declaration of which surfaces and capabilities are published to which audience. It is separate from discovery on purpose. Majordomus discovers surfaces from declarations, and `docs/WEB.md` uses `visibility: public` to mean "offered to a person" and `internal` to mean "served, not advertised". Neither says anything about the internet.

**How it works.** The policy sits beside the deployment object. The registry says what exists; the policy says what may be reached and by whom. From the two, the generator derives the edge's routes, the capabilities offered through it, the tailnet grants the edge needs and the test matrix that proves them. A capability added to the registry without a decision falls into the default, which is deny.

**In this design.** Review 1 (P0-3) saw that routing `/api/*` would publish every future API route automatically. The principle is the one discovery already keeps in the mesh: being found creates awareness, not authority. The router then matches only what this policy names, with exact semantics and one normalisation at every hop.

**Operating it.** - Review a policy change like a firewall change: it widens or narrows the public surface.
- Let `generate --check` refuse routes or grants that drift from the policy.
- Re-run the acceptance matrix after every policy revision; the lifecycle records which revision was proven.

**Pitfalls.** - Reading a presentation flag as an exposure decision.
- A wildcard route that publishes routes not yet written.
- Different path normalisation at the platform router, the edge and the origin.

**Evidence.** I5178's test: a new capability or `surface.json` without an exposure decision is not reachable through the edge, and encoded or dot-segment paths resolve the same at every hop.

Sources: `review 1 P0-3`, `docs/WEB.md:85`, `docs/MESH.md:13`, `I5178`.

#### Gate lifecycle

*Exposure as five states with evidence at every step. It replaces the circular rule "zero replicas until verified externally", because an external test needs something reachable to test.*

- Dark: a built artifact with local proof only.
- Candidate: the same artifact on the real ingress, with limited verification traffic.
- Verified: positive and negative evidence for the target configuration.
- Published, then Withdrawn when an assumption breaks; a changed artifact or policy re-opens verification.

**What it is.** A lifecycle names the states an exposure passes through and what must be true to move between them. Review 1 (P1-7) asked for it because "gate: I5155" pointed at an issue, and a closed issue proves nothing about which artifact runs, with which configuration, under which tailnet policy, or whether another public entry exists.

**How it works.** - **Dark**: the artifact is built and tested locally; no public traffic.
- **Candidate**: the same artifact on the real ingress, reachable for verification only.
- **Verified**: the acceptance set passes, positive and negative, for this exact configuration.
- **Published**: the allowed scope is open.
- **Withdrawn**: exposure is pulled because an assumption broke.

**In this design.** Every claim carries the commit, the artifact digest, the effective configuration, the policy revision, the origin's identity, the environment, the time, the command that reproduces it and its result. A configuration change made at promotion is part of what is verified, so the published state is never a different thing from the verified one. The owner's standing order adds that nothing is exposed until the acceptance set holds.

**Operating it.** The deployment check reads the declaration and reports what would fail; the served check reads what the platform actually serves. Together they tell whether the evidence on file is about what runs. If a digest or a policy revision changes, the state falls back and the matrix runs again. Withdrawal is cheap: the edge is stateless and scaling to zero is the rollback.

**Pitfalls.** - Testing one policy and publishing another.
- Taking an issue id, or a green CI run, as proof of what runs.
- Treating agreement between AI advisors as operational evidence; it is design review.
- Using a stub origin as proof of the integration.

**Evidence.** I5181 makes each state a field of the deployment's edge with the evidence it requires. The existing `deploy.check` and `served.show` capabilities are where that evidence would be read.

Sources: `review 1 P1-7`, `I5181`, `docs/EDGE.md "The gate, restated"`, `docs/generated/capabilities.md:107,294`.

#### Ephemeral tagged key

*The credential with which the edge joins the tailnet: single-use, pre-approved, ephemeral and tagged tag:edge. Narrow by design, and spent by its first use, which is why the second boot needs its own contract.*

- The tag, not the key, decides what the node may reach.
- An ephemeral node is removed automatically after it goes offline.
- Revoking a key stops new joins; it does not remove a node that already joined.
- Tagged nodes have key expiry off by default.

**What it is.** Tailscale auth keys let a machine join a tailnet without an interactive login. A key can be one-off or reusable, pre-approved or waiting for approval, ephemeral or not, and can apply tags. The edge's key is one-off, pre-approved, ephemeral and tagged `tag:edge`. It is stored in the platform configuration as `TS_AUTHKEY`, never in the repository.

**How it works.** At boot, userspace `tailscaled` presents the key to the coordination server, which registers a node with the tag's identity. From then on the node holds its own node key, and the auth key has done its work. A one-off key is now spent. An ephemeral node is deleted some time after it goes offline, so a restarted slug without local state comes back as a new node, and needs a new way to join.

**In this design.** Review 1 (P1-5) pointed out that this works exactly once. I5179 owes the rest of the contract: a clean start and a restart without state, old and new replicas overlapping during a deploy, a distinct identity per instance, who issues a new credential and how, real removal of a compromised node, the behaviour when `tailscaled` dies, and the origin's acceptable outage window.

**Operating it.** - Keep the long-lived credential that mints join keys off the slug; the slug receives only a narrow key.
- Remove a compromised node explicitly; revoking its key is not enough.
- Fail closed: a slug that cannot join reports not ready rather than serving half-open.

**Pitfalls.** - A reusable, broadly privileged key in the slug's environment, which turns one leak into tailnet access.
- Assuming key revocation removes joined nodes.
- No plan for the restart after the key was spent.

**Evidence.** I5179: a restart without local state joins under control or fails closed; two overlapping replicas hold distinct identities; after node removal the edge's requests to the origin are refused.

Sources: `tailscale.com/kb/1085/auth-keys`, `tailscale.com/kb/1111/ephemeral-nodes`, `tailscale.com/kb/1068/tags`, `review 1 P1-5`, `docs/EDGE.md "Hardening" rule 3`, `I5179`.

#### ACL grant

*Membership in the tailnet is not permission. A grant lets tag:edge reach exactly the origin's proxied port. Grants add up, so the real reach is the whole effective policy, checked by trying.*

- Tailscale policy is deny by default; each rule only adds access.
- A narrow rule for tag:edge does not cancel a broader rule that also matches it.
- The check reads the effective policy and probes forbidden services from the edge.
- A captured edge reaches at most what its effective grants allow.

**What it is.** Access control in a tailnet is a policy file of grants: which sources may reach which destinations and ports. Sources and destinations can be users, groups, tags or addresses. The policy starts from nothing: a node with no matching grant reaches nothing. The edge's intended grant is a single line: `tag:edge` may reach proton's proxied port.

**How it works.** Grants are additive. If another rule says "every member may reach proton on all ports", then `tag:edge` also has it, whatever its own narrow rule says. The node's real permission is the union of every rule that matches it. That is why a declaration review is not enough: the effective policy must be computed, and the edge must try forbidden destinations and be refused.

**In this design.** The grant bounds the blast radius of a captured edge. With the intended grant, an attacker who owns the edge process reaches proton's proxied port and nothing else: not SSH, not the vault, not the rest of the LAN. Through that port the origin still applies the authorization context, so the edge's service identity alone executes nothing a user could not.

**Operating it.** - Keep tag ownership narrow, so nobody can tag an arbitrary machine as the edge.
- Run the negative probes after every policy change, not only at bring-up.
- Treat a relayed path as normal; DERP sees metadata, so the grant, not the relay, bounds reach.

**Pitfalls.** - Reading one narrow rule as the node's whole permission.
- Checking the declaration and never probing from the edge.
- A default "allow all" rule left from the tailnet's first days.

**Evidence.** I5175: negative probes from the edge to services outside its grant fail against the effective policy, and `docs/EDGE.md` states the blast radius of a captured edge.

Sources: `tailscale.com/kb/1018/acls`, `tailscale.com/kb/1324/grants`, `review 1 P0-4`, `docs/EDGE.md "Hardening" rule 2`, `I5175`.

#### The exposure (2026-12-12)

*On 2026-12-12 the platform scaled the hosted application to zero because anonymous callers were reading its control surfaces. The only guard was a deny-list, and an audit found five ways around it.*

- /mcp, /api/v1/*, /ui and /cockpit were readable without authentication.
- The mesh key was revoked and the fail-closed gate I5155 was opened.
- Standing order: no scale-up until the gate is on master, deployed and verified from another host.
- The edge design closes the class of exposure instead of patching the list.

**What it is.** The hosted Majordomus server on Gigalixir served its whole surface on the public hostname. The surface had no accounts or tokens, and judged callers by address and by a per-capability deny-list. Anonymous internet callers read `/mcp`, `/api/v1/*`, `/ui` and `/cockpit`, and the platform's support scaled the application to zero replicas.

**How it works.** A deny-list fails open: anything not on it is allowed, including whatever is added next. An audit found five paths around it. The response had three parts: the hosted hub's key was revoked, the fail-closed gate was opened as I5155, and a second issue, I5156, was opened for defence in depth.

**In this design.** ADR 0257 does not move the surfaces back behind a better list. It removes them from the public machine. The edge holds nothing to read, authenticates before forwarding, and the origin decides every request again. The surfaces still exist, on proton, but are reachable only through that chain.

**Operating it.** The hub stays at zero replicas, and no new seed or key is set, until the acceptance set of review 1 §11 holds with evidence from the gate lifecycle. Every later change to the public surface is judged against this incident: could an anonymous caller read or run anything?

**Pitfalls.** - Relocating the surfaces without changing who may reach them.
- Replacing one deny-list with another.
- Counting a closed issue as the fix.

**Evidence.** ADR 0257's context records the incident and the order. The acceptance matrix, run against a verified candidate (I5181), is the evidence that it cannot recur through the edge.

Sources: `ADR 0257 Context`, `I5155`, `I5156`, `review 1 §11`, `docs/MCP.md:437`.

#### Unknown outcome

*When a request was sent and its answer never arrived, the truthful result is "unknown", not a retry. The caller looks the result up on the runtime that owns it.*

- An execution's idempotency key holds only while the server that ran it retains it.
- A retry that lands on another server is new work there.
- The MCP bridge already answers outcome unknown instead of re-sending a tools/call.
- The edge keeps that contract: 503 or unknown_outcome, never a blind retry.

**What it is.** Distributed systems have three outcomes for a request, not two: it succeeded, it failed, or the sender cannot know. The third arises when a connection drops or times out after the request left. For a read it hardly matters. For a mutation, guessing wrong in either direction is costly: retrying may do the work twice, and reporting failure may hide work that happened.

**How it works.** Majordomus executions accept an idempotency key. Sent again with the same input, the start is answered with the execution it already began. But the key is held only as long as that server retains the execution, so the guarantee is one server's retention (`docs/EXECUTIONS.md`). The MCP bridge applies the same rule: a `tools/call` that was sent and never answered is not sent again; the client receives `outcome unknown` with the request's id.

**In this design.** If proton starts a task and the edge loses the answer, retrying the POST on lundra starts a second task: each server keeps its contract and the composition breaks. So the edge never retries an uncertain request, answers `unknown_outcome` or `503`, and sends stateful continuations to their owning runtime. That is why the first release has one origin and the balancer waits.

**Operating it.** A client that receives `unknown_outcome` looks the execution up by id on the owning runtime, through the executions capabilities, instead of starting it again. Retries are safe only when the method is idempotent or the request provably never reached the server, which HTTP itself states for automatic retries (RFC 9110 §9.2.2).

**Pitfalls.** - Assuming two healthy servers compose into one idempotent service.
- Answering every failure with a retry.
- Hiding a truthful `503` to keep a "no 5xx" promise.

**Evidence.** I5174: a mutation that ran and whose answer was lost produces no second execution, and the client receives `unknown_outcome`. The bridge's rule is in `docs/MCP.md:53`.

Sources: `docs/EXECUTIONS.md:163-178`, `docs/MCP.md:53`, `review 1 P0-2`, `RFC 9110 §9.2.2`, `I5174`.

### Resilient ingress

#### Onion service

*A Tor onion service is reachable at a .onion address although its host has no public IP and opens no inbound port. Both sides build outbound circuits into the Tor network and meet at a relay neither of them chose alone.*

- The v3 address is derived from the service's ed25519 public key, so the name authenticates the service.
- Introduction points announce the service; a rendezvous point joins client and service.
- A full connection passes six relays, so latency is high and throughput modest.
- As a second public entry it must carry the same authorization at the origin.

**What it is.** Tor is a network of volunteer relays that carries TCP streams through circuits of three relays. An onion service is a server reachable only through Tor, at an address of 56 base32 characters plus `.onion`. Onion services are best known for hiding where a site is hosted; the property this page cares about is a different one: the host needs no public address and no port forward, because it only ever dials out.

**How it works.** The service picks a few relays as introduction points (three by default), builds circuits to them and publishes a signed descriptor to the directory relays responsible for its address. A client fetches that descriptor, picks a rendezvous point, gives it a one-time cookie, and sends an introduction, encrypted to the service, through one introduction point. The service then builds its own circuit to the rendezvous point, which joins the two. The connection spans six relays.

**The address.** A v3 address encodes the service's 32-byte ed25519 public key, a two-byte checksum and a version byte (rend-spec-v3, "Encoding onion addresses"). Whoever holds the matching private key is the service; there is no certificate authority and no DNS. With client authorization, the descriptor's inner layer is encrypted to the keys of listed clients, so others cannot even locate the introduction points.

**When to use and trade-offs.** It fits a private administration path to a home machine when no port forward is wanted and a few hundred milliseconds of extra latency do not matter. It does not fit an interactive public service or bulk transfer: six relays and circuit setup cost time, and throughput depends on volunteer capacity. When location privacy is not needed, Tor's single-hop mode shortens the service side of the path.

**In this design.** Nothing here runs Tor. If it were added, it would be another public entry beside the edge, and review 1 (P0-4) is explicit: any entry that bypasses the edge must meet the same authorization at the origin, or stay off. An onion address is a route to the origin, not a permission.

**Operate it responsibly.** - Keep the service's private key in the host's secret store and back it up; losing it loses the address.
- Enable client authorization for an admin path, and still authenticate at the origin.
- Bind the target service to loopback, so it is not reachable around Tor as well.
- Run a recent Tor release and follow the Tor Project's operator guidance.

**Evidence.** The mechanism is specified in the Tor Project's rend-spec-v3 and described in its onion-services overview; defaults are in the `tor` manual (`HiddenServiceNumIntroductionPoints`, `HiddenServiceSingleHopMode`). Review 1 P0-4 sets the rule for any alternative entry.

Sources: `spec.torproject.org/rend-spec (rend-spec-v3)`, `community.torproject.org/onion-services/overview`, `community.torproject.org/onion-services/advanced/client-auth`, `tor(1) manual`, `review 1 P0-4`.

#### Clustering

*A cluster runs several servers as one service so that losing one does not lose the service. The hard part is never the second server; it is where the state lives and who is allowed to change it.*

- Active/passive: one serves, a standby takes over. Active/active: all serve at once.
- A majority quorum keeps two halves of a split cluster from both acting as primary.
- Three members tolerate one failure; five tolerate two.
- The first release has one origin; balancing comes only for interchangeable reads.

**What it is.** Clustering puts several servers behind one name or one entry. In **active/passive**, one member serves and a standby waits with a copy of the state, taking over when the active one fails. In **active/active**, every member serves at the same time, so state must be shared, replicated or partitioned so that two members never disagree about the same object.

**How it works.** Members watch each other through heartbeats. When the network splits, each side may believe the other is dead. If both then act as primary, the cluster has split brain and writes diverge. A majority quorum prevents it: only the side with more than half the members may act. Consensus protocols such as Raft build on this; a three-member cluster tolerates one failure, a five-member cluster two.

**When to use and trade-offs.** Clustering pays when a service must survive a machine and its state can be placed deliberately. It costs consensus latency on writes, operational complexity, and at least three machines for a quorum; a two-member cluster cannot form a majority after a split without a third witness. Active/passive is simpler to reason about; active/active uses hardware better but demands interchangeable members.

**In this design.** proton and lundra are not interchangeable: each Majordomus server serves its own checkout, executions and sessions. Review 1 (P0-2) therefore sets the first release to **one origin**, with the balancer later and only for reads proven interchangeable. The Majordomus mesh replicates sessions, claims and handovers between machines, but it is a coordination fabric, not a cluster serving one request stream.

**Operate it responsibly.** - Write down where every kind of state lives before adding a second member.
- Use an odd number of voters, or a witness, so a split always has a majority side.
- Fence a failed primary before promoting a standby.
- Test failover regularly; an untested standby is a hope.

**Evidence.** The single-origin rule is review 1 P0-2 and I5174. Quorum sizes follow the Raft paper and the etcd documentation's fault-tolerance table. Replication of the mesh's records is documented in `docs/MESH.md`.

Sources: `review 1 P0-2`, `I5174`, `"In Search of an Understandable Consensus Algorithm", USENIX ATC 2014`, `etcd.io/docs (FAQ: fault tolerance)`, `docs/MESH.md`.

#### DNS round robin

*A name with several A or AAAA records, served in rotating order, spreads clients across several addresses. It is the oldest and cheapest form of load spreading, and it knows nothing about health.*

- The authoritative server rotates the order of the records it returns (RFC 1794).
- Resolvers cache one order and hand it to many clients, so the spread is coarse.
- A dead address stays in the answer until someone removes it and the TTL runs out.
- Clients that try the next address on failure (RFC 8305) give a crude failover.

**What it is.** A DNS name may hold several address records. RFC 1794 describes a name server that rotates their order between answers, so successive clients, which usually try the first address, land on different servers. No component checks whether a server is up; the spread is statistical, not managed.

**How it works.** The client asks its resolver; the resolver gets all the records with one TTL, caches them and returns them, sometimes reordered. Many clients behind one resolver receive the same order until the TTL expires. The operating system may then sort the list again: RFC 6724's destination-address selection prefers some addresses over others and can undo the rotation. Modern clients race or step through addresses after a short delay (RFC 8305 recommends 250 ms).

**When to use and trade-offs.** It suits several equivalent, stateless front ends that are each publicly reachable, when coarse spreading is enough. It fails silently when a server dies: clients that do not retry another address see errors until the record is removed and caches expire. It also cannot keep a client on the server that holds its session.

**In this design.** The home origin has no public address, so round robin cannot point at it. It could only spread clients across several edges, each with its own route to the origin, which is a later and separate contract. Its limits are why health-checked failover and rotation from a healthy pool exist.

**Operate it responsibly.** - Put only interchangeable, stateless servers in one record set.
- Monitor every address from outside; remove a dead one promptly.
- Choose a TTL that matches how fast you can react, not the smallest possible.

**Evidence.** RFC 1794 (rotation), RFC 6724 (address selection), RFC 8305 (Happy Eyeballs v2, connection attempt delay), RFC 2181 §8 (TTL).

Sources: `RFC 1794`, `RFC 6724 §6`, `RFC 8305 §5`, `RFC 2181 §8`.

#### Anycast

*The same IP prefix is announced by BGP from several sites, and the internet's routing delivers each packet to the site nearest in routing terms. It is how DNS root servers and CDNs stay close to everyone.*

- Nearest means shortest by BGP path selection, not by distance or measured latency.
- When a site withdraws its announcement, routing moves its traffic to another site.
- Long TCP connections can break if routing shifts mid-connection.
- It needs address space and an AS, or a provider that announces for you.

**What it is.** Anycast assigns one address to many servers in different places. Each site announces the same prefix to its upstream networks with BGP. Routers pick a path by their usual rules, so a packet goes to whichever announcing site their tables prefer. RFC 4786 describes how to operate such services; RFC 7094 discusses the architecture, including its use for DNS.

**How it works.** Every site runs the same service with the same address. A site that fails its health check stops announcing; within BGP convergence time, which can be seconds to minutes, packets flow to another site. Stateless UDP services such as DNS fit naturally. TCP works because routes are usually stable for the life of a connection, but a route change can send a connection's packets to a site that knows nothing of it.

**When to use and trade-offs.** It gives fast regional failover and absorbs traffic spread across many sites, with no client cooperation and no DNS caching delay. It requires routable address space, an autonomous system number and transit that accepts the announcements, or a cloud or CDN provider that offers anycast addresses. Operating BGP yourself is out of reach for a home lab.

**In this design.** Not used. The platform router in front of the slug is run by the provider, and whatever it does upstream is its concern. A home origin could benefit from anycast only through a provider whose anycast edge forwards to it, which would be another public entry under the same rules as the edge.

**Operate it responsibly.** - Tie each site's announcement to its own health, so a broken site withdraws itself.
- Keep sites interchangeable, or keep state out of them.
- Publish route origin authorizations (RPKI) for your prefixes, so others can reject hijacked announcements.

**Evidence.** RFC 4786 (BCP 126) and RFC 7094 for operation and architecture; RFC 6480 for the RPKI.

Sources: `RFC 4786 (BCP 126)`, `RFC 7094`, `RFC 6480`.

#### Health-checked DNS failover

*An authoritative DNS service probes each target and stops answering with the ones that fail. It adds health awareness to DNS, but caches decide how fast clients notice.*

- Switchover time is at least the check interval plus the TTL of the old answer.
- Some resolvers raise very low TTLs to a minimum of their own.
- A resolver may serve a stale answer when the authority is unreachable (RFC 8767).
- It works at the granularity of a name, not of a request.

**What it is.** Health-checked failover joins a monitoring system to an authoritative zone. Each target is probed; when one fails a threshold of checks, its record is withdrawn or replaced by a standby's. Managed DNS services offer this as a feature, and it can be built with any authoritative server that accepts dynamic updates.

**How it works.** Clients do not see the change until their resolver's cached answer expires. The worst case is the detection time, which is the check interval times the failure threshold, plus the TTL of the answer already cached, plus any cache in the operating system or application. Resolvers may also raise short TTLs (dnsmasq's `--min-cache-ttl`, Unbound's `cache-min-ttl`), and RFC 8767 lets them keep serving expired data when the authority cannot be reached.

**When to use and trade-offs.** It suits failover between sites or providers in minutes, without BGP and without client changes. It does not suit sub-second failover or anything stateful: clients mid-session are not moved, and different resolvers switch at different times. A low TTL speeds switchover and raises query load and dependence on the DNS provider.

**In this design.** Not used. The public name of the edge belongs to the platform. If several edges existed, health-checked DNS could withdraw one that stopped answering; each would still forward to one origin and carry the same authorization. Within the tailnet, names resolve to stable tailnet addresses and need no failover.

**Operate it responsibly.** - Probe what users use: the full path through the edge to a real read, not a bare TCP port.
- Pick TTLs from the failover time you can promise, typically 60 to 300 s.
- Alert on every withdrawal; automatic failover still needs a person to look.

**Evidence.** RFC 1035 §3.2.1 and RFC 2181 §8 (TTL), RFC 8767 (serve-stale), RFC 2308 (negative caching); dnsmasq(8) and unbound.conf(5) for TTL clamping.

Sources: `RFC 1035 §3.2.1`, `RFC 2181 §8`, `RFC 8767`, `RFC 2308`, `dnsmasq(8) --min-cache-ttl`, `unbound.conf(5) cache-min-ttl`.

#### Rapid DNS record rotation

*Short-TTL rotating DNS answers each query with a few addresses drawn from a pool of healthy origins, and changes the selection often. It combines round robin's spread with failover's health checks, under an authoritative zone you control.*

- A short TTL, typically 30 to 300 s, bounds how long a client keeps an old answer.
- Only origins that pass their health checks enter the pool.
- Query load grows with the number of resolvers divided by the TTL, not with the number of clients.
- Resolvers may lengthen very short TTLs, so the real switchover is slower than the TTL suggests.

**What it is.** Rapid DNS record rotation is a peer of round robin, anycast and health-checked failover. The authoritative server keeps a pool of origins that pass their checks and answers each query with a subset of them, chosen afresh as the pool or the rotation schedule changes. Clients are spread across healthy origins, and an origin taken out of the pool stops receiving new clients within about one TTL.

**How it works.** - A checker probes every origin and updates the pool.
- The authoritative server answers from the pool with a short TTL, for example 60 s.
- Resolvers cache the answer for at most that TTL, then ask again and may receive another subset.
- Clients connect to an address from the answer and, if it fails, try the next one.

**When to use and trade-offs.** It helps when origins come and go: rolling maintenance, scaling a pool up and down, and failover without BGP. Taking an origin out means removing it from the pool, waiting a TTL or two, then draining it. The costs are more queries, dependence on the authoritative service's availability, and imprecision: some resolvers enforce a minimum TTL, some applications cache longer, and RFC 8767 may serve stale answers when the authority is down.

**In this design.** Not used. The edge has one name on the platform, and the home origin has no public address to rotate. The technique becomes relevant only if there are several interchangeable public entries, each enforcing the same authorization at the origin. The interactive model on the resilience chapter lets you compare it with the other techniques.

**Operate it responsibly.** - Run it on an authoritative zone under your own domain, with the registrar's and provider's terms in mind.
- Keep TTLs sensible, 30 to 300 s; below that, query load rises and many resolvers clamp anyway.
- Monitor the pool, the answers served and the share of failed connections.
- Very short TTLs over a changing set of addresses also appear in abusive hosting, so some resolvers and reputation services watch for them; a stable, documented pool avoids that confusion.

**Evidence.** RFC 1794 (rotation), RFC 2181 §8 (TTL), RFC 8767 (serve-stale) and the resolver manuals for TTL clamping. The query-load estimate follows from the TTL semantics: each resolver with live clients asks at most once per TTL.

Sources: `RFC 1794`, `RFC 2181 §8`, `RFC 8767`, `RFC 8305 §5`, `dnsmasq(8) --min-cache-ttl`, `unbound.conf(5) cache-min-ttl`.

#### QUIC and HTTP/3

*QUIC is a transport protocol over UDP with TLS 1.3 built in and many streams per connection; HTTP/3 is HTTP carried on it. Its resilience features are connection migration and faster resumption.*

- Streams are independent, so one lost packet does not stall the others.
- Connection IDs let a connection survive a change of client address.
- 0-RTT sends data in the first flight, but that data can be replayed.
- Some networks block or throttle UDP, so clients keep a TCP fallback.

**What it is.** QUIC (RFC 9000) runs over UDP and provides what TCP and TLS provide together: reliable, ordered, congestion-controlled streams and encryption with TLS 1.3 (RFC 9001). HTTP/3 (RFC 9114) maps HTTP onto QUIC streams. A server advertises HTTP/3 with an `Alt-Svc` header (RFC 7838) or an HTTPS DNS record (RFC 9460), and the client switches on a later request.

**How it works.** Each QUIC packet carries a connection ID rather than relying on the address and port pair. When a phone moves from Wi-Fi to mobile data, the server sees a new address with a known connection ID, validates the new path and continues (RFC 9000 §9). Resumption can send application data in the first flight (0-RTT), at the cost that an attacker can replay it; RFC 8470 lets a server answer `425 Too Early`.

**When to use and trade-offs.** It helps mobile clients, lossy links and pages with many parallel requests. It costs CPU in user space, needs UDP to pass every firewall and middlebox on the path, and complicates load balancing, because a balancer must route by connection ID. RFC 9308 notes that clients must be ready to fall back to TCP when UDP is blocked.

**In this design.** The platform router terminates the client's connection, so connection migration would end there; this design assumes HTTP/1.1 and HTTP/2 over TCP on the public leg and does not depend on HTTP/3. The leg from the edge to the origin already runs over UDP inside WireGuard. A mutation sent as 0-RTT data would be replayable, so it would need the same care as an unknown outcome.

**Operate it responsibly.** - Keep HTTP/1.1 and HTTP/2 available; treat HTTP/3 as an upgrade, never the only path.
- Accept only idempotent requests in 0-RTT, and answer others with 425.
- Watch the share of clients that fall back to TCP; it shows where UDP is blocked.

**Evidence.** RFC 9000, RFC 9001, RFC 9114, RFC 9308; RFC 7838 and RFC 9460 for discovery; RFC 8470 for early data in HTTP.

Sources: `RFC 9000 §5.1, §9`, `RFC 9001 §9.2`, `RFC 9114`, `RFC 9308`, `RFC 7838`, `RFC 9460`, `RFC 8470`.

#### Service mesh

*A service mesh puts a proxy beside each service, or on each node, and gives those proxies identities, mutual TLS, retries, timeouts and circuit breakers from one control plane. The Majordomus mesh shares the word but solves a different problem.*

- Every call between services passes two proxies that authenticate each other with mTLS.
- Workload identity (for example a SPIFFE ID) replaces trust in network addresses.
- Retries and circuit breakers live in the proxy, so they need retry budgets to avoid storms.
- The Majordomus mesh coordinates sessions and claims between servers; it is not a data plane.

**What it is.** In a service mesh such as Istio or Linkerd, traffic between services is intercepted by proxies, either a sidecar per service or a shared proxy per node. A control plane issues each workload a short-lived certificate naming its identity, often in SPIFFE form, and pushes routing, retry and timeout policy to every proxy. Applications speak plain HTTP to their local proxy and get encryption and policy without code changes.

**How it works.** The calling proxy opens mutual TLS to the called proxy; both present certificates, and authorization rules match on identities, not IP addresses. The proxy can retry failed requests, time them out, and eject an upstream that keeps failing (outlier detection) or stop sending to it when limits are reached (circuit breaking). Each of these protects one call and can, misconfigured, multiply load on a failing service.

**When to use and trade-offs.** It pays for many services owned by different teams, where uniform identity and telemetry are worth an extra proxy hop and its memory. For a handful of services on a few machines it is usually more machinery than problem. Automatic retries are unsafe for non-idempotent calls unless the application marks which ones may be repeated.

**In this design.** The Majordomus mesh is something else: servers on the owner's machines exchange signed messages to share sessions, claims, handovers and reviews, judged against a trust list of Ed25519 keys. It routes no application traffic and retries nothing. Between the edge and the origin, WireGuard authenticates the two nodes, and the authorization context carries the caller, which together cover what a mesh's mTLS and identity would.

**Operate it responsibly.** - Give every retry policy a budget, and retry only idempotent requests.
- Rotate workload certificates automatically and keep their lifetimes short.
- Measure the proxy's added latency and memory before rolling it out widely.

**Evidence.** The Istio and Linkerd documentation (mutual TLS, identity), the SPIFFE specification, and Envoy's documentation on circuit breaking and outlier detection. The Majordomus mesh is described in `docs/MESH.md`.

Sources: `istio.io/latest/docs/concepts/security`, `linkerd.io/2/features/automatic-mtls`, `spiffe.io/docs/latest/spiffe-about/overview`, `envoyproxy.io docs: circuit breaking, outlier detection`, `docs/MESH.md:13,139-144`.

#### Overlay network

*An overlay is a virtual network whose packets travel inside the packets of another network. The tailnet is one: a WireGuard overlay that gives every machine a stable address whatever NAT it sits behind.*

- Encapsulation adds headers: about 60 bytes for WireGuard over IPv4, 50 for VXLAN.
- The overlay's MTU is smaller than the underlay's; Tailscale uses 1280.
- A coordination plane distributes keys and addresses, and becomes a dependency.
- Two layers mean two places to debug: the tunnel and the path under it.

**What it is.** An overlay network is built on top of an existing network, the underlay, by wrapping each overlay packet in an underlay packet. Data-centre overlays such as VXLAN (RFC 7348) carry Ethernet frames inside UDP to stretch a layer-2 segment across routers. Mesh VPNs such as WireGuard-based tailnets carry IP packets inside encrypted UDP between machines anywhere on the internet.

**How it works.** Each node has an overlay address and a table mapping peers to underlay endpoints. To send, it encrypts or wraps the packet and sends it to the peer's current endpoint. WireGuard adds a 20-byte IPv4 header, an 8-byte UDP header, a 16-byte message header and a 16-byte authentication tag, 60 bytes in all. A coordination service, in the tailnet's case Tailscale's, tells nodes about each other; NAT traversal and relays find a path.

**When to use and trade-offs.** Overlays give stable addressing and encryption across networks you do not control, which is exactly the home-lab problem. They cost header overhead and a smaller MTU, CPU for encryption, a dependency on the coordination plane, and harder debugging: a slow request may be the overlay, the relay or the underlay. Access control moves from network position to the overlay's own policy.

**In this design.** The tailnet is the overlay joining the slug to proton. The slug runs it in userspace because it has no TUN device, and reaches it through SOCKS5. Membership in the overlay grants nothing by itself: the grant limits the edge to the origin port, and the origin authorizes each request.

**Operate it responsibly.** - Lower the MTU, or clamp TCP MSS, to the overlay's size, or large packets disappear.
- Keep the overlay's access policy as narrow as a firewall's, and review it as one.
- Monitor whether paths are direct or relayed; a relay is normal but slower.
- Have a way in that does not depend on the coordination plane, for the day it is down.

**Evidence.** RFC 7348 (VXLAN) and RFC 7364 (overlay problem statement); the WireGuard whitepaper for its message format; Tailscale's source for the 1280-byte MTU (`net/tstun/mtu.go`). ADR 0257 Decision 1 names the tailnet as the backbone.

Sources: `RFC 7348 §5`, `RFC 7364`, `wireguard.com/papers/wireguard.pdf`, `tailscale/tailscale net/tstun/mtu.go`, `ADR 0257 Decision 1`, `docs/MESH.md:146-157`.

#### Load- and latency-aware routing

*Instead of rotating blindly, a router can pick the upstream with the fewest outstanding requests, the lowest recent latency, or the nearest location. Each method needs interchangeable upstreams to be safe.*

- Least outstanding requests reacts to load immediately and needs no clock.
- EWMA weighs recent latency more than old latency, so a slowing server loses traffic.
- Power of two choices: sample two at random, take the better; nearly as good as checking all.
- Review 1 P0-2 still applies: only interchangeable reads may be balanced.

**What it is.** Load-aware routing chooses among upstreams by their current state. The usual signals are the number of requests in flight to each, a moving average of response time, or the client's location. Envoy's least-request balancer, Finagle's "peak EWMA" and GeoDNS are common implementations of these three ideas.

**How it works.** - **Least outstanding requests**: count requests in flight per upstream and pick the smallest.
- **EWMA**: keep an exponentially weighted moving average of latency per upstream; a recent slow answer raises it quickly.
- **Power of two choices**: pick two upstreams at random and send to the less loaded; this avoids herding onto one "best" server.
- **GeoDNS**: answer DNS by the resolver's location, refined by EDNS Client Subnet (RFC 7871).

**When to use and trade-offs.** These methods beat round robin when upstreams differ in speed or load changes quickly. They depend on fresh signals: a stale average sends traffic to a server that has since slowed. GeoDNS is coarse and leaks part of the client's address to the authority. None of them knows whether a given upstream can serve a given request; that is a separate question.

**In this design.** There is one origin, so there is nothing to choose. Review 1 (P0-2) sets the rule for later: only reads declared interchangeable may be spread, and the choice starts from identity, the right repository, runtime and session owner, and only then from load. The tailnet already makes a latency choice of its own, picking the nearest relay region when no direct path exists.

**Operate it responsibly.** - Filter candidates by suitability first, then rank them by load or latency.
- Decay old measurements, and give a new upstream a cautious start.
- Never move a mutation or a stateful stream because another upstream looks faster.

**Evidence.** Envoy's load-balancer documentation; Finagle's client documentation on P2C and peak EWMA; "The Power of Two Choices in Randomized Load Balancing" (IEEE TPDS 12(10), 2001); RFC 7871. The single-origin rule is review 1 P0-2 and I5174.

Sources: `envoyproxy.io docs: load balancers`, `twitter.github.io/finagle (P2C, peak EWMA)`, `IEEE TPDS 12(10), 2001`, `RFC 7871`, `review 1 P0-2`, `I5174`, `tailscale.com/kb/1232/derp-servers`.

#### Graceful failover and draining

*Draining takes a server out of service without breaking the requests it is serving: readiness off, new work stops arriving, in-flight work completes, long streams are told to reconnect, and only then does the process stop.*

- The order matters: readiness off first, stop last.
- HTTP/2 announces the end with GOAWAY; HTTP/1.1 with Connection: close.
- A WebSocket is closed with code 1001, going away; an SSE client reconnects with Last-Event-ID.
- During a deploy, old and new edge replicas overlap and need distinct identities.

**What it is.** A server is stopped for many ordinary reasons: a deploy, a host update, a scale-down. Stopping it abruptly fails every request in flight and every open stream. Draining is the procedure that avoids that, and graceful failover is the same procedure when the stop is forced by a fault on a neighbour rather than planned.

**How it works.** - Mark the server not ready, so health checks and balancers stop sending new work.
- Stop accepting connections; tell open ones to close: HTTP/2 `GOAWAY` (RFC 9113 §6.8), HTTP/1.1 `Connection: close`.
- Let in-flight requests finish within a grace period.
- Close WebSockets with 1001 (RFC 6455 §7.4.1); SSE clients reconnect and resume with `Last-Event-ID`.
- Stop the process.

**When to use and trade-offs.** Always, for planned stops. The trade-off is the grace period: too short and long requests are cut; too long and a deploy waits on one slow client. Platforms bound it, for example Kubernetes' default termination grace of 30 s. Work longer than the grace should be an execution that survives a reconnect, not a request held open.

**In this design.** The Majordomus server already stops in order on `SIGTERM`: it closes sessions and listeners and releases its lease, and ends at once after eight seconds. The edge needs more (review 1 P1-5, P1-6): during a deploy an old and a new replica overlap, each with its own tailnet identity (I5179), and the Cockpit's WebSocket and `/events` must reconnect to the new one with the origin check intact (I5180).

**Operate it responsibly.** - Turn readiness off and wait at least one health-check interval before refusing connections.
- Give clients a reconnect path that resumes, not restarts, their work.
- Never retry a mutation that was in flight when the server stopped; report an unknown outcome.

**Evidence.** RFC 9113 §6.8, RFC 9112 §9.6, RFC 6455 §7.4.1, the HTML Standard's server-sent events (`Last-Event-ID`), the Kubernetes pod-lifecycle documentation, and `docs/MCP.md:52` for the server's ordered stop. I5179 and I5180 owe the edge's tests.

Sources: `RFC 9113 §6.8`, `RFC 9112 §9.6`, `RFC 6455 §7.4.1`, `html.spec.whatwg.org (server-sent events)`, `kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle`, `docs/MCP.md:52`, `review 1 P1-5, P1-6`, `I5179`, `I5180`.
