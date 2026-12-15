/* MJ-TR-0257, part "system": Majordomus, MCP, the mesh and algoglyph.
   Terms: majordomus, capability-registry, mcp, mcp-surface, discovery, multicast, mesh-hub,
   hosted-hub, trust-list, enrolment, journal, procfile, algoglyph, webmcp.
   Chapters: mesh (ord 4), algoglyph (ord 10).
   Every fact names its source in `src`; paths without a prefix are in prismatic-majordomus,
   paths prefixed algoglyph/ are in the sibling repository. */
'use strict';

/* ------------------------------------------------------------------ figures */

FLOWS['mesh-discovery'] = {
  alt: L(`Three discovery sources feed one verification path: multicast datagrams on the local segment, signed answers from hubs on port 8791, and answers from tailnet peers. Every envelope passes the checks of size, shape, version, bounds, staleness and signature. The trust policy then decides: an unknown key is observed and refused, a listed key becomes a candidate in the registry. Only the link handshake, a signed hello and welcome, turns a candidate into a linked peer.`),
  nodes: [
    { id: 'mc', kind: 'home', icon: 'radar', t: L('Multicast'), s: L('one LAN segment'), go: 'multicast' },
    { id: 'hub', kind: 'home', icon: 'hub', t: L('Hubs'), s: L('rendezvous on port 8791'), go: 'mesh-hub' },
    { id: 'tn', kind: 'infra', icon: 'mesh', t: L('Tailnet peers'), s: L('asked every 60 s'), go: 'tailnet' },
    { id: 'ver', kind: 'store', icon: 'shield', t: L('Verification path'), s: L('size, shape, signature'), go: 'discovery' },
    { id: 'pol', kind: 'store', icon: 'key', t: L('Trust policy'), s: L('deny_unknown, listed keys'), go: 'trust-list' },
    { id: 'deny', kind: 'hazard', icon: 'alert', t: L('Unknown key'), s: L('observed, trusted for nothing'), go: 'trust-list' },
    { id: 'reg', kind: 'store', icon: 'book', t: L('Registry'), s: L('node by runtime'), go: 'discovery' },
    { id: 'link', kind: 'home', icon: 'plug', t: L('Link handshake'), s: L('fourteen ordered checks'), go: 'journal' }
  ],
  edges: [
    { s: 'mc', t: 'ver', kind: 'req', l: L('signed datagram') },
    { s: 'hub', t: 'ver', kind: 'duplex', l: L('mesh.register') },
    { s: 'tn', t: 'ver', kind: 'duplex', l: L('register answer') },
    { s: 'ver', t: 'pol', kind: 'req', l: L('verified envelope') },
    { s: 'pol', t: 'deny', kind: 'deny', l: L('unlisted') },
    { s: 'pol', t: 'reg', kind: 'req', l: L('candidate') },
    { s: 'reg', t: 'link', kind: 'duplex', l: L('hello, welcome') }
  ]
};

FLOWS['mesh-checkout'] = {
  alt: L(`Claude Code, Codex and Gemini CLI each start the same launcher. The first process to create the lease file atomically becomes the shared server of the checkout and answers its own client over stdio. The later ones bridge their stdio to the server's /mcp route, one HTTP request per message. The server hands every call to one executor, which looks the capability up in the registry and returns its result along the same path.`),
  nodes: [
    { id: 'cc', kind: 'actor', icon: 'user', t: L('Claude Code'), s: L('elected, serves stdio'), go: 'mcp' },
    { id: 'cx', kind: 'actor', icon: 'user', t: L('Codex'), s: L('bridged to /mcp'), go: 'mcp' },
    { id: 'gm', kind: 'actor', icon: 'user', t: L('Gemini CLI'), s: L('bridged to /mcp'), go: 'mcp' },
    { id: 'srv', kind: 'home', icon: 'server', t: L('Shared server'), s: L('port 8741 or 8742-9740'), go: 'mcp-surface' },
    { id: 'lease', kind: 'store', icon: 'file', t: L('Lease file'), s: L('server.json, created atomically'), go: 'mcp-surface' },
    { id: 'exec', kind: 'store', icon: 'gear', t: L('One executor'), s: L('Context::execute'), go: 'capability-registry' },
    { id: 'reg', kind: 'store', icon: 'book', t: L('Capability registry'), s: L('241 capabilities at 1.5.0'), go: 'capability-registry' }
  ],
  edges: [
    { s: 'cc', t: 'srv', kind: 'duplex', l: L('MCP over stdio') },
    { s: 'cx', t: 'srv', kind: 'duplex', l: L('bridge over HTTP') },
    { s: 'gm', t: 'srv', kind: 'duplex', l: L('bridge over HTTP') },
    { s: 'srv', t: 'lease', kind: 'ctl', l: L('holds lease') },
    { s: 'srv', t: 'exec', kind: 'duplex', l: L('call, result') },
    { s: 'exec', t: 'reg', kind: 'duplex', l: L('descriptor, handler') }
  ]
};

FLOWS['mesh-journal'] = {
  alt: L(`A runtime on a MacBook links to the hub on lundra, and the hub links to a runtime on jetson. Each link runs one sync round per heartbeat: both sides send their marks and receive the events their marks lack, so one round replicates both ways. The hub stores and relays the signed events but cannot forge one, because every reader checks the origin's signature. Every runtime folds the same events into the same state with the same digest.`),
  nodes: [
    { id: 'mac', kind: 'home', icon: 'server', t: L('MacBook runtime'), s: L('a session server'), go: 'journal' },
    { id: 'lun', kind: 'home', icon: 'hub', t: L('lundra hub'), s: L('port 8791, idle 0'), go: 'lundra' },
    { id: 'forge', kind: 'hazard', icon: 'alert', t: L('Forged event'), s: L('signature does not verify'), go: 'journal' },
    { id: 'jr', kind: 'store', icon: 'book', t: L('Signed journal'), s: L('stream, sequence, Lamport stamp'), go: 'journal' },
    { id: 'jet', kind: 'home', icon: 'cpu', t: L('jetson runtime'), s: L('hub, linked over LAN'), go: 'jetson' },
    { id: 'st', kind: 'store', icon: 'check', t: L('Folded state'), s: L('same digest everywhere'), go: 'journal' }
  ],
  edges: [
    { s: 'mac', t: 'lun', kind: 'duplex', l: L('sync by marks') },
    { s: 'forge', t: 'lun', kind: 'deny', l: L('refused') },
    { s: 'lun', t: 'jr', kind: 'duplex', l: L('store, relay') },
    { s: 'lun', t: 'jet', kind: 'duplex', l: L('sync by marks') },
    { s: 'jr', t: 'st', kind: 'req', l: L('fold') }
  ]
};

FLOWS['mj-projections'] = {
  alt: L(`A coding agent calls a tool over MCP; a person uses the HTTP surfaces in a browser or the command line in a terminal. All three transports hand the call to the same executor, which reads and writes the .ai layer of the repository and returns the answer along the path it came. No transport holds a capability of its own.`),
  nodes: [
    { id: 'agent', kind: 'actor', icon: 'user', t: L('Coding agent'), s: L('Claude, Codex, Gemini'), go: 'mcp' },
    { id: 'person', kind: 'actor', icon: 'user', t: L('Person'), s: L('browser or terminal') },
    { id: 'mcp', kind: 'home', icon: 'api', t: L('MCP'), s: L('stdio and /mcp'), go: 'mcp-surface' },
    { id: 'http', kind: 'home', icon: 'route', t: L('HTTP'), s: L('/api/v1, /ui, /cockpit'), go: 'mcp-surface' },
    { id: 'cli', kind: 'home', icon: 'gear', t: L('Command line'), s: L('bin/majordomus'), go: 'majordomus' },
    { id: 'exec', kind: 'store', icon: 'crown', t: L('One executor'), s: L('Context::execute'), go: 'capability-registry' },
    { id: 'layer', kind: 'store', icon: 'book', t: L('The .ai layer'), s: L('repo tracked, local ignored'), go: 'majordomus' }
  ],
  edges: [
    { s: 'agent', t: 'mcp', kind: 'duplex', l: L('tools/call') },
    { s: 'person', t: 'http', kind: 'duplex', l: L('GET, POST') },
    { s: 'person', t: 'cli', kind: 'duplex', l: L('command, exit code') },
    { s: 'mcp', t: 'exec', kind: 'duplex', l: L('execute') },
    { s: 'http', t: 'exec', kind: 'duplex', l: L('execute') },
    { s: 'cli', t: 'exec', kind: 'duplex', l: L('execute') },
    { s: 'exec', t: 'layer', kind: 'duplex', l: L('read, write') }
  ]
};

FLOWS['capability-registry'] = {
  alt: L(`A contributor adds one capability! block to a module. module! composes the module's capabilities and compose_modules! composes the modules into one registry. majordomus generate reads the registry and writes docs/generated and the other projections; with --check it compares instead of writing, and CI refuses a merge or a deploy when a committed file is stale.`),
  nodes: [
    { id: 'dev', kind: 'actor', icon: 'user', t: L('Contributor'), s: L('edits one block') },
    { id: 'cap', kind: 'store', icon: 'file', t: L('capability! block'), s: L('id, schemas, handler'), go: 'capability-registry' },
    { id: 'mod', kind: 'store', icon: 'gear', t: L('Module composition'), s: L('module!, compose_modules!'), go: 'capability-registry' },
    { id: 'reg', kind: 'store', icon: 'book', t: L('Registry'), s: L('241 at generation 1.5.0'), go: 'capability-registry' },
    { id: 'gen', kind: 'store', icon: 'gear', t: L('generate --check'), s: L('render or compare'), go: 'procfile' },
    { id: 'out', kind: 'store', icon: 'file', t: L('docs/generated'), s: L('registry.json, openapi.json'), go: 'capability-registry' },
    { id: 'stale', kind: 'hazard', icon: 'alert', t: L('Stale file'), s: L('CI refuses the merge') }
  ],
  edges: [
    { s: 'dev', t: 'cap', kind: 'req', l: L('adds') },
    { s: 'cap', t: 'mod', kind: 'req', l: L('composed') },
    { s: 'mod', t: 'reg', kind: 'req', l: L('builds') },
    { s: 'reg', t: 'gen', kind: 'duplex', l: L('read, render') },
    { s: 'gen', t: 'out', kind: 'duplex', l: L('write, compare') },
    { s: 'gen', t: 'stale', kind: 'deny', l: L('mismatch') }
  ]
};

FLOWS['mcp-protocol'] = {
  alt: L(`An agent host speaks JSON-RPC 2.0 to an MCP server over one of two standard transports: stdio, one message per line, or Streamable HTTP, POST requests that carry an Mcp-Session-Id after initialize. The server answers tools/list and tools/call from its tools and resources/read from its resources, and every answer goes back on the transport that carried the request.`),
  nodes: [
    { id: 'host', kind: 'actor', icon: 'user', t: L('Agent host'), s: L('Claude Code, Codex, Gemini'), go: 'mcp' },
    { id: 'stdio', kind: 'store', icon: 'plug', t: L('stdio'), s: L('one JSON line each'), go: 'mcp' },
    { id: 'http', kind: 'store', icon: 'route', t: L('Streamable HTTP'), s: L('POST, Mcp-Session-Id'), go: 'mcp' },
    { id: 'srv', kind: 'home', icon: 'server', t: L('MCP server'), s: L('initialize, capabilities'), go: 'mcp-surface' },
    { id: 'tools', kind: 'store', icon: 'gear', t: L('Tools'), s: L('tools/list, tools/call'), go: 'mcp' },
    { id: 'res', kind: 'store', icon: 'book', t: L('Resources'), s: L('resources/read by URI'), go: 'mcp' }
  ],
  edges: [
    { s: 'host', t: 'stdio', kind: 'duplex', l: L('JSON-RPC 2.0') },
    { s: 'host', t: 'http', kind: 'duplex', l: L('JSON-RPC 2.0') },
    { s: 'stdio', t: 'srv', kind: 'duplex', l: L('child process') },
    { s: 'http', t: 'srv', kind: 'duplex', l: L('request, response') },
    { s: 'srv', t: 'tools', kind: 'duplex', l: L('call, result') },
    { s: 'srv', t: 'res', kind: 'duplex', l: L('read, content') }
  ]
};

FLOWS['mcp-remote'] = {
  alt: L(`A caller on another host reaches the shared server beyond loopback. A capability whose effect is read is answered; a signed mesh message (hello, sync, register) is answered once the handler verifies it against the trust policy; every other route and every writing tool is refused with HTTP 403 before its handler runs. To write from another machine, the caller opens an SSH tunnel, so that its requests arrive from loopback.`),
  nodes: [
    { id: 'rem', kind: 'actor', icon: 'user', t: L('Other host'), s: L('beyond loopback'), go: 'mcp-surface' },
    { id: 'ssh', kind: 'infra', icon: 'lock', t: L('SSH tunnel'), s: L('ssh -L 8741'), go: 'mcp-surface' },
    { id: 'srv', kind: 'home', icon: 'server', t: L('Shared server'), s: L('judged per request'), go: 'mcp-surface' },
    { id: 'read', kind: 'store', icon: 'check', t: L('Read capability'), s: L('effect: read'), go: 'capability-registry' },
    { id: 'sig', kind: 'store', icon: 'key', t: L('Signed mesh input'), s: L('hello, sync, register'), go: 'trust-list' },
    { id: 'no', kind: 'hazard', icon: 'wall', t: L('Writing tool'), s: L('403 forbidden'), go: 'mcp-surface' }
  ],
  edges: [
    { s: 'rem', t: 'srv', kind: 'duplex', l: L('read request') },
    { s: 'rem', t: 'ssh', kind: 'duplex', l: L('write intent') },
    { s: 'ssh', t: 'srv', kind: 'duplex', l: L('from loopback') },
    { s: 'srv', t: 'read', kind: 'duplex', l: L('answered') },
    { s: 'srv', t: 'sig', kind: 'duplex', l: L('verified first') },
    { s: 'srv', t: 'no', kind: 'deny', l: L('remote write') }
  ]
};

