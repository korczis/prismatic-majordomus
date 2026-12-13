/* MJ-TR-0257: the strings of the interactive models (models.js draws them). */
var MUI = {
  nat: {
    title: L('NAT traversal simulator'),
    cap: L('Choose how each NAT maps and filters, then run: STUN, the candidate exchange and the simultaneous probes either open a direct path or leave the tunnel on the relay.'),
    alt: L('An interactive model. The edge on the left and proton on the right each sit behind a NAT. Running it shows STUN queries, the exchange of candidates through the coordination plane, and probes crossing both NATs; the log below the drawing states each step and the outcome, direct or relayed.'),
    edgeNat: L('Edge-side NAT'), homeNat: L('Home NAT'), udp: L('UDP'), udpOn: L('allowed'), udpOff: L('blocked'),
    probes: L('Port probes'), run: L('Run'), stepLog: L('What happened'),
    types: { open: L('No NAT (public address)'), full: L('Easy: endpoint-independent, open filter'), prc: L('Easy: endpoint-independent, port-restricted'), sym: L('Hard: mapping varies by destination') },
    typesShort: { open: L('No NAT'), full: L('Easy, open filter'), prc: L('Easy, port-restricted'), sym: L('Hard, per destination') },
    measured: L('measured 2026-12-13'),
    s1: L('Both peers ask STUN for their public mapping.'),
    s1hard: L('The hard NAT gives each destination a new port, so the port STUN saw is not the one the peer will meet.'),
    s2: L('The candidates travel through the coordination plane.'),
    s3: L('Both peers send probes to each other at the same moment.'),
    okDirect: L('A probe crossed both NATs: a direct WireGuard path is open, and traffic flows both ways.'),
    okOpen: L('One side has a public address, so the other simply dials it: direct.'),
    okGuess: L('The port probes hit an open mapping on the hard side: direct, by the birthday paradox.'),
    failGuess: L('No probe hit an open mapping on the hard side.'),
    failHard: L('Both NATs vary their mapping by destination; no probe can be aimed.'),
    failUdp: L('UDP is blocked, so no probe can pass.'),
    relay: L('The tunnel stays on the DERP relay over HTTPS: slower, still end-to-end encrypted.'),
    chance: L('chance of a direct path'), direct: L('direct'), relayed: L('relayed'), idle: L('Press Run')
  },
  rtt: {
    title: L('Measured round trips on the home tailnet'),
    cap: L('<b>proton answers in a median of 8 ms</b>, directly over the LAN; lundra answered none of 40 pings through the relay that day. Each dot is one ping.'),
    alt: L('A strip chart of 40 tailscale pings to each of four nodes, recorded on 2026-12-13 from the owner\'s laptop on the home LAN. The table under the chart lists the minimum, median, 95th percentile and maximum for each node and the path the answers took.'),
    fleet: L('Fleet round trips'), regions: L('Relay regions'), host: L('Node'), path: L('Path'), min: L('min'), median: L('median'), p95: L('p95'), max: L('max'),
    none: L('no answer'), of: L('of'), answered: L('answered'), ms: L('ms'), regionsCap: L('Latency from the laptop to each DERP relay region (tailscale netcheck); the nearest is Frankfurt.')
  },
  lat: {
    title: L('Latency model of a public request'),
    cap: L('An illustrative model, not a measurement: only the tailnet leg rests on a recorded round trip; the other legs are stated assumptions until I5182 records distributions.'),
    alt: L('A stacked bar of the five legs of a request: client to edge, the edge\'s authentication and proxying, edge to origin, the origin\'s service time, and the return. Sliders set the edge-to-origin round trip and the service time; buttons choose a direct or relayed tunnel and the edge region.'),
    rtt: L('Edge to origin RTT'), svc: L('Origin service time'), direct: L('direct'), derp: L('relayed'),
    near: L('edge near home'), far: L('edge in the US'), legs: [L('client to edge (TLS)'), L('edge auth and proxy'), L('edge to origin'), L('origin service'), L('origin to client')],
    total: L('model total'), path: L('Tunnel'), region: L('Edge region')
  },
  hats: {
    title: L('Five functions: two ship, three are deferred'),
    cap: L('Each role is the same reverse proxy configured differently, or a separate contract; choose one to read what it really is and when it ships.'),
    alt: L('A set of five tabs: proxy, router, balancer, DNS and NAT. Each tab says what the role is in this design, when it ships, and links to its page.'),
    open: L('Open the page')
  },
  dns: {
    title: L('DNS resilience simulator'),
    cap: L('A model: an origin dies at 60 s; the curves show what share of requests still go to it under each strategy. A shorter TTL heals faster and costs more DNS queries.'),
    alt: L('A line chart of the share of failed requests over ten minutes after one of several origins dies, for round robin without health checks, health-checked failover, rapid DNS record rotation and anycast. Controls set the strategy, the TTL, the number of origins and the share of resolvers that ignore the TTL; the readout gives the failed request-seconds and the DNS query load.'),
    strat: { rr: L('Round robin'), failover: L('Health-checked failover'), rotation: L('Rapid record rotation'), anycast: L('Anycast') },
    ttl: L('TTL (s)'), origins: L('Origins'), sticky: L('Resolvers ignoring TTL'), failed: L('failed request-seconds'), queries: L('queries per client per hour'),
    x: L('seconds after the start'), y: L('share of requests failing')
  }
};
