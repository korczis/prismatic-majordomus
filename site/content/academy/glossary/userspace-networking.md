+++
title = "Userspace networking"
description = "Running the TCP/IP and WireGuard stack as an ordinary process rather than in the kernel — no TUN device, no root, no NET_ADMIN — which is exactly how the overlay runs inside a single unprivileged PaaS slug, and the trade-off in throughput that buys."
template = "page.html"
[extra]
lang = "en"
tags = ["userspace", "netstack", "WireGuard", "tailscaled", "unprivileged"]
related = ["academy/glossary/scale-to-zero/", "academy/glossary/routing/"]
[extra.translations]
cs = "academy/glossary/sitovani-v-uzivatelskem-prostoru/"
+++
{% raw %}
## Perex

**Userspace networking** means running the network stack — the TCP/IP state machine and, here, the
[WireGuard](@/academy/glossary/wireguard.md) tunnel — as an ordinary, unprivileged process instead
of inside the operating-system kernel. A conventional VPN client asks the kernel for a virtual
network interface (a *TUN device*) and the privilege to configure routes; it needs `root` or the
`NET_ADMIN` capability to do so. A PaaS slug has neither: it is one process in a sandbox that cannot
create devices or touch the host's routing table. Userspace networking is what lets the overlay run
there anyway. The whole stack — packet assembly, the WireGuard handshake, the connection table —
lives inside the process's own memory, and the only thing it asks of the platform is an ordinary
outbound socket.

## How it works

In the ordinary arrangement, an application calls `connect()` and the kernel does the rest: it
consults the routing table, decides the packet belongs on the VPN interface, hands it to the TUN
device, from which the VPN daemon reads it, encrypts it, and sends the ciphertext out a real
interface. Three of those steps need privilege the slug does not have: **creating** the TUN device,
**writing** the routing table so traffic is steered onto it, and **binding** low-level sockets. In a
locked-down container these operations fail outright.

The userspace client (in the supervised overlay, `tailscaled` in *userspace-networking* mode) carries
its own TCP/IP implementation — a **netstack** — and never touches a TUN device. A connection is made
through the client's own API rather than the kernel's:

1. The application asks the client to dial a peer on the overlay (`Dial`), rather than calling the
   kernel's `connect()`.
2. The netstack builds the IP and TCP segments in process memory, exactly as a kernel would, keeping
   its own connection table.
3. Each outgoing segment is handed to the in-process WireGuard engine, encrypted, and written to an
   **ordinary UDP socket** — the one thing the sandbox does allow.
4. Inbound ciphertext arrives on that same UDP socket, is decrypted, and is fed back into the
   netstack, which reassembles the stream and delivers it to the application.

The kernel sees only encrypted UDP to and from one address. It never learns there is an overlay at
all, which is precisely why no privilege is required.

## Per-process routing, subnet routers and exit nodes, and the trade against kernel WireGuard

This is the deepening — the consequences of putting the stack in the process rather than the kernel.

**Routing becomes per-process, not system-wide.** Because there is no TUN device and no host route,
the overlay does not capture traffic for the whole machine; only connections dialed *through the
client's API* ride the overlay. That is a feature in a slug: the reverse proxy explicitly dials the
origin over the overlay, while its ordinary outbound HTTPS to the platform goes out the normal path.
There is no ambiguity about which traffic is tunnelled, because the application chose, call by call,
rather than a kernel routing table deciding for every process on the host.

**Subnet routers and exit nodes extend reachability, under explicit approval.** A node can advertise
that it will relay traffic for an entire subnet behind it (a **subnet router**) or for all egress
traffic (an **exit node**). The point to understand defensively is that an advertised route does not
take effect on anyone's say-so: the control plane must **approve** the advertised routes before peers
will use them. Advertising is a request; approval is the decision. This keeps a single compromised or
misconfigured node from silently inserting itself into paths it was never meant to carry — the same
"nothing is trusted until a policy grants it" posture as [deny-by-default](@/academy/glossary/deny-by-default.md).

**The trade against kernel WireGuard is portability and debuggability for throughput.** Kernel
WireGuard is faster: it processes packets in the kernel's optimised path with no per-packet copy into
userspace. A userspace netstack copies and processes each packet in the process, so it has a lower
throughput ceiling and higher per-packet CPU. What it buys is decisive for this design: it runs with
**no kernel module, no root and no `NET_ADMIN`**, on any platform that grants an outbound socket, and
the whole stack is an ordinary process you can attach a debugger to, trace, and reason about without
kernel tooling. For an edge whose job is authenticated ingress rather than bulk transfer, portability
and auditability are worth more than the throughput a kernel tunnel would add.

