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

## What the kernel normally does, and why the slug cannot ask

In the ordinary arrangement, an application calls `connect()` and the kernel does the rest: it
consults the routing table, decides the packet belongs on the VPN interface, hands it to the TUN
device, from which the VPN daemon reads it, encrypts it, and sends the ciphertext out a real
interface. Three of those steps need privilege the slug does not have: **creating** the TUN device,
**writing** the routing table so traffic is steered onto it, and **binding** low-level sockets. In a
locked-down container these operations fail outright. The design cannot require the platform to grant
`NET_ADMIN`, both because many platforms refuse and because a process that *can* rewrite the host's
routing table has a far larger blast radius than an authenticated edge should.

## The mechanism: a netstack in the process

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

**Worked example (illustrative).** The edge slug runs as PID 1 in a container with no added
capabilities (`CAP_NET_ADMIN` absent, `/dev/net/tun` not present). A request arrives that must reach
the origin at the overlay address `100.64.0.12:443`. The reverse proxy does not `connect()` to it;
it asks the userspace client to dial `100.64.0.12:443`. The netstack frames the SYN, the WireGuard
engine encrypts it into a UDP datagram addressed to the origin's discovered endpoint
`198.51.100.7:41641`, and the slug's one allowed socket sends it. To the platform, the slug is a
normal process making a normal outbound UDP flow.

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


## How it is recognised and analysed

The path a connection took is readable from the client's own diagnostics: a userspace client reports
its netstack connections and the discovered endpoints they ride on, distinct from any kernel-mode
interface. Two things are worth verifying rather than assuming. First, **that the slug really is
unprivileged** — a design that quietly fell back to requiring `NET_ADMIN` would have a larger threat
surface than claimed, so the absence of the capability is checked, not trusted. Second, **the
throughput cost** — a userspace stack copies and processes each packet in the process rather than in
the kernel's optimised path, so it has a lower ceiling and higher per-packet CPU; this is read from
the runtime's own counters, not inferred. The analysis is of one's own slug, at the level of
understanding and measurement.

## Its role in the edge design

In [Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md), the edge is a single
process on a platform that grants no network privilege. Userspace networking is the enabling fact:
it is why "the slug is a node of the tailnet" is true without the slug being privileged. It also
sharpens an honest claim in the paper — the slug is *the application plus its userspace overlay
client in one process*, so its resource use must be measured over the whole runtime, which ties
directly to [scale-to-zero](@/academy/glossary/scale-to-zero.md) cold starts and to how the overlay is
built in [the tailnet](@/academy/glossary/overlay-tailnet.md).

## Use it live

The overlay client the control plane coordinates is reachable through the Majordomus surfaces: the
MCP tools at [the MCP surface](@/docs/mcp.md), the [capability registry](@/docs/api-capabilities.md),
the [OpenAPI document](/openapi.json), and the running delivery at [/ui/](/ui/).

## Related work and references

- *gVisor netstack* — the userspace TCP/IP implementation the pattern is commonly built on.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), whose protocol runs equally in a
  userspace engine.
- Tailscale — *userspace networking mode*, the deployment shape this design relies on in a slug.

See also [WireGuard](@/academy/glossary/wireguard.md), the tunnel the netstack carries;
[the overlay / tailnet](@/academy/glossary/overlay-tailnet.md) it joins; and
[routing](@/academy/glossary/routing.md), which decides where a dialed connection goes.
{% endraw %}