FLOWS.multicast = {
  alt: L(`A runtime sends a signed envelope of at most 1200 bytes to the group 239.255.77.77, port 7741, every 15 seconds. Every runtime on the same machine hears it, because the sockets are bound with SO_REUSEPORT, and so does every runtime on the same LAN segment. The router does not forward it: the TTL is 1, so the datagram dies at the first hop, and the tailnet does not carry it either.`),
  nodes: [
    { id: 'a', kind: 'home', icon: 'server', t: L('Runtime A'), s: L('sends every 15 s'), go: 'discovery' },
    { id: 'grp', kind: 'infra', icon: 'radar', t: L('Multicast group'), s: L('239.255.77.77:7741, TTL 1'), go: 'multicast' },
    { id: 'b', kind: 'home', icon: 'server', t: L('Runtime B'), s: L('same machine, SO_REUSEPORT'), go: 'discovery' },
    { id: 'c', kind: 'home', icon: 'server', t: L('Runtime C'), s: L('same LAN segment'), go: 'discovery' },
    { id: 'rt', kind: 'hazard', icon: 'wall', t: L('Router'), s: L('TTL 1 ends here'), go: 'nat' }
  ],
  edges: [
    { s: 'a', t: 'grp', kind: 'req', l: L('signed envelope') },
    { s: 'grp', t: 'b', kind: 'req', l: L('heard') },
    { s: 'grp', t: 'c', kind: 'req', l: L('heard') },
    { s: 'grp', t: 'rt', kind: 'deny', l: L('not forwarded') }
  ]
};

FLOWS['mesh-hub'] = {
  alt: L(`A session's server registers with a hub on port 8791 through mesh.register and gets back the signed envelopes the hub holds. The hub is a service of its host: launchd or systemd keeps it running, and an hourly update agent asks the release pointer for the newest release, installs it and restarts the hub onto it, or puts the previous release back.`),
  nodes: [
    { id: 'n', kind: 'home', icon: 'server', t: L('Session server'), s: L('any enrolled machine'), go: 'enrolment' },
    { id: 'hub', kind: 'home', icon: 'hub', t: L('Hub on 8791'), s: L('serve --idle 0'), go: 'mesh-hub' },
    { id: 'svc', kind: 'store', icon: 'gear', t: L('Service manager'), s: L('launchd or systemd'), go: 'mesh-hub' },
    { id: 'upd', kind: 'store', icon: 'clock', t: L('Update agent'), s: L('hourly hub update'), go: 'mesh-hub' },
    { id: 'rel', kind: 'infra', icon: 'cloud', t: L('Release pointer'), s: L('releases/latest.json') }
  ],
  edges: [
    { s: 'n', t: 'hub', kind: 'duplex', l: L('mesh.register') },
    { s: 'svc', t: 'hub', kind: 'ctl', l: L('keeps alive') },
    { s: 'upd', t: 'svc', kind: 'ctl', l: L('restart onto') },
    { s: 'upd', t: 'rel', kind: 'duplex', l: L('newest release') }
  ]
};

FLOWS['hosted-hub'] = {
  alt: L(`An owner's node outside the home segment registered with the hosted hub over HTTPS through the platform's router. The hub took its node key from a seed held as a platform secret and advertised its public URL. Anonymous callers on the internet reached the same router and read the unauthenticated surface, which is why the provider scaled the application to zero replicas on 2026-12-12.`),
  nodes: [
    { id: 'n', kind: 'home', icon: 'server', t: L('Owner node'), s: L('outside the segment'), go: 'mesh-hub' },
    { id: 'anon', kind: 'hazard', icon: 'alert', t: L('Anonymous caller'), s: L('internet, crawlers'), go: 'exposure' },
    { id: 'rt', kind: 'infra', icon: 'cloud', t: L('Platform router'), s: L('TLS, gigalixirapp.com'), go: 'router' },
    { id: 'hub', kind: 'edge', icon: 'hub', t: L('Hosted hub'), s: L('serve --advertise'), go: 'hosted-hub' },
    { id: 'seed', kind: 'store', icon: 'key', t: L('Seed variable'), s: L('a platform secret'), go: 'hosted-hub' },
    { id: 'off', kind: 'hazard', icon: 'wall', t: L('Zero replicas'), s: L('since 2026-12-12'), go: 'exposure' }
  ],
  edges: [
    { s: 'n', t: 'rt', kind: 'duplex', l: L('https register') },
    { s: 'anon', t: 'rt', kind: 'duplex', l: L('unauthenticated reads') },
    { s: 'rt', t: 'hub', kind: 'duplex', l: L('forward') },
    { s: 'seed', t: 'hub', kind: 'ctl', l: L('node key') },
    { s: 'hub', t: 'off', kind: 'deny', l: L('provider stop') }
  ]
};

FLOWS['trust-list'] = {
  alt: L(`A peer whose envelope verified asks to link. The trust policy in force is the working tree's copy of the declaration, narrowed to the trunk's committed copy, so a branch can remove keys but never add one. Under deny_unknown a listed key may complete the link handshake; an unlisted key is observed and refused as untrusted.`),
  nodes: [
    { id: 'peer', kind: 'home', icon: 'radar', t: L('Verified peer'), s: L('signature checks out'), go: 'discovery' },
    { id: 'trunk', kind: 'store', icon: 'file', t: L('Trunk declaration'), s: L('committed, enabled, seven keys'), go: 'trust-list' },
    { id: 'wt', kind: 'store', icon: 'file', t: L('Working tree copy'), s: L('may narrow, never widen'), go: 'trust-list' },
    { id: 'pol', kind: 'store', icon: 'key', t: L('deny_unknown'), s: L('listed keys only'), go: 'trust-list' },
    { id: 'link', kind: 'home', icon: 'plug', t: L('Link admitted'), s: L('after the handshake'), go: 'journal' },
    { id: 'no', kind: 'hazard', icon: 'alert', t: L('Unlisted key'), s: L('refused untrusted'), go: 'trust-list' }
  ],
  edges: [
    { s: 'trunk', t: 'wt', kind: 'ctl', l: L('narrows') },
    { s: 'wt', t: 'pol', kind: 'ctl', l: L('in force') },
    { s: 'peer', t: 'pol', kind: 'duplex', l: L('is key listed') },
    { s: 'pol', t: 'link', kind: 'duplex', l: L('trusted') },
    { s: 'pol', t: 'no', kind: 'deny', l: L('unlisted') }
  ]
};

FLOWS.enrolment = {
  alt: L(`An operator runs majordomus mesh enrol on the machine. It creates the node identity if there is none and adds the public key to trust.allow, refusing an edit that would not parse back. Once the declaration is committed on the trunk, every server a session starts on that machine binds 0.0.0.0 and peers can dial it; MAJORDOMUS_HTTP_HOST=127.0.0.1 keeps the machine on loopback.`),
  nodes: [
    { id: 'op', kind: 'actor', icon: 'user', t: L('Operator'), s: L('on the machine'), go: 'enrolment' },
    { id: 'en', kind: 'store', icon: 'gear', t: L('mesh enrol'), s: L('adds the key, idempotent'), go: 'enrolment' },
    { id: 'decl', kind: 'store', icon: 'file', t: L('Mesh declaration'), s: L('trust.allow on the trunk'), go: 'trust-list' },
    { id: 'opt', kind: 'store', icon: 'key', t: L('Opt-out variable'), s: L('MAJORDOMUS_HTTP_HOST=127.0.0.1'), go: 'enrolment' },
    { id: 'srv', kind: 'home', icon: 'server', t: L('Session server'), s: L('binds 0.0.0.0'), go: 'mcp-surface' },
    { id: 'peers', kind: 'home', icon: 'mesh', t: L('Mesh peers'), s: L('can now dial it'), go: 'journal' }
  ],
  edges: [
    { s: 'op', t: 'en', kind: 'duplex', l: L('run, result') },
    { s: 'en', t: 'decl', kind: 'duplex', l: L('edit, parse back') },
    { s: 'decl', t: 'srv', kind: 'ctl', l: L('enrolled machine') },
    { s: 'opt', t: 'srv', kind: 'ctl', l: L('keeps loopback') },
    { s: 'peers', t: 'srv', kind: 'duplex', l: L('dial, link') }
  ]
};

FLOWS.procfile = {
  alt: L(`The deployment object is the only description of the slug. The generator reads it and renders the Gigalixir Procfile, the buildpack hooks and the Dockerfile. The platform starts the web process from the Procfile. A hand edit to any rendered file is refused by majordomus generate --check, which compares the committed bytes with a fresh render.`),
  nodes: [
    { id: 'obj', kind: 'store', icon: 'book', t: L('Deployment object'), s: L('deployments/majordomus.yaml'), go: 'procfile' },
    { id: 'gen', kind: 'store', icon: 'gear', t: L('Generator'), s: L('generate deployment'), go: 'procfile' },
    { id: 'pf', kind: 'store', icon: 'file', t: L('Procfile'), s: L('deploy/gigalixir/Procfile'), go: 'procfile' },
    { id: 'hk', kind: 'store', icon: 'file', t: L('Buildpack hooks'), s: L('compile, detect, release'), go: 'procfile' },
    { id: 'df', kind: 'store', icon: 'file', t: L('Dockerfile'), s: L('the GHCR image'), go: 'procfile' },
    { id: 'edit', kind: 'hazard', icon: 'alert', t: L('Hand edit'), s: L('refused by --check'), go: 'procfile' },
    { id: 'plat', kind: 'infra', icon: 'cloud', t: L('Gigalixir'), s: L('starts web on PORT'), go: 'slug' }
  ],
  edges: [
    { s: 'obj', t: 'gen', kind: 'req', l: L('read') },
    { s: 'gen', t: 'pf', kind: 'req', l: L('render') },
    { s: 'gen', t: 'hk', kind: 'req', l: L('render') },
    { s: 'gen', t: 'df', kind: 'req', l: L('render') },
    { s: 'edit', t: 'pf', kind: 'deny', l: L('refused') },
    { s: 'pf', t: 'plat', kind: 'req', l: L('web process') }
  ]
};

FLOWS['algoglyph-chain'] = {
  alt: L(`Four Rust crates are compiled to two WebAssembly modules. The Vite build bundles them with the page and derives the MCP files from the registry. GitHub Pages serves the result as static files, and a browser fetches them and runs everything locally. No server of the owner's takes part in a call.`),
  nodes: [
    { id: 'br', kind: 'actor', icon: 'user', t: L('Browser'), s: L('any visitor or agent'), go: 'webmcp' },
    { id: 'pages', kind: 'infra', icon: 'cloud', t: L('GitHub Pages'), s: L('static files, no server'), go: 'algoglyph' },
    { id: 'build', kind: 'store', icon: 'gear', t: L('Vite build'), s: L('derived MCP routes'), go: 'algoglyph' },
    { id: 'wasm', kind: 'store', icon: 'chip', t: L('WebAssembly'), s: L('kernels and lab modules'), go: 'algoglyph' },
    { id: 'rust', kind: 'store', icon: 'cpu', t: L('Rust crates'), s: L('four crates, one registry'), go: 'algoglyph' }
  ],
  edges: [
    { s: 'br', t: 'pages', kind: 'duplex', l: L('GET files') },
    { s: 'build', t: 'pages', kind: 'req', l: L('deploy') },
    { s: 'wasm', t: 'build', kind: 'req', l: L('bundled') },
    { s: 'rust', t: 'wasm', kind: 'req', l: L('cargo rustc') }
  ]
};

FLOWS['algoglyph-webmcp'] = {
  alt: L(`A browser agent calls a tool the page registered on document.modelContext. The page passes the input to a Web Worker, which runs the lab module, the native MCP server compiled to WebAssembly, and the result travels back to the agent. The same lab module answers POST mcp in the service worker and, outside the browser, the Node host that Claude Code starts over stdio, so all paths return the same bytes.`),
  nodes: [
    { id: 'agent', kind: 'actor', icon: 'user', t: L('Browser agent'), s: L('Chrome with WebMCP'), go: 'webmcp' },
    { id: 'cc', kind: 'actor', icon: 'user', t: L('Claude Code'), s: L('installed stdio host'), go: 'mcp' },
    { id: 'sw', kind: 'store', icon: 'gear', t: L('Service worker'), s: L('answers POST mcp'), go: 'webmcp' },
    { id: 'page', kind: 'store', icon: 'glyph', t: L('The page'), s: L('document.modelContext tools'), go: 'webmcp' },
    { id: 'node', kind: 'store', icon: 'plug', t: L('Node host'), s: L('JSON-RPC lines on stdio'), go: 'mcp' },
    { id: 'wk', kind: 'store', icon: 'cpu', t: L('Web Worker'), s: L('CapabilityHost'), go: 'webmcp' },
    { id: 'lab', kind: 'store', icon: 'chip', t: L('Lab module'), s: L('algoglyph_lab.wasm, mcp::reply'), go: 'algoglyph' }
  ],
  edges: [
    { s: 'agent', t: 'page', kind: 'duplex', l: L('execute, result') },
    { s: 'cc', t: 'node', kind: 'duplex', l: L('tools/call') },
    { s: 'page', t: 'sw', kind: 'duplex', l: L('POST mcp') },
    { s: 'page', t: 'wk', kind: 'duplex', l: L('postMessage') },
    { s: 'wk', t: 'lab', kind: 'duplex', l: L('one MCP line') },
    { s: 'sw', t: 'lab', kind: 'duplex', l: L('one MCP line') },
    { s: 'node', t: 'lab', kind: 'duplex', l: L('same bytes') }
  ]
};