## A worked example

The edge slug runs as PID 1 in a container with no added capabilities (`CAP_NET_ADMIN` absent,
`/dev/net/tun` not present). A request arrives that must reach the origin at the overlay address
`100.64.0.12:443`. The reverse proxy does not `connect()` to it; it asks the userspace client to dial
`100.64.0.12:443`. The netstack frames the SYN, the WireGuard engine encrypts it into a UDP datagram
addressed to the origin's discovered endpoint `198.51.100.7:41641`, and the slug's one allowed socket
sends it. To the platform, the slug is a normal process making a normal outbound UDP flow. Had the
origin advertised a subnet route for the hosts behind it, the slug could only dial into that subnet
*after* the control plane approved the advertised route — the approval, not the advertisement, is what
made the path usable.

## A diagram

<pre class="mermaid">
flowchart LR
  subgraph SLUG["Unprivileged slug (one process)"]
    direction TB
    APP["reverse proxy"]
    NS["netstack&lt;br/&gt;(TCP/IP in userspace)"]
    WG["WireGuard engine"]
    APP --&gt;|"Dial 100.64.0.12:443"| NS
    NS --&gt;|"IP/TCP segments"| WG
  end
  SOCK(["ordinary UDP socket&lt;br/&gt;(no privilege)"])
  WG --&gt;|"encrypted datagram"| SOCK
  SOCK --&gt;|"to 198.51.100.7:41641"| NET["overlay peer"]
</pre>

<p class="fig-cap text-sm text-body-subtle">The stack lives in the process: the application dials
through the client's API, the netstack frames the segments, the WireGuard engine encrypts them, and
one ordinary UDP socket carries the ciphertext. The kernel sees only UDP.</p>

## Its place in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the edge is a single
process on a platform that grants no network privilege. Userspace networking is the enabling fact:
it is why "the slug is a node of the tailnet" is true without the slug being privileged. It also
sharpens an honest claim in the paper — the slug is *the application plus its userspace overlay
client in one process*, so its resource use must be measured over the whole runtime, which ties
directly to [scale-to-zero](@/academy/glossary/scale-to-zero.md) cold starts and to how the overlay is
built in [the tailnet](@/academy/glossary/overlay-tailnet.md). The per-process dialing it enables is
exactly what [routing](@/academy/glossary/routing.md) binds to a service identity, and the route
approval it requires is the same posture as [deny-by-default](@/academy/glossary/deny-by-default.md).

## Use it live

The overlay client the control plane coordinates is reachable through the Majordomus surfaces: the
MCP tools at [the MCP surface](@/docs/mcp.md), the [capability registry](@/docs/api-capabilities.md),
the [OpenAPI document](/openapi.json), and the running delivery at [`/ui/`](@/docs/ui.md). The approved-route
graph an overlay forms — nodes and the subnets each may carry — is the kind of node/edge structure you
can lay out and explore in the [algoglyph graph workbench](https://korczis.github.io/algoglyph/#/graph).

## How it is measured — tests and benchmarks

Two things are verified rather than assumed. First, **that the slug really is unprivileged** — the
method is to read the process's capability set and confirm `CAP_NET_ADMIN` is absent and
`/dev/net/tun` does not exist, rather than trusting the deployment file. Second, **the throughput
cost** — a userspace stack's lower ceiling and higher per-packet CPU are read from the runtime's own
counters over the whole process. The actual throughput ceiling, per-packet CPU, and the overhead
against a kernel-WireGuard baseline are *deferred* — not yet recorded under load.

## Related work and references

- *gVisor netstack* — the userspace TCP/IP implementation the pattern is commonly built on.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), whose protocol runs equally in a
  userspace engine.
- Tailscale — *userspace networking mode*, the deployment shape this design relies on in a slug;
  and its subnet-router and exit-node route-approval model.

See also [WireGuard](@/academy/glossary/wireguard.md), the tunnel the netstack carries;
[the overlay / tailnet](@/academy/glossary/overlay-tailnet.md) it joins; and
[routing](@/academy/glossary/routing.md), which decides where a dialed connection goes.
{% endraw %}
