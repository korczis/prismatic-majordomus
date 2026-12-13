/* MJ-TR-0257 — deeper glossary pages: standfirst, mechanism, role here, pitfalls, evidence.
   Keys mirror TERMS in data.js; every link targets an existing TERMS key. */
'use strict';
const DEEP = {
  'authz-context': {
    tags: ['authorization', 'identity', 'security', 'majordomus'],
    perex: L(`The origin decides every request from a verified context of who asks, through whom, for what and on which data.`),
    how: L(`<p>An authorization decision needs more than a valid token. The origin's shared executor receives the caller (person or agent), the service that delivered the request, the resource and project, the capability and its effect, the data scope, and when the grant expires or is revoked.</p><p>Because REST, MCP and <code>executions.start</code> all reach the same executor, one capability gets one decision on every projection; no entry can allow what another refuses.</p>`),
    here: L(`<p>A token checked at the ${a('edge', 'edge')} has no meaning at proton by itself. Without this context the origin either treats the caller as remote (and the token enables nothing) or as local (and the bypass returns). The first version supports the owner only and says so; it builds on ADR 0256 (I5159), which denies a caller on another host by default.</p>`),
    pitfalls: L(`<ul><li>Treating a request forwarded by the edge as a local caller.</li><li>Checking permission in one projection and not the others.</li><li>Passing the client's token through to another service.</li><li>Presenting an owner-only v1 as a general permission model.</li></ul>`),
    evidence: L(`<p>I5177: a limited client's permitted read succeeds, and its mutation is refused over REST, MCP and <code>executions.start</code> alike; it cannot read another project.</p>`)
  },
  'exposure-policy': {
    tags: ['policy', 'security', 'edge', 'majordomus'],
    perex: L(`Discovery says what exists; an explicit policy says what the internet may reach, and a missing decision is a denial.`),
    how: L(`<p>The policy sits beside the deployment object and names, for each published surface, who may reach it. Routes, the offered capabilities, network grants and the test matrix are derived from the policy and the registry together.</p><p>The route matcher has exact semantics, and paths are normalised the same way by the platform router, the edge and the origin, so an encoded or dot-segment path cannot slip past it.</p>`),
    here: L(`<p>Majordomus discovers surfaces from declarations, and <code>visibility: public</code> on a web surface means offered to a person, not exposed to the internet. The ${a('edge', 'edge')} publishes only what this policy names, so adding a capability never widens the public surface by accident.</p>`),
    pitfalls: L(`<ul><li>Reading a presentation flag as an exposure decision.</li><li>A prefix such as <code>/mcp*</code> matching more than intended.</li><li>Different path normalisation at the router, the edge and the origin.</li></ul>`),
    evidence: L(`<p>I5178: a new capability or <code>surface.json</code> without an exposure decision stays unreachable through the edge, proven by a test.</p>`)
  },
  'gate-lifecycle': {
    tags: ['evidence', 'deployment', 'operations', 'policy'],
    perex: L(`Exposure moves through five states, and each step carries evidence for the exact artifact and policy that run.`),
    how: L(`<p><strong>Dark</strong>: a built artifact with local proof. <strong>Candidate</strong>: the same artifact on the real ingress with limited verification traffic. <strong>Verified</strong>: positive and negative evidence for the target configuration. <strong>Published</strong>: the allowed scope. <strong>Withdrawn</strong>: exposure pulled when an assumption breaks.</p><p>Each claim records commit, artifact digest, effective configuration, policy revision, origin identity, environment, time, reproduction command and result. A change of artifact or policy re-opens verification.</p>`),
    here: L(`<p>It replaces the circular "zero replicas until verified externally": an external test needs a reachable candidate. A closed ${a('gate', 'I5155')} is not evidence of the deployed state; this lifecycle is how the edge earns its way from dark to published.</p>`),
    pitfalls: L(`<ul><li>Testing one policy and publishing another.</li><li>Taking an issue id as proof of what runs.</li><li>Treating agreement between advisors as operational evidence.</li></ul>`),
    evidence: L(`<p>I5181: every state is a field of the deployment's edge with the evidence it requires, and a changed digest or policy revision re-opens it.</p>`)
  },
  'unknown-outcome': {
    tags: ['failure-mode', 'protocol', 'majordomus', 'routing'],
    perex: L(`When a mutation's answer is lost, the honest result is "unknown", never a retry on another runtime.`),
    how: L(`<p>An execution's idempotence key holds only while the server that ran it still retains it. A retry that lands on another server is new work to that server.</p><p>So a sent call whose answer never arrived is reported as <code>unknown_outcome</code>; the caller can look the result up on the runtime that owns it instead of starting it again.</p>`),
    here: L(`<p>If proton starts a task and the response is lost, a weighted retry onto lundra would start a second task. The ${a('edge', 'edge')} keeps the MCP contract instead: no blind retry of an uncertain mutation, and stateful continuations go to their owning runtime.</p>`),
    pitfalls: L(`<ul><li>Assuming two healthy servers compose into one idempotent service.</li><li>Answering every failure with a retry.</li><li>Hiding a truthful <code>503</code> to keep a "no 5xx" promise.</li></ul>`),
    evidence: L(`<p>I5174: a mutation that ran and whose answer was lost produces no second execution, and the client receives <code>unknown_outcome</code>.</p>`)
  },
  nat: {
    tags: ['nat-traversal', 'transport', 'routing'],
    perex: L(`A NAT lets many devices share one address and silently drops traffic nobody asked for.`),
    how: L(`<p>When a device behind the NAT sends a packet out, the NAT rewrites its source address and port and remembers the mapping, so the reply can find its way back.</p><p>A packet arriving from outside with no matching mapping has nowhere to go and is dropped. Inbound connections therefore need either port forwarding or ${a('holepunch', 'hole punching')}.</p>`),
    here: L(`<p>Both ends sit behind NAT: proton behind the home router, the slug behind the platform. Neither opens an inbound port; both dial out, and the ${a('tailnet', 'tailnet')} meets them in the middle.</p>`),
    pitfalls: L(`<ul><li>Assuming every NAT behaves the same; some are strict enough to defeat punching.</li><li>Opening a port forward "just for now" and creating a second public entry.</li></ul>`),
    evidence: L(`<p>Not applicable as a property of this design; the home router's forwarding table should show no inbound rule for proton.</p>`)
  },
  stun: {
    tags: ['nat-traversal', 'protocol'],
    perex: L(`STUN tells a peer what its own address looks like from outside its NAT.`),
    how: L(`<p>A peer sends a small request to a STUN server; the server answers with the source address and port it observed. That observed mapping is what the other peer must aim at.</p><p>STUN only discovers; it carries no application traffic.</p>`),
    here: L(`<p>The overlay client does this for both the slug and proton as part of establishing a path; the design does not implement STUN itself.</p>`),
    pitfalls: L(`<ul><li>Expecting STUN alone to create a connection.</li><li>Assuming the mapping it reports stays valid for every destination; strict NATs vary it.</li></ul>`),
    evidence: L(`<p>Not applicable directly; whether a direct path formed is visible in the connection type the overlay reports (I5182 records it).</p>`)
  },
  holepunch: {
    tags: ['nat-traversal', 'transport'],
    perex: L(`Two peers send to each other at once so that each NAT takes the other's packet for a reply.`),
    how: L(`<p>After exchanging their observed mappings through ${a('stun', 'STUN')} and a coordinator, both peers transmit simultaneously. Each outbound packet creates a mapping, and the other side's packet then matches it.</p><p>It often works and sometimes does not: strict NATs and some firewalls defeat it, and the traffic then goes through a ${a('derp', 'relay')}.</p>`),
    here: L(`<p>Between the slug and proton, a punched path means the packets skip the relay; a relayed path is still a working path. The design treats both as normal modes.</p>`),
    pitfalls: L(`<ul><li>Promising a direct path; UDP makes punching possible, never guaranteed.</li><li>Treating a relayed path as an outage.</li></ul>`),
    evidence: L(`<p>I5182 records direct and relayed paths from the real slug, with their latency distributions.</p>`)
  },
  wireguard: {
    tags: ['encryption', 'transport', 'overlay'],
    perex: L(`A small, modern encrypted tunnel over UDP that the overlay builds on.`),
    how: L(`<p>Each peer has a key pair; a peer accepts packets only from keys it knows. Packets are encrypted and sent as UDP datagrams, so the same tunnel works over a punched direct path or through a relay.</p><p>WireGuard itself does not distribute keys or find peers; the ${a('tailnet', 'tailnet')} coordinates that.</p>`),
    here: L(`<p>Every byte between the slug and proton travels inside WireGuard. On the slug it runs in ${a('userspace', 'userspace')}, because the platform gives no TUN device.</p>`),
    pitfalls: L(`<ul><li>Equating "encrypted" with "authorized": the tunnel proves the node, not the caller.</li><li>Assuming UDP guarantees a direct path.</li></ul>`),
    evidence: L(`<p>Not applicable on its own; the edge's authorization evidence is I5177 and I5175.</p>`)
  },
  tailnet: {
    tags: ['overlay', 'mesh', 'transport'],
    perex: L(`The private network the overlay builds across the owner's machines, each with a stable address.`),
    how: L(`<p>A coordination service hands out keys and addresses; peers then talk directly over ${a('wireguard', 'WireGuard')} where they can and through a ${a('derp', 'relay')} where they cannot.</p><p>Membership puts a node on the network; what it may reach is decided by the access policy, through ${a('acl', 'grants')} that add up.</p>`),
    here: L(`<p>proton, lundra, jetson and rpi4 live here, and owner devices reach them directly. The slug joins as a tagged node so it can reach the origin port, and nothing else.</p>`),
    pitfalls: L(`<ul><li>Treating membership as permission.</li><li>Forgetting that an untrusted node on the tailnet is part of the threat model.</li></ul>`),
    evidence: L(`<p>I5175: negative probes from the edge to services outside its grant fail against the effective policy.</p>`)
  },
  derp: {
    tags: ['relay', 'transport', 'nat-traversal'],
    perex: L(`An encrypted relay that carries the tunnel when no direct path forms.`),
    how: L(`<p>Both peers keep a connection to a relay server. When ${a('holepunch', 'hole punching')} fails, packets go peer, relay, peer. They are still WireGuard-encrypted, so the relay forwards bytes it cannot read.</p><p>A path may start relayed and upgrade to direct later; relaying is a normal mode, not a failure.</p>`),
    here: L(`<p>From a PaaS slug a relayed path is likely at times. It adds latency and the relay sees metadata, so the edge's reachable set is bounded by its grant, not by trust in the relay.</p>`),
    pitfalls: L(`<ul><li>Reading a relayed connection as broken.</li><li>Forgetting that relayed traffic still passes through the edge's PaaS, with its costs.</li></ul>`),
    evidence: L(`<p>I5182 measures the relayed path from the real slug; I5180 checks a slow client under a forced relay.</p>`)
  },
  userspace: {
    tags: ['overlay', 'edge', 'deployment'],
    perex: L(`The overlay client run entirely in userspace, the supported mode where no TUN device exists.`),
    how: L(`<p>With <code>--tun=userspace-networking</code> the client implements the network stack in its own process instead of the kernel. Applications reach the tailnet through a local ${a('socks5', 'SOCKS5')} or HTTP proxy port.</p><p>No kernel routing changes and no special privilege are needed.</p>`),
    here: L(`<p>The Gigalixir slug has no <code>CAP_NET_ADMIN</code>, so this is the only way it can join. It means the slug runs two processes, the application and <code>tailscaled</code>, whose combined memory I5182 measures.</p>`),
    pitfalls: L(`<ul><li>Calling the edge "one process".</li><li>Not defining what happens when <code>tailscaled</code> dies while the app keeps serving.</li></ul>`),
    evidence: L(`<p>I5172 renders the bootstrap; I5179 defines the behaviour when <code>tailscaled</code> fails; I5182 measures RSS and CPU.</p>`)
  },
  socks5: {
    tags: ['proxy', 'edge', 'overlay'],
    perex: L(`The local proxy port through which the edge opens every connection into the tailnet.`),
    how: L(`<p>SOCKS5 lets a program ask a proxy to open a connection on its behalf. The userspace overlay client listens on a local port; the edge's reverse proxy connects to the origin through it.</p>`),
    here: L(`<p>It keeps the slug's only listening surface its single HTTP port: the SOCKS5 port is bound locally and used by the ${a('reverse-proxy', 'reverse proxy')} alone.</p>`),
    pitfalls: L(`<ul><li>Binding the proxy port beyond localhost.</li><li>Losing streaming behaviour (WebSocket, SSE) through a proxy hop that buffers.</li></ul>`),
    evidence: L(`<p>I5180: the Cockpit and <code>/events</code> stream through the edge in a real browser.</p>`)
  },
  authkey: {
    tags: ['identity', 'security', 'operations'],
    perex: L(`The credential with which the edge joins the tailnet, narrow by design and spent by its first use.`),
    how: L(`<p>A join key can be single-use, pre-authorized, ephemeral and tagged. The tag decides the node's grants; ephemeral nodes disappear when they go offline.</p><p>Revoking the key stops new joins but does not remove a node that already joined; node identity has its own lifecycle.</p>`),
    here: L(`<p>The slug gets it from the platform config, never the repository. A single-use key is spent at first boot, so the second boot, overlapping replicas, re-issue and real node removal are an operating contract of their own (I5179).</p>`),
    pitfalls: L(`<ul><li>A reusable broad key in the slug's environment.</li><li>Assuming key revocation removes joined nodes.</li><li>No plan for the restart after the key was spent.</li></ul>`),
    evidence: L(`<p>I5179: a restart without local state joins under control or fails closed, and a removed node demonstrably loses access.</p>`)
  },
  acl: {
    tags: ['policy', 'security', 'overlay'],
    perex: L(`The access rule that lets the edge reach the origin port, read together with every other rule.`),
    how: L(`<p>Grants say which sources may reach which destinations and ports. They are additive: a narrow grant for <code>tag:edge</code> does not cancel a broader one that also matches it.</p><p>So the real reach of a node is the union of every rule that applies, the effective policy.</p>`),
    here: L(`<p>The intended grant gives the edge proton's proxied port only, not SSH, the vault or the LAN. Whether that holds is a property of the whole policy, checked by trying.</p>`),
    pitfalls: L(`<ul><li>Reading one narrow rule as the node's whole permission.</li><li>Checking the declaration but never probing from the edge.</li></ul>`),
    evidence: L(`<p>I5175: real negative probes from the edge to forbidden services fail against the effective policy.</p>`)
  },
  'reverse-proxy': {
    tags: ['proxy', 'edge', 'routing'],
    perex: L(`A server that accepts requests for another server and forwards them to it.`),
    how: L(`<p>The proxy terminates the client's HTTP request, chooses an upstream, opens a connection, forwards the request and streams the response back. Headers about the client are set by the proxy, not trusted from the client.</p><p>It gives HTTP routing and can balance; it does not by itself make a DNS authority or a NAT gateway.</p>`),
    here: L(`<p>The ${a('edge', 'edge')} is this proxy, forwarding only what the ${a('exposure-policy', 'exposure policy')} publishes, to one origin in the first release.</p>`),
    pitfalls: L(`<ul><li>Forwarding client-supplied <code>X-Forwarded-For</code>.</li><li>Breaking WebSocket upgrades or buffering SSE.</li><li>Claiming DNS and NAT from the same mechanism.</li></ul>`),
    evidence: L(`<p>I5173 for forwarding and header hygiene; I5180 for streams and real clients.</p>`)
  },
  health: {
    tags: ['operations', 'routing', 'failure-mode'],
    perex: L(`Readiness says a server is up; it does not say the server is the right one for a request.`),
    how: L(`<p>An upstream exposes a readiness path such as <code>/api/v1/ready</code>, and a proxy can probe it. Suitability is more: the right repository, runtime, session or execution, and whether a retry is safe.</p>`),
    here: L(`<p>The first release has one origin, so readiness only decides whether to answer or report unavailability. Balancing across the fleet comes later, only for reads proven interchangeable; see ${a('unknown-outcome', 'unknown outcome')}.</p>`),
    pitfalls: L(`<ul><li>Treating <code>/ready = 200</code> as permission to send any request there.</li><li>Promising "no 5xx" when an honest <code>503</code> is the right answer.</li></ul>`),
    evidence: L(`<p>I5174: a wrong repository or runtime is never used as a substitute, and an all-down origin gets a defined answer.</p>`)
  },
  'split-dns': {
    tags: ['dns', 'routing'],
    perex: L(`The world resolves one public name; inside, a private resolver knows the fleet.`),
    how: L(`<p>Split-horizon DNS answers the same query differently by where it comes from. Public resolvers know only the public record; internal clients ask an internal resolver that also knows private names.</p>`),
    here: L(`<p>Only the slug's hostname is public; the ${a('mothership', 'mothership')}'s resolver serves the fleet's names. It is a later, separate contract, not a product of the reverse proxy.</p>`),
    pitfalls: L(`<ul><li>Leaking internal names into public DNS.</li><li>Calling the edge a DNS server.</li></ul>`),
    evidence: L(`<p>Not in the first release; it needs its own issue and proof when it is taken up.</p>`)
  },
  masquerade: {
    tags: ['nat-traversal', 'routing', 'security'],
    perex: L(`proton translates for chosen inside services so the overlay can reach them, never the whole LAN.`),
    how: L(`<p>Masquerading rewrites the source of forwarded traffic to the gateway's own address, so devices that know nothing of the overlay can answer. Advertised subnet routes tell overlay peers what lies behind the gateway.</p>`),
    here: L(`<p>A later contract: proton could expose a named inside service through the edge under the ${a('exposure-policy', 'exposure policy')}. Not part of the first release.</p>`),
    pitfalls: L(`<ul><li>Advertising the whole subnet when one service was meant.</li><li>Losing the original client identity behind the gateway's address.</li></ul>`),
    evidence: L(`<p>Not in the first release; it needs its own issue and proof.</p>`)
  },
  slug: {
    tags: ['edge', 'deployment'],
    perex: L(`The small PaaS container with the only public name in this design.`),
    how: L(`<p>The platform's router terminates public TLS and forwards plain HTTP to the container's one port. The container has no raw listening ports, no TUN device and egress addresses that can change.</p><p>Its declared memory of 256 MB is a hypothesis in the deployment object until it is measured.</p>`),
    here: L(`<p>It becomes the ${a('edge', 'edge')} and holds no capability of its own. Everything it runs is rendered by the ${a('procfile', 'generator')}.</p>`),
    pitfalls: L(`<ul><li>Saying TLS ends in the slug.</li><li>Trusting the YAML's region or resources as the running replica's settings.</li><li>A generic "metered" cost model instead of the actual tier.</li></ul>`),
    evidence: L(`<p>I5182 measures the slug's runtime and cost; I5181 records which artifact runs there.</p>`)
  },
  edge: {
    tags: ['edge', 'proxy', 'security'],
    perex: L(`The public slug in its new role: authenticate, then forward only what is published.`),
    how: L(`<p>The edge receives a request from the platform router, authenticates it, strips client-supplied trust headers, sets its own, and forwards it over the overlay to the one declared origin.</p><p>It never retries an uncertain mutation and serves nothing of its own beyond liveness.</p>`),
    here: L(`<p>It is a chokepoint, not the only guard: the ${a('origin', 'origin')} authorizes every request from a verified ${a('authz-context', 'context')}, and any second public entry is off or held to the same rule.</p>`),
    pitfalls: L(`<ul><li>Granting edge traffic the authority of a local caller.</li><li>Leaving a captured edge out of the threat model.</li><li>Treating a 401 as proof that nothing was forwarded.</li></ul>`),
    evidence: L(`<p>I5173 (authenticate, then forward), I5175 (every entry, a captured edge), I5181 (lifecycle evidence).</p>`)
  },
  origin: {
    tags: ['majordomus', 'authorization', 'deployment'],
    perex: L(`proton, the home server that holds every real surface and makes every authorization decision.`),
    how: L(`<p>The origin runs Majordomus with <code>/mcp</code>, <code>/api</code>, <code>/ui</code> and <code>/cockpit</code>. It is reached over the tailnet, never by an inbound connection from the internet.</p>`),
    here: L(`<p>In the first release it is the only origin. Every entry — the edge, a tailnet client, any other public path — reaches the same ${a('authz-context', 'authorization')} here. Its acceptable outage window is to be declared (I5179).</p>`),
    pitfalls: L(`<ul><li>Delegating authorization to the edge alone.</li><li>Assuming two names with weights give continuous availability.</li></ul>`),
    evidence: L(`<p>I5177 (one decision on every projection), I5173 (a real capability, not a stub).</p>`)
  },
  mothership: {
    tags: ['majordomus', 'mesh', 'operations'],
    perex: L(`proton as the always-on home anchor of the owner's fleet.`),
    how: L(`<p>A reinstalled on-prem Xeon server with mirrored disks, a secrets vault, an internal resolver, a NAT service and a mesh hub, with lundra, jetson and rpi4 behind it.</p>`),
    here: L(`<p>It is the ${a('origin', 'origin')} the edge fronts and the ${a('mesh-hub', 'hub')} other machines link to. Owner devices reach it directly over the tailnet; they never need the edge.</p>`),
    pitfalls: L(`<ul><li>Recovering the origin through the public edge it serves.</li><li>Leaving the home outage window undeclared.</li></ul>`),
    evidence: L(`<p>I5179 states the acceptable outage window and the recovery path without a working public edge.</p>`)
  },
  'mesh-hub': {
    tags: ['mesh', 'majordomus', 'identity'],
    perex: L(`A declared, always-on Majordomus server that other machines find and link to.`),
    how: L(`<p>A hub relays sessions, claims and handovers between machines. Peers find it through ${a('discovery', 'discovery')} and accept it only through the signed trust list.</p>`),
    here: L(`<p>proton runs one, so it is reachable without an interactive session. Signed mesh messages are an authentication of their own, with replay protection, not a public exemption at the edge.</p>`),
    pitfalls: L(`<ul><li>Exposing detailed diagnostics or topology under a "mesh" exemption.</li><li>Accepting a replayed signed message.</li></ul>`),
    evidence: L(`<p>I5175: a replayed signed mesh message is refused.</p>`)
  },
  majordomus: {
    tags: ['majordomus', 'deployment', 'mcp'],
    perex: L(`The supervisory layer whose server, registry and generator this design is built from.`),
    how: L(`<p>One shared server per checkout serves the repository's layer over HTTP, ${a('mcp', 'MCP')} and the command line from one capability registry. Rules, records and surfaces are derived objects, and generated files are refused when edited by hand.</p>`),
    here: L(`<p>The edge is declared on its deployment object and rendered by its ${a('procfile', 'generator')}; the origin is a Majordomus server; the plan for this work is a milestone with issues I5172–I5182 that any mesh worker can implement.</p>`),
    pitfalls: L(`<ul><li>Using <code>visibility: public</code> as an internet exposure decision.</li><li>Assuming the registry's offer equals what is safe to publish.</li></ul>`),
    evidence: L(`<p>I5172 (declared and generated), I5178 (exposure policy).</p>`)
  },
  mcp: {
    tags: ['mcp', 'protocol', 'majordomus'],
    perex: L(`The protocol through which agents call a server's tools and read its resources.`),
    how: L(`<p>A client sends tool calls and resource reads to a server over a transport such as streamable HTTP. Revisions differ: the 2026-07-28 revision removed transport sessions and changed cancellation, so "supports MCP" means nothing without the list of revisions.</p>`),
    here: L(`<p>Majordomus serves every capability as an MCP tool or resource on the origin. An MCP endpoint is a control surface, so it lives behind the ${a('gate', 'gate')}, and a sent call without an answer is never retried.</p>`),
    pitfalls: L(`<ul><li>Mixing a protocol upgrade into the edge work.</li><li>Losing the owner of a session under the older session model.</li><li>Passing a client token through to another service.</li></ul>`),
    evidence: L(`<p>I5180: <code>docs/MCP.md</code> lists the supported revisions, and each is tested.</p>`)
  },
  discovery: {
    tags: ['mesh', 'identity', 'security'],
    perex: L(`How machines find each other — and why being found never means being trusted.`),
    how: L(`<p>Multicast, a broadcast fallback and tailnet rendezvous produce candidate peers (ADR 0050). Every datagram is checked against a signed trust list before a candidate becomes a peer.</p>`),
    here: L(`<p>The same principle governs the edge: a surface the registry discovers is not thereby published; the ${a('exposure-policy', 'exposure policy')} decides.</p>`),
    pitfalls: L(`<ul><li>Turning automatic discovery into automatic public permission.</li></ul>`),
    evidence: L(`<p>I5178: an undeclared surface stays private.</p>`)
  },
  algoglyph: {
    tags: ['mcp', 'protocol'],
    perex: L(`A sibling project that runs classic algorithms as MCP tools, locally in the browser.`),
    how: L(`<p>It is a static site whose algorithms (Dijkstra, A*, sorting, mazes, the sieve, Knuth–Morris–Pratt) execute as WebAssembly in the page and are offered as ${a('mcp', 'MCP')} tools.</p>`),
    here: L(`<p>Its ordinary computation never needs the home origin. It could optionally reach a remote capability or a private dataset through the edge, under the same exposure policy.</p>`),
    pitfalls: L(`<ul><li>Making a static, local tool depend on the home origin's availability.</li></ul>`),
    evidence: L(`<p>Not applicable to the first release.</p>`)
  },
  procfile: {
    tags: ['deployment', 'majordomus', 'evidence'],
    perex: L(`The generator that renders everything the slug runs from one deployment object.`),
    how: L(`<p>The deployment object is the only description of the slug. The generator renders it into the Procfile, the buildpack hooks and the Dockerfile, and <code>generate --check</code> refuses a hand edit.</p><p>That check proves the files match the declaration; it does not prove the declaration or the running deployment is correct.</p>`),
    here: L(`<p>An <code>edge:</code> block will declare the overlay bootstrap and the <code>serve --edge</code> flags; without it the rendered files stay byte-identical to today's.</p>`),
    pitfalls: L(`<ul><li>Taking a clean <code>generate --check</code> as proof of a correct deployment.</li><li>Reading fields the generator does not use as running settings.</li></ul>`),
    evidence: L(`<p>I5172 (golden render tests); I5181 (evidence of what is deployed).</p>`)
  },
  axum: {
    tags: ['edge', 'proxy', 'majordomus'],
    perex: L(`The edge is the Majordomus binary in a serve mode, not a separate proxy product.`),
    how: L(`<p><code>serve --edge</code> runs on the server's async (axum) path, so the authentication and the proxy live in the same tested code as the rest of the server.</p>`),
    here: L(`<p>No second proxy process, but the slug still runs the application beside <code>tailscaled</code>; memory and CPU are measured for both together.</p>`),
    pitfalls: L(`<ul><li>Calling the whole slug one process.</li><li>Buffering streams the Cockpit relies on.</li></ul>`),
    evidence: L(`<p>I5173 (behaviour), I5180 (streams), I5182 (RSS and CPU).</p>`)
  },
  hats: {
    tags: ['proxy', 'routing', 'dns'],
    perex: L(`Proxy, router, balancer, DNS and NAT: two come from the reverse proxy, the rest are separate contracts.`),
    how: L(`<p>The ${a('reverse-proxy', 'reverse proxy')} gives routing and, later, balancing for interchangeable reads. ${a('split-dns', 'Split DNS')} and ${a('masquerade', 'masquerading')} need their own semantics and proofs.</p>`),
    here: L(`<p>The first release is an authenticated HTTP ingress over the overlay. The other hats are staged after it.</p>`),
    pitfalls: L(`<ul><li>Advertising five functions when one ships.</li></ul>`),
    evidence: L(`<p>The milestone the-edge-is-declared-and-generated covers proxy and routing only.</p>`)
  },
  gate: {
    tags: ['security', 'authorization', 'evidence'],
    perex: L(`Fail-closed authentication for callers from another host, and the reason the edge stays dark.`),
    how: L(`<p>A caller from another host without a valid credential gets <code>401</code>. Liveness may be public; a signed mesh message is another authentication with its own signature contract and replay protection, not an exemption.</p>`),
    here: L(`<p>I5155 opened this gate after the exposure. A closed issue is not evidence of what is deployed, so the edge moves through the ${a('gate-lifecycle', 'gate lifecycle')} with evidence at every step.</p>`),
    pitfalls: L(`<ul><li>Proving denial by the 401 alone instead of the origin's log.</li><li>Exempting detailed diagnostics with liveness.</li></ul>`),
    evidence: L(`<p>I5181 (lifecycle evidence), I5173 (denial proven by the origin's correlated log).</p>`)
  },
  exposure: {
    tags: ['security', 'failure-mode', 'operations'],
    perex: L(`The 2026-12-12 incident: control surfaces readable without authentication.`),
    how: L(`<p>Anonymous callers read the hosted application's control surfaces; the only guard was a deny-list an audit defeated. The platform scaled the app to zero, the key was revoked and a fail-closed gate opened.</p>`),
    here: L(`<p>This design is the way back for the public box: emptied of surfaces, with authorization on the origin for every entry.</p>`),
    pitfalls: L(`<ul><li>Relocating the surfaces without changing who may reach them.</li><li>A deny-list instead of deny by default.</li></ul>`),
    evidence: L(`<p>The review's acceptance matrix, run against a verified candidate (I5181).</p>`)
  },
  latency: {
    tags: ['measurement', 'transport'],
    perex: L(`Where a request's time goes — modelled today, to be measured from the real slug.`),
    how: L(`<p>A request crosses the client-to-edge leg, the edge's authentication and proxy, the edge-to-origin leg, the origin's work and the way back. Each leg varies with connection state, path type and load.</p><p>One round-trip time does not determine a p95; that needs recorded distributions.</p>`),
    here: L(`<p>The 61 ms tailnet round trip to proton is an observation from one session, not a measurement. The latency model is an illustrative scenario until I5182 records direct and ${a('derp', 'relayed')}, cold and warm distributions.</p>`),
    pitfalls: L(`<ul><li>Deriving a p95 from one RTT.</li><li>Expecting a direct overlay path to remove the traffic through the PaaS.</li></ul>`),
    evidence: L(`<p>I5182: p50, p95 and p99 recorded for direct and relayed paths, cold and warm.</p>`)
  }
};