/* ------------------------------------------------------------------ terms */

TERMS.majordomus = {
  group: 'system', icon: 'crown', tags: ['majordomus', 'supervision', 'mcp', 'derivation'],
  t: L('Majordomus'), s: L('Supervision that agents cannot talk past'),
  perex: L(`The owner's supervisory layer for AI coding agents: one canonical policy in the repository, a task and its scope kept in files rather than a conversation, and a refusal to call work finished until a contract is met. Its server is the origin this paper fronts.`),
  key: [
    L(`Its stated purpose is "Your AI agents say the work is done. Majordomus makes them prove it."`),
    L(`It is two programs: a small portable shell tool for the task cycle and a Rust executable for the server, MCP, the Cockpit, the mesh and the generators.`),
    L(`Everything it serves is a projection of one capability registry, and every generated file is refused when edited by hand.`),
    L(`Two principles run through it: git is the authority, and numbers in prose are computed or forbidden.`),
    L(`It runs on the owner's machines and never invokes a model.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Majordomus is a supervisory layer for repositories that AI coding agents work in. The README states the problem it addresses in one line: "Your AI agents say the work is done. Majordomus makes them prove it." It holds one canonical policy for how AI workers operate in a repository, generates the instruction file each tool reads (<code>CLAUDE.md</code>, <code>AGENTS.md</code>, <code>GEMINI.md</code>), keeps the task, its paths and its handover in the repository, reports when two workers are about to collide, and refuses "finished" until a contract is met.</p><p>It decides; it does not do the work. An agent remains the worker, and Majordomus never invokes a model of its own.</p>`) },
    { h: L('The .ai layer'), b: L(`<p>The state Majordomus governs lives in one portable directory, <code>.ai/</code>, that can be read without the tool. <code>.ai/repo/</code> is tracked and canonical: the policy, rules, decisions (ADRs), issues, the mesh declaration and the deployment objects. <code>.ai/local/</code> belongs to one checkout and is ignored by git: the active task, session state and the server's lease.</p><p>The policy file, <code>policy.yaml</code>, is provider-neutral, and an unknown key in it is an error rather than a silently ignored setting. <code>majordomus update</code> regenerates the provider files and stamps each with the policy hash, so a hand edit is detected.</p>`) },
    { h: L('Two programs'), b: L(`<p>The shell tool, <code>bin/majordomus</code>, needs bash 3.2 or newer, git and a SHA-256 tool, so it runs on a stock macOS or Linux. It answers <code>init</code>, <code>start</code>, <code>check</code>, <code>finish</code> and the rest of the task cycle by itself.</p><p>Every command it does not know it hands to the Rust executable shipped beside it as <code>libexec/majordomus-cli</code>. That is where <code>mcp</code>, <code>serve</code>, <code>generate</code>, <code>worktree</code> and the whole mesh live. The server this paper calls the ${a('origin', 'origin')} is that executable started with <code>serve</code>.</p>`) },
    { h: L('Two principles'), b: L(`<p><strong>Git is the authority; everything else is an aid.</strong> Identity fields of a record (branch, head, the state of the working tree) are computed from git, and a record body that tries to set them is rejected.</p><p><strong>Numbers in prose are computed or forbidden.</strong> <code>doctor</code> fails on a hardcoded count in the always-loaded instruction file. This paper follows the same rule where it can: the capability counts on these pages are read from <code>docs/generated/registry.json</code> and labelled with the generation they came from.</p>`) },
    { h: L('In this design'), b: L(`<p>Three roles of Majordomus meet in the edge design. The home server runs a Majordomus server and holds every real surface: <code>/mcp</code>, <code>/api/v1</code>, <code>/ui</code> and <code>/cockpit</code>. The public slug is the same executable, declared on a deployment object and rendered by its ${a('procfile', 'generator')}. And the owner's machines cooperate through the <a href="#ch-mesh">mesh</a>, which is a separate trust domain from the public edge.</p><p>The edge therefore adds no new product; it changes where one existing executable listens and what it forwards.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Reading <code>visibility: public</code> on a web surface as an internet exposure decision. It means offered to a person, not exposed to the internet; the ${a('exposure-policy', 'exposure policy')} is the decision.</li><li>Treating the shell tool and the Rust executable as one program: a command missing from one is not missing from the product.</li><li>Quoting a count without its generation. The registry changes with every release.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>Every capability, with its MCP tool, HTTP route and command, is listed by <code>majordomus capabilities list</code>, or over MCP by <code>majordomus_capabilities</code>. <code>majordomus doctor</code> proves the manifest resolves and that nothing under <code>.ai/local/</code> is tracked.</p>`) }
  ],
  fig: 'mj-projections',
  wire: [
    { k: 'mcp', v: 'majordomus_capabilities' },
    { k: 'api', v: 'GET /api/v1/capabilities' },
    { k: 'cli', v: 'majordomus capabilities list' },
    { k: 'ui', v: '/ui' },
    { k: 'ui', v: '/cockpit' },
    { k: 'file', v: '.ai/repo/policy.yaml' }
  ],
  src: ['README.md:16', 'README.md:26-33', 'README.md:169-171', 'README.md:219-234', 'README.md:262-265', 'README.md:767-776'],
  r: ['capability-registry', 'mcp-surface', 'procfile', 'origin', 'journal']
};

TERMS['capability-registry'] = {
  group: 'system', icon: 'book', tags: ['majordomus', 'derivation', 'registry', 'mcp'],
  t: L('Capability registry'), s: L('Declare once, derive everything'),
  perex: L(`The single table of operations the Majordomus executable can perform. Each operation is declared once in Rust, and the MCP tools, HTTP routes, OpenAPI document, command line, Cockpit and reference pages are all generated from that declaration.`),
  key: [
    L(`A capability is one capability! block with a typed input, a typed output, an exposure and a handler.`),
    L(`module! groups capabilities, and compose_modules! groups modules into the registry.`),
    L(`Every call, from any transport, passes through one executor, Context::execute.`),
    L(`At generation 1.5.0 the registry holds 241 executable capabilities in 63 modules, 220 of them exposed as MCP tools.`),
    L(`majordomus generate --check refuses any committed projection that no longer matches the registry.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A capability is one operation of the Majordomus executable, such as listing the mesh peers or enrolling a machine. Each is declared exactly once, in a <code>capability!</code> block in its module's Rust file. The block names an id, a kind (query or command), a title and description, typed input and output, a stability level, its exposure (an MCP tool or resource, an HTTP method and path, a command), tags, an optional cache policy and benchmark cases, and the handler.</p><p>Nothing else declares the operation. There is no MCP tool list, router table or OpenAPI file written by hand.</p>`) },
    { h: L('How it works'), b: L(`<p>Modules compose their capabilities with <code>module!</code>, and the root composes the modules with <code>compose_modules!</code>. The result is the registry the executable builds at start.</p><p>Every call goes through one path: <code>Context::execute</code>, then <code>CapabilityExecutor::execute</code>, then the handler. The stdio session, <code>/mcp</code>, the HTTP routes, the command line and the benchmark runners convert protocols and do nothing else. That is why instrumentation, caching and, in this design, the ${a('authz-context', 'authorization decision')} apply to every transport at once.</p>`) },
    { h: L('Generation and the check'), b: L(`<p><code>majordomus generate</code> writes <code>docs/generated/</code> (the registry manifest, the capability reference, the OpenAPI document), <code>share/allow/</code>, the provider bootstraps and the site's data. <code>majordomus generate --check</code> says which of those files is stale, and CI refuses a merge or a deploy from a stale one.</p><p>Adding a capability is therefore: define the types, write the handler, add the block, run the derive. The MCP tool, the route, the Swagger entry and the reference page follow from the same run.</p>`) },
    { h: L('The counts'), b: L(`<p>Read from <code>docs/generated/registry.json</code>, whose generator line names <code>majordomus-cli 1.5.0</code>:</p><ul><li>241 executable capabilities: 195 queries and 46 commands;</li><li>63 modules, the largest being <code>mesh</code> with 37 capabilities;</li><li>220 capabilities exposed as MCP tools.</li></ul><p>A running server adds one resource capability per object of the repository's layer, so its live totals are far higher and change with every commit. Quote a count only with its generation.</p>`) },
    { h: L('In this design'), b: L(`<p>The one-executor property is what makes a public edge tractable. If REST, MCP and <code>executions.start</code> each had their own code path, each would need its own guard, and the weakest would decide. With one executor, one ${a('authz-context', 'authorization context')} can be checked once for every projection.</p><p>The same property has a cost: adding a capability adds it to every transport, so publishing must be an explicit ${a('exposure-policy', 'exposure decision')}, never a side effect of the registry growing.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Editing a generated file. <code>generate --check</code> refuses it; change the declaration and regenerate.</li><li>Taking the registry's offer as what is safe to publish. The registry says what exists; the exposure policy says what is reachable.</li><li>Comparing a live server's capability total with the executable count: the first includes one resource per repository object.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus capabilities list</code> prints every capability with its projections; <code>majordomus generate --check</code> exits non-zero naming each stale file. The counts above can be recomputed from the committed manifest with any JSON reader: count <code>capabilities</code>, group them by <code>kind</code>, and count those whose <code>exposure.mcp.tool</code> is set.</p>`) }
  ],
  fig: 'capability-registry',
  wire: [
    { k: 'mcp', v: 'majordomus_capabilities' },
    { k: 'api', v: 'GET /api/v1/capabilities' },
    { k: 'mcp', v: 'majordomus_mcp' },
    { k: 'cli', v: 'majordomus generate --check' },
    { k: 'file', v: 'docs/generated/registry.json' },
    { k: 'ui', v: '/swagger' }
  ],
  src: ['README.md:630-658', 'README.md:696-707', 'docs/CAPABILITIES.md:21-30', 'docs/CAPABILITIES.md:164-172', 'docs/generated/registry.json', 'docs/generated/capabilities.md:85', 'docs/generated/capabilities.md:195'],
  r: ['majordomus', 'mcp', 'mcp-surface', 'procfile', 'authz-context', 'exposure-policy']
};

TERMS.mcp = {
  group: 'system', icon: 'api', tags: ['mcp', 'protocol', 'json-rpc'],
  t: L('Model Context Protocol'), s: L('How agents call tools'),
  perex: L(`An open protocol through which an AI application (the host) asks a server to list and call tools and to read resources. Messages are JSON-RPC 2.0; the standard transports are stdio and Streamable HTTP.`),
  key: [
    L(`A server offers tools (operations an agent may call) and resources (content addressed by a URI).`),
    L(`Every message is a JSON-RPC 2.0 request, response or notification, opened by an initialize handshake.`),
    L(`Over stdio the client starts the server as a child process and exchanges one JSON message per line.`),
    L(`Over Streamable HTTP the client POSTs messages to one endpoint and carries an Mcp-Session-Id after initialize.`),
    L(`Tool annotations such as readOnlyHint and destructiveHint are hints for the client, not enforcement.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>The Model Context Protocol (MCP) standardises how an AI application connects to the programs that give it abilities. The application is the host; it runs one client per server it talks to. A server describes what it offers and answers calls; it does not run a model.</p><p>This paper uses two MCP servers. Majordomus serves its capability registry as MCP tools and resources, and ${a('algoglyph', 'algoglyph')} serves algorithms the same way. Both name the revision they speak; algoglyph's stdio server declares <code>2025-06-18</code>.</p>`) },
    { h: L('How it works'), b: L(`<p>A session opens with <code>initialize</code>: the client names itself and the revision it speaks, and the server answers with its own capabilities and, optionally, instructions. Then the client may call:</p><ul><li><code>tools/list</code> for each tool's name, description, input and output JSON Schemas and annotations;</li><li><code>tools/call</code> with a name and arguments, answered by content and, when the tool declares an output schema, structured content;</li><li><code>resources/list</code> and <code>resources/read</code>, which return content by URI.</li></ul><p>A failed call is either a JSON-RPC error or a tool result with <code>isError: true</code>.</p>`) },
    { h: L('The two transports'), b: L(`<p><strong>stdio</strong>: the host starts the server as a child process and writes one JSON-RPC message per line to its standard input, reading answers from its standard output. Nothing listens on a port. This is how <code>.mcp.json</code> starts Majordomus for Claude Code.</p><p><strong>Streamable HTTP</strong>: the client POSTs each message to one endpoint, such as <code>/mcp</code>. The <code>initialize</code> answer carries an <code>Mcp-Session-Id</code> that later requests repeat; <code>DELETE</code> ends the session, and a client re-initialises when an expired session is answered 404.</p>`) },
    { h: L('In this design'), b: L(`<p>An MCP endpoint is a control surface. On Majordomus it carries writing tools, such as <code>majordomus_mesh_enrol</code>, beside the reads. That is why <code>/mcp</code> lives on the ${a('origin', 'origin')} behind the ${a('gate', 'gate')}, and why the edge forwards it only after authentication.</p><p>It is also why the edge never retries a <code>tools/call</code> it sent without getting an answer: a write may already have run. The paper calls that state an ${a('unknown-outcome', 'unknown outcome')}.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Treating annotations as security. <code>readOnlyHint</code> tells a client what to expect; only the server can refuse a write.</li><li>Saying "supports MCP" without naming the revisions and transports. Sessions and cancellation differ between revisions.</li><li>Passing a client's token through to a different service the server calls.</li><li>Assuming a session id proves identity. Majordomus judges each request by where it came from, not by the session it names.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mcp --inspect</code> prints what would be served and every diagnostic. Over MCP, <code>majordomus_mcp</code> (HTTP <code>GET /api/v1/mcp</code>) describes the projection: every tool and resource and the capability it comes from.</p>`) }
  ],
  fig: 'mcp-protocol',
  wire: [
    { k: 'mcp', v: 'majordomus_mcp' },
    { k: 'api', v: 'GET /api/v1/mcp' },
    { k: 'api', v: 'POST /mcp' },
    { k: 'file', v: '.mcp.json' },
    { k: 'doc', v: 'https://modelcontextprotocol.io/specification/2025-06-18' }
  ],
  src: ['MCP specification, revision 2025-06-18 (modelcontextprotocol.io)', 'docs/MCP.md:10-16', 'docs/MCP.md:497', 'docs/MCP.md:811-821', 'docs/MCP.md:912-920', 'algoglyph/crates/algoglyph-runtime/src/mcp.rs:1-14'],
  r: ['mcp-surface', 'capability-registry', 'webmcp', 'gate', 'unknown-outcome']
};

