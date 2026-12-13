+++
title = "Academy"
description = "The technical papers and the glossary behind Majordomus. Long-form design records with interactive figures, and a term-by-term reference, each piece bilingual where the argument is the owner's own."
sort_by = "weight"
template = "academy.html"
weight = 6
+++
{% raw %}
The academy is where a design is written down in full and kept honest: a technical report states
what was decided, why, and — as plainly — what is not yet true, and a glossary gives every term
the report leans on its own page, so a reader can follow one idea without reading the whole
paper. Nothing here is a brochure. A claim that is only designed says so; a claim that is built
but not yet proven in production says that too.

The first report, **[Fronting a Home Origin from a PaaS Edge](@/academy/papers/mj-tr-0257.md)**,
is the design record of ADR 0257: how one small, internet-exposed platform slug becomes an
authenticated edge in front of a home server that sits behind NAT, reachable only over an
encrypted overlay. The [glossary](@/academy/glossary/_index.md) explains the networking it
rests on — NAT traversal, WireGuard, relays, and the security posture that gates it.
{% endraw %}
