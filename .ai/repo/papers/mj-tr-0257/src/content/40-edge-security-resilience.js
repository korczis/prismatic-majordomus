/* MJ-TR-0257: the edge, its security and resilient ingress. Terms of the groups edge, security
   and resilience; the chapters inversion (5), threat (6), resilience (9) and owner-review (12);
   and their figures. Every L() string has its Czech in 40-edge-security-resilience.cs.json. */

/* ---------------------------------------------------------------- the edge */

TERMS['slug'] = {
  group: 'edge', icon: 'cloud', tags: ['edge', 'paas', 'deployment'],
  t: L('The slug (Gigalixir)'), s: L('The public PaaS container'),
  perex: L('A small container on a platform-as-a-service, behind the platform router. It is the only machine in this design with a public name, and for that reason alone it becomes the edge.'),
  key: [
    L('The platform router terminates public TLS and forwards plain HTTP to the slug on one port.'),
    L('The slug has no raw listening ports, no TUN device and no CAP_NET_ADMIN.'),
    L('Its 256 MB of memory is a declared hypothesis, not a measurement.'),
    L('It was scaled to zero on 2026-12-12 and stays dark until the acceptance set holds.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>"Slug" is the platform's word for a built, runnable copy of an application. On Gigalixir it runs as a container behind the platform's own router. The router owns the public hostname, terminates TLS and passes each request to the container's single HTTP port, named by the <code>PORT</code> variable. The container sees only what the router forwards: it cannot listen on another port and cannot create network devices.</p>`) },
    { h: L('How it works'), b: L(`<p>Three connections are involved, and they are easy to conflate. The client speaks TLS to the platform router. The router speaks to the slug inside the platform's network. The slug, in this design, speaks to the origin over the ${a('tailnet', 'tailnet')}. Only the first is public. Review 1 corrected the earlier claim that TLS ends in the slug: it ends at the router, so the slug never holds a public certificate.</p>`) },
    { h: L('In this design'), b: L(`<p>The deployment object <code>.ai/repo/deployments/majordomus.yaml</code> describes the slug, and the ${a('procfile', 'generator')} renders its Procfile. Today that Procfile starts the whole Majordomus server. Under ADR 0257 it would start ${a('userspace', 'userspace tailscaled')} and <code>serve --edge</code> instead, and the slug would hold no capability of its own. That is the ${a('edge', 'edge')}.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Replicas are set on the platform, not in the repository; the slug is at zero today.</li><li>Secrets such as the overlay join key live in the platform configuration, never in a tracked file.</li><li>What the platform actually serves is read back with <code>majordomus served show</code>, not assumed from the YAML.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Reading <code>region</code>, <code>machines</code> or <code>resources</code> in the YAML as facts about the running replica: the generated files do not read them (review 1, §9).</li><li>Treating 256 MB as enough for the application plus <code>tailscaled</code> before I5182 measures both.</li><li>Assuming a generic "metered" cost instead of the actual tier.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The current Procfile line and the declared memory are in the repository (<code>deploy/gigalixir/Procfile:7</code>, <code>majordomus.yaml:73</code>). The scale-to-zero is recorded in ADR 0257's context. Runtime memory, CPU and cost are owed by I5182; which artifact runs where is owed by I5181.</p>`) }
  ],
  fig: 'slugAnatomy',
  wire: [
    { k: 'mcp', v: 'majordomus_deployments' }, { k: 'api', v: 'GET /api/v1/deployments' },
    { k: 'mcp', v: 'majordomus_served' }, { k: 'api', v: 'GET /api/v1/served' },
    { k: 'file', v: '.ai/repo/deployments/majordomus.yaml' }
  ],
  src: ['deploy/gigalixir/Procfile:7', '.ai/repo/deployments/majordomus.yaml:73,81,94-98', 'ADR 0257 Context', 'review 1 P1-6, §9', 'docs.gigalixir.com/concepts', 'I5182'],
  r: ['edge', 'userspace', 'exposure', 'procfile', 'axum']
};

TERMS['edge'] = {
  group: 'edge', icon: 'gate', tags: ['edge', 'proxy', 'security'],
  t: L('The edge'), s: L('Authenticate, then forward'),
  perex: L('The public slug in its new role. It authenticates each request, removes what the client may not assert, and forwards only what the exposure policy publishes, over the tailnet, to one origin.'),
  key: [
    L('The edge holds no capability of its own beyond liveness, readiness and the signed mesh routes.'),
    L('It is a chokepoint, not the only guard: the origin decides every request again.'),
    L('It never retries a request whose outcome is uncertain.'),
    L('A captured edge is part of the threat model, with a stated blast radius.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>An edge is the first machine a public request reaches that belongs to the service operator. Here it is the ${a('slug', 'slug')}, running the Majordomus binary in an edge mode. It sits between the platform router and the home ${a('origin', 'origin')}, and its job is narrow: decide whether a request may pass, and if so, carry it to the origin and carry the answer back.</p>`) },
    { h: L('How it works'), b: L(`<p>For each request the edge checks the credential at the ${a('gate', 'gate')}. It strips client-supplied forwarding and authorization headers, sets the trusted ones itself, and matches the path against the routes derived from the ${a('exposure-policy', 'exposure policy')}. A request no route names is refused. A matched request goes through the local ${a('socks5', 'SOCKS5')} port of userspace <code>tailscaled</code> to the origin, and the response streams back on the same connection.</p>`) },
    { h: L('In this design'), b: L(`<p>The edge closes the 2026-12-12 exposure by construction: the surfaces that were anonymously readable no longer live on the public machine at all. But review 1 (P0-1) showed that authentication at the edge is not authorization at the origin. The origin therefore receives a verified ${a('authz-context', 'authorization context')} and decides each request itself; the edge's own credential never carries the authority of a local caller.</p>`) },
    { h: L('Operating it'), b: L(`<p>The edge is stateless, so scaling it to zero loses nothing and is the rollback. It moves through the ${a('gate-lifecycle', 'gate lifecycle')}: dark today, a candidate only with limited verification traffic, published only after positive and negative evidence. Owner devices never need it: they reach the fleet directly over the tailnet.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Treating a request forwarded by the edge as a loopback caller, which reopens the bypass ADR 0126 closed.</li><li>Taking a <code>401</code> as proof that nothing was forwarded; only the origin's correlated log proves that.</li><li>Leaving a second public entry, such as Funnel, enabled without the same origin-side rule.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>Nothing is built yet. I5173 owes the end-to-end tests (anonymous refused, authenticated forwarded, spoofed header replaced); I5175 owes the negative probes and the blast radius; I5181 owes the lifecycle evidence for the deployed artifact.</p>`) }
  ],
  fig: 'edgeDecision',
  wire: [
    { k: 'none', v: L('Planned in I5173; not built yet.') },
    { k: 'doc', v: 'docs/EDGE.md' },
    { k: 'mcp', v: 'majordomus_deploy_check' }, { k: 'api', v: 'GET /api/v1/deployments/check' }
  ],
  src: ['ADR 0257 Decision 2', 'docs/EDGE.md "Hardening"', 'review 1 P0-1, P0-4', 'ADR 0126', 'I5173', 'I5175'],
  r: ['origin', 'gate', 'reverse-proxy', 'slug', 'authz-context', 'exposure-policy']
};

TERMS['reverse-proxy'] = {
  group: 'edge', icon: 'route', tags: ['proxy', 'http', 'routing'],
  t: L('Reverse proxy'), s: L('A server that forwards for another'),
  perex: L('A server that accepts requests on behalf of another server, forwards them and returns the answers. The edge\'s first release is one: an authenticated reverse proxy in front of one origin.'),
  key: [
    L('HTTP calls it a gateway: an intermediary acting as the origin server for the client.'),
    L('It sets the forwarding headers itself and never trusts the ones the client sent.'),
    L('It gives routing and balancing; it does not by itself give DNS or a NAT gateway.'),
    L('Streams (WebSocket, SSE) must pass through it unbuffered.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>RFC 9110 names three kinds of HTTP intermediary: a proxy chosen by the client, a gateway that the client takes for the origin, and a tunnel. A reverse proxy is the gateway. The client addresses a public name, and the proxy, not the client, decides which upstream server answers. The client does not see the upstream and cannot address it.</p>`) },
    { h: L('How it works'), b: L(`<p>The proxy terminates the client's HTTP request, chooses an upstream, opens or reuses a connection to it, forwards the request and streams the response back. It adds <code>Forwarded</code> or <code>X-Forwarded-For</code> so the upstream knows who asked. Because any client can send those headers too, a correct proxy removes the incoming values first and writes its own (RFC 7239, §8).</p>`) },
    { h: L('In this design'), b: L(`<p>The ${a('edge', 'edge')} is this proxy. Its upstream is one origin, reached through userspace <code>tailscaled</code>. The first release ships two of the ${a('hats', 'five functions')}, proxy and ${a('router', 'router')}, and both come from it directly. A ${a('balancer', 'balancer')} (only ever for interchangeable reads), DNS and NAT were considered and deferred; none is part of the first release.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Bound every buffer and timeout, so a slow client cannot hold memory without limit.</li><li>Pass WebSocket upgrades in both directions and keep the <code>Origin</code> header the Cockpit checks.</li><li>Flush server-sent events as they are written.</li><li>Drain in-flight requests before a replica stops (see ${a('draining', 'draining')}).</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Forwarding the client's <code>X-Forwarded-For</code>, so the origin trusts an address the client chose.</li><li>Stripping <code>Origin</code> to "fix" a WebSocket refusal, which removes the protection instead.</li><li>Retrying a non-idempotent request on another upstream after its answer was lost.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5173 owes the header test (a spoofed <code>X-Forwarded-For</code> is replaced by the edge's value); I5180 owes the streaming tests in a real browser. RFC 9110 §3.7 and RFC 7239 are the definitions used here.</p>`) }
  ],
  fig: 'proxyHop',
  wire: [{ k: 'none', v: L('Planned in I5173; not built yet.') }],
  src: ['RFC 9110 §3.7', 'RFC 7239 §8', 'docs/EDGE.md "Hardening" rule 1', 'review 1 P1-6, §9', 'I5173', 'I5180'],
  r: ['edge', 'hats', 'router', 'balancer', 'axum', 'socks5']
};

TERMS['health'] = {
  group: 'edge', icon: 'pulse', tags: ['operations', 'routing', 'failure-mode'],
  t: L('Health checks'), s: L('Ready is not the same as right'),
  perex: L('A health check asks a server whether it is alive and whether it is ready to take work. Readiness tells the edge when to answer with an honest 503; it never proves that a server is the right one for a request.'),
  key: [
    L('Liveness asks "is the process running"; readiness asks "may it take traffic now".'),
    L('Majordomus serves both, at /api/v1/live and /api/v1/ready, and a richer report at /api/v1/health.'),
    L('A 200 from /ready says nothing about the repository, runtime, session or execution a request needs.'),
    L('With one origin, readiness decides only between forwarding and a truthful 503.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A health check is a small request a proxy or orchestrator sends on a schedule to an upstream, and a rule for what to do with the answer. Two questions are usually separated. Liveness: is the process alive at all, or should it be restarted? Readiness: should it receive traffic right now, or is it starting, draining or overloaded? Mixing the two restarts servers that were only busy.</p>`) },
    { h: L('How it works'), b: L(`<p>The checker calls a path such as <code>/api/v1/ready</code> every few seconds with a short timeout. After a number of failures it marks the upstream down; after a number of successes, up again. The thresholds trade detection speed against flapping. A passive variant watches real responses instead and ejects an upstream after repeated errors, which is what service meshes call outlier detection.</p>`) },
    { h: L('In this design'), b: L(`<p>The first release has <strong>one origin</strong>. Readiness therefore chooses only between forwarding and answering <code>503</code>. Spreading work across the fleet by readiness alone was withdrawn after review 1 (P0-2), because proton and lundra hold different repositories, runtimes and executions. Suitability is a property of the request, and the ${a('balancer', 'balancer')} page explains which reads may later be spread.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Probe from the edge, through the same tunnel requests take, so a broken path shows as not ready.</li><li>Keep the readiness path cheap and free of authorization, but free of detail too: liveness may be public, diagnostics may not.</li><li>Turn readiness off first when stopping a replica, so new work stops arriving before in-flight work ends.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Treating <code>/ready = 200</code> as permission to send any request to that server.</li><li>Promising "no 5xx": when the only origin is down, <code>503</code> is the correct answer.</li><li>Exposing topology or version detail on a public health route.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The routes exist and are registered capabilities (<code>health.live</code>, <code>health.ready</code>, <code>health.report</code>). The edge's behaviour on an unready or absent origin is owed by I5174, which requires a defined answer for new reads, unsent requests, executed mutations, broken streams and an all-down fleet.</p>`) }
  ],
  fig: 'healthProbe',
  wire: [
    { k: 'api', v: 'GET /api/v1/live' }, { k: 'api', v: 'GET /api/v1/ready' },
    { k: 'mcp', v: 'majordomus_health' }, { k: 'api', v: 'GET /api/v1/health' }
  ],
  src: ['docs/generated/capabilities.md:166-168', 'review 1 P0-2', 'I5174', 'ADR 0202'],
  r: ['balancer', 'unknown-outcome', 'origin', 'draining', 'dns-failover']
};

TERMS['axum'] = {
  group: 'edge', icon: 'cpu', tags: ['edge', 'rust', 'majordomus'],
  t: L('serve --edge (axum)'), s: L('The edge as a serve mode'),
  perex: L('The edge is not a separate proxy product. It is the Majordomus binary started in an edge mode on its asynchronous HTTP path, so authentication and forwarding live in the same tested code as the rest of the server.'),
  key: [
    L('axum is a Rust web framework built on the tokio runtime and the hyper HTTP library.'),
    L('One binary means one set of tests and one release, not a Caddy sidecar beside the server.'),
    L('The slug still runs two processes: the application and tailscaled.'),
    L('Memory and CPU are measured for both together (I5182).')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>axum is a routing and middleware layer over hyper, the HTTP implementation, running on the tokio asynchronous runtime. The edge would be one of the server's modes:<code>majordomus serve --edge</code> with the declared origin and routes as flags rendered from the deployment object.</p>`) },
    { h: L('How it works'), b: L(`<p>Each request passes a chain of middleware: authenticate, normalise the path, match a route, rewrite headers. The proxy handler then opens an upstream connection through the SOCKS5 port and copies bytes both ways. In an asynchronous server a slow client does not hold a thread, but it can still hold buffers, so each copy needs a bound and backpressure.</p>`) },
    { h: L('In this design'), b: L(`<p>An independent consultation on 2026-12-13 preferred the single binary over a Caddy sidecar: fewer moving parts, and the trust rules are tested where they are written. The ${a('procfile', 'generator')} would put the flags into the Procfile, so the edge's configuration cannot drift from its declaration without <code>generate --check</code> refusing it.</p>`) },
    { h: L('Operating it'), b: L(`<p>The process handles <code>SIGTERM</code> by stopping in order: it records the request, closes sessions and listeners and releases its lease, and ends at once if that has not finished within eight seconds. For the edge, that ordered stop is where ${a('draining', 'draining')} belongs. If <code>tailscaled</code> dies while the application lives, the edge must report itself not ready rather than accept requests it cannot carry (I5179).</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Calling the slug "one process" when it runs two.</li><li>Buffering the Cockpit's stream in a middleware that waits for a complete body.</li><li>Letting the edge mode inherit routes the full server would serve.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>Behaviour is owed by I5173, streams by I5180, RSS and CPU of the whole runtime by I5182. The ordered stop is documented for the existing server in <code>docs/MCP.md:52</code>.</p>`) }
  ],
  fig: 'edgeProcess',
  wire: [
    { k: 'none', v: L('Planned in I5173; not built yet.') },
    { k: 'file', v: 'apps/majordomus-cli/src/deploy/render.rs:452' }
  ],
  src: ['ADR 0257 Consequences (independent review)', 'docs/EDGE.md "Hardening"', 'docs/MCP.md:52', 'docs.rs/axum', 'I5173', 'I5182'],
  r: ['reverse-proxy', 'procfile', 'userspace', 'draining', 'slug']
};

TERMS['hats'] = {
  group: 'edge', icon: 'hat', tags: ['proxy', 'routing', 'dns', 'nat'],
  t: L('Five functions, two shipped'), s: L('Proxy and router ship; three are deferred'),
  perex: L('The owner asked for something between a balancer, proxy, router, DNS and NAT. The first release is an authenticated HTTP ingress to one origin: proxy and router ship from the reverse proxy, and the other three were considered and deferred, each to its own contract.'),
  key: [
    L('Proxy and router: the first release, from the reverse proxy itself.'),
    L('Balancer: considered, deferred; only reads proven interchangeable could ever be spread.'),
    L('DNS: considered, deferred; today one public record outside, the tailnet and dnsmasq inside.'),
    L('NAT: considered, deferred; proton masquerades its subnet privately, and nothing of it is reachable through the edge.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>ADR 0257 Decision 3: the first release is an authenticated HTTP ingress to <strong>one</strong> origin, proton. Of the five functions the owner named, proxy and router ship, and both come from the reverse proxy. Balancer, DNS and NAT are listed in the ADR under "Considered, deferred": each would be its own contract with its own proof, and none is part of the shipped design. A reverse proxy is not an authoritative DNS server and not a NAT gateway.</p>`) },
    { h: L('How it works'), b: L(`<ul><li>${a('reverse-proxy', 'Proxy')}: the edge accepts and forwards; the tunnel is the route.</li><li>${a('router', 'Router')}: host and path pick the origin service; the route table is the allow-list.</li><li>${a('balancer', 'Balancer')} (deferred): several origins for one route, only for reads proven interchangeable.</li><li>${a('split-dns', 'DNS')} (deferred): different answers inside and outside.</li><li>${a('masquerade', 'NAT')} (deferred): a gateway that rewrites addresses for chosen inside services.</li></ul>`) },
    { h: L('In this design'), b: L(`<p>The first release is named for what it is: an authenticated HTTP ingress over an overlay, to one origin. Proxy and router ship with it. Balancing is deferred to I5174's rules on which reads are interchangeable; a mutation is never balanced. DNS and NAT already exist at home as dnsmasq and proton's masquerade, but neither is reachable through the edge, and each would need its own policy, grants and tests.</p>`) },
    { h: L('Operating it'), b: L(`<p>Try the five functions in the interactive model below: each one names where it lives and whether it ships or is deferred. A role that is not in the first release has no route at the edge, so it cannot be reached by accident. Adding one is a change to the ${a('exposure-policy', 'exposure policy')}, reviewed like any other widening of the public surface.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Advertising five functions when one ships.</li><li>Assuming a balancer is safe because every backend answers <code>/ready</code>.</li><li>Publishing internal names in public DNS while "adding DNS".</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The milestone <code>the-edge-is-declared-and-generated</code> covers proxy and routing only (I5172, I5173, I5178). The deferral of balancer, DNS and NAT is recorded in ADR 0257, "Considered, deferred".</p>`) }
  ],
  model: 'hats',
  wire: [{ k: 'none', v: L('Planned in I5173; not built yet.') }, { k: 'doc', v: 'docs/EDGE.md' }],
  src: ['ADR 0257 Decision 3, "Considered, deferred"', 'review 1 §9', 'docs/EDGE.md', 'I5174', 'I5178'],
  r: ['reverse-proxy', 'router', 'balancer', 'split-dns', 'masquerade']
};

TERMS['balancer'] = {
  group: 'edge', icon: 'hub', tags: ['routing', 'load-balancing', 'failure-mode'],
  t: L('Load balancer'), s: L('Many origins, one entry'),
  perex: L('A balancer spreads requests for one name across several upstreams. It is safe only when any of them would give the same answer; in this design that means some reads, later, and never a mutation.'),
  key: [
    L('Balancing assumes the upstreams are interchangeable for the request in hand.'),
    L('proton and lundra are not interchangeable: repository, runtime, session and execution differ.'),
    L('The first release has one origin, so it balances nothing.'),
    L('A lost answer to a mutation is reported, never retried on another upstream.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A load balancer keeps a pool of upstreams for one service and picks one per request or per connection. Picking can be round robin, weighted, by fewest outstanding requests, or by measured latency (see ${a('latency-routing', 'latency-aware routing')}). Health checks remove upstreams that stop answering. The balancer may work at layer 4, moving TCP connections, or at layer 7, reading HTTP.</p>`) },
    { h: L('How it works'), b: L(`<p>The hidden assumption is that every upstream in the pool can serve every request routed to it. Stateless web servers in front of one shared database meet it. Majordomus servers do not: each serves its own checkout, keeps its own executions, and holds an execution's idempotency key only while it retains that execution (<code>docs/EXECUTIONS.md</code>). A retry that lands elsewhere is new work.</p>`) },
    { h: L('In this design'), b: L(`<p>The v2 design weighted <code>/api/*</code> across proton and lundra. Review 1 (P0-2) returned it: a lost answer retried on lundra starts a second execution. The first release therefore has one origin. A later pool may serve only reads declared interchangeable, chosen by service and repository identity, protocol compatibility and the owner of the session, following ADR 0202's rule to route to an identity, never an address.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Declare, per operation, whether it is interchangeable; default to "not".</li><li>Keep stateful continuations (an MCP session, an execution's events) on their owning runtime.</li><li>Give every failure a defined answer: new read, unsent request, executed mutation, broken stream, all upstreams down.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Balancing by <code>/ready</code> alone.</li><li>Automatic retry of a POST after a timeout (RFC 9110 §9.2.2 forbids it for non-idempotent methods unless the client knows better).</li><li>Sticky sessions as a substitute for knowing who owns the state.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5174 owes the tests: no second execution after a lost answer, no substitute runtime, only declared reads spread. Until then the balancer is a planned role, not a feature.</p>`) }
  ],
  fig: 'balancerReads',
  wire: [{ k: 'none', v: L('Planned in I5174; not built yet.') }],
  src: ['review 1 P0-2', 'docs/EXECUTIONS.md:163-178', 'ADR 0202', 'RFC 9110 §9.2.2', 'I5174'],
  r: ['health', 'unknown-outcome', 'latency-routing', 'clustering', 'hats']
};

TERMS['router'] = {
  group: 'edge', icon: 'route', tags: ['routing', 'http', 'policy'],
  t: L('HTTP router'), s: L('The route table is the allow-list'),
  perex: L('The router maps a public host and path to an origin service. At the edge the same table is the allow-list: a request no route names is refused, not forwarded.'),
  key: [
    L('Routes are derived from the exposure policy, not written by hand beside the registry.'),
    L('The matcher has exact semantics; a prefix like /mcp* must not match more than intended.'),
    L('Paths are normalised the same way by the platform router, the edge and the origin.'),
    L('An unmatched path gets a refusal, and nothing reaches the origin.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>An HTTP router chooses a handler or upstream from parts of the request: the host, the path, sometimes the method or a header. Inside an application this is ordinary request routing. At an edge it doubles as access control, because whatever the table does not mention cannot be reached from outside. That double use is why its semantics must be exact.</p>`) },
    { h: L('How it works'), b: L(`<p>The router first normalises the path: it decodes percent-encoding once, resolves <code>.</code> and <code>..</code> segments and collapses repeated slashes, then compares against the routes. If the platform router, the edge and the origin normalise differently, a path such as <code>/mcp/%2e%2e/api/v1/...</code> can mean one thing at the edge and another at the origin. RFC 3986 §5.2.4 defines dot-segment removal.</p>`) },
    { h: L('In this design'), b: L(`<p>The v2 sketch named routes by prefix, <code>/mcp*</code> and <code>/api/*</code>. Review 1 (P0-3) asked for exact matcher semantics and for routes derived from an explicit ${a('exposure-policy', 'exposure policy')}, so that a new capability or <code>surface.json</code> never becomes public by being discovered. The first release routes to one origin; the router chooses the service on it, not a machine.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Test every route with encoded, dot-segment and double-slash variants.</li><li>Log the matched route with each forwarded request, so the origin's log can be correlated.</li><li>Treat a route change as a policy change: it re-opens verification in the ${a('gate-lifecycle', 'gate lifecycle')}.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>A catch-all prefix that silently publishes every future route under it.</li><li>Normalising at the edge but forwarding the raw path.</li><li>Routing by <code>Host</code> without checking it against the declared names.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5178 owes the tests: an undeclared surface stays unreachable, and encoded and dot-segment paths resolve identically at every hop. I5173 owes the refusal of an undeclared path.</p>`) }
  ],
  fig: 'routerTable',
  wire: [{ k: 'none', v: L('Planned in I5173 and I5178; not built yet.') }],
  src: ['review 1 P0-3', 'RFC 3986 §5.2.4', 'I5173', 'I5178', 'docs/EDGE.md "How it is declared and generated"'],
  r: ['exposure-policy', 'reverse-proxy', 'edge', 'hats']
};

TERMS['split-dns'] = {
  group: 'edge', icon: 'book', tags: ['dns', 'routing', 'privacy'],
  t: L('Split-horizon DNS'), s: L('One public name, a private map'),
  perex: L('The same question gets different answers depending on who asks. The internet resolves one record that points at the edge; inside the tailnet, MagicDNS and proton\'s dnsmasq resolve the fleet.'),
  key: [
    L('A DNS lookup is a round trip: client to resolver, resolver to authority, and the answers back.'),
    L('Public DNS holds one record for the edge and nothing internal.'),
    L('On the tailnet, MagicDNS answers machine names and can forward a home domain to dnsmasq.'),
    L('An authoritative DNS service run by the edge is a separate contract, not part of the first release.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Split-horizon DNS, or split DNS, serves different data for the same names inside and outside a network (RFC 9499 lists both terms). It keeps internal names and addresses out of public view while letting internal clients use the same names. The cost is two views of the truth, which must not leak into each other.</p>`) },
    { h: L('How it works'), b: L(`<p>A lookup is a round trip in two legs. The client sends a recursive query to its resolver and waits. The resolver, if it has no cached answer, asks the authoritative servers iteratively, gets the record with its TTL, caches it and returns it. Nothing in this is one-way: every query has an answer, and the TTL in that answer decides how long the next query is avoided.</p>`) },
    { h: L('In this design'), b: L(`<p>Outside, a client resolves the edge's public name through its own resolver; the authoritative zone holds one record that points at the platform hostname. Inside, a laptop on the tailnet asks MagicDNS at <code>100.100.100.100</code>, which answers tailnet machine names and forwards the home domain to dnsmasq on ${a('mothership', 'proton')}. The two views never share a record.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Keep the public zone to the edge's record; review every addition as a publication.</li><li>Configure the home domain as a restricted nameserver on the tailnet, so only tailnet clients ask dnsmasq.</li><li>Choose TTLs knowingly: the public record's TTL bounds how quickly a change of edge reaches clients (see ${a('dns-failover', 'DNS failover')}).</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>An internal name or <code>100.x</code> address copied into the public zone.</li><li>Calling the edge a DNS server: it serves no DNS.</li><li>Drawing a lookup as one arrow; the answer and its TTL are half the protocol.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>dnsmasq on proton and the tailnet's MagicDNS exist today (ADR 0257 Context). The public side is the platform's hostname. Running DNS from the edge is not planned in the milestone and would need its own issue and tests.</p>`) }
  ],
  fig: 'dnsRoundTrip',
  wire: [{ k: 'none', v: L('Not wired: dnsmasq and MagicDNS run outside Majordomus.') }],
  src: ['RFC 9499 (split DNS, split-horizon)', 'RFC 1034 §2.4, §4.3.1', 'tailscale.com/kb/1081/magicdns', 'tailscale.com/kb/1054/dns', 'ADR 0257 Context, Decision 3'],
  r: ['magicdns', 'mothership', 'hats', 'dns-failover', 'dns-round-robin']
};

/* ---------------------------------------------------------------- security */

TERMS['gate'] = {
  group: 'security', icon: 'shield', tags: ['security', 'authentication', 'evidence'],
  t: L('The auth gate (I5155)'), s: L('Fail closed for remote callers'),
  perex: L('The fail-closed check that refuses a caller from another host without a valid credential. It was opened the day of the exposure, and the edge stays dark until it is proven on the deployed artifact.'),
  key: [
    L('A caller from another host without a valid credential gets 401.'),
    L('Liveness may stay public; detailed diagnostics and topology may not.'),
    L('A signed mesh message is another authentication, with its own contract, not an exemption.'),
    L('A closed issue is not evidence of the deployed state.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>The gate is the authentication step at the front of the server's HTTP surface. "Fail closed" means that when the check cannot decide, because the credential is missing, malformed or unknown, the answer is a refusal. I5155 opened it on 2026-12-12 after ${a('exposure', 'the exposure')}, and the standing order is that the hosted app is not scaled up until it is on master, deployed and verified from another host.</p>`) },
    { h: L('How it works'), b: L(`<p>Before this gate the server judged a request only by where it came from: a caller beyond loopback could run reads and verified signed mesh input, and everything else was refused <code>403</code> (<code>docs/MCP.md</code>, ADR 0126). The gate adds a credential to that judgment. Three classes of request remain distinct: liveness, which may answer anyone; signed mesh messages, verified against the trust list with replay protection; and everything else, which needs the credential.</p>`) },
    { h: L('In this design'), b: L(`<p>The edge enforces the gate before it forwards, and the origin enforces it again, because a request that reaches the origin by another entry must meet the same rule (review 1, P0-4). The edge's own service credential is not a user's credential: it proves the request came through the edge, and the ${a('authz-context', 'authorization context')} carries who asked.</p>`) },
    { h: L('Operating it'), b: L(`<p>The credential lives in the platform configuration, never in the repository. Exposure moves through the ${a('gate-lifecycle', 'gate lifecycle')}, and each step records the artifact digest and policy revision it was proven for. A change to either re-opens verification, so "the gate passed" is always a statement about one artifact and one configuration.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Proving denial by the <code>401</code> alone instead of the origin's correlated log.</li><li>Letting a health exemption grow into a diagnostics exemption.</li><li>Accepting a replayed signed message because its signature is valid.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5181 owes lifecycle evidence; I5173 owes denial proven at the origin; I5175 owes the replay test. The remote-caller rule the gate builds on is in <code>docs/MCP.md:437-451</code>.</p>`) }
  ],
  fig: 'gateDecision',
  wire: [{ k: 'none', v: L('Planned in I5155 and I5173; not deployed.') }, { k: 'doc', v: 'docs/MCP.md' }],
  src: ['ADR 0257 Context, Decision 5', 'docs/MCP.md:437-451', 'ADR 0126', 'review 1 P0-4, P1-7', 'I5181', 'I5175'],
  r: ['edge', 'gate-lifecycle', 'authz-context', 'exposure', 'mesh-hub']
};

TERMS['authz-context'] = {
  group: 'security', icon: 'key', tags: ['authorization', 'identity', 'security'],
  t: L('Authorization context'), s: L('Who asks, through whom, for what'),
  perex: L('The verified facts the origin needs to decide one request: who asks, through which entry, for which capability and effect, on which data, and until when. One capability gets one decision over every projection.'),
  key: [
    L('A token checked at the edge has no meaning at the origin by itself.'),
    L('The shared executor decides, so REST, MCP and executions.start cannot disagree.'),
    L('The first version supports the owner only, and says so.'),
    L('No token is passed through to another service.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Authentication says who the caller is; authorization says what that caller may do here, now. The context is the bundle of facts an authorization decision needs: the person or agent, the edge service that delivered the request, the resource and project, the capability and its effect, the data scope, and when the grant expires or is revoked. Without all of them, a decision is a guess.</p>`) },
    { h: L('How it works'), b: L(`<p>Majordomus serves every capability over REST, MCP and the command line from one registry and one executor. The decision belongs in that executor, not in a transport, so that one capability gets the same answer however it is called. <code>executions.start</code> matters most: it runs any capability by name, so a check in the REST handler alone would be bypassed through it.</p>`) },
    { h: L('In this design'), b: L(`<p>Review 1 (P0-1) found the gap. Under today's rules a remote caller only reads or sends signed mesh messages. So a request forwarded by the ${a('edge', 'edge')} either stays remote and the token enables nothing, or is treated as local and the bypass returns. I5177 closes it with a verified context, building on ADR 0256 (I5159), which denies a caller on another host by default.</p>`) },
    { h: L('Operating it'), b: L(`<p>Version one is the owner alone, declared as such rather than sold as a general permission model. For remote MCP the design must say whether the edge and origin are one resource server or exchange a downstream credential, following the MCP authorization specification; in neither case is the client's token passed through. Expiry and revocation are part of the context, so a revoked grant fails the next request.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Treating a request forwarded by the edge as a local caller.</li><li>Checking permission in one projection and not the others.</li><li>Passing the client's token on to another service.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5177's test: a limited client's permitted read succeeds, the same capability's mutation is refused over REST, MCP and <code>executions.start</code> alike, and the client cannot read another project.</p>`) }
  ],
  fig: 'authzContext',
  wire: [
    { k: 'none', v: L('Planned in I5177; not built yet.') },
    { k: 'mcp', v: 'majordomus_execution_start' }, { k: 'api', v: 'POST /api/v1/executions/start' }
  ],
  src: ['review 1 P0-1', 'docs/MCP.md:437-447', 'I5177', 'ADR 0257 "Review 1"', 'modelcontextprotocol.io/specification (authorization)'],
  r: ['gate', 'exposure-policy', 'edge', 'mcp', 'origin']
};

TERMS['exposure-policy'] = {
  group: 'security', icon: 'shield', tags: ['policy', 'security', 'exposure'],
  t: L('Exposure policy'), s: L('Discovery finds; policy publishes'),
  perex: L('Discovery says what exists. An explicit policy says what the internet may reach, and by whom. A missing decision is a denial, so adding a capability never widens the public surface by itself.'),
  key: [
    L('visibility: public on a web surface means offered to a person, not exposed to the internet.'),
    L('Routes, offered capabilities, tailnet grants and the test matrix are derived from the policy and the registry.'),
    L('Deny by default: what the policy does not name is unreachable through the edge.'),
    L('It is one canonical fact, not a hand list kept beside the registry.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>An exposure policy is a declaration of which surfaces and capabilities are published to which audience. It is separate from discovery on purpose. Majordomus discovers surfaces from declarations, and <code>docs/WEB.md</code> uses <code>visibility: public</code> to mean "offered to a person" and <code>internal</code> to mean "served, not advertised". Neither says anything about the internet.</p>`) },
    { h: L('How it works'), b: L(`<p>The policy sits beside the deployment object. The registry says what exists; the policy says what may be reached and by whom. From the two, the generator derives the edge's routes, the capabilities offered through it, the tailnet grants the edge needs and the test matrix that proves them. A capability added to the registry without a decision falls into the default, which is deny.</p>`) },
    { h: L('In this design'), b: L(`<p>Review 1 (P0-3) saw that routing <code>/api/*</code> would publish every future API route automatically. The principle is the one ${a('discovery', 'discovery')} already keeps in the mesh: being found creates awareness, not authority. The ${a('router', 'router')} then matches only what this policy names, with exact semantics and one normalisation at every hop.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Review a policy change like a firewall change: it widens or narrows the public surface.</li><li>Let <code>generate --check</code> refuse routes or grants that drift from the policy.</li><li>Re-run the acceptance matrix after every policy revision; the ${a('gate-lifecycle', 'lifecycle')} records which revision was proven.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Reading a presentation flag as an exposure decision.</li><li>A wildcard route that publishes routes not yet written.</li><li>Different path normalisation at the platform router, the edge and the origin.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5178's test: a new capability or <code>surface.json</code> without an exposure decision is not reachable through the edge, and encoded or dot-segment paths resolve the same at every hop.</p>`) }
  ],
  fig: 'exposureDerivation',
  wire: [{ k: 'none', v: L('Planned in I5178; not built yet.') }, { k: 'doc', v: 'docs/WEB.md' }],
  src: ['review 1 P0-3', 'docs/WEB.md:85', 'docs/MESH.md:13', 'I5178'],
  r: ['router', 'discovery', 'authz-context', 'gate-lifecycle', 'edge']
};

TERMS['gate-lifecycle'] = {
  group: 'security', icon: 'check', tags: ['evidence', 'deployment', 'operations'],
  t: L('Gate lifecycle'), s: L('Dark, candidate, verified, published, withdrawn'),
  perex: L('Exposure as five states with evidence at every step. It replaces the circular rule "zero replicas until verified externally", because an external test needs something reachable to test.'),
  key: [
    L('Dark: a built artifact with local proof only.'),
    L('Candidate: the same artifact on the real ingress, with limited verification traffic.'),
    L('Verified: positive and negative evidence for the target configuration.'),
    L('Published, then Withdrawn when an assumption breaks; a changed artifact or policy re-opens verification.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A lifecycle names the states an exposure passes through and what must be true to move between them. Review 1 (P1-7) asked for it because "gate: I5155" pointed at an issue, and a closed issue proves nothing about which artifact runs, with which configuration, under which tailnet policy, or whether another public entry exists.</p>`) },
    { h: L('How it works'), b: L(`<ul><li><strong>Dark</strong>: the artifact is built and tested locally; no public traffic.</li><li><strong>Candidate</strong>: the same artifact on the real ingress, reachable for verification only.</li><li><strong>Verified</strong>: the acceptance set passes, positive and negative, for this exact configuration.</li><li><strong>Published</strong>: the allowed scope is open.</li><li><strong>Withdrawn</strong>: exposure is pulled because an assumption broke.</li></ul>`) },
    { h: L('In this design'), b: L(`<p>Every claim carries the commit, the artifact digest, the effective configuration, the policy revision, the origin's identity, the environment, the time, the command that reproduces it and its result. A configuration change made at promotion is part of what is verified, so the published state is never a different thing from the verified one. The owner's standing order adds that nothing is exposed until the acceptance set holds.</p>`) },
    { h: L('Operating it'), b: L(`<p>The deployment check reads the declaration and reports what would fail; the served check reads what the platform actually serves. Together they tell whether the evidence on file is about what runs. If a digest or a policy revision changes, the state falls back and the matrix runs again. Withdrawal is cheap: the edge is stateless and scaling to zero is the rollback.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Testing one policy and publishing another.</li><li>Taking an issue id, or a green CI run, as proof of what runs.</li><li>Treating agreement between AI advisors as operational evidence; it is design review.</li><li>Using a stub origin as proof of the integration.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5181 makes each state a field of the deployment's edge with the evidence it requires. The existing <code>deploy.check</code> and <code>served.show</code> capabilities are where that evidence would be read.</p>`) }
  ],
  fig: 'gateLifecycle',
  wire: [
    { k: 'mcp', v: 'majordomus_deploy_check' }, { k: 'api', v: 'GET /api/v1/deployments/check' },
    { k: 'mcp', v: 'majordomus_served' }, { k: 'api', v: 'GET /api/v1/served' },
    { k: 'none', v: L('Lifecycle states planned in I5181; not built yet.') }
  ],
  src: ['review 1 P1-7', 'I5181', 'docs/EDGE.md "The gate, restated"', 'docs/generated/capabilities.md:107,294'],
  r: ['gate', 'exposure-policy', 'edge', 'exposure']
};

TERMS['authkey'] = {
  group: 'security', icon: 'key', tags: ['identity', 'security', 'operations', 'overlay'],
  t: L('Ephemeral tagged key'), s: L('How the edge joins the tailnet'),
  perex: L('The credential with which the edge joins the tailnet: single-use, pre-approved, ephemeral and tagged tag:edge. Narrow by design, and spent by its first use, which is why the second boot needs its own contract.'),
  key: [
    L('The tag, not the key, decides what the node may reach.'),
    L('An ephemeral node is removed automatically after it goes offline.'),
    L('Revoking a key stops new joins; it does not remove a node that already joined.'),
    L('Tagged nodes have key expiry off by default.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Tailscale auth keys let a machine join a tailnet without an interactive login. A key can be one-off or reusable, pre-approved or waiting for approval, ephemeral or not, and can apply tags. The edge's key is one-off, pre-approved, ephemeral and tagged <code>tag:edge</code>. It is stored in the platform configuration as <code>TS_AUTHKEY</code>, never in the repository.</p>`) },
    { h: L('How it works'), b: L(`<p>At boot, userspace <code>tailscaled</code> presents the key to the coordination server, which registers a node with the tag's identity. From then on the node holds its own node key, and the auth key has done its work. A one-off key is now spent. An ephemeral node is deleted some time after it goes offline, so a restarted slug without local state comes back as a new node, and needs a new way to join.</p>`) },
    { h: L('In this design'), b: L(`<p>Review 1 (P1-5) pointed out that this works exactly once. I5179 owes the rest of the contract: a clean start and a restart without state, old and new replicas overlapping during a deploy, a distinct identity per instance, who issues a new credential and how, real removal of a compromised node, the behaviour when <code>tailscaled</code> dies, and the origin's acceptable outage window.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Keep the long-lived credential that mints join keys off the slug; the slug receives only a narrow key.</li><li>Remove a compromised node explicitly; revoking its key is not enough.</li><li>Fail closed: a slug that cannot join reports not ready rather than serving half-open.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>A reusable, broadly privileged key in the slug's environment, which turns one leak into tailnet access.</li><li>Assuming key revocation removes joined nodes.</li><li>No plan for the restart after the key was spent.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5179: a restart without local state joins under control or fails closed; two overlapping replicas hold distinct identities; after node removal the edge's requests to the origin are refused.</p>`) }
  ],
  fig: 'edgeJoin',
  wire: [{ k: 'none', v: L('Planned in I5179; not built yet.') }],
  src: ['tailscale.com/kb/1085/auth-keys', 'tailscale.com/kb/1111/ephemeral-nodes', 'tailscale.com/kb/1068/tags', 'review 1 P1-5', 'docs/EDGE.md "Hardening" rule 3', 'I5179'],
  r: ['acl', 'userspace', 'tailnet', 'gate', 'edge']
};

TERMS['acl'] = {
  group: 'security', icon: 'shield', tags: ['policy', 'security', 'overlay'],
  t: L('ACL grant'), s: L('Only the origin port, nothing else'),
  perex: L('Membership in the tailnet is not permission. A grant lets tag:edge reach exactly the origin\'s proxied port. Grants add up, so the real reach is the whole effective policy, checked by trying.'),
  key: [
    L('Tailscale policy is deny by default; each rule only adds access.'),
    L('A narrow rule for tag:edge does not cancel a broader rule that also matches it.'),
    L('The check reads the effective policy and probes forbidden services from the edge.'),
    L('A captured edge reaches at most what its effective grants allow.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Access control in a tailnet is a policy file of grants: which sources may reach which destinations and ports. Sources and destinations can be users, groups, tags or addresses. The policy starts from nothing: a node with no matching grant reaches nothing. The edge's intended grant is a single line: <code>tag:edge</code> may reach proton's proxied port.</p>`) },
    { h: L('How it works'), b: L(`<p>Grants are additive. If another rule says "every member may reach proton on all ports", then <code>tag:edge</code> also has it, whatever its own narrow rule says. The node's real permission is the union of every rule that matches it. That is why a declaration review is not enough: the effective policy must be computed, and the edge must try forbidden destinations and be refused.</p>`) },
    { h: L('In this design'), b: L(`<p>The grant bounds the blast radius of a captured edge. With the intended grant, an attacker who owns the edge process reaches proton's proxied port and nothing else: not SSH, not the vault, not the rest of the LAN. Through that port the origin still applies the ${a('authz-context', 'authorization context')}, so the edge's service identity alone executes nothing a user could not.</p>`) },
    { h: L('Operating it'), b: L(`<ul><li>Keep tag ownership narrow, so nobody can tag an arbitrary machine as the edge.</li><li>Run the negative probes after every policy change, not only at bring-up.</li><li>Treat a relayed path as normal; DERP sees metadata, so the grant, not the relay, bounds reach.</li></ul>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Reading one narrow rule as the node's whole permission.</li><li>Checking the declaration and never probing from the edge.</li><li>A default "allow all" rule left from the tailnet's first days.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5175: negative probes from the edge to services outside its grant fail against the effective policy, and <code>docs/EDGE.md</code> states the blast radius of a captured edge.</p>`) }
  ],
  fig: 'aclGrants',
  wire: [{ k: 'none', v: L('Planned in I5175; not built yet.') }, { k: 'cli', v: 'majordomus deploy check' }],
  src: ['tailscale.com/kb/1018/acls', 'tailscale.com/kb/1324/grants', 'review 1 P0-4', 'docs/EDGE.md "Hardening" rule 2', 'I5175'],
  r: ['authkey', 'tailnet', 'origin', 'edge', 'derp']
};

TERMS['exposure'] = {
  group: 'security', icon: 'alert', tags: ['security', 'incident', 'operations'],
  t: L('The exposure (2026-12-12)'), s: L('Why this design exists'),
  perex: L('On 2026-12-12 the platform scaled the hosted application to zero because anonymous callers were reading its control surfaces. The only guard was a deny-list, and an audit found five ways around it.'),
  key: [
    L('/mcp, /api/v1/*, /ui and /cockpit were readable without authentication.'),
    L('The mesh key was revoked and the fail-closed gate I5155 was opened.'),
    L('Standing order: no scale-up until the gate is on master, deployed and verified from another host.'),
    L('The edge design closes the class of exposure instead of patching the list.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>The hosted Majordomus server on Gigalixir served its whole surface on the public hostname. The surface had no accounts or tokens, and judged callers by address and by a per-capability deny-list. Anonymous internet callers read <code>/mcp</code>, <code>/api/v1/*</code>, <code>/ui</code> and <code>/cockpit</code>, and the platform's support scaled the application to zero replicas.</p>`) },
    { h: L('How it works'), b: L(`<p>A deny-list fails open: anything not on it is allowed, including whatever is added next. An audit found five paths around it. The response had three parts: the hosted hub's key was revoked, the ${a('gate', 'fail-closed gate')} was opened as I5155, and a second issue, I5156, was opened for defence in depth.</p>`) },
    { h: L('In this design'), b: L(`<p>ADR 0257 does not move the surfaces back behind a better list. It removes them from the public machine. The ${a('edge', 'edge')} holds nothing to read, authenticates before forwarding, and the origin decides every request again. The surfaces still exist, on proton, but are reachable only through that chain.</p>`) },
    { h: L('Operating it'), b: L(`<p>The hub stays at zero replicas, and no new seed or key is set, until the acceptance set of review 1 §11 holds with evidence from the ${a('gate-lifecycle', 'gate lifecycle')}. Every later change to the public surface is judged against this incident: could an anonymous caller read or run anything?</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Relocating the surfaces without changing who may reach them.</li><li>Replacing one deny-list with another.</li><li>Counting a closed issue as the fix.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>ADR 0257's context records the incident and the order. The acceptance matrix, run against a verified candidate (I5181), is the evidence that it cannot recur through the edge.</p>`) }
  ],
  fig: 'exposureIncident',
  wire: [{ k: 'mcp', v: 'majordomus_served' }, { k: 'api', v: 'GET /api/v1/served' }],
  src: ['ADR 0257 Context', 'I5155', 'I5156', 'review 1 §11', 'docs/MCP.md:437'],
  r: ['gate', 'edge', 'slug', 'gate-lifecycle', 'hosted-hub']
};

TERMS['unknown-outcome'] = {
  group: 'security', icon: 'alert', tags: ['failure-mode', 'protocol', 'idempotence'],
  t: L('Unknown outcome'), s: L('Why a lost answer is never retried'),
  perex: L('When a request was sent and its answer never arrived, the truthful result is "unknown", not a retry. The caller looks the result up on the runtime that owns it.'),
  key: [
    L('An execution\'s idempotency key holds only while the server that ran it retains it.'),
    L('A retry that lands on another server is new work there.'),
    L('The MCP bridge already answers outcome unknown instead of re-sending a tools/call.'),
    L('The edge keeps that contract: 503 or unknown_outcome, never a blind retry.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Distributed systems have three outcomes for a request, not two: it succeeded, it failed, or the sender cannot know. The third arises when a connection drops or times out after the request left. For a read it hardly matters. For a mutation, guessing wrong in either direction is costly: retrying may do the work twice, and reporting failure may hide work that happened.</p>`) },
    { h: L('How it works'), b: L(`<p>Majordomus executions accept an idempotency key. Sent again with the same input, the start is answered with the execution it already began. But the key is held only as long as that server retains the execution, so the guarantee is one server's retention (<code>docs/EXECUTIONS.md</code>). The MCP bridge applies the same rule: a <code>tools/call</code> that was sent and never answered is not sent again; the client receives <code>outcome unknown</code> with the request's id.</p>`) },
    { h: L('In this design'), b: L(`<p>If proton starts a task and the edge loses the answer, retrying the POST on lundra starts a second task: each server keeps its contract and the composition breaks. So the ${a('edge', 'edge')} never retries an uncertain request, answers <code>unknown_outcome</code> or <code>503</code>, and sends stateful continuations to their owning runtime. That is why the first release has one origin and the ${a('balancer', 'balancer')} waits.</p>`) },
    { h: L('Operating it'), b: L(`<p>A client that receives <code>unknown_outcome</code> looks the execution up by id on the owning runtime, through the executions capabilities, instead of starting it again. Retries are safe only when the method is idempotent or the request provably never reached the server, which HTTP itself states for automatic retries (RFC 9110 §9.2.2).</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Assuming two healthy servers compose into one idempotent service.</li><li>Answering every failure with a retry.</li><li>Hiding a truthful <code>503</code> to keep a "no 5xx" promise.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>I5174: a mutation that ran and whose answer was lost produces no second execution, and the client receives <code>unknown_outcome</code>. The bridge's rule is in <code>docs/MCP.md:53</code>.</p>`) }
  ],
  fig: 'lostAnswer',
  wire: [
    { k: 'mcp', v: 'majordomus_execution' }, { k: 'api', v: 'GET /api/v1/executions/get' },
    { k: 'doc', v: 'docs/EXECUTIONS.md' },
    { k: 'none', v: L('The edge behaviour is planned in I5174; not built yet.') }
  ],
  src: ['docs/EXECUTIONS.md:163-178', 'docs/MCP.md:53', 'review 1 P0-2', 'RFC 9110 §9.2.2', 'I5174'],
  r: ['balancer', 'health', 'edge', 'mcp', 'draining']
};

/* ---------------------------------------------------------------- resilient ingress */

TERMS['onion-service'] = {
  group: 'resilience', icon: 'door', tags: ['tor', 'ingress', 'nat-traversal', 'privacy'],
  t: L('Onion service'), s: L('Reachable with no inbound port'),
  perex: L('A Tor onion service is reachable at a .onion address although its host has no public IP and opens no inbound port. Both sides build outbound circuits into the Tor network and meet at a relay neither of them chose alone.'),
  key: [
    L('The v3 address is derived from the service\'s ed25519 public key, so the name authenticates the service.'),
    L('Introduction points announce the service; a rendezvous point joins client and service.'),
    L('A full connection passes six relays, so latency is high and throughput modest.'),
    L('As a second public entry it must carry the same authorization at the origin.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Tor is a network of volunteer relays that carries TCP streams through circuits of three relays. An onion service is a server reachable only through Tor, at an address of 56 base32 characters plus <code>.onion</code>. Onion services are best known for hiding where a site is hosted; the property this page cares about is a different one: the host needs no public address and no port forward, because it only ever dials out.</p>`) },
    { h: L('How it works'), b: L(`<p>The service picks a few relays as introduction points (three by default), builds circuits to them and publishes a signed descriptor to the directory relays responsible for its address. A client fetches that descriptor, picks a rendezvous point, gives it a one-time cookie, and sends an introduction, encrypted to the service, through one introduction point. The service then builds its own circuit to the rendezvous point, which joins the two. The connection spans six relays.</p>`) },
    { h: L('The address'), b: L(`<p>A v3 address encodes the service's 32-byte ed25519 public key, a two-byte checksum and a version byte (rend-spec-v3, "Encoding onion addresses"). Whoever holds the matching private key is the service; there is no certificate authority and no DNS. With client authorization, the descriptor's inner layer is encrypted to the keys of listed clients, so others cannot even locate the introduction points.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It fits a private administration path to a home machine when no port forward is wanted and a few hundred milliseconds of extra latency do not matter. It does not fit an interactive public service or bulk transfer: six relays and circuit setup cost time, and throughput depends on volunteer capacity. When location privacy is not needed, Tor's single-hop mode shortens the service side of the path.</p>`) },
    { h: L('In this design'), b: L(`<p>Nothing here runs Tor. If it were added, it would be another public entry beside the ${a('edge', 'edge')}, and review 1 (P0-4) is explicit: any entry that bypasses the edge must meet the same ${a('authz-context', 'authorization')} at the origin, or stay off. An onion address is a route to the origin, not a permission.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Keep the service's private key in the host's secret store and back it up; losing it loses the address.</li><li>Enable client authorization for an admin path, and still authenticate at the origin.</li><li>Bind the target service to loopback, so it is not reachable around Tor as well.</li><li>Run a recent Tor release and follow the Tor Project's operator guidance.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The mechanism is specified in the Tor Project's rend-spec-v3 and described in its onion-services overview; defaults are in the <code>tor</code> manual (<code>HiddenServiceNumIntroductionPoints</code>, <code>HiddenServiceSingleHopMode</code>). Review 1 P0-4 sets the rule for any alternative entry.</p>`) }
  ],
  fig: 'onionRendezvous',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['spec.torproject.org/rend-spec (rend-spec-v3)', 'community.torproject.org/onion-services/overview', 'community.torproject.org/onion-services/advanced/client-auth', 'tor(1) manual', 'review 1 P0-4'],
  r: ['nat', 'reverse-tunnel', 'edge', 'authz-context', 'overlay']
};

TERMS['clustering'] = {
  group: 'resilience', icon: 'server', tags: ['availability', 'consensus', 'state'],
  t: L('Clustering'), s: L('Several origins behind one entry'),
  perex: L('A cluster runs several servers as one service so that losing one does not lose the service. The hard part is never the second server; it is where the state lives and who is allowed to change it.'),
  key: [
    L('Active/passive: one serves, a standby takes over. Active/active: all serve at once.'),
    L('A majority quorum keeps two halves of a split cluster from both acting as primary.'),
    L('Three members tolerate one failure; five tolerate two.'),
    L('The first release has one origin; balancing comes only for interchangeable reads.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Clustering puts several servers behind one name or one entry. In <strong>active/passive</strong>, one member serves and a standby waits with a copy of the state, taking over when the active one fails. In <strong>active/active</strong>, every member serves at the same time, so state must be shared, replicated or partitioned so that two members never disagree about the same object.</p>`) },
    { h: L('How it works'), b: L(`<p>Members watch each other through heartbeats. When the network splits, each side may believe the other is dead. If both then act as primary, the cluster has split brain and writes diverge. A majority quorum prevents it: only the side with more than half the members may act. Consensus protocols such as Raft build on this; a three-member cluster tolerates one failure, a five-member cluster two.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>Clustering pays when a service must survive a machine and its state can be placed deliberately. It costs consensus latency on writes, operational complexity, and at least three machines for a quorum; a two-member cluster cannot form a majority after a split without a third witness. Active/passive is simpler to reason about; active/active uses hardware better but demands interchangeable members.</p>`) },
    { h: L('In this design'), b: L(`<p>proton and lundra are not interchangeable: each Majordomus server serves its own checkout, executions and sessions. Review 1 (P0-2) therefore sets the first release to <strong>one origin</strong>, with the ${a('balancer', 'balancer')} later and only for reads proven interchangeable. The Majordomus ${a('mesh-hub', 'mesh')} replicates sessions, claims and handovers between machines, but it is a coordination fabric, not a cluster serving one request stream.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Write down where every kind of state lives before adding a second member.</li><li>Use an odd number of voters, or a witness, so a split always has a majority side.</li><li>Fence a failed primary before promoting a standby.</li><li>Test failover regularly; an untested standby is a hope.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The single-origin rule is review 1 P0-2 and I5174. Quorum sizes follow the Raft paper and the etcd documentation's fault-tolerance table. Replication of the mesh's records is documented in <code>docs/MESH.md</code>.</p>`) }
  ],
  fig: 'activePassive',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['review 1 P0-2', 'I5174', '"In Search of an Understandable Consensus Algorithm", USENIX ATC 2014', 'etcd.io/docs (FAQ: fault tolerance)', 'docs/MESH.md'],
  r: ['balancer', 'health', 'dns-failover', 'draining', 'unknown-outcome']
};

TERMS['dns-round-robin'] = {
  group: 'resilience', icon: 'book', tags: ['dns', 'load-balancing', 'availability'],
  t: L('DNS round robin'), s: L('Several records, client-side spread'),
  perex: L('A name with several A or AAAA records, served in rotating order, spreads clients across several addresses. It is the oldest and cheapest form of load spreading, and it knows nothing about health.'),
  key: [
    L('The authoritative server rotates the order of the records it returns (RFC 1794).'),
    L('Resolvers cache one order and hand it to many clients, so the spread is coarse.'),
    L('A dead address stays in the answer until someone removes it and the TTL runs out.'),
    L('Clients that try the next address on failure (RFC 8305) give a crude failover.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A DNS name may hold several address records. RFC 1794 describes a name server that rotates their order between answers, so successive clients, which usually try the first address, land on different servers. No component checks whether a server is up; the spread is statistical, not managed.</p>`) },
    { h: L('How it works'), b: L(`<p>The client asks its resolver; the resolver gets all the records with one TTL, caches them and returns them, sometimes reordered. Many clients behind one resolver receive the same order until the TTL expires. The operating system may then sort the list again: RFC 6724's destination-address selection prefers some addresses over others and can undo the rotation. Modern clients race or step through addresses after a short delay (RFC 8305 recommends 250 ms).</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It suits several equivalent, stateless front ends that are each publicly reachable, when coarse spreading is enough. It fails silently when a server dies: clients that do not retry another address see errors until the record is removed and caches expire. It also cannot keep a client on the server that holds its session.</p>`) },
    { h: L('In this design'), b: L(`<p>The home origin has no public address, so round robin cannot point at it. It could only spread clients across several ${a('edge', 'edges')}, each with its own route to the origin, which is a later and separate contract. Its limits are why ${a('dns-failover', 'health-checked failover')} and ${a('dns-rotation', 'rotation from a healthy pool')} exist.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Put only interchangeable, stateless servers in one record set.</li><li>Monitor every address from outside; remove a dead one promptly.</li><li>Choose a TTL that matches how fast you can react, not the smallest possible.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 1794 (rotation), RFC 6724 (address selection), RFC 8305 (Happy Eyeballs v2, connection attempt delay), RFC 2181 §8 (TTL).</p>`) }
  ],
  fig: 'roundRobin',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['RFC 1794', 'RFC 6724 §6', 'RFC 8305 §5', 'RFC 2181 §8'],
  r: ['dns-failover', 'dns-rotation', 'split-dns', 'balancer', 'anycast']
};

TERMS['anycast'] = {
  group: 'resilience', icon: 'radar', tags: ['bgp', 'routing', 'availability'],
  t: L('Anycast'), s: L('One address, many places'),
  perex: L('The same IP prefix is announced by BGP from several sites, and the internet\'s routing delivers each packet to the site nearest in routing terms. It is how DNS root servers and CDNs stay close to everyone.'),
  key: [
    L('Nearest means shortest by BGP path selection, not by distance or measured latency.'),
    L('When a site withdraws its announcement, routing moves its traffic to another site.'),
    L('Long TCP connections can break if routing shifts mid-connection.'),
    L('It needs address space and an AS, or a provider that announces for you.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Anycast assigns one address to many servers in different places. Each site announces the same prefix to its upstream networks with BGP. Routers pick a path by their usual rules, so a packet goes to whichever announcing site their tables prefer. RFC 4786 describes how to operate such services; RFC 7094 discusses the architecture, including its use for DNS.</p>`) },
    { h: L('How it works'), b: L(`<p>Every site runs the same service with the same address. A site that fails its health check stops announcing; within BGP convergence time, which can be seconds to minutes, packets flow to another site. Stateless UDP services such as DNS fit naturally. TCP works because routes are usually stable for the life of a connection, but a route change can send a connection's packets to a site that knows nothing of it.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It gives fast regional failover and absorbs traffic spread across many sites, with no client cooperation and no DNS caching delay. It requires routable address space, an autonomous system number and transit that accepts the announcements, or a cloud or CDN provider that offers anycast addresses. Operating BGP yourself is out of reach for a home lab.</p>`) },
    { h: L('In this design'), b: L(`<p>Not used. The platform router in front of the ${a('slug', 'slug')} is run by the provider, and whatever it does upstream is its concern. A home origin could benefit from anycast only through a provider whose anycast edge forwards to it, which would be another public entry under the same rules as the ${a('edge', 'edge')}.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Tie each site's announcement to its own health, so a broken site withdraws itself.</li><li>Keep sites interchangeable, or keep state out of them.</li><li>Publish route origin authorizations (RPKI) for your prefixes, so others can reject hijacked announcements.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 4786 (BCP 126) and RFC 7094 for operation and architecture; RFC 6480 for the RPKI.</p>`) }
  ],
  fig: 'anycastRoute',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['RFC 4786 (BCP 126)', 'RFC 7094', 'RFC 6480'],
  r: ['dns-round-robin', 'dns-failover', 'latency-routing', 'clustering']
};

TERMS['dns-failover'] = {
  group: 'resilience', icon: 'pulse', tags: ['dns', 'availability', 'health-checks'],
  t: L('Health-checked DNS failover'), s: L('Remove the target that fails'),
  perex: L('An authoritative DNS service probes each target and stops answering with the ones that fail. It adds health awareness to DNS, but caches decide how fast clients notice.'),
  key: [
    L('Switchover time is at least the check interval plus the TTL of the old answer.'),
    L('Some resolvers raise very low TTLs to a minimum of their own.'),
    L('A resolver may serve a stale answer when the authority is unreachable (RFC 8767).'),
    L('It works at the granularity of a name, not of a request.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Health-checked failover joins a monitoring system to an authoritative zone. Each target is probed; when one fails a threshold of checks, its record is withdrawn or replaced by a standby's. Managed DNS services offer this as a feature, and it can be built with any authoritative server that accepts dynamic updates.</p>`) },
    { h: L('How it works'), b: L(`<p>Clients do not see the change until their resolver's cached answer expires. The worst case is the detection time, which is the check interval times the failure threshold, plus the TTL of the answer already cached, plus any cache in the operating system or application. Resolvers may also raise short TTLs (dnsmasq's <code>--min-cache-ttl</code>, Unbound's <code>cache-min-ttl</code>), and RFC 8767 lets them keep serving expired data when the authority cannot be reached.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It suits failover between sites or providers in minutes, without BGP and without client changes. It does not suit sub-second failover or anything stateful: clients mid-session are not moved, and different resolvers switch at different times. A low TTL speeds switchover and raises query load and dependence on the DNS provider.</p>`) },
    { h: L('In this design'), b: L(`<p>Not used. The public name of the ${a('edge', 'edge')} belongs to the platform. If several edges existed, health-checked DNS could withdraw one that stopped answering; each would still forward to one origin and carry the same authorization. Within the tailnet, ${a('split-dns', 'names')} resolve to stable tailnet addresses and need no failover.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Probe what users use: the full path through the edge to a real read, not a bare TCP port.</li><li>Pick TTLs from the failover time you can promise, typically 60 to 300 s.</li><li>Alert on every withdrawal; automatic failover still needs a person to look.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 1035 §3.2.1 and RFC 2181 §8 (TTL), RFC 8767 (serve-stale), RFC 2308 (negative caching); dnsmasq(8) and unbound.conf(5) for TTL clamping.</p>`) }
  ],
  fig: 'healthDns',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['RFC 1035 §3.2.1', 'RFC 2181 §8', 'RFC 8767', 'RFC 2308', 'dnsmasq(8) --min-cache-ttl', 'unbound.conf(5) cache-min-ttl'],
  r: ['dns-round-robin', 'dns-rotation', 'health', 'anycast', 'split-dns']
};

TERMS['dns-rotation'] = {
  group: 'resilience', icon: 'clock', tags: ['dns', 'availability', 'health-checks'],
  t: L('Rapid DNS record rotation'), s: L('Short TTL, a healthy pool'),
  perex: L('Short-TTL rotating DNS answers each query with a few addresses drawn from a pool of healthy origins, and changes the selection often. It combines round robin\'s spread with failover\'s health checks, under an authoritative zone you control.'),
  key: [
    L('A short TTL, typically 30 to 300 s, bounds how long a client keeps an old answer.'),
    L('Only origins that pass their health checks enter the pool.'),
    L('Query load grows with the number of resolvers divided by the TTL, not with the number of clients.'),
    L('Resolvers may lengthen very short TTLs, so the real switchover is slower than the TTL suggests.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Rapid DNS record rotation is a peer of ${a('dns-round-robin', 'round robin')}, ${a('anycast', 'anycast')} and ${a('dns-failover', 'health-checked failover')}. The authoritative server keeps a pool of origins that pass their checks and answers each query with a subset of them, chosen afresh as the pool or the rotation schedule changes. Clients are spread across healthy origins, and an origin taken out of the pool stops receiving new clients within about one TTL.</p>`) },
    { h: L('How it works'), b: L(`<ul><li>A checker probes every origin and updates the pool.</li><li>The authoritative server answers from the pool with a short TTL, for example 60 s.</li><li>Resolvers cache the answer for at most that TTL, then ask again and may receive another subset.</li><li>Clients connect to an address from the answer and, if it fails, try the next one.</li></ul>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It helps when origins come and go: rolling maintenance, scaling a pool up and down, and failover without BGP. Taking an origin out means removing it from the pool, waiting a TTL or two, then draining it. The costs are more queries, dependence on the authoritative service's availability, and imprecision: some resolvers enforce a minimum TTL, some applications cache longer, and RFC 8767 may serve stale answers when the authority is down.</p>`) },
    { h: L('In this design'), b: L(`<p>Not used. The edge has one name on the platform, and the home origin has no public address to rotate. The technique becomes relevant only if there are several interchangeable public entries, each enforcing the same ${a('authz-context', 'authorization')} at the origin. The interactive model on <a href="#ch-resilience">the resilience chapter</a> lets you compare it with the other techniques.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Run it on an authoritative zone under your own domain, with the registrar's and provider's terms in mind.</li><li>Keep TTLs sensible, 30 to 300 s; below that, query load rises and many resolvers clamp anyway.</li><li>Monitor the pool, the answers served and the share of failed connections.</li><li>Very short TTLs over a changing set of addresses also appear in abusive hosting, so some resolvers and reputation services watch for them; a stable, documented pool avoids that confusion.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 1794 (rotation), RFC 2181 §8 (TTL), RFC 8767 (serve-stale) and the resolver manuals for TTL clamping. The query-load estimate follows from the TTL semantics: each resolver with live clients asks at most once per TTL.</p>`) }
  ],
  fig: 'rotationPool',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['RFC 1794', 'RFC 2181 §8', 'RFC 8767', 'RFC 8305 §5', 'dnsmasq(8) --min-cache-ttl', 'unbound.conf(5) cache-min-ttl'],
  r: ['dns-round-robin', 'dns-failover', 'health', 'draining', 'anycast']
};

TERMS['quic'] = {
  group: 'resilience', icon: 'bolt', tags: ['transport', 'udp', 'http'],
  t: L('QUIC and HTTP/3'), s: L('Transport over UDP, with TLS inside'),
  perex: L('QUIC is a transport protocol over UDP with TLS 1.3 built in and many streams per connection; HTTP/3 is HTTP carried on it. Its resilience features are connection migration and faster resumption.'),
  key: [
    L('Streams are independent, so one lost packet does not stall the others.'),
    L('Connection IDs let a connection survive a change of client address.'),
    L('0-RTT sends data in the first flight, but that data can be replayed.'),
    L('Some networks block or throttle UDP, so clients keep a TCP fallback.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>QUIC (RFC 9000) runs over UDP and provides what TCP and TLS provide together: reliable, ordered, congestion-controlled streams and encryption with TLS 1.3 (RFC 9001). HTTP/3 (RFC 9114) maps HTTP onto QUIC streams. A server advertises HTTP/3 with an <code>Alt-Svc</code> header (RFC 7838) or an HTTPS DNS record (RFC 9460), and the client switches on a later request.</p>`) },
    { h: L('How it works'), b: L(`<p>Each QUIC packet carries a connection ID rather than relying on the address and port pair. When a phone moves from Wi-Fi to mobile data, the server sees a new address with a known connection ID, validates the new path and continues (RFC 9000 §9). Resumption can send application data in the first flight (0-RTT), at the cost that an attacker can replay it; RFC 8470 lets a server answer <code>425 Too Early</code>.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It helps mobile clients, lossy links and pages with many parallel requests. It costs CPU in user space, needs UDP to pass every firewall and middlebox on the path, and complicates load balancing, because a balancer must route by connection ID. RFC 9308 notes that clients must be ready to fall back to TCP when UDP is blocked.</p>`) },
    { h: L('In this design'), b: L(`<p>The platform router terminates the client's connection, so connection migration would end there; this design assumes HTTP/1.1 and HTTP/2 over TCP on the public leg and does not depend on HTTP/3. The leg from the edge to the origin already runs over UDP inside ${a('wireguard', 'WireGuard')}. A mutation sent as 0-RTT data would be replayable, so it would need the same care as an ${a('unknown-outcome', 'unknown outcome')}.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Keep HTTP/1.1 and HTTP/2 available; treat HTTP/3 as an upgrade, never the only path.</li><li>Accept only idempotent requests in 0-RTT, and answer others with 425.</li><li>Watch the share of clients that fall back to TCP; it shows where UDP is blocked.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 9000, RFC 9001, RFC 9114, RFC 9308; RFC 7838 and RFC 9460 for discovery; RFC 8470 for early data in HTTP.</p>`) }
  ],
  fig: 'quicMigration',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['RFC 9000 §5.1, §9', 'RFC 9001 §9.2', 'RFC 9114', 'RFC 9308', 'RFC 7838', 'RFC 9460', 'RFC 8470'],
  r: ['wireguard', 'reverse-proxy', 'latency', 'unknown-outcome', 'overlay']
};

TERMS['service-mesh'] = {
  group: 'resilience', icon: 'mesh', tags: ['mtls', 'identity', 'retries', 'proxy'],
  t: L('Service mesh'), s: L('A proxy beside every service'),
  perex: L('A service mesh puts a proxy beside each service, or on each node, and gives those proxies identities, mutual TLS, retries, timeouts and circuit breakers from one control plane. The Majordomus mesh shares the word but solves a different problem.'),
  key: [
    L('Every call between services passes two proxies that authenticate each other with mTLS.'),
    L('Workload identity (for example a SPIFFE ID) replaces trust in network addresses.'),
    L('Retries and circuit breakers live in the proxy, so they need retry budgets to avoid storms.'),
    L('The Majordomus mesh coordinates sessions and claims between servers; it is not a data plane.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>In a service mesh such as Istio or Linkerd, traffic between services is intercepted by proxies, either a sidecar per service or a shared proxy per node. A control plane issues each workload a short-lived certificate naming its identity, often in SPIFFE form, and pushes routing, retry and timeout policy to every proxy. Applications speak plain HTTP to their local proxy and get encryption and policy without code changes.</p>`) },
    { h: L('How it works'), b: L(`<p>The calling proxy opens mutual TLS to the called proxy; both present certificates, and authorization rules match on identities, not IP addresses. The proxy can retry failed requests, time them out, and eject an upstream that keeps failing (outlier detection) or stop sending to it when limits are reached (circuit breaking). Each of these protects one call and can, misconfigured, multiply load on a failing service.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>It pays for many services owned by different teams, where uniform identity and telemetry are worth an extra proxy hop and its memory. For a handful of services on a few machines it is usually more machinery than problem. Automatic retries are unsafe for non-idempotent calls unless the application marks which ones may be repeated.</p>`) },
    { h: L('In this design'), b: L(`<p>The ${a('majordomus', 'Majordomus')} mesh is something else: servers on the owner's machines exchange signed messages to share sessions, claims, handovers and reviews, judged against a trust list of Ed25519 keys. It routes no application traffic and retries nothing. Between the edge and the origin, ${a('wireguard', 'WireGuard')} authenticates the two nodes, and the ${a('authz-context', 'authorization context')} carries the caller, which together cover what a mesh's mTLS and identity would.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Give every retry policy a budget, and retry only idempotent requests.</li><li>Rotate workload certificates automatically and keep their lifetimes short.</li><li>Measure the proxy's added latency and memory before rolling it out widely.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The Istio and Linkerd documentation (mutual TLS, identity), the SPIFFE specification, and Envoy's documentation on circuit breaking and outlier detection. The Majordomus mesh is described in <code>docs/MESH.md</code>.</p>`) }
  ],
  fig: 'meshSidecar',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_peers' }, { k: 'api', v: 'GET /api/v1/mesh/peers' }, { k: 'doc', v: 'docs/MESH.md' },
    { k: 'none', v: L('No sidecar service mesh is deployed; the Majordomus mesh is a coordination fabric.') }
  ],
  src: ['istio.io/latest/docs/concepts/security', 'linkerd.io/2/features/automatic-mtls', 'spiffe.io/docs/latest/spiffe-about/overview', 'envoyproxy.io docs: circuit breaking, outlier detection', 'docs/MESH.md:13,139-144'],
  r: ['mesh-hub', 'trust-list', 'wireguard', 'authz-context', 'latency-routing']
};

TERMS['overlay'] = {
  group: 'resilience', icon: 'mesh', tags: ['overlay', 'encapsulation', 'transport'],
  t: L('Overlay network'), s: L('A network carried inside another'),
  perex: L('An overlay is a virtual network whose packets travel inside the packets of another network. The tailnet is one: a WireGuard overlay that gives every machine a stable address whatever NAT it sits behind.'),
  key: [
    L('Encapsulation adds headers: about 60 bytes for WireGuard over IPv4, 50 for VXLAN.'),
    L('The overlay\'s MTU is smaller than the underlay\'s; Tailscale uses 1280.'),
    L('A coordination plane distributes keys and addresses, and becomes a dependency.'),
    L('Two layers mean two places to debug: the tunnel and the path under it.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>An overlay network is built on top of an existing network, the underlay, by wrapping each overlay packet in an underlay packet. Data-centre overlays such as VXLAN (RFC 7348) carry Ethernet frames inside UDP to stretch a layer-2 segment across routers. Mesh VPNs such as WireGuard-based tailnets carry IP packets inside encrypted UDP between machines anywhere on the internet.</p>`) },
    { h: L('How it works'), b: L(`<p>Each node has an overlay address and a table mapping peers to underlay endpoints. To send, it encrypts or wraps the packet and sends it to the peer's current endpoint. WireGuard adds a 20-byte IPv4 header, an 8-byte UDP header, a 16-byte message header and a 16-byte authentication tag, 60 bytes in all. A coordination service, in the tailnet's case Tailscale's, tells nodes about each other; NAT traversal and ${a('derp', 'relays')} find a path.</p>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>Overlays give stable addressing and encryption across networks you do not control, which is exactly the home-lab problem. They cost header overhead and a smaller MTU, CPU for encryption, a dependency on the coordination plane, and harder debugging: a slow request may be the overlay, the relay or the underlay. Access control moves from network position to the overlay's own policy.</p>`) },
    { h: L('In this design'), b: L(`<p>The ${a('tailnet', 'tailnet')} is the overlay joining the ${a('slug', 'slug')} to proton. The slug runs it in ${a('userspace', 'userspace')} because it has no TUN device, and reaches it through SOCKS5. Membership in the overlay grants nothing by itself: the ${a('acl', 'grant')} limits the edge to the origin port, and the origin authorizes each request.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Lower the MTU, or clamp TCP MSS, to the overlay's size, or large packets disappear.</li><li>Keep the overlay's access policy as narrow as a firewall's, and review it as one.</li><li>Monitor whether paths are direct or relayed; a relay is normal but slower.</li><li>Have a way in that does not depend on the coordination plane, for the day it is down.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 7348 (VXLAN) and RFC 7364 (overlay problem statement); the WireGuard whitepaper for its message format; Tailscale's source for the 1280-byte MTU (<code>net/tstun/mtu.go</code>). ADR 0257 Decision 1 names the tailnet as the backbone.</p>`) }
  ],
  fig: 'overlayStack',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_doctor' }, { k: 'api', v: 'GET /api/v1/mesh/doctor' },
    { k: 'none', v: L('The overlay is Tailscale, not Majordomus code; the mesh only reads it.') }
  ],
  src: ['RFC 7348 §5', 'RFC 7364', 'wireguard.com/papers/wireguard.pdf', 'tailscale/tailscale net/tstun/mtu.go', 'ADR 0257 Decision 1', 'docs/MESH.md:146-157'],
  r: ['tailnet', 'wireguard', 'derp', 'userspace', 'acl']
};

TERMS['latency-routing'] = {
  group: 'resilience', icon: 'route', tags: ['routing', 'load-balancing', 'latency'],
  t: L('Load- and latency-aware routing'), s: L('Send work where it will be fastest'),
  perex: L('Instead of rotating blindly, a router can pick the upstream with the fewest outstanding requests, the lowest recent latency, or the nearest location. Each method needs interchangeable upstreams to be safe.'),
  key: [
    L('Least outstanding requests reacts to load immediately and needs no clock.'),
    L('EWMA weighs recent latency more than old latency, so a slowing server loses traffic.'),
    L('Power of two choices: sample two at random, take the better; nearly as good as checking all.'),
    L('Review 1 P0-2 still applies: only interchangeable reads may be balanced.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Load-aware routing chooses among upstreams by their current state. The usual signals are the number of requests in flight to each, a moving average of response time, or the client's location. Envoy's least-request balancer, Finagle's "peak EWMA" and GeoDNS are common implementations of these three ideas.</p>`) },
    { h: L('How it works'), b: L(`<ul><li><strong>Least outstanding requests</strong>: count requests in flight per upstream and pick the smallest.</li><li><strong>EWMA</strong>: keep an exponentially weighted moving average of latency per upstream; a recent slow answer raises it quickly.</li><li><strong>Power of two choices</strong>: pick two upstreams at random and send to the less loaded; this avoids herding onto one "best" server.</li><li><strong>GeoDNS</strong>: answer DNS by the resolver's location, refined by EDNS Client Subnet (RFC 7871).</li></ul>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>These methods beat round robin when upstreams differ in speed or load changes quickly. They depend on fresh signals: a stale average sends traffic to a server that has since slowed. GeoDNS is coarse and leaks part of the client's address to the authority. None of them knows whether a given upstream can serve a given request; that is a separate question.</p>`) },
    { h: L('In this design'), b: L(`<p>There is one origin, so there is nothing to choose. Review 1 (P0-2) sets the rule for later: only reads declared interchangeable may be spread, and the choice starts from identity, the right repository, runtime and session owner, and only then from load. The tailnet already makes a latency choice of its own, picking the nearest ${a('derp', 'relay')} region when no direct path exists.</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Filter candidates by suitability first, then rank them by load or latency.</li><li>Decay old measurements, and give a new upstream a cautious start.</li><li>Never move a mutation or a stateful stream because another upstream looks faster.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>Envoy's load-balancer documentation; Finagle's client documentation on P2C and peak EWMA; "The Power of Two Choices in Randomized Load Balancing" (IEEE TPDS 12(10), 2001); RFC 7871. The single-origin rule is review 1 P0-2 and I5174.</p>`) }
  ],
  fig: 'p2cChoice',
  wire: [{ k: 'none', v: L('Not deployed: described for reference; nothing in this design uses it today.') }],
  src: ['envoyproxy.io docs: load balancers', 'twitter.github.io/finagle (P2C, peak EWMA)', 'IEEE TPDS 12(10), 2001', 'RFC 7871', 'review 1 P0-2', 'I5174', 'tailscale.com/kb/1232/derp-servers'],
  r: ['balancer', 'health', 'latency', 'anycast', 'service-mesh']
};

TERMS['draining'] = {
  group: 'resilience', icon: 'door', tags: ['operations', 'deployment', 'streams'],
  t: L('Graceful failover and draining'), s: L('Stop new work, finish old work'),
  perex: L('Draining takes a server out of service without breaking the requests it is serving: readiness off, new work stops arriving, in-flight work completes, long streams are told to reconnect, and only then does the process stop.'),
  key: [
    L('The order matters: readiness off first, stop last.'),
    L('HTTP/2 announces the end with GOAWAY; HTTP/1.1 with Connection: close.'),
    L('A WebSocket is closed with code 1001, going away; an SSE client reconnects with Last-Event-ID.'),
    L('During a deploy, old and new edge replicas overlap and need distinct identities.')
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A server is stopped for many ordinary reasons: a deploy, a host update, a scale-down. Stopping it abruptly fails every request in flight and every open stream. Draining is the procedure that avoids that, and graceful failover is the same procedure when the stop is forced by a fault on a neighbour rather than planned.</p>`) },
    { h: L('How it works'), b: L(`<ul><li>Mark the server not ready, so ${a('health', 'health checks')} and balancers stop sending new work.</li><li>Stop accepting connections; tell open ones to close: HTTP/2 <code>GOAWAY</code> (RFC 9113 §6.8), HTTP/1.1 <code>Connection: close</code>.</li><li>Let in-flight requests finish within a grace period.</li><li>Close WebSockets with 1001 (RFC 6455 §7.4.1); SSE clients reconnect and resume with <code>Last-Event-ID</code>.</li><li>Stop the process.</li></ul>`) },
    { h: L('When to use and trade-offs'), b: L(`<p>Always, for planned stops. The trade-off is the grace period: too short and long requests are cut; too long and a deploy waits on one slow client. Platforms bound it, for example Kubernetes' default termination grace of 30 s. Work longer than the grace should be an execution that survives a reconnect, not a request held open.</p>`) },
    { h: L('In this design'), b: L(`<p>The Majordomus server already stops in order on <code>SIGTERM</code>: it closes sessions and listeners and releases its lease, and ends at once after eight seconds. The edge needs more (review 1 P1-5, P1-6): during a deploy an old and a new replica overlap, each with its own tailnet identity (${a('authkey', 'I5179')}), and the Cockpit's WebSocket and <code>/events</code> must reconnect to the new one with the origin check intact (I5180).</p>`) },
    { h: L('Operate it responsibly'), b: L(`<ul><li>Turn readiness off and wait at least one health-check interval before refusing connections.</li><li>Give clients a reconnect path that resumes, not restarts, their work.</li><li>Never retry a mutation that was in flight when the server stopped; report an ${a('unknown-outcome', 'unknown outcome')}.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>RFC 9113 §6.8, RFC 9112 §9.6, RFC 6455 §7.4.1, the HTML Standard's server-sent events (<code>Last-Event-ID</code>), the Kubernetes pod-lifecycle documentation, and <code>docs/MCP.md:52</code> for the server's ordered stop. I5179 and I5180 owe the edge's tests.</p>`) }
  ],
  fig: 'drainSequence',
  wire: [{ k: 'doc', v: 'docs/MCP.md' }, { k: 'none', v: L('Edge draining is planned in I5179 and I5180; not built yet.') }],
  src: ['RFC 9113 §6.8', 'RFC 9112 §9.6', 'RFC 6455 §7.4.1', 'html.spec.whatwg.org (server-sent events)', 'kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle', 'docs/MCP.md:52', 'review 1 P1-5, P1-6', 'I5179', 'I5180'],
  r: ['health', 'axum', 'authkey', 'unknown-outcome', 'clustering']
};

/* ---------------------------------------------------------------- figures */

FLOWS.inversionRoundTrip = {
  alt: L('A client sends HTTPS to the platform router, which ends TLS and passes plain HTTP to the edge. The edge refuses a request without a valid credential with 401 and forwards nothing. An authenticated request goes through the local SOCKS5 port into the tailnet and over WireGuard to proton, which decides it again. Each answer returns up the same path.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('person or agent'), go: 'authz-context' },
    { id: 'router', kind: 'infra', icon: 'cloud', t: L('Platform router'), s: L('public TLS ends here'), go: 'slug' },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('authenticate, then forward'), go: 'edge' },
    { id: 'refuse', kind: 'hazard', icon: 'alert', t: L('Refused'), s: L('401, nothing forwarded'), go: 'gate' },
    { id: 'tailnet', kind: 'infra', icon: 'mesh', t: L('Tailnet'), s: L('direct or relayed'), go: 'tailnet' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('origin decides again'), go: 'origin' }
  ],
  edges: [
    { s: 'client', t: 'router', kind: 'duplex', l: L('HTTPS') },
    { s: 'router', t: 'edge', kind: 'duplex', l: L('HTTP to slug') },
    { s: 'edge', t: 'refuse', kind: 'deny', l: L('no credential') },
    { s: 'edge', t: 'tailnet', kind: 'duplex', l: L('via SOCKS5') },
    { s: 'tailnet', t: 'proton', kind: 'duplex', l: L('WireGuard') }
  ] };

FLOWS.dnsRoundTrip = {
  alt: L('Outside: a client sends a query to its recursive resolver, which asks the public authoritative zone, receives the one record for the edge with its TTL, caches it and returns the answer to the client. Inside: a laptop on the tailnet asks MagicDNS, which answers tailnet names itself and forwards the home domain to dnsmasq on proton; each answer returns the same way. The two views share no record.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('on the internet') },
    { id: 'laptop', kind: 'actor', icon: 'user', t: L('Laptop'), s: L('owner device on tailnet'), go: 'tailnet' },
    { id: 'resolver', kind: 'infra', icon: 'radar', t: L('Recursive resolver'), s: L('caches for the TTL'), go: 'dns-failover' },
    { id: 'magic', kind: 'infra', icon: 'radar', t: L('MagicDNS'), s: L('100.100.100.100'), go: 'magicdns' },
    { id: 'zone', kind: 'infra', icon: 'book', t: L('Public zone'), s: L('one record for edge'), go: 'split-dns' },
    { id: 'dnsmasq', kind: 'home', icon: 'ship', t: L('dnsmasq'), s: L('on proton, home domain'), go: 'mothership' }
  ],
  edges: [
    { s: 'client', t: 'resolver', kind: 'duplex', l: L('query and answer') },
    { s: 'resolver', t: 'zone', kind: 'duplex', l: L('iterative query') },
    { s: 'laptop', t: 'magic', kind: 'duplex', l: L('fleet name') },
    { s: 'magic', t: 'dnsmasq', kind: 'duplex', l: L('home domain') }
  ] };

FLOWS.threatBoundaries = {
  alt: L('An adversary on the internet reaches the edge, which may itself be captured. From the edge, probes to the vault, SSH or the LAN are refused by the effective grants; only the overlay path to the origin is allowed. An untrusted tailnet node also reaches the origin. The origin decides every request: an allowed one runs a capability on its named runtime, anything else is refused and runs nothing. Answers return the way they came.'),
  nodes: [
    { id: 'adv', kind: 'hazard', icon: 'user', t: L('Adversary'), s: L('one of four kinds') },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('may itself be captured'), go: 'edge' },
    { id: 'node', kind: 'hazard', icon: 'mesh', t: L('Tailnet node'), s: L('untrusted member'), go: 'tailnet' },
    { id: 'lan', kind: 'hazard', icon: 'lock', t: L('Vault, SSH, LAN'), s: L('outside the grant'), go: 'acl' },
    { id: 'origin', kind: 'home', icon: 'shield', t: L('Origin'), s: L('decides every request'), go: 'authz-context' },
    { id: 'cap', kind: 'home', icon: 'check', t: L('Capability'), s: L('on its named runtime'), go: 'unknown-outcome' },
    { id: 'refuse', kind: 'hazard', icon: 'alert', t: L('Refused'), s: L('nothing runs'), go: 'gate' }
  ],
  edges: [
    { s: 'adv', t: 'edge', kind: 'duplex', l: L('HTTPS and token') },
    { s: 'edge', t: 'lan', kind: 'deny', l: L('probe refused') },
    { s: 'edge', t: 'origin', kind: 'duplex', l: L('overlay') },
    { s: 'node', t: 'origin', kind: 'duplex', l: L('same rules') },
    { s: 'origin', t: 'cap', kind: 'duplex', l: L('allowed') },
    { s: 'origin', t: 'refuse', kind: 'deny', l: L('not allowed') }
  ] };

FLOWS.gateLifecycle = {
  alt: L('Dark: the artifact is built with local proof. Candidate: the same artifact runs on the real ingress with limited verification traffic. Verified: the acceptance set passes, positive and negative. Published: the allowed scope opens. From the candidate or the published state, a failed check or a broken assumption leads to Withdrawn. A changed artifact or policy starts again from Dark.'),
  nodes: [
    { id: 'dark', kind: 'store', icon: 'lock', t: L('Dark'), s: L('artifact, local proof'), go: 'gate-lifecycle' },
    { id: 'cand', kind: 'edge', icon: 'radar', t: L('Candidate'), s: L('real ingress, limited'), go: 'gate-lifecycle' },
    { id: 'ver', kind: 'edge', icon: 'check', t: L('Verified'), s: L('positive and negative'), go: 'gate-lifecycle' },
    { id: 'pub', kind: 'edge', icon: 'gate', t: L('Published'), s: L('the allowed scope'), go: 'gate-lifecycle' },
    { id: 'wd', kind: 'hazard', icon: 'alert', t: L('Withdrawn'), s: L('an assumption broke'), go: 'gate-lifecycle' }
  ],
  edges: [
    { s: 'dark', t: 'cand', kind: 'req', l: L('same artifact') },
    { s: 'cand', t: 'ver', kind: 'req', l: L('matrix passes') },
    { s: 'ver', t: 'pub', kind: 'req', l: L('scope opened') },
    { s: 'cand', t: 'wd', kind: 'deny', l: L('evidence fails') },
    { s: 'pub', t: 'wd', kind: 'deny', l: L('assumption breaks') }
  ] };

FLOWS.slugAnatomy = {
  alt: L('A client speaks HTTPS to the platform router, where public TLS ends. The router passes plain HTTP to serve --edge on the slug\'s one port. The edge reaches userspace tailscaled through SOCKS5, and tailscaled carries the request over WireGuard to proton. Each answer returns the same way.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('on the internet') },
    { id: 'router', kind: 'infra', icon: 'cloud', t: L('Platform router'), s: L('public TLS ends here'), go: 'slug' },
    { id: 'app', kind: 'edge', icon: 'cpu', t: L('serve --edge'), s: L('the one HTTP port'), go: 'axum' },
    { id: 'ts', kind: 'edge', icon: 'chip', t: L('tailscaled'), s: L('userspace, SOCKS5'), go: 'userspace' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('the origin'), go: 'origin' }
  ],
  edges: [
    { s: 'client', t: 'router', kind: 'duplex', l: L('HTTPS') },
    { s: 'router', t: 'app', kind: 'duplex', l: L('plain HTTP') },
    { s: 'app', t: 'ts', kind: 'duplex', l: L('SOCKS5') },
    { s: 'ts', t: 'proton', kind: 'duplex', l: L('WireGuard') }
  ] };

FLOWS.edgeDecision = {
  alt: L('A request reaches the gate. Without a valid credential it is refused with 401. With one, it is matched against the routes derived from the exposure policy; a path no route names is refused. A matched request is forwarded over the tailnet to the one declared origin, and the answer comes back the same way.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('request with credential') },
    { id: 'gate', kind: 'edge', icon: 'shield', t: L('Gate'), s: L('check the credential'), go: 'gate' },
    { id: 'r401', kind: 'hazard', icon: 'alert', t: L('401'), s: L('no valid credential'), go: 'gate' },
    { id: 'route', kind: 'edge', icon: 'route', t: L('Route match'), s: L('from exposure policy'), go: 'router' },
    { id: 'none', kind: 'hazard', icon: 'alert', t: L('Refused'), s: L('no route names it'), go: 'exposure-policy' },
    { id: 'origin', kind: 'home', icon: 'ship', t: L('Origin'), s: L('one declared origin'), go: 'origin' }
  ],
  edges: [
    { s: 'client', t: 'gate', kind: 'duplex', l: L('request') },
    { s: 'gate', t: 'r401', kind: 'deny', l: L('missing or bad') },
    { s: 'gate', t: 'route', kind: 'duplex', l: L('authenticated') },
    { s: 'route', t: 'none', kind: 'deny', l: L('unnamed path') },
    { s: 'route', t: 'origin', kind: 'duplex', l: L('over tailnet') }
  ] };

FLOWS.proxyHop = {
  alt: L('A client sends a request that carries its own X-Forwarded-For header. The reverse proxy drops that header, writes its own forwarding headers and forwards the request to the upstream, which sees only the proxy\'s values. The answer streams back through the proxy.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('sends X-Forwarded-For') },
    { id: 'proxy', kind: 'edge', icon: 'route', t: L('Reverse proxy'), s: L('writes its own headers'), go: 'reverse-proxy' },
    { id: 'spoof', kind: 'hazard', icon: 'alert', t: L('Client header'), s: L('dropped, never trusted') },
    { id: 'up', kind: 'home', icon: 'server', t: L('Upstream'), s: L('sees proxy values only'), go: 'origin' }
  ],
  edges: [
    { s: 'client', t: 'proxy', kind: 'duplex', l: L('request') },
    { s: 'proxy', t: 'spoof', kind: 'deny', l: L('stripped') },
    { s: 'proxy', t: 'up', kind: 'duplex', l: L('forwarded') }
  ] };

FLOWS.healthProbe = {
  alt: L('A client sends a request to the edge. The edge has probed the origin\'s readiness path through the tunnel; if the origin is ready the request is forwarded and the answer returns. If it is not ready, the edge answers with an honest 503 instead of guessing.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('any request') },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('knows origin readiness'), go: 'edge' },
    { id: 'origin', kind: 'home', icon: 'ship', t: L('Origin'), s: L('GET /api/v1/ready'), go: 'origin' },
    { id: 's503', kind: 'hazard', icon: 'alert', t: L('Honest 503'), s: L('origin not ready'), go: 'unknown-outcome' }
  ],
  edges: [
    { s: 'client', t: 'edge', kind: 'duplex', l: L('request') },
    { s: 'edge', t: 'origin', kind: 'duplex', l: L('probe, forward') },
    { s: 'edge', t: 's503', kind: 'fallback', l: L('if not ready') }
  ] };

FLOWS.edgeProcess = {
  alt: L('The deployment object\'s edge block is rendered into the flags of serve --edge. The platform router passes HTTP to that process. It reaches the second process on the slug, userspace tailscaled, through SOCKS5, and tailscaled carries the request to the origin over the tailnet. Answers return the same way.'),
  nodes: [
    { id: 'obj', kind: 'store', icon: 'file', t: L('Deployment object'), s: L('the edge: block'), go: 'procfile' },
    { id: 'router', kind: 'infra', icon: 'cloud', t: L('Platform router'), s: L('to the PORT only'), go: 'slug' },
    { id: 'app', kind: 'edge', icon: 'cpu', t: L('serve --edge'), s: L('axum, one binary'), go: 'axum' },
    { id: 'ts', kind: 'edge', icon: 'chip', t: L('tailscaled'), s: L('the second process'), go: 'userspace' },
    { id: 'origin', kind: 'home', icon: 'ship', t: L('Origin'), s: L('over the tailnet'), go: 'origin' }
  ],
  edges: [
    { s: 'obj', t: 'app', kind: 'ctl', l: L('rendered flags') },
    { s: 'router', t: 'app', kind: 'duplex', l: L('HTTP') },
    { s: 'app', t: 'ts', kind: 'duplex', l: L('SOCKS5') },
    { s: 'ts', t: 'origin', kind: 'duplex', l: L('WireGuard') }
  ] };

FLOWS.balancerReads = {
  alt: L('A client calls the edge. Today every request goes to proton, which owns the session and the execution. Later, only reads declared interchangeable may also go to lundra. A retry of a mutation on another machine is refused outright.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('read or mutation') },
    { id: 'edge', kind: 'edge', icon: 'hub', t: L('Edge'), s: L('one origin today'), go: 'edge' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('owns the execution'), go: 'origin' },
    { id: 'lundra', kind: 'home', icon: 'server', t: L('lundra'), s: L('declared reads, later'), go: 'lundra' },
    { id: 'retry', kind: 'hazard', icon: 'alert', t: L('Retry elsewhere'), s: L('refused for mutations'), go: 'unknown-outcome' }
  ],
  edges: [
    { s: 'client', t: 'edge', kind: 'duplex', l: L('request') },
    { s: 'edge', t: 'proton', kind: 'duplex', l: L('every request') },
    { s: 'edge', t: 'lundra', kind: 'duplex', l: L('later: reads') },
    { s: 'edge', t: 'retry', kind: 'deny', l: L('never') }
  ] };

FLOWS.routerTable = {
  alt: L('A client request reaches the route table, which is derived from the exposure policy and matches exactly. /mcp goes to MCP on proton; /cockpit and /api go to the server on proton; each answer returns the same way. A path no route names is refused and nothing is forwarded.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('host and path') },
    { id: 'table', kind: 'edge', icon: 'route', t: L('Route table'), s: L('derived, exact match'), go: 'router' },
    { id: 'mcp', kind: 'home', icon: 'api', t: L('/mcp'), s: L('MCP on proton'), go: 'mcp' },
    { id: 'cockpit', kind: 'home', icon: 'ship', t: L('/cockpit, /api'), s: L('server on proton'), go: 'origin' },
    { id: 'refuse', kind: 'hazard', icon: 'alert', t: L('Refused'), s: L('no route, no forward'), go: 'exposure-policy' }
  ],
  edges: [
    { s: 'client', t: 'table', kind: 'duplex', l: L('request') },
    { s: 'table', t: 'mcp', kind: 'duplex', l: L('published') },
    { s: 'table', t: 'cockpit', kind: 'duplex', l: L('published') },
    { s: 'table', t: 'refuse', kind: 'deny', l: L('unnamed path') }
  ] };

FLOWS.gateDecision = {
  alt: L('A remote caller presents a credential and a mesh peer presents a signed message; both reach the gate. A valid credential or a verified, non-replayed signature lets the request run its capability, and the answer returns. A missing or bad credential is refused with 401.'),
  nodes: [
    { id: 'caller', kind: 'actor', icon: 'user', t: L('Remote caller'), s: L('another host'), go: 'authz-context' },
    { id: 'peer', kind: 'actor', icon: 'mesh', t: L('Mesh peer'), s: L('signed message'), go: 'mesh-hub' },
    { id: 'gate', kind: 'edge', icon: 'shield', t: L('Gate'), s: L('fail closed'), go: 'gate' },
    { id: 'cap', kind: 'home', icon: 'check', t: L('Capability'), s: L('runs after the check'), go: 'authz-context' },
    { id: 'r401', kind: 'hazard', icon: 'alert', t: L('401'), s: L('nothing runs') }
  ],
  edges: [
    { s: 'caller', t: 'gate', kind: 'duplex', l: L('credential') },
    { s: 'peer', t: 'gate', kind: 'duplex', l: L('signature, no replay') },
    { s: 'gate', t: 'cap', kind: 'duplex', l: L('allowed') },
    { s: 'gate', t: 'r401', kind: 'deny', l: L('missing or bad') }
  ] };

FLOWS.authzContext = {
  alt: L('The edge and a tailnet client both reach the origin\'s shared executor, which receives a verified context: caller, scope and expiry. If the context allows it, the capability runs, whether called over REST, MCP or executions.start, and the answer returns. Otherwise the answer is 403 and nothing runs.'),
  nodes: [
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('service identity'), go: 'edge' },
    { id: 'tclient', kind: 'actor', icon: 'user', t: L('Tailnet client'), s: L('owner device'), go: 'tailnet' },
    { id: 'ctx', kind: 'store', icon: 'key', t: L('Context'), s: L('caller, scope, expiry') },
    { id: 'exec', kind: 'home', icon: 'shield', t: L('Shared executor'), s: L('one decision'), go: 'authz-context' },
    { id: 'cap', kind: 'home', icon: 'check', t: L('Capability'), s: L('REST, MCP, executions'), go: 'mcp' },
    { id: 'refuse', kind: 'hazard', icon: 'alert', t: L('403'), s: L('nothing runs'), go: 'gate' }
  ],
  edges: [
    { s: 'edge', t: 'exec', kind: 'duplex', l: L('forwarded') },
    { s: 'tclient', t: 'exec', kind: 'duplex', l: L('direct') },
    { s: 'ctx', t: 'exec', kind: 'ctl', l: L('verified facts') },
    { s: 'exec', t: 'cap', kind: 'duplex', l: L('allowed') },
    { s: 'exec', t: 'refuse', kind: 'deny', l: L('not allowed') }
  ] };

FLOWS.exposureDerivation = {
  alt: L('The registry offers what exists to the exposure policy. The policy derives the edge routes and the tailnet grants. A surface with no decision in the policy is denied by default and never becomes a route.'),
  nodes: [
    { id: 'reg', kind: 'store', icon: 'book', t: L('Registry'), s: L('what exists'), go: 'capability-registry' },
    { id: 'pol', kind: 'store', icon: 'shield', t: L('Exposure policy'), s: L('who may reach what'), go: 'exposure-policy' },
    { id: 'routes', kind: 'edge', icon: 'route', t: L('Edge routes'), s: L('derived, never hand-kept'), go: 'router' },
    { id: 'grants', kind: 'infra', icon: 'lock', t: L('Tailnet grants'), s: L('derived'), go: 'acl' },
    { id: 'undecided', kind: 'hazard', icon: 'alert', t: L('Undecided surface'), s: L('denied by default') }
  ],
  edges: [
    { s: 'reg', t: 'pol', kind: 'ctl', l: L('candidates') },
    { s: 'pol', t: 'routes', kind: 'ctl', l: L('derives') },
    { s: 'pol', t: 'grants', kind: 'ctl', l: L('derives') },
    { s: 'pol', t: 'undecided', kind: 'deny', l: L('no decision') }
  ] };

FLOWS.edgeJoin = {
  alt: L('The platform configuration hands a one-off key to tailscaled at first boot, which joins through the coordination server and becomes a node tagged tag:edge. After a restart without local state the key is already spent: the coordination server refuses the join, and the slug fails closed instead of serving half-open.'),
  nodes: [
    { id: 'cfg', kind: 'store', icon: 'key', t: L('Platform config'), s: L('one-off join key'), go: 'authkey' },
    { id: 'restart', kind: 'edge', icon: 'chip', t: L('Restart, no state'), s: L('key already spent'), go: 'draining' },
    { id: 'boot', kind: 'edge', icon: 'chip', t: L('First boot'), s: L('tailscaled joins'), go: 'userspace' },
    { id: 'coord', kind: 'infra', icon: 'mesh', t: L('Coordination'), s: L('tags node tag:edge'), go: 'tailnet' },
    { id: 'fail', kind: 'hazard', icon: 'alert', t: L('Fail closed'), s: L('not ready, no traffic'), go: 'authkey' }
  ],
  edges: [
    { s: 'cfg', t: 'boot', kind: 'ctl', l: L('key') },
    { s: 'boot', t: 'coord', kind: 'duplex', l: L('join') },
    { s: 'restart', t: 'coord', kind: 'duplex', l: L('join again') },
    { s: 'coord', t: 'fail', kind: 'deny', l: L('spent key') }
  ] };

FLOWS.aclGrants = {
  alt: L('Two rules match the edge: the narrow grant to the origin port, and a broader rule elsewhere in the policy. Both add up in the effective policy, which applies to the edge node. The edge reaches the origin port and gets answers; its probes to SSH, the vault and the LAN must be refused, and the check proves that by trying.'),
  nodes: [
    { id: 'g1', kind: 'store', icon: 'file', t: L('Narrow grant'), s: L('tag:edge to origin port'), go: 'acl' },
    { id: 'g2', kind: 'store', icon: 'file', t: L('Broader rule'), s: L('also matches tag:edge') },
    { id: 'eff', kind: 'infra', icon: 'shield', t: L('Effective policy'), s: L('union of all grants'), go: 'acl' },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge node'), s: L('probes from here'), go: 'edge' },
    { id: 'port', kind: 'home', icon: 'ship', t: L('Origin port'), s: L('the proxied service'), go: 'origin' },
    { id: 'deny', kind: 'hazard', icon: 'lock', t: L('SSH, vault, LAN'), s: L('must be refused') }
  ],
  edges: [
    { s: 'g1', t: 'eff', kind: 'ctl', l: L('adds access') },
    { s: 'g2', t: 'eff', kind: 'ctl', l: L('adds access') },
    { s: 'eff', t: 'edge', kind: 'ctl', l: L('applies') },
    { s: 'edge', t: 'port', kind: 'duplex', l: L('allowed') },
    { s: 'edge', t: 'deny', kind: 'deny', l: L('probe refused') }
  ] };

FLOWS.exposureIncident = {
  alt: L('Before: an anonymous caller read the hosted app\'s control surfaces, guarded only by a deny-list, until the platform scaled the app to zero. After: the same caller meets the fail-closed gate I5155 and receives 401; nothing is read.'),
  nodes: [
    { id: 'platform', kind: 'infra', icon: 'cloud', t: L('Platform'), s: L('scaled it to zero'), go: 'slug' },
    { id: 'anon', kind: 'hazard', icon: 'user', t: L('Anonymous caller'), s: L('no credential') },
    { id: 'app', kind: 'hazard', icon: 'alert', t: L('Hosted app'), s: L('deny-list only'), go: 'exposure' },
    { id: 'gate', kind: 'edge', icon: 'shield', t: L('Gate I5155'), s: L('fail closed'), go: 'gate' },
    { id: 'r401', kind: 'hazard', icon: 'alert', t: L('401'), s: L('nothing is read') }
  ],
  edges: [
    { s: 'platform', t: 'app', kind: 'ctl', l: L('zero replicas') },
    { s: 'anon', t: 'app', kind: 'duplex', l: L('before: read') },
    { s: 'anon', t: 'gate', kind: 'duplex', l: L('after') },
    { s: 'gate', t: 'r401', kind: 'deny', l: L('refused') }
  ] };

FLOWS.lostAnswer = {
  alt: L('A client sends a mutation to the edge, which forwards it to proton. proton runs it, but the answer is lost on the way back. The edge does not retry on lundra, which would run it a second time; it answers the client with unknown_outcome, and the client looks the result up on proton.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('sent a mutation') },
    { id: 'edge', kind: 'edge', icon: 'gate', t: L('Edge'), s: L('answer lost in transit'), go: 'edge' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('ran the mutation'), go: 'origin' },
    { id: 'lundra', kind: 'hazard', icon: 'server', t: L('lundra'), s: L('would run it twice'), go: 'lundra' }
  ],
  edges: [
    { s: 'client', t: 'edge', kind: 'duplex', l: L('unknown_outcome') },
    { s: 'edge', t: 'proton', kind: 'duplex', l: L('POST, no reply') },
    { s: 'edge', t: 'lundra', kind: 'deny', l: L('no retry') }
  ] };

FLOWS.onionRendezvous = {
  alt: L('The client fetches the service\'s descriptor from the directory relays, sends an introduction through an introduction point, which passes it to the onion service, and builds a three-hop circuit to a rendezvous point. The service builds its own three-hop circuit to the same rendezvous point, which joins the two. Data then flows both ways through six relays; the service never accepts an inbound connection.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Tor client'), s: L('knows the .onion address') },
    { id: 'hsdir', kind: 'infra', icon: 'book', t: L('Directory relays'), s: L('hold the descriptor') },
    { id: 'rp', kind: 'infra', icon: 'relay', t: L('Rendezvous point'), s: L('joins two circuits') },
    { id: 'ip', kind: 'infra', icon: 'door', t: L('Introduction point'), s: L('passes the introduction') },
    { id: 'svc', kind: 'home', icon: 'server', t: L('Onion service'), s: L('outbound circuits only'), go: 'onion-service' }
  ],
  edges: [
    { s: 'client', t: 'hsdir', kind: 'duplex', l: L('fetch descriptor') },
    { s: 'client', t: 'rp', kind: 'duplex', l: L('three hops') },
    { s: 'client', t: 'ip', kind: 'ctl', l: L('introduce') },
    { s: 'ip', t: 'svc', kind: 'ctl', l: L('introduction') },
    { s: 'rp', t: 'svc', kind: 'duplex', l: L('three hops') }
  ] };

FLOWS.activePassive = {
  alt: L('A client reaches one entry. The entry sends requests to the active member and gets answers; only when the active member fails does it send them to the standby. Both members send heartbeats to a witness, so that a split always leaves one side with a majority.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('one name') },
    { id: 'entry', kind: 'edge', icon: 'gate', t: L('Entry'), s: L('edge or balancer'), go: 'balancer' },
    { id: 'active', kind: 'home', icon: 'ship', t: L('Active'), s: L('serves now'), go: 'origin' },
    { id: 'standby', kind: 'home', icon: 'server', t: L('Standby'), s: L('takes over on failure'), go: 'clustering' },
    { id: 'witness', kind: 'store', icon: 'check', t: L('Witness'), s: L('breaks the tie') }
  ],
  edges: [
    { s: 'client', t: 'entry', kind: 'duplex', l: L('request') },
    { s: 'entry', t: 'active', kind: 'duplex', l: L('normal path') },
    { s: 'entry', t: 'standby', kind: 'fallback', l: L('on failure') },
    { s: 'active', t: 'witness', kind: 'ctl', l: L('heartbeat') },
    { s: 'standby', t: 'witness', kind: 'ctl', l: L('heartbeat') }
  ] };

FLOWS.roundRobin = {
  alt: L('The client asks its resolver, which asks the zone and receives three addresses in rotated order; the answer returns to the client. The client connects to the first address, server A. If that connection fails, a client that implements Happy Eyeballs tries the next address, server B.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('tries first address') },
    { id: 'resolver', kind: 'infra', icon: 'radar', t: L('Resolver'), s: L('caches one order') },
    { id: 'a', kind: 'home', icon: 'server', t: L('Server A'), s: L('first in the answer') },
    { id: 'b', kind: 'home', icon: 'server', t: L('Server B'), s: L('next in the answer') },
    { id: 'zone', kind: 'infra', icon: 'book', t: L('Zone'), s: L('A1, A2, A3 rotated'), go: 'dns-round-robin' }
  ],
  edges: [
    { s: 'client', t: 'resolver', kind: 'duplex', l: L('query and answer') },
    { s: 'client', t: 'a', kind: 'duplex', l: L('connect') },
    { s: 'client', t: 'b', kind: 'fallback', l: L('if A fails') },
    { s: 'resolver', t: 'zone', kind: 'duplex', l: L('rotated order') }
  ] };

FLOWS.anycastRoute = {
  alt: L('Site A and site B announce the same prefix with BGP. The client\'s packets reach an upstream router, which picks the best BGP path and delivers them to site A; answers return the same way. If site A withdraws its announcement, the router sends the packets to site B.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('one address') },
    { id: 'siteB', kind: 'edge', icon: 'radar', t: L('Site B'), s: L('announces same prefix'), go: 'anycast' },
    { id: 'router', kind: 'infra', icon: 'route', t: L('Upstream router'), s: L('best BGP path') },
    { id: 'siteA', kind: 'edge', icon: 'radar', t: L('Site A'), s: L('nearest by BGP'), go: 'anycast' }
  ],
  edges: [
    { s: 'client', t: 'router', kind: 'duplex', l: L('packets') },
    { s: 'siteB', t: 'router', kind: 'ctl', l: L('announces') },
    { s: 'router', t: 'siteA', kind: 'duplex', l: L('delivered') }
  ] };

FLOWS.healthDns = {
  alt: L('A health checker probes every target; target B fails its probes, so the checker withdraws its record from the authoritative zone. A client asks its resolver, which returns a cached answer or, on a miss, asks the zone and now receives only healthy targets. Each answer returns the way it came.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('asks by name') },
    { id: 'checker', kind: 'infra', icon: 'pulse', t: L('Health checker'), s: L('probes every target'), go: 'health' },
    { id: 'resolver', kind: 'infra', icon: 'radar', t: L('Resolver'), s: L('caches for the TTL') },
    { id: 'dead', kind: 'hazard', icon: 'server', t: L('Target B'), s: L('failing its probes') },
    { id: 'zone', kind: 'infra', icon: 'book', t: L('Authoritative zone'), s: L('healthy targets only'), go: 'dns-failover' }
  ],
  edges: [
    { s: 'client', t: 'resolver', kind: 'duplex', l: L('query and answer') },
    { s: 'checker', t: 'dead', kind: 'deny', l: L('probe fails') },
    { s: 'resolver', t: 'zone', kind: 'duplex', l: L('on cache miss') },
    { s: 'checker', t: 'zone', kind: 'ctl', l: L('withdraw B') }
  ] };

FLOWS.rotationPool = {
  alt: L('A health checker keeps a pool of origins that pass their probes. The authoritative zone draws a subset from the pool for each answer, with a short TTL. A client asks its resolver; the resolver asks the zone again once per TTL and returns the current subset to the client.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('asks by name') },
    { id: 'checker', kind: 'infra', icon: 'pulse', t: L('Health checker'), s: L('probes the origins'), go: 'health' },
    { id: 'resolver', kind: 'infra', icon: 'radar', t: L('Resolver'), s: L('asks again per TTL') },
    { id: 'pool', kind: 'store', icon: 'hub', t: L('Healthy pool'), s: L('origins that pass') },
    { id: 'zone', kind: 'infra', icon: 'book', t: L('Authoritative zone'), s: L('short-TTL answers'), go: 'dns-rotation' }
  ],
  edges: [
    { s: 'client', t: 'resolver', kind: 'duplex', l: L('query and answer') },
    { s: 'checker', t: 'pool', kind: 'ctl', l: L('updates') },
    { s: 'resolver', t: 'zone', kind: 'duplex', l: L('every TTL') },
    { s: 'pool', t: 'zone', kind: 'ctl', l: L('draws a subset') }
  ] };

FLOWS.quicMigration = {
  alt: L('A client talks to a QUIC server over its Wi-Fi address. It moves to mobile data and its address changes. Its packets keep the same connection ID, so the server validates the new path and the connection continues in both directions without a new handshake.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('moves between networks') },
    { id: 'wifi', kind: 'infra', icon: 'wall', t: L('Wi-Fi path'), s: L('first address') },
    { id: 'mobile', kind: 'infra', icon: 'wall', t: L('Mobile path'), s: L('new address') },
    { id: 'server', kind: 'edge', icon: 'bolt', t: L('QUIC server'), s: L('knows the connection ID'), go: 'quic' }
  ],
  edges: [
    { s: 'client', t: 'wifi', kind: 'duplex', l: L('before the move') },
    { s: 'client', t: 'mobile', kind: 'duplex', l: L('after the move') },
    { s: 'wifi', t: 'server', kind: 'duplex', l: L('connection ID') },
    { s: 'mobile', t: 'server', kind: 'duplex', l: L('path validated') }
  ] };

FLOWS.meshSidecar = {
  alt: L('Service A speaks plain HTTP to its sidecar on localhost. Sidecar A opens mutual TLS to sidecar B, each proving its workload identity with a certificate from the control plane, which also pushes retry and timeout policy. Sidecar B passes the call to service B on localhost, and the answer returns the same way.'),
  nodes: [
    { id: 'svcA', kind: 'home', icon: 'server', t: L('Service A'), s: L('plain HTTP locally') },
    { id: 'cp', kind: 'infra', icon: 'gear', t: L('Control plane'), s: L('certificates and policy'), go: 'service-mesh' },
    { id: 'pA', kind: 'edge', icon: 'shield', t: L('Sidecar A'), s: L('identity of A'), go: 'service-mesh' },
    { id: 'pB', kind: 'edge', icon: 'shield', t: L('Sidecar B'), s: L('identity of B'), go: 'service-mesh' },
    { id: 'svcB', kind: 'home', icon: 'server', t: L('Service B'), s: L('plain HTTP locally') }
  ],
  edges: [
    { s: 'svcA', t: 'pA', kind: 'duplex', l: L('localhost') },
    { s: 'cp', t: 'pA', kind: 'ctl', l: L('cert, policy') },
    { s: 'cp', t: 'pB', kind: 'ctl', l: L('cert, policy') },
    { s: 'pA', t: 'pB', kind: 'duplex', l: L('mutual TLS') },
    { s: 'pB', t: 'svcB', kind: 'duplex', l: L('localhost') }
  ] };

FLOWS.overlayStack = {
  alt: L('The edge application dials proton\'s tailnet address. tailscaled encrypts the inner packet and wraps it in an outer UDP packet, about 60 bytes larger, which crosses the internet underlay directly to proton when a path exists, or through a DERP relay when it does not. proton decrypts and delivers it; the answer returns the same way.'),
  nodes: [
    { id: 'app', kind: 'actor', icon: 'user', t: L('Edge app'), s: L('dials a tailnet address'), go: 'edge' },
    { id: 'ts', kind: 'edge', icon: 'chip', t: L('tailscaled'), s: L('encrypts, adds 60 bytes'), go: 'wireguard' },
    { id: 'under', kind: 'infra', icon: 'cloud', t: L('Internet underlay'), s: L('UDP between endpoints'), go: 'nat' },
    { id: 'derp', kind: 'relay', icon: 'relay', t: L('DERP relay'), s: L('if no direct path'), go: 'derp' },
    { id: 'proton', kind: 'home', icon: 'ship', t: L('proton'), s: L('decrypts and delivers'), go: 'origin' }
  ],
  edges: [
    { s: 'app', t: 'ts', kind: 'duplex', l: L('inner packet') },
    { s: 'ts', t: 'under', kind: 'duplex', l: L('outer UDP') },
    { s: 'ts', t: 'derp', kind: 'fallback', l: L('relayed') },
    { s: 'under', t: 'proton', kind: 'duplex', l: L('direct path') },
    { s: 'derp', t: 'proton', kind: 'fallback' }
  ] };

FLOWS.p2cChoice = {
  alt: L('A request reaches the balancer, which samples two upstreams at random. Upstream A has three requests in flight and upstream B has one, so the request goes to B and the answer returns through the balancer. Only upstreams that are suitable for the request are sampled at all.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Client'), s: L('an interchangeable read') },
    { id: 'lb', kind: 'edge', icon: 'route', t: L('Balancer'), s: L('sample two, take one'), go: 'latency-routing' },
    { id: 'a', kind: 'home', icon: 'server', t: L('Upstream A'), s: L('three in flight') },
    { id: 'b', kind: 'home', icon: 'server', t: L('Upstream B'), s: L('one in flight') }
  ],
  edges: [
    { s: 'client', t: 'lb', kind: 'duplex', l: L('request') },
    { s: 'lb', t: 'a', kind: 'ctl', l: L('sampled') },
    { s: 'lb', t: 'b', kind: 'duplex', l: L('sampled, chosen') }
  ] };

FLOWS.drainSequence = {
  alt: L('Clients reach a router that sends work only to ready replicas. The old edge replica has turned readiness off: it receives no new requests, finishes the ones in flight with the origin, and closes its streams with 1001 so clients reconnect. The new replica, with its own tailnet identity, takes the new requests and forwards them to the origin.'),
  nodes: [
    { id: 'client', kind: 'actor', icon: 'user', t: L('Clients'), s: L('requests and streams') },
    { id: 'lb', kind: 'infra', icon: 'cloud', t: L('Router'), s: L('to ready replicas'), go: 'health' },
    { id: 'old', kind: 'edge', icon: 'gate', t: L('Old replica'), s: L('readiness off, draining'), go: 'draining' },
    { id: 'new', kind: 'edge', icon: 'gate', t: L('New replica'), s: L('its own identity'), go: 'authkey' },
    { id: 'origin', kind: 'home', icon: 'ship', t: L('Origin'), s: L('one origin'), go: 'origin' }
  ],
  edges: [
    { s: 'client', t: 'lb', kind: 'duplex', l: L('request') },
    { s: 'lb', t: 'old', kind: 'ctl', l: L('no new work') },
    { s: 'lb', t: 'new', kind: 'duplex', l: L('new work') },
    { s: 'old', t: 'origin', kind: 'duplex', l: L('in-flight only') },
    { s: 'new', t: 'origin', kind: 'duplex', l: L('over tailnet') }
  ] };

/* ---------------------------------------------------------------- chapters */

CHAPTERS.push(
  { slug: 'inversion', ord: 5, part: 'edge', e: L('Architecture'), t: L('The role inversion: one ingress, one origin'),
    lead: L('The public machine holds nothing and only decides who may pass; the home machine holds everything and is never dialed from outside.'),
    key: [
      L('The edge authenticates each request, then forwards it over the tailnet to one origin, which decides it again.'),
      L('Every hop is a round trip: the answer comes back up the same path the request went down.'),
      L('The first release is an authenticated HTTP ingress to one origin; balancer, DNS and NAT were considered and deferred.'),
      L('DNS is split: one public record for the edge, the tailnet and dnsmasq for the fleet.')
    ],
    src: ['ADR 0257 Decision 1-3, "Considered, deferred"', 'docs/EDGE.md "The shape"', 'review 1 P0-1, P0-2, §9', 'tailscale.com/kb/1081/magicdns', 'RFC 1034 §4.3.1'],
    rel: ['edge', 'origin', 'reverse-proxy', 'hats', 'split-dns', 'slug'],
    blocks: [
      { h: L('Who holds what') },
      { p: L(`<p>Before the inversion, the ${a('slug', 'slug')} was the application: it held every surface and answered every request. ${a('mothership', 'proton')} had the compute, the disk and the fleet, but no public address. ADR 0257 swaps their roles. The slug becomes the ${a('edge', 'edge')}, a machine that holds no capability of its own, and proton becomes the ${a('origin', 'origin')}, the only place where work is done.</p><p>The two are joined by a ${a('wireguard', 'WireGuard')} path inside the ${a('tailnet', 'tailnet')}. Both ends dial out to the coordination and relay plane, so neither the platform nor the home ${a('nat', 'NAT')} is asked to accept an inbound connection.</p>`) },
      { h: L('One request, there and back') },
      { p: L(`<p>A client opens HTTPS to the platform router, which ends TLS and passes plain HTTP to the edge. The edge checks the credential at the ${a('gate', 'gate')}; without one the answer is <code>401</code> and nothing goes further. With one, the edge strips what the client may not assert, matches the path against routes derived from the ${a('exposure-policy', 'exposure policy')}, and sends the request through the local ${a('socks5', 'SOCKS5')} port of ${a('userspace', 'userspace tailscaled')}, over the tailnet, to proton.</p><p>proton does not trust the edge's verdict. It receives a verified ${a('authz-context', 'authorization context')} and decides the request again, so an entry that bypassed the edge would meet the same rule. The answer then travels back up the same chain.</p>`) },
      { flow: 'inversionRoundTrip', cap: L('The whole request and response path: every link is a round trip, and the only refusal on the way in is the edge\'s 401; the origin decides again.') },
      { h: L('What ships, and what was considered and deferred') },
      { p: L(`<p>The owner asked for "something between a balancer, proxy, router, DNS and NAT". ADR 0257 Decision 3 ships two of them: the first release is an authenticated HTTP ingress to one origin, and its proxy and router are the ${a('reverse-proxy', 'reverse proxy')} itself. The other three are listed under "Considered, deferred", each a separate contract with its own proof. The cards say which is which.</p>`) },
      { cards: [
        { t: L('Proxy: the edge itself'), d: L('Accepts, authenticates and forwards; the tunnel is the route. First release.'), go: 'reverse-proxy' },
        { t: L('Router: the route table'), d: L('Host and path pick the service on the origin; the table is also the allow-list. First release.'), go: 'router' },
        { t: L('Balancer: considered, deferred'), d: L('Not in the first release. Only reads proven interchangeable could ever be spread; mutations stay on their owning runtime (I5174).'), go: 'balancer' },
        { t: L('DNS: considered, deferred'), d: L('Today one public record points at the edge and the tailnet and dnsmasq resolve names inside. An authoritative DNS service would be its own contract.'), go: 'split-dns' },
        { t: L('NAT: considered, deferred'), d: L('proton masquerades its subnet privately; a public gateway to chosen inside services would be its own contract.'), go: 'masquerade' }
      ] },
      { model: 'hats' },
      { callout: L('<strong>Staged on purpose.</strong> DNS and NAT are separate contracts with their own semantics, grants and evidence (review 1, §9). The first release is named for what it is: an authenticated HTTP ingress over an overlay, to one origin.') },
      { h: L('The DNS role, drawn as a round trip') },
      { p: L(`<p>A DNS lookup is not one arrow. The client asks its recursive resolver and waits; the resolver asks the authoritative servers, receives the record and its TTL, caches it and answers. Every query has a reply, and the TTL in the reply decides when the next query is needed.</p><p>In this design the two views of the name space never meet. Outside, the public zone holds one record that leads to the edge. Inside, a laptop on the tailnet asks ${a('magicdns', 'MagicDNS')}, which answers tailnet machine names itself and forwards the home domain to dnsmasq on proton. See ${a('split-dns', 'split-horizon DNS')}.</p>`) },
      { flow: 'dnsRoundTrip', cap: L('Two lookups, each a round trip: the public one ends at a single record for the edge, the private one at dnsmasq on proton. No record crosses between them.') }
    ] },

  { slug: 'threat', ord: 6, part: 'edge', e: L('Security'), t: L('Threat model'),
    lead: L('No control surface without authentication, no secret on the public machine, and a stated limit on what a captured edge can do.'),
    key: [
      L('Six adversaries: the open internet, a path observer, a limited token, a stolen credential, a captured edge and an untrusted tailnet node.'),
      L('Tailnet grants add up; the effective policy is checked by probing from the edge.'),
      L('A signed mesh message is another authentication, with replay protection, not an exemption.'),
      L('A captured edge reaches one port on the origin and acts at most as the callers passing through it.')
    ],
    src: ['review 1 P0-1, P0-4', 'docs/EDGE.md "Hardening"', 'ADR 0257 Consequences', 'docs/MCP.md:437-451', 'ADR 0126', 'tailscale.com/kb/1018/acls', 'I5175', 'I5177'],
    rel: ['gate', 'acl', 'authkey', 'authz-context', 'edge', 'exposure'],
    blocks: [
      { h: L('What is protected') },
      { p: L(`<p>The assets are the origin's control surfaces, <code>/mcp</code>, <code>/api</code>, <code>/ui</code> and <code>/cockpit</code>, which can read and change repositories and start work on the owner's machines; the rest of the home network behind proton; and the credentials that open both. ${a('exposure', 'The exposure of 2026-12-12')} showed what happens when the first are reachable without authentication.</p>`) },
      { h: L('The adversaries') },
      { p: L(`<p>The v2 model had two: the open internet and an observer on the path. Review 1 (P0-4) added four that hold some legitimate access, because a design that only stops strangers fails the day one credential leaks.</p>`) },
      { table: { head: [L('Adversary'), L('What it has'), L('What stops it')], rows: [
        [L('Open internet'), L('Any request to the public name'), L('The gate at the edge; the same rule again at the origin')],
        [L('Path observer'), L('Sight of traffic, including relayed traffic'), L('TLS to the router, WireGuard to the origin; DERP sees metadata only')],
        [L('Limited token'), L('A valid credential with few rights'), L('One decision per capability on every projection (I5177)')],
        [L('Stolen credential'), L('A real caller\'s credential'), L('Expiry and revocation in the authorization context')],
        [L('Captured edge'), L('The edge process or its node key'), L('Effective grants limit it to one port; no local authority (I5175)')],
        [L('Untrusted tailnet node'), L('Membership in the overlay'), L('Grants, and the origin\'s own authorization')]
      ] } },
      { flow: 'threatBoundaries', cap: L('Trust boundaries: the edge reaches one port and is refused elsewhere; every path into the origin, the edge\'s or a tailnet node\'s, meets the same decision.') },
      { h: L('Rules the edge keeps') },
      { cards: [
        { t: L('Trust is set at the edge'), d: L('Client forwarding and authorization headers are stripped; the origin never trusts X-Forwarded-For or a loopback source.'), go: 'reverse-proxy' },
        { t: L('Grants add up'), d: L('A narrow grant does not cancel a broader rule; the effective policy is computed and probed from the edge.'), go: 'acl' },
        { t: L('A narrow, spent key'), d: L('One-off, pre-approved, ephemeral, tagged tag:edge; the restart is its own contract.'), go: 'authkey' },
        { t: L('Signed mesh is authentication'), d: L('A signature contract, signer permissions and replay protection; liveness may be public, diagnostics may not.'), go: 'gate' }
      ] },
      { h: L('The blast radius of a captured edge') },
      { p: L(`<p>Assume an attacker controls the edge process and its node key. With the intended ${a('acl', 'grant')}, the effective policy lets that node reach proton's proxied port and nothing else: not SSH, not the vault, not the LAN. Through that port the origin applies the ${a('authz-context', 'authorization context')}, and the edge's own service identity carries no user's authority, so it cannot act as a local caller.</p><p>What remains is real: the platform router ends TLS before the slug, so a captured edge sees the credentials of callers passing through it and can act as them, within their rights, until those credentials expire or are revoked. Short lifetimes, audience-bound tokens and fast revocation bound this. I5175 owes the authoritative statement of this limit in <code>docs/EDGE.md</code>.</p>`) },
      { callout: L(`<strong>Every entry, one rule.</strong> A second public entry, such as Tailscale Funnel on proton, is not a fallback: it bypasses the edge. It stays off unless it meets the same authorization at the origin (review 1, P0-4; <a href="#ch-resilience">chapter 9</a> applies the same rule to onion services and every other ingress).`) }
    ] },

  { slug: 'resilience', ord: 9, part: 'resilience', e: L('Resilience'), t: L('Resilient ingress: onion services, clustering and DNS'),
    lead: L('How a self-hosted service stays reachable when a machine, a path or a site fails: the techniques, what each needs, and how fast each recovers.'),
    key: [
      L('Every technique here is a legitimate availability tool for one\'s own infrastructure; each has costs.'),
      L('DNS-based methods recover within a TTL at best; anycast within BGP convergence; connection-level methods within a request.'),
      L('Several origins help only when they are interchangeable for the request in hand.'),
      L('None of these is deployed today, and nothing is exposed until the acceptance matrix holds.')
    ],
    src: ['RFC 1794', 'RFC 8305', 'RFC 2181 §8', 'RFC 8767', 'RFC 4786', 'RFC 7094', 'RFC 9000', 'spec.torproject.org/rend-spec', 'review 1 P0-2, P0-4, §11', 'docs/EDGE.md'],
    rel: ['onion-service', 'clustering', 'dns-round-robin', 'anycast', 'dns-failover', 'dns-rotation', 'quic', 'service-mesh', 'overlay', 'latency-routing', 'draining'],
    blocks: [
      { callout: L('<strong>Status.</strong> None of the techniques in this chapter is deployed. The hosted edge stays at zero replicas, and nothing is exposed, until the acceptance set of review 1 §11 holds with evidence from the gate lifecycle. This chapter is a reference for choosing later, not a description of what runs.') },
      { h: L('Three questions') },
      { p: L(`<p>Resilient ingress is three separate problems that are easy to blur. First: how does traffic reach a machine that has no public address? Second: when there are several machines, which one gets a given request, and what happens when it fails? Third: how quickly do clients learn that something changed? Each technique below answers one of these, and its limits come from the others.</p>`) },
      { h: L('Reaching a home machine at all') },
      { p: L(`<p>A home server behind ${a('nat', 'NAT')} can be reached without a port forward only if it dials out first. This design uses an ${a('overlay', 'overlay')}: the tailnet joins the edge and proton, with ${a('derp', 'DERP')} as the fallback. An ${a('onion-service', 'onion service')} achieves the same through the Tor network, at a large cost in latency, and is a fit for a private administration path. Whatever the path, review 1 (P0-4) applies: each public entry must meet the same authorization at the origin.</p>`) },
      { h: L('Several origins') },
      { p: L(`<p>${a('clustering', 'Clustering')} keeps a service alive when a machine dies, but only if the state is placed so that another member can serve. ${a('latency-routing', 'Load- and latency-aware routing')} picks the best member for each request, and ${a('draining', 'draining')} takes one out without breaking its requests. All three assume interchangeable members. Majordomus servers are not, which is why the first release has one origin and why the ${a('service-mesh', 'Majordomus mesh')} coordinates machines rather than balancing them.</p>`) },
      { h: L('Telling clients where to go') },
      { p: L(`<p>${a('dns-round-robin', 'DNS round robin')} spreads clients with no health awareness. ${a('dns-failover', 'Health-checked failover')} removes failed targets, and ${a('dns-rotation', 'rapid DNS record rotation')} serves a rotating subset of a healthy pool under a short TTL; both are bounded by resolver caches. ${a('anycast', 'Anycast')} moves traffic by routing instead, within BGP convergence, and needs a provider for a home lab. ${a('quic', 'QUIC')} adds resilience inside one connection, surviving a change of client address.</p>`) },
      { h: L('Try it') },
      { p: L(`<p>The model below runs a pool of origins behind one name. Pick round robin, health-checked failover, rotation or anycast, set the TTL, then kill an origin and watch the share of failed requests over time. The curves are a model with stated assumptions, not a measurement.</p>`) },
      { model: 'dns' },
      { h: L('Compared') },
      { table: { head: [L('Technique'), L('Needs'), L('Failover time'), L('Fits a home lab')], rows: [
        [L('Onion service'), L('Tor on the origin; Tor-capable clients'), L('None built in; a restarted service is reachable again once its descriptor is republished'), L('Yes, for a private admin path')],
        [L('Overlay (tailnet)'), L('A client on every machine; a coordination plane'), L('Automatic switch between direct and relayed paths'), L('Yes; this design\'s backbone')],
        [L('Clustering'), L('Three or more members, or a witness; placed state'), L('Detection plus promotion, typically seconds'), L('Only for interchangeable services')],
        [L('Load- and latency-aware routing'), L('Interchangeable upstreams; fresh signals'), L('The next request'), L('Only with several equal origins')],
        [L('Draining'), L('Readiness checks; reconnecting clients'), L('Planned: no failed requests if the grace period suffices'), L('Yes; needed for any redeploy')],
        [L('DNS round robin'), L('Several public addresses'), L('Until the record is removed and caches expire; clients may try the next address'), L('Rarely; the origin has no public address')],
        [L('Health-checked DNS failover'), L('An authoritative zone with health checks'), L('Check interval times threshold, plus the TTL'), L('Yes, with a managed DNS provider')],
        [L('Rapid DNS record rotation'), L('An authoritative zone you control; a health-checked pool'), L('About one TTL after removal, longer where resolvers clamp'), L('Yes, with several public entries')],
        [L('Anycast'), L('Address space and an AS, or a provider'), L('BGP convergence, seconds to minutes'), L('Only through a provider')],
        [L('QUIC and HTTP/3'), L('UDP end to end; a TCP fallback'), L('Survives a client address change in place'), L('Not needed; the platform ends TLS')],
        [L('Service mesh'), L('A proxy per service; a control plane'), L('Per request: retries and outlier ejection'), L('Usually more machinery than problem')]
      ] } },
      { h: L('A note on reputation') },
      { p: L(`<p>Some of these techniques have a dual-use reputation: onion services are associated with hidden hosting, and very short DNS TTLs over changing addresses with abusive hosting. Used on infrastructure one owns, under one's own names and with the platforms' terms respected, they are ordinary availability engineering. This paper documents them for that purpose and deploys none of them.</p>`) },
      { flow: 'rotationPool', cap: L('Rotation from a healthy pool: the checker decides who is in the pool, the zone draws a subset per answer, and the TTL bounds how long a resolver keeps an old answer.') }
    ] },

  { slug: 'owner-review', ord: 12, part: 'review', e: L('Opposition'), t: L('The owner\'s review of ADR 0256'),
    lead: L('The owner accepted the network foundation and returned the secure public entry for rework. Every finding became an issue, and the review is enforced doctrine on the authorization milestone.'),
    key: [
      L('Central gap: binding the caller\'s identity, the permission for one capability, the right runtime and proof of the deployed configuration.'),
      L('Four blocking findings (P0) and three more (P1), each mapped to an issue from I5174 to I5182.'),
      L('The §9 corrections withdrew five claims; §10 requires the relation to ADRs 0202, 0204 and 0251 to be explicit.'),
      L('The §11 acceptance set must hold before any public launch, with evidence from the gate lifecycle.')
    ],
    src: ['owner\'s review of ADR 0256 (2026-12-13, against 3332d7b)', 'review 1, "Disposition"', 'ADR 0257 "Review 1"', 'I5174', 'I5175', 'I5177', 'I5178', 'I5179', 'I5180', 'I5181', 'I5182'],
    rel: ['authz-context', 'unknown-outcome', 'exposure-policy', 'acl', 'authkey', 'gate-lifecycle', 'draining'],
    blocks: [
      { h: L('The verdict') },
      { p: L(`<p>The owner's review was written against the snapshot <code>3332d7b</code>, when this design still carried the number 0256. It accepts the network foundation: a small public entry, compute at home, an off-the-shelf overlay, a declared deployment with drift checks. It returns the secure public entry for rework, because several properties were asserted as if proven. The central gap is a binding: <strong>caller identity, permission for a capability, the correct runtime, and proof of the configuration actually deployed</strong>.</p><p>It reached the same findings as <a href="#ch-review">review 1</a> independently, and adds a rule of its own: it is the owner's word and is applied as enforced doctrine on the authorization milestone.</p>`) },
      { h: L('Blocking findings (P0)') },
      { cards: [
        { t: L('P0-1: a bearer means nothing at the origin'), d: L('A verified context reaches the shared executor; one capability, one decision over REST, MCP and executions.start. Carried by I5177.'), go: 'authz-context' },
        { t: L('P0-2: weighted fleet routing'), d: L('Backends are not interchangeable; one origin first, balance only proven reads, and a truthful 503 or unknown_outcome. Carried by I5174.'), go: 'unknown-outcome' },
        { t: L('P0-3: discovery is not publication'), d: L('visibility: public is presentation; an explicit policy decides, a missing decision denies, matchers are pinned. Carried by I5178.'), go: 'exposure-policy' },
        { t: L('P0-4: not a single auth point'), d: L('Another entry bypasses the edge; grants add up; signed mesh is authentication; state the blast radius. Carried by I5175.'), go: 'acl' }
      ] },
      { h: L('Further findings (P1)') },
      { cards: [
        { t: L('P1-5: survive the second start'), d: L('Restart without state, replica overlap, per-instance identity, real node removal, a declared outage window. Carried by I5179.'), go: 'authkey' },
        { t: L('P1-6: serve the real clients'), d: L('TLS ends at the router; WebSocket with its Origin check, SSE, cancellation, draining, listed MCP revisions. Carried by I5180.'), go: 'draining' },
        { t: L('P1-7: an issue id is not evidence'), d: L('Dark, candidate, verified, published, withdrawn, each with digest and policy revision; consensus of AI advisors is design review only. Carried by I5181.'), go: 'gate-lifecycle' }
      ] },
      { flow: 'gateLifecycle', cap: L('P1-7 as a lifecycle: each forward step needs evidence for the exact artifact and policy; a failed check or broken assumption withdraws the exposure.') },
      { h: L('The §9 corrections') },
      { p: L(`<ul><li>The first release is <strong>an authenticated HTTP ingress to one origin</strong>; balancing, DNS, subnet routing, exit nodes and masquerade were considered and deferred, each needing its own semantics and evidence (${a('hats', 'five functions, two shipped')}).</li><li>"UDP, therefore punchable" is wrong; a relayed path is a supported mode (${a('derp', 'DERP')}).</li><li>The slug runs the application and <code>tailscaled</code>, not one process; 256 MB is a hypothesis, and the YAML's region and resources are not read by generated files (${a('slug', 'the slug')}).</li><li>A direct overlay does not remove the PaaS hop.</li><li>One 61 ms round trip does not give an HTTP p95; cold and warm, direct and relayed, concurrency, streams, errors, throughput and memory must be measured (${a('latency', 'latency')}, I5182).</li></ul>`) },
      { h: L('The §10 cross-references') },
      { table: { head: [L('ADR'), L('What it decided'), L('Relation to this design')], rows: [
        [L('ADR 0202'), L('The mesh routes work to an identity, never an address'), L('Backends are bound to service and runtime identity; the edge keeps the rule (I5174)')],
        [L('ADR 0204'), L('Tailnet first; public ingress by Cloudflare Tunnel with Access, gated by I3196'), L('The PaaS edge is an alternative; it neither supersedes nor amends 0204 until its first milestone is verified')],
        [L('ADR 0251'), L('A browser joins the mesh over WebRTC through a trusted hub (proposed)'), L('The only browser direct path this design would use, under its own acceptance contract')]
      ] } },
      { h: L('The §11 acceptance set') },
      { p: L(`<p>Twelve scenarios must pass, each with evidence from the ${a('gate-lifecycle', 'gate lifecycle')}, before any public launch. The owner's standing order keeps the hosted hub at zero replicas until they do.</p>`) },
      { table: { head: [L('Scenario'), L('Required result')], rows: 'ACCEPT' } },
      { h: L('From finding to issue') },
      { table: { head: [L('Finding'), L('Issue'), L('What closes it')], rows: [
        [L('P0-1 authorization context'), L('I5177'), L('A limited client reads but cannot mutate through any projection')],
        [L('P0-2 owning runtime'), L('I5174'), L('A lost answer never produces a second execution')],
        [L('P0-3 exposure policy'), L('I5178'), L('An undeclared surface stays unreachable')],
        [L('P0-4 every entry, captured edge'), L('I5175'), L('Negative probes fail; a second entry meets the same rule')],
        [L('P1-5 restartable identity'), L('I5179'), L('A stateless restart joins under control or fails closed')],
        [L('P1-6 real clients'), L('I5180'), L('The Cockpit streams through the edge in a real browser')],
        [L('P1-7 evidence of deployment'), L('I5181'), L('The matrix runs against the candidate with digest and policy revision')],
        [L('§9 measurement and cost'), L('I5182'), L('Distributions, memory and cost recorded from the real slug')]
      ] } },
      { callout: L('<strong>Scope of the first release, in the review\'s words.</strong> One origin, explicit permissions, real MCP and Cockpit traffic, a restartable identity and a verified deployment. DNS, NAT, general fleet balancing and the browser direct path are separate, later contracts.') }
    ] }
);