TERMS['mcp-surface'] = {
  group: 'system', icon: 'server', tags: ['majordomus', 'mcp', 'server', 'security'],
  t: L('The Majordomus MCP surface'), s: L('One shared server per checkout'),
  perex: L(`How Majordomus serves MCP: every client in a checkout joins one shared server, elected through a lease file, which also serves HTTP, Swagger and the Cockpit. A caller from another host may read and may send signed mesh messages; everything else is refused with 403.`),
  key: [
    L(`The first process to create the lease file atomically becomes the server; later clients bridge their stdio to its /mcp route.`),
    L(`A primary checkout asks for port 8741; a linked worktree derives a stable port in 8742-9740.`),
    L(`It is not a daemon: it ends when its last client leaves, and its only file is the lease.`),
    L(`A call that was sent and never answered is reported as outcome unknown and never sent again.`),
    L(`A remote caller gets reads and signed mesh input only; any write is answered 403 before its handler runs.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p><code>majordomus mcp</code> is a process the MCP client starts. It speaks MCP on stdin and stdout and joins the repository's one shared server for this checkout. The first such process binds the HTTP projection beside its stdio session: a home page listing every surface, the documentation, <code>/swagger</code>, <code>/openapi.json</code>, every capability route under <code>/api/v1</code>, <code>/ui</code>, <code>/cockpit</code> and <code>/mcp</code>.</p><p>Claude Code, Codex and Gemini CLI all name the same launcher, <code>bin/majordomus-mcp</code>, so whichever opens the repository first becomes the server and the others attach.</p>`) },
    { h: L('How it works'), b: L(`<ul><li><strong>Election</strong>: the first process to create <code>.ai/local/state/mcp/server.json</code> atomically is the server; it binds, writes its URL into the file and logs it.</li><li><strong>Port</strong>: 8741 for a primary checkout; for a linked worktree, a port in 8742-9740 derived from the worktree's identity, the same on every start. A taken port is replaced by a free one and both are logged.</li><li><strong>Attaching</strong>: a later process reads the lease, checks the server answers for this root and bridges its stdio to <code>/mcp</code>, one HTTP request per message and a ping every 20 seconds.</li><li><strong>Lifetime</strong>: the server ends when its own client and the last peer have gone, and removes the lease.</li></ul>`) },
    { h: L('Failure and retries'), b: L(`<p>If a bridged peer's server dies, the peer elects again on its next message and carries its client's <code>initialize</code> across. It re-sends the failed message only when the server provably did not run it (no connection, 404 for a lost session, 409 for a lost lease) or when the message is idempotent.</p><p>A <code>tools/call</code> that was sent and never answered is not sent again: the client gets JSON-RPC error -32603 saying <code>outcome unknown</code>, so a writing tool never runs twice. Messages are bounded at 1 MiB on either transport.</p>`) },
    { h: L('Callers from another host'), b: L(`<p>The surface has no accounts or tokens, so a request is judged by where it came from. From an address that is not loopback, a capability runs only when its effect is <code>read</code> or when its input is a signed mesh message the handler verifies against the trust policy: <code>link.hello</code>, <code>link.sync</code> and <code>register</code>. Every other route and every writing tool answers HTTP 403 before the handler runs. The decision is per request; a session id is a name, not a proof.</p><p>To write from another machine, the documented path is an SSH tunnel (<code>ssh -L 8741:127.0.0.1:8741</code>), whose requests arrive from loopback. A loopback request that names another host is refused, which blocks DNS rebinding.</p>`) },
    { h: L('The peers board'), b: L(`<p>Every session is a peer, named from the client's <code>initialize</code> (<code>claude-code</code>, <code>codex</code>, <code>gemini-cli</code>) and numbered <code>p1</code>, <code>p2</code> in attachment order. A worker announces its intent and paths with <code>majordomus_announce</code>; <code>majordomus_peers</code> gathers the boards of every checkout of the repository. A peer id is a position on one board and is reused after a reconnect, so it is never an identity.</p><p>On a mesh-enabled repository each announcement also travels to other machines as an advisory claim in the ${a('journal', 'journal')}.</p>`) },
    { h: L('In this design'), b: L(`<p>The remote-caller rule is the reason the hosted deployment was exposed: a server bound to <code>0.0.0.0</code> on the public internet handed every caller the read surface. The fail-closed ${a('gate', 'gate')} (I5155) changes the rule for remote callers to "no valid token, nothing but health and signed mesh routes". The edge then forwards to the origin's loopback-equivalent surface only what that gate admits.</p>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus serve status</code> (MCP <code>majordomus_server</code>, <code>GET /api/v1/server</code>) reports the desired and bound address and port. <code>majordomus runtimes --host</code> lists every runtime on the machine from their leases. The log line <code>shared server listening on http://127.0.0.1:8741</code> names every surface the moment the server is up.</p>`) }
  ],
  fig: 'mcp-remote',
  wire: [
    { k: 'mcp', v: 'majordomus_server' },
    { k: 'api', v: 'GET /api/v1/server' },
    { k: 'mcp', v: 'majordomus_peers' },
    { k: 'mcp', v: 'majordomus_announce' },
    { k: 'ui', v: '/swagger' },
    { k: 'api', v: 'GET /openapi.json' },
    { k: 'file', v: '.ai/local/state/mcp/server.json' }
  ],
  src: ['docs/MCP.md:10-36', 'docs/MCP.md:42-58', 'docs/MCP.md:437-454', 'docs/MCP.md:485-497', 'docs/MCP.md:596-612', 'docs/MESH.md:698-705', 'ADR 0003'],
  r: ['mcp', 'capability-registry', 'gate', 'unknown-outcome', 'exposure', 'enrolment']
};

TERMS.discovery = {
  group: 'system', icon: 'radar', tags: ['mesh', 'discovery', 'identity', 'security'],
  t: L('Discovery'), s: L('Awareness, not authority'),
  perex: L(`How Majordomus runtimes of one repository learn that others exist: from multicast, hubs, seeds and tailnet peers. Its governing sentence is "Discovery creates awareness, not authority": a runtime that is found is listed, and nothing more.`),
  key: [
    L(`Every source produces candidates; none of them admits a peer.`),
    L(`Every envelope passes one verification path: size, shape, version, bounds, staleness, signature, own-runtime skip, then the trust policy.`),
    L(`Envelopes are at most 1200 bytes, signed, and carry no secret, path or repository content.`),
    L(`The registry is bounded: 256 nodes, presence decays after 60 s, records expire after 15 min.`),
    L(`A poisoned rendezvous can withhold nodes but cannot invent one, because every envelope carries its own signature.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Discovery is the first of three steps by which machines start to cooperate: they are found, then trusted, then linked. ADR 0050 sets its rule: providers observe and one manager decides. A provider hears bytes and passes them up; it parses nothing and holds no peers. The manager owns the one verification path and the one registry, keyed by node and runtime.</p><p>Identity is a key, not an address. A node is an Ed25519 key pair; a hostname, IP address, port or PID is an attribute that may change.</p>`) },
    { h: L('How it works'), b: L(`<p>Every datagram heard, and every answer from a rendezvous, passes the same checks in order: size, shape, version, bounds, staleness and signature, then a skip of its own runtime, then the trust policy. The parser refuses before it trusts and is property-tested never to panic on any input.</p><p>An envelope carries public facts only: the key, runtime, instance, endpoints, transports, repository identities and version. The repository identity is a digest of its root commits, so two clones of one repository match and an unrelated one does not.</p>`) },
    { h: L('The sources'), b: L(`<ul><li>${a('multicast', 'Multicast')} on the local segment, the preferred source.</li><li>Broadcast, a declared fallback, off by default and disabled in this repository.</li><li>Rendezvous: every Majordomus server answers <code>mesh.register</code>, so any declared ${a('mesh-hub', 'hub')} hands back the envelopes it holds.</li><li>Seeds: endpoints dialed directly; this repository declares none.</li><li>The ${a('tailnet', 'tailnet')}: a provider reads <code>tailscale status --json</code> every 60 s and asks each online peer on 8791 and 8741.</li></ul>`) },
    { h: L('The registry'), b: L(`<p>One registry deduplicates by node id across sources: a node heard on multicast and returned by a hub is one record with two sightings. It holds at most 256 nodes, never evicts a trusted record for space, protects against replay per instance, lets presence decay after 60 seconds and expires a record after 15 minutes. It is in memory and gone with the process.</p><p>The command line, HTTP, MCP and the Cockpit are projections of the registry and hold nothing of their own.</p>`) },
    { h: L('In this design'), b: L(`<p>The edge design borrows the principle, not the mechanism. Being found on a network does not make the edge a trusted peer, and a surface the registry discovers is not thereby published: the ${a('exposure-policy', 'exposure policy')} decides. Conversely, the edge does not need discovery at all; it is configured with one declared origin.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Turning automatic discovery into automatic permission. A found node under <code>deny_unknown</code> is listed and trusted for nothing.</li><li>Treating an address as identity. A DHCP lease moves; a key does not.</li><li>Reading "no nodes" as "no peers". Multicast does not cross the router or the tailnet; check the hubs and the tailnet provider.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mesh status</code> lists the providers, their tallies and the refusals by reason (<code>signature</code>, <code>version</code>, ...); <code>majordomus mesh nodes</code> lists one row per node and runtime. A rising <code>signature</code> count points at a broken or hostile sender.</p>`) }
  ],
  fig: 'mesh-discovery',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh' },
    { k: 'api', v: 'GET /api/v1/mesh' },
    { k: 'mcp', v: 'majordomus_mesh_nodes' },
    { k: 'api', v: 'GET /api/v1/mesh/nodes' },
    { k: 'cli', v: 'majordomus mesh status' }
  ],
  src: ['docs/MESH.md:13', 'docs/MESH.md:137-157', 'ADR 0050:44-92', 'docs/MESH.md:1424-1430', '.ai/repo/mesh/majordomus.yaml:65-74'],
  r: ['multicast', 'mesh-hub', 'trust-list', 'tailnet', 'exposure-policy', 'service-mesh']
};

TERMS.multicast = {
  group: 'system', icon: 'radar', tags: ['mesh', 'discovery', 'udp', 'lan'],
  t: L('Multicast discovery'), s: L('One group, one segment'),
  perex: L(`The preferred discovery source: every runtime sends a signed envelope to the UDP group 239.255.77.77, port 7741, every 15 seconds, with a TTL of 1. It finds runtimes on the same machine and the same LAN segment, and nothing beyond.`),
  key: [
    L(`Group 239.255.77.77, port 7741, TTL 1, interval 15 s, as committed in the mesh declaration.`),
    L(`Each envelope is signed and at most 1200 bytes.`),
    L(`Sockets bind with SO_REUSEADDR and SO_REUSEPORT, so every runtime on one machine hears the group.`),
    L(`TTL 1 keeps it on one segment; it does not cross a router or the tailnet.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>IP multicast sends one datagram to a group address, and the network delivers a copy to every host that has joined the group. Addresses in 239.0.0.0/8 are administratively scoped, meant for use inside one organisation. Majordomus uses the group 239.255.77.77 on UDP port 7741 as a shared notice board for runtimes of the same repository.</p>`) },
    { h: L('How it works'), b: L(`<p>Every 15 seconds each runtime sends its signed envelope to the group. Every runtime that receives one passes it through the ${a('discovery', 'verification path')} and, if it survives, records or refreshes the sender in its registry.</p><p>The sockets are bound with <code>SO_REUSEADDR</code> and <code>SO_REUSEPORT</code>, so several runtimes on one machine (the primary checkout and each linked worktree) can all bind port 7741 and all hear the group. A server bound to <code>0.0.0.0</code> advertises its interfaces' addresses; one bound to loopback advertises an address no other machine can dial.</p>`) },
    { h: L('Why it stays on one segment'), b: L(`<p>The TTL of 1 means the first router discards the datagram, which is the point: the mesh is not meant to announce itself beyond the local network. Two further limits apply in practice. The tailnet carries unicast traffic between its peers and does not route this multicast, and the macOS firewall drops it inbound unless the executable is admitted.</p><p>So multicast finds the worktrees of one machine and the machines on one LAN. Everything else is found through ${a('mesh-hub', 'hubs')} and the ${a('tailnet', 'tailnet')} provider.</p>`) },
    { h: L('In this design'), b: L(`<p>The edge runs on a PaaS slug, on a network the owner does not control, so it never hears or sends this group. That is intended: an edge that announced itself on the platform's network, or listened for announcements there, would widen the surface the design tries to shrink.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Expecting multicast to find a machine on another segment or across the tailnet.</li><li>A runtime on loopback: it is heard but cannot be dialed back.</li><li>A firewall that admits the installed release but not a build under a worktree's <code>target/</code>: that build is heard only outbound.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mesh doctor</code> runs its <code>udp</code>, <code>multicast</code> and <code>firewall</code> checks and exits 10 when one fails, naming the remedy. The group, port, TTL and interval are read from <code>.ai/repo/mesh/majordomus.yaml</code>.</p>`) }
  ],
  fig: 'multicast',
  wire: [
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml' },
    { k: 'mcp', v: 'majordomus_mesh_doctor' },
    { k: 'api', v: 'GET /api/v1/mesh/doctor' },
    { k: 'cli', v: 'majordomus mesh doctor' },
    { k: 'mcp', v: 'majordomus_mesh_firewall' }
  ],
  src: ['.ai/repo/mesh/majordomus.yaml:65-70', 'docs/MESH.md:139-144', 'docs/MESH.md:171-178', 'docs/MESH.md:942', 'docs/MESH.md:961-962', 'docs/MESH.md:36-41', 'RFC 2365 (administratively scoped IP multicast)'],
  r: ['discovery', 'mesh-hub', 'tailnet', 'nat']
};

TERMS['mesh-hub'] = {
  group: 'system', icon: 'hub', tags: ['mesh', 'discovery', 'operations', 'home-lab'],
  t: L('Mesh hub'), s: L('An always-on meeting point'),
  perex: L(`A Majordomus server that runs with nobody working, on port 8791, so that machines on different segments can find each other through it. The repository declares hubs on jetson, lundra, rpi4 and the owner's two MacBook Pros, each installed and updated as a service.`),
  key: [
    L(`Every Majordomus server is a rendezvous: mesh.register verifies a signed envelope and answers with the envelopes it holds.`),
    L(`Declared hubs: jetson and lundra by LAN and tailnet address, rpi4 and two MacBook Pros by tailnet address, all on port 8791, asked every 30 s.`),
    L(`A hub that does not answer is asked less often, the interval doubling per failure up to eight times, and delays nothing else.`),
    L(`majordomus mesh hub install writes the launchd or systemd units; an hourly agent follows the release.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A session's server ends when its last client leaves, so a machine is reachable on the mesh only while someone works on it. A hub is a server started with <code>serve --host 0.0.0.0 --port 8791 --idle 0</code> in a dedicated checkout, kept running by the host's service manager. Machines that cannot hear each other's ${a('multicast', 'multicast')} register with it and learn about each other.</p><p>A hub is a meeting point, not an authority. It hands out signed envelopes; each receiver verifies them and applies its own trust list.</p>`) },
    { h: L('How it works'), b: L(`<p>Every server registers with every declared hub it can reach, one thread per hub with a 5-second bound per request. <code>mesh.register</code> accepts a signed envelope, verifies it exactly as a datagram, and answers with the envelopes it holds. Each of those carries its own signature, so a poisoned hub can withhold nodes but cannot invent one.</p><p>A hub that does not answer is asked less and less often: the 30-second interval doubles per failure, up to eight times. A server whose every hub is unreachable still starts, discovers and links over multicast exactly as one with none.</p>`) },
    { h: L('The declared hubs'), b: L(`<ul><li>${a('jetson', 'jetson')}: LAN 192.168.100.30 and its tailnet address.</li><li>${a('lundra', 'lundra')}: LAN 192.168.100.10 and its tailnet address.</li><li>${a('rpi4', 'rpi4')} and the owner's two MacBook Pros: tailnet address only, because their LAN addresses are DHCP leases that move.</li><li>The ${a('hosted-hub', 'hosted hub')} on Gigalixir, over HTTPS, now scaled to zero.</li></ul><p>All private hubs listen on port 8791 and are asked every 30 seconds.</p>`) },
    { h: L('Operating it'), b: L(`<p>A hub is written by <code>majordomus mesh hub install</code>, never by hand: a launchd agent on macOS (<code>RunAtLoad</code>, <code>KeepAlive</code>) or a systemd user unit on Linux (<code>Restart=always</code>). Install refuses a checkout on a branch, a machine the declaration does not name as a hub, and an executable that is not the installer's launcher.</p><p>Every hour an update agent runs <code>mesh hub update --apply</code>: it installs a newer release with provenance verified, restarts the hub onto it, and puts the previous release back if the hub does not answer with the new version within 90 seconds.</p>`) },
    { h: L('In this design'), b: L(`<p>The ${a('mothership', 'mothership')}, proton, is meant to be such a meeting point, one that needs no interactive session. It has a node identity, but its key is not yet on the trunk's list: the pull request that adds it (#3628) is open. The public edge is a different thing: it forwards authenticated HTTP to one origin and is not listed as a hub. Signed mesh routes may pass the ${a('gate', 'gate')} because the signature is their authentication, not because the edge trusts them.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Hand-written units. Before 2026-11-28 they drifted: one pointed at a deleted checkout and the hub was dead for eleven days.</li><li>A host firewall that drops port 8791, which makes a hub nobody can register with.</li><li>On Linux, a user unit without lingering starts at login, not at boot.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mesh hub</code> reads the units, the service state and <code>~/.local/state/majordomus/hub-update.json</code>, and exits 10 when no update has run within two hours or the hub serves an older release than is published.</p>`) }
  ],
  fig: 'mesh-hub',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_hub' },
    { k: 'api', v: 'GET /api/v1/mesh/hub' },
    { k: 'cli', v: 'majordomus mesh hub install' },
    { k: 'mcp', v: 'majordomus_mesh_register' },
    { k: 'api', v: 'POST /api/v1/mesh/register' }
  ],
  src: ['.ai/repo/mesh/majordomus.yaml:73-89', 'docs/MESH.md:957-968', 'docs/MESH.md:996-1075', 'ADR 0050:85-92', 'ADR 0199', 'docs/MESH.md:1080-1085', 'PR #3628'],
  r: ['discovery', 'hosted-hub', 'mothership', 'lundra', 'jetson', 'rpi4']
};

TERMS['hosted-hub'] = {
  group: 'system', icon: 'cloud', tags: ['mesh', 'deployment', 'security', 'incident'],
  t: L('The hosted hub'), s: L('A public rendezvous, now stopped'),
  perex: L(`A Majordomus server on Gigalixir that served as the one public mesh hub, reached only over TLS, with its node key held as a platform secret. On 2026-12-12 the provider scaled it to zero after unauthenticated internet callers read its surface; it is the slug this paper turns into an edge.`),
  key: [
    L(`ADR 0220 made it a rendezvous only over TLS, with the key held as a secret and the mesh readable only by trusted callers.`),
    L(`The seed is read from the platform variable MAJORDOMUS_MESH_NODE_SEED; the value never appears in the tree, a log or an answer.`),
    L(`--advertise makes it announce its public URL instead of internal pod addresses.`),
    L(`It was optional by design: a node that cannot reach it backs off and keeps every other path.`),
    L(`Since 2026-12-12 it runs zero replicas, and a pull request to revoke its key is open.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Two of the owner's machines with no network path between them can still meet through a server both can reach. ADR 0220 (accepted) made the Gigalixir deployment of Majordomus that server: <code>https://prismatic-majordomus.gigalixirapp.com</code>, on the free tier, listed in the mesh declaration as the one public hub.</p><p>It was declared optional and never a dependency: one instance on a platform that can restart it.</p>`) },
    { h: L('How it works'), b: L(`<ul><li><strong>TLS first.</strong> An <code>https://</code> endpoint is reached over TLS with the certificate verified against compiled-in Mozilla roots; an <code>http://</code> endpoint with a public address is refused before connecting.</li><li><strong>The key is a secret.</strong> A dyno has no disk that outlives a boot, so <code>serve --node-seed-env MAJORDOMUS_MESH_NODE_SEED</code> derives the key from a seed in that variable and keeps one node id across boots. With the variable missing or malformed the mesh stays off.</li><li><strong>It says where it is.</strong> <code>--advertise</code> announces the public URL, not internal addresses.</li><li><strong>The mesh is read by the trusted.</strong> Mesh reads answer a remote caller only with a request signed by a listed key.</li></ul>`) },
    { h: L('The exposure'), b: L(`<p>Decision 4 of ADR 0220 protected the mesh reads, but the rest of the read surface stayed open to any caller, as ADR 0126 allows beyond loopback, and the Procfile started <code>serve --host 0.0.0.0</code> with no authentication. On 2026-12-12 Gigalixir reported unauthenticated requests from the internet, including crawlers, reaching <code>/mcp</code>, <code>/api/v1/*</code>, <code>/ui</code> and <code>/cockpit</code> with successful responses, and scaled the application to zero replicas. The paper treats this as ${a('exposure', 'the exposure')}.</p>`) },
    { h: L('What followed'), b: L(`<p>The incident record names the response: revoke the hub's key from <code>trust.allow</code> (pull request #3619), and add a fail-closed rule that a caller from another host without a valid token reaches nothing but health and signed mesh routes (I5155, pull request #3621). As of 2026-12-13 both pull requests are open, so the trunk's declaration still lists the hub's key and <code>docs/MESH.md</code> still describes the hub as live. The record says the application is not to be scaled up before the gate is verified from another host.</p>`) },
    { h: L('In this design'), b: L(`<p>The same slug is the candidate ${a('edge', 'edge')}. The lesson carried over is direct: a public process must authenticate before it forwards or answers, and the slug must hold nothing worth stealing. In the new role it would not be a mesh hub at all; the private mesh keeps its own paths through the home hubs and the ${a('tailnet', 'tailnet')}.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Scaling the application up because "hosting exists" before the gate is on the trunk, deployed and verified.</li><li>Treating a leaked seed as anything but a key compromise. Rotation is a new seed, a new listed key, and the old one removed.</li><li>Reading the documentation of the hub as its current state.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The Procfile line that started it is generated: <code>deploy/gigalixir/Procfile</code> passes <code>--advertise</code> and <code>--node-seed-env</code> from the deployment object. <code>majordomus_deployments_observed</code> reports what each deployment was last seen serving.</p>`) }
  ],
  fig: 'hosted-hub',
  wire: [
    { k: 'file', v: 'deploy/gigalixir/Procfile' },
    { k: 'file', v: '.ai/repo/deployments/majordomus.yaml' },
    { k: 'mcp', v: 'majordomus_deployments_observed' },
    { k: 'api', v: 'GET /api/v1/deployments/observed' },
    { k: 'none', v: L('Not serving: the application has run zero replicas since 2026-12-12.') }
  ],
  src: ['ADR 0220:32-110', 'docs/MESH.md:112-117', 'docs/MESH.md:174-178', 'docs/MESH.md:281-296', 'docs/MESH.md:970-978', 'deploy/gigalixir/Procfile:7', 'commit c5fac20cb6be: .ai/repo/knowledge/curated/the-hosted-hub-was-exposed-and-its-key-revoked.md', 'PR #3619', 'PR #3621'],
  r: ['mesh-hub', 'exposure', 'gate', 'edge', 'slug', 'trust-list']
};

TERMS['trust-list'] = {
  group: 'system', icon: 'key', tags: ['mesh', 'identity', 'security', 'trust'],
  t: L('Trust list'), s: L('Who may link, declared in git'),
  perex: L(`The list of Ed25519 public keys a repository's mesh trusts, committed in its mesh declaration under deny_unknown. A key that is not listed is observed and trusted for nothing, and a machine whose own key is unlisted keeps its mesh closed.`),
  key: [
    L(`The policy is deny_unknown: a valid unknown key is recorded, listed and refused at the handshake.`),
    L(`The trunk's declaration lists seven keys: six of the owner's machines and the hosted hub.`),
    L(`A working tree may narrow trust and never widen it; tofu is honoured only from the trunk, and CI refuses a committed tofu.`),
    L(`A key withdrawn from the list loses its links when the server reads the change, with no restart.`),
    L(`A machine whose own key is unlisted binds no multicast socket, registers with no hub and opens no link.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>The <code>trust</code> section of <code>.ai/repo/mesh/majordomus.yaml</code> names a policy and, under <code>allow</code>, a list of public keys, each with a comment naming the machine. Three policies exist: <code>deny_unknown</code> (the default), <code>allowlist</code> (the same plus the list) and <code>tofu</code> (trust on first use, a development convenience that every listing names as such).</p><p>This repository uses <code>deny_unknown</code> with seven keys: two MacBook Pros, the iMac, jetson, lundra, rpi4 and the hosted hub. This paper gives the count only, never a key or fingerprint.</p>`) },
    { h: L('How it works'), b: L(`<p>Trust is a precondition of a link, not a link. A key in the list may complete the ${a('journal', 'handshake')}; an unknown key is observed, listed and refused <code>untrusted</code> if it dials. A node id reappearing under a different key is rejected under every policy.</p><p>The list is read with every new generation of the repository. A key withdrawn from it loses its links at once and its next hello is refused, with no restart. The machine's own key is trusted as itself, which is what lets two worktrees of one machine link.</p>`) },
    { h: L('Which copy is obeyed'), b: L(`<p>When the trunk holds a committed copy of the declaration, a checkout obeys its working tree's copy with every widening removed: the mesh is on only if the trunk's is, the policy is no looser, and every key, endpoint and seed must also be in the trunk's copy. A contributor's branch checked out for review therefore cannot make the reviewer's runtime trust the author's key.</p><p><code>mesh doctor</code> fails its <code>trust-root</code> check naming each ignored line, and <code>scripts/ci/mesh-check</code> refuses a committed <code>tofu</code>.</p>`) },
    { h: L('A closed mesh'), b: L(`<p>Under <code>deny_unknown</code>, a machine whose own key is not in the list keeps the mesh closed: no multicast socket, no hub registration, no seed dialed, no link. Without that rule, a contributor's clone of a public repository would announce itself and dial every endpoint the repository commits, while every peer refused it.</p><p><code>mesh status</code> gives the reason with the key to list, and the session briefing says <code>Mesh: CLOSED</code>. Listing the key and committing it opens the mesh with no restart.</p>`) },
    { h: L('In this design'), b: L(`<p>The edge is not on the list and does not need to be. It forwards HTTP; it does not link, claim or publish. Even if it were found on a network, ${a('discovery', 'discovery')} would only list it. The hosted hub's key is the cautionary case: a key held on a public platform is a key whose compromise is a mesh compromise, which is why its revocation is the first act of the incident response.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Editing the list on a branch and expecting it to take effect. Only the trunk widens trust.</li><li>A <code>tofu</code> policy on a shared network: every key on the segment that knows the repository identity can link.</li><li>Printing keys in documents. A key is public, but this paper names none, by house rule.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mesh identity</code> prints this machine's key for the list. <code>majordomus mesh doctor</code> fails its <code>trust</code> check with the key and the remedy when it is unlisted, and its <code>runtime</code> check reads <code>closed</code>.</p>`) }
  ],
  fig: 'trust-list',
  wire: [
    { k: 'file', v: '.ai/repo/mesh/majordomus.yaml' },
    { k: 'mcp', v: 'majordomus_mesh_identity' },
    { k: 'api', v: 'GET /api/v1/mesh/identity' },
    { k: 'cli', v: 'majordomus mesh identity' },
    { k: 'mcp', v: 'majordomus_mesh_doctor' }
  ],
  src: ['.ai/repo/mesh/majordomus.yaml:90-106', 'docs/MESH.md:180-230', 'docs/MESH.md:949-955', 'ADR 0050:44-77'],
  r: ['discovery', 'enrolment', 'journal', 'hosted-hub', 'acl']
};

TERMS.enrolment = {
  group: 'system', icon: 'door', tags: ['mesh', 'identity', 'operations', 'trust'],
  t: L('Enrolment'), s: L('A machine joins the mesh'),
  perex: L(`The one step that joins a machine to a repository's mesh: majordomus mesh enrol lists the machine's public key in the trust list, and the change is committed on the trunk. On an enrolled machine every server a session starts binds all interfaces, so peers can dial it.`),
  key: [
    L(`mesh enrol creates the node identity if needed, adds its key to trust.allow and refuses an edit that would not parse back.`),
    L(`A machine is enrolled when the trunk commits an enabled declaration that lists its existing key.`),
    L(`An enrolled machine's servers bind 0.0.0.0 when no flag or variable names an interface.`),
    L(`MAJORDOMUS_HTTP_HOST=127.0.0.1 keeps an enrolled machine on loopback.`),
    L(`ADR 0234, which introduced this, is still marked proposed although the documentation describes it as in force.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Enrolment is the act by which a repository says "this machine is one of ours". It names a machine by its key, not by its address or its clone. Running <code>majordomus mesh enrol</code> on the machine adds the public key to <code>trust.allow</code> under a comment naming the machine, creating the node identity first when there is none. It is idempotent: a listed key changes nothing. The comments and other lines stay as they were.</p><p>Then the file is committed. Until it reaches the trunk, nothing opens.</p>`) },
    { h: L('What "enrolled" means'), b: L(`<p>ADR 0234 defines it precisely. A machine is enrolled when all of these hold:</p><ul><li>the trunk holds a committed copy of the mesh declaration;</li><li>the declaration in force (the working tree's, narrowed to the trunk's) is enabled;</li><li>this machine's identity file already exists;</li><li>its public key is listed literally in <code>trust.allow</code>. A <code>tofu</code> policy enrols nobody.</li></ul>`) },
    { h: L('Binding all interfaces'), b: L(`<p>Before ADR 0234, a session's server bound loopback and advertised <code>127.0.0.1</code>, which nobody could dial. On 2026-11-22 the four machines of the fleet were linked only because a person had started a hub by hand on each one.</p><p>Now, on an enrolled machine, a server that no flag and no <code>MAJORDOMUS_HTTP_HOST</code> places binds <code>0.0.0.0</code>, in the primary checkout and in linked worktrees alike, and logs which key and declaration made it do so. A machine nobody listed stays on loopback.</p>`) },
    { h: L('The opt-out'), b: L(`<p><code>MAJORDOMUS_HTTP_HOST=127.0.0.1</code> keeps an enrolled machine on loopback, and an explicit <code>--host</code> still binds where it says. The variable belongs to the machine and nothing tracked can set it. The earlier rule "no tracked file can move the bind" became "no tracked file alone can move it": the file lists keys, and only the machine holding a listed private key answers yes.</p>`) },
    { h: L('In this design'), b: L(`<p>Binding <code>0.0.0.0</code> on the home LAN puts the read surface in reach of every host on that LAN, unencrypted; ADR 0234 accepts that for enrolled machines on the owner's networks. It must never be confused with publication. The edge reaches the ${a('origin', 'origin')} over the ${a('tailnet', 'tailnet')}, and the public flip waits on the ${a('gate', 'gate')}, not on enrolment.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Enrolling on a branch and waiting for it to work. The trunk's copy decides.</li><li>A macOS firewall that does not admit the executable: the server binds every interface but can only dial out. <code>sudo majordomus mesh firewall apply</code> admits the installed releases.</li><li>Relying on the record status: ADR 0234 still says <code>proposed</code> while <code>docs/MESH.md</code> and <code>docs/MCP.md</code> describe it as how the product works.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus serve status</code> reports the resolved bind as <code>desired.host</code>. <code>majordomus mesh doctor</code> passes its <code>trust</code> check once the key is listed and names the remedy until then.</p>`) }
  ],
  fig: 'enrolment',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_enrol' },
    { k: 'api', v: 'POST /api/v1/mesh/enrol' },
    { k: 'cli', v: 'majordomus mesh enrol' },
    { k: 'mcp', v: 'majordomus_server' },
    { k: 'cli', v: 'sudo majordomus mesh firewall apply' }
  ],
  src: ['ADR 0234:30-95', 'docs/MESH.md:18-50', 'docs/MCP.md:361-430', 'docs/generated/modules/mesh.md:202-216', 'docs/MESH.md:908-925'],
  r: ['trust-list', 'mcp-surface', 'discovery', 'mesh-hub', 'tailnet']
};

TERMS.journal = {
  group: 'system', icon: 'book', tags: ['mesh', 'replication', 'cooperation', 'protocol'],
  t: L('The mesh journal'), s: L('Signed events, replicated by marks'),
  perex: L(`The replicated log through which linked runtimes cooperate: every session, claim, handover and review is a signed event, and every runtime folds the same events into the same state. Links are admitted by a 14-check handshake, and replication compares marks instead of flooding.`),
  key: [
    L(`A link is admitted only by a signed hello and welcome that pass fourteen ordered checks.`),
    L(`Events are signed by their origin's key; a relay can withhold an event but cannot forge or alter one.`),
    L(`Delivery is at-least-once and application is idempotent; exactly-once is not promised.`),
    L(`Each sync round exchanges marks and only the events the other side lacks, in both directions.`),
    L(`Only session metadata, claims, handovers, reviews and a few typed records travel; source code never does.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>Once two runtimes trust each other, they cooperate through one journal of signed events. The event kinds are <code>session_opened</code>, <code>session_closed</code>, <code>claim_acquired</code>, <code>claim_released</code>, <code>handover_published</code>, <code>handover_consumed</code>, <code>review_requested</code>, <code>review_answered</code>, <code>review_withdrawn</code>, <code>session_beat</code>, <code>build_cache_offered</code>, <code>build_cache_withdrawn</code> and <code>record_written</code>.</p><p>Each event carries its stream, a dense sequence number, a Lamport stamp, the repository identity, the origin's key, a body and an Ed25519 signature over all of it.</p>`) },
    { h: L('The handshake'), b: L(`<p>A dialer posts a signed hello to <code>POST /api/v1/mesh/link/hello</code>. The answerer checks, in a fixed order, that cooperation is running, the message is within 900 KiB, it is well formed, the signature verifies, the timestamp is within 300 seconds, the nonce is well formed, the protocol ranges meet, it is not a self-link, it is addressed to this runtime, the repository matches, the key is trusted, the hello is not older than the live link, the nonce is new, and the peer table has room.</p><p>The replay checks come after trust, so a stranger cannot fill the nonce cache.</p>`) },
    { h: L('Replication by marks'), b: L(`<p>A sync request carries the dialer's marks (for each stream, the highest sequence it holds and its beat) and the events the answerer lacks; the answer does the same the other way. One round replicates both ways, and once marks agree, rounds carry no events. A runtime joining late gets exactly what its marks lack.</p><p>Within a stream events apply in sequence order; across streams the fold orders by Lamport stamp, stream and sequence, so arrival order never changes the state. Every runtime with the same events computes the same digest.</p>`) },
    { h: L('What it guarantees'), b: L(`<ul><li>Authenticity end to end: a consumer verifies the origin's key, so a relay can withhold but not forge.</li><li>At-least-once delivery with idempotent application.</li><li>Bounds: 48 KiB per event, 32 KiB per handover body, 1 to 64 paths per claim.</li></ul><p>Not guaranteed: exactly-once delivery, strong consistency or linearisable claims, confidentiality on the wire, operation across a WAN or through NAT. A claim is admission on one runtime plus a deterministic winner when two meet, not a lock across machines.</p>`) },
    { h: L('In this design'), b: L(`<p>The journal is the reason signed mesh routes may pass the ${a('gate', 'gate')} without a bearer token: a hello or sync is authenticated by its signature and checked against the trust list before anything else. The edge never becomes a party to the journal. It holds no key and folds no events, so a captured edge cannot claim, publish or answer a review.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Treating a claim as a lock. A partition lets both sides claim; the conflict is named after healing.</li><li>Reading <code>mesh state</code> digests across runtimes at different compaction points; compare live claims instead.</li><li>Assuming the link is encrypted. Only an <code>https://</code> hub is; links to advertised addresses are cleartext and kept to private networks and the tailnet.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus mesh peers</code> lists machines, runtimes, sessions and each link's state; <code>majordomus mesh events</code> pages the journal; <code>majordomus mesh state</code> prints the folded counts and the digest. <code>majordomus monitor --follow</code> shows sessions, claims, handovers and reviews from every machine in one stream.</p>`) }
  ],
  fig: 'mesh-journal',
  wire: [
    { k: 'mcp', v: 'majordomus_mesh_peers' },
    { k: 'api', v: 'GET /api/v1/mesh/peers' },
    { k: 'mcp', v: 'majordomus_mesh_events' },
    { k: 'api', v: 'GET /api/v1/mesh/events' },
    { k: 'mcp', v: 'majordomus_mesh_state' },
    { k: 'api', v: 'POST /api/v1/mesh/link/hello' },
    { k: 'api', v: 'POST /api/v1/mesh/link/sync' },
    { k: 'ui', v: '/cockpit/mesh' }
  ],
  src: ['docs/MESH.md:232-279', 'docs/MESH.md:281-296', 'docs/MESH.md:378-421', 'docs/MESH.md:1504-1513', 'README.md:438-449', 'ADR 0067'],
  r: ['trust-list', 'discovery', 'mesh-hub', 'gate', 'service-mesh']
};

TERMS.procfile = {
  group: 'system', icon: 'gear', tags: ['deployment', 'majordomus', 'derivation', 'evidence'],
  t: L('The generator'), s: L('One object renders the slug'),
  perex: L(`The deployment object .ai/repo/deployments/majordomus.yaml is the only description of the slug. majordomus generate renders it into the Gigalixir Procfile, the buildpack hooks and the Dockerfile, and generate --check refuses a hand edit to any of them.`),
  key: [
    L(`One declaration, several rendered files: deploy/gigalixir/Procfile, the compile, detect and release hooks, and deploy/Dockerfile.`),
    L(`Each rendered file opens with a banner naming its source and the command that regenerates it.`),
    L(`generate --check compares the committed files with a fresh render and fails on any difference.`),
    L(`A clean check proves the files match the declaration; it does not prove the declaration or the running deployment is right.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>A deployment object is a typed YAML record (<code>schema: deployment/v1</code>) that describes how this repository's executable is built and served: the package and binary, the build inputs, the listen block, the provider and its URL. For the Gigalixir application it is <code>.ai/repo/deployments/majordomus.yaml</code>.</p><p>The generator, <code>majordomus generate deployment</code>, is the only writer of the files the platform reads.</p>`) },
    { h: L('How it works'), b: L(`<p>The generator renders three kinds of file from the one object:</p><ul><li><code>deploy/gigalixir/Procfile</code>, whose <code>web</code> line starts <code>majordomus serve</code> on the platform's <code>PORT</code>, with <code>--advertise</code> and <code>--node-seed-env</code> taken from the object;</li><li>the inline buildpack's hooks under <code>deploy/gigalixir/bin/</code>: <code>compile</code>, <code>detect</code> and <code>release</code>;</li><li><code>deploy/Dockerfile</code>, which builds the GHCR container image.</li></ul><p>What is pushed to the platform is assembled from the object's build inputs at one commit, never the whole repository.</p>`) },
    { h: L('The check'), b: L(`<p><code>majordomus generate --check</code> renders again in memory and compares byte for byte with what is committed. A hand edit, or a change to the object without regenerating, fails the check, and CI refuses the merge or deploy. The rendered files say so in their banner: "Do not edit: <code>majordomus generate --check</code> refuses a hand edit."</p>`) },
    { h: L('In this design'), b: L(`<p>The edge is to be declared on the same object: an <code>edge:</code> block naming the overlay bootstrap and the <code>serve --edge</code> flags (I5172). Without that block the rendered files stay byte-identical to today's, which is the test that adding the feature changes nothing for a deployment that does not use it.</p><p>This also answers who may change the public surface: only a reviewed commit to the object, not a hand edit on the platform.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Taking a clean <code>generate --check</code> as proof of a correct deployment. It proves consistency, not correctness.</li><li>Reading fields the generator ignores as running settings. The object itself says <code>region</code>, <code>machines</code> and <code>resources</code> are required by the schema and read by no generated file.</li><li>Changing platform configuration by hand, outside the object.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p><code>majordomus generate --check</code> exits non-zero naming each stale file. <code>majordomus_deploy_check</code> (<code>GET /api/v1/deployments/check</code>) says whether the declared deployments would work, and <code>majordomus_deployments_observed</code> what each was last seen serving.</p>`) }
  ],
  fig: 'procfile',
  wire: [
    { k: 'cli', v: 'majordomus generate --check' },
    { k: 'file', v: 'deploy/gigalixir/Procfile' },
    { k: 'file', v: 'deploy/Dockerfile' },
    { k: 'mcp', v: 'majordomus_deploy_check' },
    { k: 'api', v: 'GET /api/v1/deployments/check' },
    { k: 'mcp', v: 'majordomus_deployment' }
  ],
  src: ['.ai/repo/deployments/majordomus.yaml:1-20', 'deploy/gigalixir/Procfile:1-7', 'deploy/Dockerfile:1-5', 'README.md:654-658', 'docs/generated/capabilities.md:107-111'],
  r: ['majordomus', 'capability-registry', 'slug', 'axum', 'hosted-hub']
};

TERMS.algoglyph = {
  group: 'system', icon: 'glyph', tags: ['algoglyph', 'mcp', 'wasm', 'static-site'],
  t: L('algoglyph'), s: L('Algorithms as plates and tools'),
  perex: L(`A sibling project of the owner's: a static gallery of algorithms and physical systems drawn live in the browser, whose computations are also offered as MCP tools. Everything runs from Rust compiled to WebAssembly, served by GitHub Pages with no server behind it.`),
  key: [
    L(`At the time of writing the gallery has 447 live plates, 1773 planned, and 21 comparison labs.`),
    L(`Four Rust crates hold 13 kernels, 39 Rhai packages and one capability registry.`),
    L(`Two WebAssembly modules run in the page; the lab module is the native MCP server compiled to wasm.`),
    L(`The site derives 52 MCP tools and their files at build time and is deployed to GitHub Pages.`),
    L(`No tool call reaches a remote server: the computation happens in the visitor's browser or a local process.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>algoglyph is a gallery of plates. Each plate is one algorithm or physical system running live in the browser, with its parameters as controls and its state as readouts: comparisons and writes for a sort, frontier size for a search, energy drift for an integrator. The README counts are derived from the catalogue: 447 live plates and 1773 planned, 21 comparison labs, in 14 wings.</p><p>It is a static site: Vite, TypeScript, p5.js, Alpine.js and Flowbite Pro, with nothing loaded from a CDN.</p>`) },
    { h: L('How it works'), b: L(`<p>The delivery chain runs in one direction:</p><ul><li><strong>Rust</strong>: four crates (cli, kernels, lab, runtime) with 13 kernels and 39 Rhai packages, validated by one capability registry.</li><li><strong>WebAssembly</strong>: <code>algoglyph_kernels.wasm</code> and <code>algoglyph_lab.wasm</code>, built for <code>wasm32-unknown-unknown</code>.</li><li><strong>Derived pages</strong>: the build writes <code>capabilities.json</code>, <code>.well-known/mcp.json</code>, <code>mcp/tools.json</code> and one file per tool.</li><li><strong>GitHub Pages</strong>: two workflows deploy; production serves <code>revision.txt</code> and is verified in a real browser after every deploy.</li></ul>`) },
    { h: L('Its MCP server'), b: L(`<p>Every registered capability is one MCP tool, named from its id with dots made underscores. The native server speaks JSON-RPC 2.0 on stdio, revision <code>2025-06-18</code>, and marks every tool read-only, idempotent and closed-world. The same function, <code>algoglyph_runtime::mcp::reply</code>, answers in four places: the native binary, the lab module in a ${a('webmcp', 'WebMCP')} worker, the service worker behind <code>POST mcp</code>, and the Node host Claude Code installs.</p><p>Seven tools return answers that carry a certificate a short checker verifies.</p>`) },
    { h: L('In this design'), b: L(`<p>algoglyph is the counterexample that keeps the edge honest. Its ordinary computation never needs the home ${a('origin', 'origin')}, and review 1 states that it must not depend on it. The <a href="#ch-algoglyph">algoglyph chapter</a> sets out what the edge would and would not add. In short: nothing for the computation, possibly an authenticated route to private data later, under the same ${a('exposure-policy', 'exposure policy')}.</p>`) },
    { h: L('Pitfalls'), b: L(`<ul><li>Making a static, local tool depend on the availability of a home server.</li><li>Assuming the site can serve MCP to a client outside the browser. GitHub Pages runs no server; such a client uses the install line, which runs the same module locally.</li><li>Expecting Majordomus to list algoglyph's tools: that integration is blocked on Majordomus 1.5.0, which cannot register a repository's executable capability.</li></ul>`) },
    { h: L('Evidence'), b: L(`<p>The live site is <code>https://korczis.github.io/algoglyph/</code>; its server card is <code>.well-known/mcp.json</code> and its tool list <code>mcp/tools.json</code>. Locally, <code>algoglyph capabilities mcp</code> starts the native stdio server, and <code>curl -fsSL https://korczis.github.io/algoglyph/install.sh | sh</code> installs the Node host after checking every file's SHA-256.</p>`) }
  ],
  fig: 'algoglyph-chain',
  wire: [
    { k: 'ui', v: 'https://korczis.github.io/algoglyph/' },
    { k: 'file', v: '.well-known/mcp.json' },
    { k: 'file', v: 'mcp/tools.json' },
    { k: 'cli', v: 'algoglyph capabilities mcp' },
    { k: 'none', v: L('Not wired to Majordomus: blocked on Majordomus 1.5.0, which cannot register a repository executable capability (algoglyph ADR 0013).') }
  ],
  src: ['algoglyph/README.md:32-40', 'algoglyph/README.md:86-98', 'algoglyph/README.md:123-152', 'algoglyph/docs/ARCHITECTURE.md:9-41', 'algoglyph/docs/ARCHITECTURE.md:279', 'algoglyph/crates/algoglyph-runtime/src/mcp.rs:1-28', 'MJ-TR-0257 review 1, section 10'],
  r: ['webmcp', 'mcp', 'origin', 'exposure-policy']
};

TERMS.webmcp = {
  group: 'system', icon: 'glyph', tags: ['algoglyph', 'mcp', 'browser', 'wasm'],
  t: L('WebMCP'), s: L('The page as an MCP server'),
  perex: L(`A browser API, proposed by Chrome, through which a web page registers tools that an AI agent in the browser can call. algoglyph registers every tool of its native MCP server on document.modelContext and answers each call from WebAssembly in a Web Worker, byte for byte as the native server would.`),
  key: [
    L(`The page calls document.modelContext.registerTool once per tool, with the native name, schemas, annotations and an execute function.`),
    L(`The module loads only when the browser offers modelContext; other visitors load nothing more.`),
    L(`MCP annotations are translated: openWorldHint becomes untrustedContentHint, a destructive write becomes consequentialHint.`),
    L(`It runs in Chrome 149 and Edge 150 under an origin trial, or in any Chromium started with --enable-features=WebMCP.`),
    L(`Playwright checks in CI and after every deploy compare every call with the native server, byte for byte.`)
  ],
  secs: [
    { h: L('What it is'), b: L(`<p>${a('mcp', 'MCP')} normally connects an agent host to a server process. WebMCP moves the server into the page: a site registers tools on <code>document.modelContext</code>, and an agent running in the browser lists and calls them. Chrome runs it as an origin trial from version 149 and Edge from 150; Firefox and Safari have none.</p><p>algoglyph adopted it in its ADR 0016 because its production is a static site that cannot host a server.</p>`) },
    { h: L('How it works'), b: L(`<p>One line in <code>src/main.ts</code> imports <code>src/webmcp/</code> only when <code>'modelContext' in document</code>. <code>registerTools</code> asks the host for the native <code>tools/list</code> and calls <code>registerTool</code> once per entry with its name, title, description, input and output schemas, annotations and an <code>execute</code> function, all under one <code>AbortSignal</code>.</p><p><code>execute</code> passes the input unchanged to a Web Worker, which runs the lab module through <code>CapabilityHost</code>. The browser validates nothing and fills no default; the kernel validates, on the path every interface shares.</p>`) },
    { h: L('Annotations'), b: L(`<p>WebMCP's tool annotations are not MCP's. The browser keeps <code>readOnlyHint</code>, <code>untrustedContentHint</code>, <code>consequentialHint</code> and <code>debugging</code> and drops the rest. <code>webmcpAnnotations</code> therefore derives the browser's hints from MCP's: <code>openWorldHint</code> (default true) becomes <code>untrustedContentHint</code>, and a tool that is not read-only and is destructive becomes <code>consequentialHint</code>. MCP's <code>idempotentHint</code> has no counterpart.</p>`) },
    { h: L('One answer on every path'), b: L(`<p>The same lab module answers four ways in: WebMCP in the page, the service worker behind <code>POST mcp</code>, the Node host that Claude Code starts over stdio, and the native binary. Because each wraps the one Rust function, <code>algoglyph_runtime::mcp::reply</code>, names, schemas, results and refusals are the same bytes on every path.</p><p>That is why the tests compare against the native server and never against the page's own code.</p>`) },
    { h: L('Operating it'), b: L(`<p>A visitor's Chrome offers the API to the origin only when the page carries a valid trial token. The token's single home is <code>config/webmcp.yaml</code>; the build writes the <code>origin-trial</code> meta tag only when it is set. At the time of writing it is empty, so the live tools answer only a browser started with the feature flag.</p>`) },
    { h: L('In this design'), b: L(`<p>WebMCP is the clearest case of computation without an origin. The agent, the page, the worker and the module all run in the visitor's browser; GitHub Pages only delivered the files. No request reaches any server of the owner's, so the ${a('edge', 'edge')} and the home origin have nothing to add to a call and nothing to lose if they are down.</p>`) },
    { h: L('Evidence'), b: L(`<p><code>algoglyph/test/webmcp.test.ts</code> (vitest) checks the registered tools against the manifest and the reference fixtures. <code>algoglyph/scripts/webmcp-check.mjs</code> drives Chromium with <code>--enable-features=WebMCP</code> through Playwright, on the built site in CI and on production after every deploy, and requires every example of every tool to return the server's text byte for byte.</p>`) }
  ],
  fig: 'algoglyph-webmcp',
  wire: [
    { k: 'ui', v: 'https://korczis.github.io/algoglyph/' },
    { k: 'file', v: '.well-known/mcp.json' },
    { k: 'file', v: 'config/webmcp.yaml' },
    { k: 'file', v: 'src/webmcp/index.ts' },
    { k: 'ui', v: 'https://korczis.github.io/algoglyph/#/mcp' }
  ],
  src: ['algoglyph/src/webmcp/index.ts:1-17', 'algoglyph/src/webmcp/index.ts:33-89', 'algoglyph/src/webmcp/index.ts:129-135', 'algoglyph/src/main.ts:1468', 'algoglyph/docs/ARCHITECTURE.md:456-497', 'algoglyph/.ai/repo/adrs/0016-webmcp-the-page-is-an-mcp-server-for-browser-agents.md', 'algoglyph/config/webmcp.yaml:1-20', 'algoglyph/.github/workflows/ci.yml:222-229', 'algoglyph/.github/workflows/verify.yml:79-87'],
  r: ['algoglyph', 'mcp', 'edge', 'origin']
};

/* ------------------------------------------------------------------ chapters */

CHAPTERS.push({
  slug: 'mesh', ord: 4, part: 'system', e: L('System'),
  t: L('The mesh: Majordomus, MCP and discovery'),
  lead: L(`The owner's machines already cooperate without a public entry. Each checkout runs one shared Majordomus server; machines find each other by multicast, hubs and the tailnet; they trust only keys committed in git; and linked runtimes replicate one signed journal. This chapter explains that system and why the edge must stay outside it: being found is not being trusted, and the edge does not become a peer by being reachable.`),
  key: [
    L(`One shared server per checkout serves MCP, HTTP and the Cockpit from one capability registry and one executor.`),
    L(`Discovery creates awareness, not authority: every source yields candidates, and only the trust list and the handshake admit a peer.`),
    L(`Trust is a list of keys on the trunk; a branch can narrow it but never widen it.`),
    L(`Linked runtimes replicate signed events by comparing marks; a relay can withhold but not forge.`),
    L(`The mesh is not a WAN overlay and does no NAT traversal; the edge is not a mesh peer and holds no mesh key.`)
  ],
  src: ['docs/MESH.md:1-66', 'docs/MCP.md:10-58', 'README.md:438-455', 'ADR 0050', 'ADR 0067', 'ADR 0220', 'ADR 0234', 'ADR 0202', '.ai/repo/mesh/majordomus.yaml'],
  rel: ['majordomus', 'mcp-surface', 'discovery', 'trust-list', 'journal', 'mesh-hub', 'hosted-hub', 'enrolment'],
  blocks: [
    { h: L('Why the paper needs the mesh') },
    { p: L(`<p>The edge in this paper fronts a home server, proton, that runs Majordomus. That server is not alone. The owner works with several AI coding sessions at once, in several terminals, worktrees and machines: two MacBook Pros, an iMac, ${a('lundra', 'lundra')}, ${a('jetson', 'jetson')} and ${a('rpi4', 'rpi4')}. They already find each other, divide work and hand it over, through the Majordomus mesh, and none of that needs a public address.</p><p>A public edge changes the reachability of one server. It must not change who the mesh trusts. To see where that line runs, the reader needs the mesh's own model: how a server is formed, how it is found, how it is trusted and what it replicates.</p>`) },
    { h: L('One checkout, one server') },
    { p: L(`<p>Every MCP client in a checkout (Claude Code, Codex, Gemini CLI) starts the same launcher. The first process to create the lease file <code>.ai/local/state/mcp/server.json</code> atomically becomes the ${a('mcp-surface', 'shared server')}; the rest bridge their stdio to its <code>/mcp</code> route. A primary checkout asks for port 8741, a linked worktree for a stable port in 8742-9740. The server ends when its last client leaves; it is not a daemon.</p><p>Behind the transports sits one executor, <code>Context::execute</code>, and one ${a('capability-registry', 'capability registry')}: at generation 1.5.0, 241 capabilities in 63 modules, 220 of them MCP tools.</p>`) },
    { flow: 'mesh-checkout', cap: L('One checkout: three agent clients share one server, which hands every call to one executor over one registry. The lease file decides which process is the server.') },
    { p: L(`<p>Two properties of this server matter for the edge. First, a sent call without an answer is reported as <code>outcome unknown</code> and never sent again, the behaviour the edge must copy as its ${a('unknown-outcome', 'unknown outcome')} rule. Second, a caller from another host may only read and send signed mesh messages; every write is refused with 403. That rule protected writes, not reads, and the hosted deployment showed what an open read surface costs.</p>`) },
    { h: L('Finding each other') },
    { p: L(`<p>The mesh's first sentence is "Discovery creates awareness, not authority" (ADR 0050). A machine is identified by an Ed25519 key, never by its address. Runtimes learn about each other from several sources: ${a('multicast', 'multicast')} on the local segment (239.255.77.77:7741, TTL 1, every 15 s), declared ${a('mesh-hub', 'hubs')} on port 8791, the ${a('tailnet', 'tailnet')} provider that asks every online peer, and optionally seeds and a broadcast fallback, both unused here.</p><p>Every envelope, whatever its source, passes one verification path into one bounded registry. Nothing on that path admits a peer.</p>`) },
    { flow: 'mesh-discovery', cap: L('Discovery: three sources feed one verification path; the trust policy splits verified envelopes into candidates and refused unknowns; only the handshake links.') },
    { p: L(`<p>Multicast cannot cross a router or the tailnet, which is why hubs exist. A hub is a Majordomus server kept running as a service with nobody working, answering <code>mesh.register</code> with the signed envelopes it holds. Because every envelope is signed by its own node, a poisoned hub can hide nodes but cannot invent one. A hub that does not answer is asked less often, up to eight times the 30-second interval, and blocks nothing else.</p>`) },
    { h: L('Trust is declared in git') },
    { p: L(`<p>The ${a('trust-list', 'trust list')} is part of the committed mesh declaration. Its policy is <code>deny_unknown</code> and it lists seven keys: six machines and the hosted hub. A valid but unknown key is observed, listed and trusted for nothing. A machine whose own key is not listed keeps its mesh closed altogether: it sends no multicast, registers with no hub and dials nobody.</p><p>The trunk is the authority. A working tree may narrow trust and never widen it, so a branch under review cannot make the reviewer's runtime trust its author. ${a('enrolment', 'Enrolment')} is the one step that adds a machine: <code>majordomus mesh enrol</code>, then a commit.</p>`) },
    { callout: L(`Since ADR 0234 an enrolled machine's servers bind 0.0.0.0 by default so that peers can dial them, and MAJORDOMUS_HTTP_HOST=127.0.0.1 opts out. That widens reachability on the owner's LAN and tailnet. It is not publication: nothing reaches the public internet without the edge, and the edge waits on the gate.`) },
    { h: L('Linking and replicating') },
    { p: L(`<p>A link starts with a signed hello posted to <code>/api/v1/mesh/link/hello</code>. The answerer applies fourteen checks in a fixed order, from size and signature through repository identity and trust to replay and capacity, and answers with a signed welcome that the dialer checks the same way. Each refusal is typed and counted.</p><p>Linked runtimes then cooperate through the ${a('journal', 'journal')}: sessions, claims, handovers and reviews as signed events. Each heartbeat, a sync round exchanges marks and only the events the other side lacks, in both directions. Delivery is at-least-once and application idempotent, so every runtime folds the same state.</p>`) },
    { flow: 'mesh-journal', cap: L('Linked runtimes replicate one signed journal by comparing marks. A hub relays events but cannot forge one, and every runtime folds the same state.') },
    { h: L('The hubs, and the one that was public') },
    { p: L(`<p>The private hubs run on jetson, lundra, rpi4 and the two MacBook Pros, each installed as a launchd or systemd service by <code>majordomus mesh hub install</code> and moved to each new release by an hourly agent. The ${a('hosted-hub', 'hosted hub')} on Gigalixir was the path from anywhere: reached only over TLS, its key derived from a seed held as the platform secret <code>MAJORDOMUS_MESH_NODE_SEED</code>, its public URL announced with <code>--advertise</code>.</p><p>It also served the rest of the read surface to anonymous callers. On 2026-12-12 the provider scaled it to zero after ${a('exposure', 'the exposure')}, and revoking its key from the trust list is an open pull request.</p>`) },
    { h: L('What the mesh is not') },
    { p: L(`<p>The documentation is explicit. The mesh is not a lock service with strong consistency, not a file synchroniser, not a remote execution facility, not an encrypted transport except toward an <code>https://</code> hub, and not a WAN federation: it does no NAT traversal, and rendezvous and seeds need reachable addresses. ADR 0202 keeps it that way on purpose: Majordomus selects among proven transports instead of implementing ${a('ice', 'ICE')} or ${a('holepunch', 'hole punching')}.</p><p>It is also not a ${a('service-mesh', 'service mesh')} in the data-centre sense: no sidecar proxies, no traffic routing between services. It is an ${a('overlay', 'overlay')} of coordination records running on networks that already connect.</p>`) },
    { h: L('Where the edge stands') },
    { p: L(`<p>The edge is reachable, and it reaches the origin over the tailnet. Neither fact makes it a mesh peer. It holds no node key, is not in the trust list, folds no journal and cannot claim, publish or review. If a mesh runtime ever heard of it, discovery would list it and trust it for nothing.</p><p>The one overlap is narrow. Signed mesh routes (<code>link.hello</code>, <code>link.sync</code>, <code>register</code>) may pass the ${a('gate', 'gate')} without a bearer token, because their signature is their authentication and the origin checks it against the trust list before anything else. The edge forwards those bytes; it does not vouch for them.</p>`) },
    { table: { head: [L('Question'), L('The mesh'), L('The edge')], rows: [
      [L('Who is admitted'), L('Keys committed on the trunk'), L('Callers with a valid token, per route')],
      [L('How it is found'), L('Multicast, hubs, tailnet'), L('A public name on the platform')],
      [L('What it holds'), L('A node key and the journal'), L('Nothing worth stealing')],
      [L('What crosses the internet'), L('Only TLS to a hub, now none'), L('Authenticated HTTP to one origin')]
    ] } },
    { h: L('Contradictions in the record') },
    { p: L(`<p>The sources disagree in places, and the reader should know where:</p><ul><li>ADR 0234 (enrolled machines bind all interfaces) and ADR 0050 (discovery) are still <code>proposed</code>, while <code>docs/MESH.md</code> and <code>docs/MCP.md</code> describe both as how the product works. ADR 0067 (cooperation) is also <code>proposed</code>.</li><li><code>docs/HOW_IT_WORKS.md</code> lists the Tailscale discovery provider as not built; <code>docs/MESH.md</code> documents it as shipped, with its interval and ports.</li><li>ADR 0050 said the mesh client has no TLS; ADR 0220 added it.</li><li>The trunk still lists the hosted hub's key and describes the hub as live, although the hub has run zero replicas since 2026-12-12.</li></ul>`) }
  ]
});

CHAPTERS.push({
  slug: 'algoglyph', ord: 10, part: 'system', e: L('System'),
  t: L('Computation without an origin: algoglyph WebMCP'),
  lead: L(`algoglyph is the owner's other MCP server, and it needs no home origin at all. Its tools are Rust compiled to WebAssembly and run in the visitor's browser or in a local process; GitHub Pages only delivers the files. This chapter explains how, and sets out what the edge would and would not add to it.`),
  key: [
    L(`algoglyph is static: GitHub Pages serves files, and every computation runs in the browser or a local process.`),
    L(`One Rust function answers MCP on four paths: WebMCP in the page, the service worker, a Node host over stdio and the native binary.`),
    L(`Tests compare every path with the native server, byte for byte, in CI and on production.`),
    L(`Review 1: "AlgoGlyph is static + local WASM and must not depend on the home origin".`),
    L(`The edge adds nothing to its computation; it could later front private data, under the same exposure policy.`)
  ],
  src: ['algoglyph/README.md:32-152', 'algoglyph/docs/ARCHITECTURE.md:9-41', 'algoglyph/docs/ARCHITECTURE.md:270-300', 'algoglyph/docs/ARCHITECTURE.md:456-535', 'algoglyph/.ai/repo/adrs/0016-webmcp-the-page-is-an-mcp-server-for-browser-agents.md', 'MJ-TR-0257 review 1, section 10'],
  rel: ['algoglyph', 'webmcp', 'mcp', 'origin', 'edge', 'exposure-policy'],
  blocks: [
    { h: L('A server that is not a server') },
    { p: L(`<p>${a('algoglyph', 'algoglyph')} is a gallery of algorithms and physical systems, 447 live plates at the time of writing, drawn live in the browser. Its computations are also tools an agent can call: 52 of them, derived from one capability registry in Rust. Yet nothing about it runs on a server the owner operates. The site is a set of static files on GitHub Pages, and the computation is two WebAssembly modules the page loads.</p><p>That makes it the natural control case for this paper. Majordomus needs a home origin because its state lives in a repository on a machine. algoglyph's state is the input of one call.</p>`) },
    { h: L('One server, four ways in') },
    { p: L(`<p>The native MCP server is one Rust function, <code>algoglyph_runtime::mcp::reply</code>, which answers one stdio line with one line. The lab module is the same registry compiled to wasm, and <code>src/core/capability-host.ts</code> wraps it with no protocol code of its own. Every path below runs that one function, so names, schemas, results and refusals are identical bytes.</p>`) },
    { table: { head: [L('Path'), L('Who calls it'), L('What answers')], rows: [
      [L('WebMCP in the page'), L('An agent in Chrome with WebMCP'), L('The lab module in a Web Worker')],
      [L('POST mcp on the site'), L('A page the service worker controls'), L('The lab module in the service worker')],
      [L('stdio, installed host'), L('Claude Code on the owner\'s machine'), L('The lab module in Node')],
      [L('Native binary'), L('Any local MCP client'), L('algoglyph capabilities mcp')]
    ] } },
    { h: L('The WebMCP path') },
    { p: L(`<p>${a('webmcp', 'WebMCP')} is Chrome's proposed API for pages that offer tools to agents. When the browser exposes <code>document.modelContext</code>, the page imports its WebMCP module and calls <code>registerTool</code> once per entry of the native <code>tools/list</code>, with an <code>execute</code> function that hands the input, unvalidated, to a Web Worker. The worker runs the lab module and returns the native result; the kernel does the validation, on the path every interface shares.</p><p>Visitors whose browser lacks the API load none of this. Today that is most of them: the origin trial token in <code>config/webmcp.yaml</code> is still empty.</p>`) },
    { flow: 'algoglyph-webmcp', cap: L('Computation without an origin: every path ends in the same lab module, in the browser or a local process. No arrow leaves the machine the agent runs on.') },
    { h: L('Why it needs no origin') },
    { p: L(`<p>Follow a call to the end. The agent runs in the browser; the page, worker and module run in the same browser; the result returns to the agent. GitHub Pages took part only when the files were first fetched, and the service worker caches them for offline use. The README states the consequence: nothing leaves the browser, and a client outside the browser uses the install line, which runs the same module in Node.</p><p>So the home ${a('origin', 'origin')} can be down, slow or unreachable with no effect on any algoglyph tool. That independence is a property worth keeping, and review 1 makes it a requirement.</p>`) },
    { callout: L(`Review 1, section 10: "AlgoGlyph is static + local WASM and must not depend on the home origin". This paper adopts it as a design constraint: no algoglyph tool may need the edge or the home origin to answer.`) },
    { h: L('What the edge would and would not add') },
    { p: L(`<p>The ${a('edge', 'edge')} would add nothing to the computation. A call answered in the visitor's browser would only get slower and more fragile through a PaaS hop and a home server. Nor would the edge make algoglyph reachable by clients outside the browser: the install line already does that, locally, with every file checked against its SHA-256.</p><p>What it could add, later and optionally, is an authenticated route from algoglyph to something that genuinely lives at home: a private dataset or a Majordomus capability. Such a route would be one more published surface, admitted only by the ${a('exposure-policy', 'exposure policy')} and the ${a('gate', 'gate')}, and no plate would stop working if it failed.</p>`) },
    { table: { head: [L('Concern'), L('With the edge'), L('Without it')], rows: [
      [L('Tool computation'), L('No change; must not route through it'), L('In the browser or a local process')],
      [L('Delivery of the site'), L('Not involved'), L('GitHub Pages')],
      [L('Clients outside the browser'), L('Not needed'), L('Install line, local Node host')],
      [L('Private data, later'), L('Possible, behind gate and policy'), L('Not available')]
    ] } },
    { h: L('How it is proved') },
    { steps: [
      L(`<code>algoglyph/test/webmcp.test.ts</code> (vitest) loads the lab module in Node and checks that the registered tools are the manifest's and that the reference requests return their committed fixtures.`),
      L(`<code>algoglyph/scripts/webmcp-check.mjs</code> drives Chromium with <code>--enable-features=WebMCP</code> through Playwright on the built site in CI, and requires every example of every tool to return the native server's text byte for byte.`),
      L(`The same script runs against production after every deploy, from the Verify production job.`),
      L(`<code>algoglyph/scripts/mcp-proof.mjs</code> checks the stdio server with the official MCP SDK against an independent oracle.`)
    ] },
    { p: L(`<p>Majordomus does not yet list algoglyph's tools. Its architecture notes record the integration as blocked on Majordomus 1.5.0, which cannot register a repository's executable capability. That is a gap in Majordomus, not a dependency of algoglyph on it.</p>`) }
  ]
});
