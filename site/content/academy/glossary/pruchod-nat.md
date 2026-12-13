+++
title = "Průchod NAT"
description = "Jak se dva stroje za překladem síťových adres navzájem dosáhnou: STUN ke zjištění vlastní veřejné adresy, proražení díry k otevření přímé cesty, ICE k jejímu výběru — a relé, když síť přímou cestu zakazuje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/nat-traversal/"
source_digest = "c9170968b0fd16847f09e726afd4186b810ce28582e43b0356ffab6df5e08ca1"
tags = ["NAT", "STUN", "ICE", "proražení-díry", "průchod"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/derp-rele/", "academy/glossary/co-je-wireguard/", "academy/glossary/co-je-stun/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/probijeni-der/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/nat-traversal/"
+++
{% raw %}
## Perex

**Průchod NAT** je soubor technik, jimiž dva stroje, které oba sedí za překladem síťových adres,
navážou spojení, přestože ani jeden nemá veřejnou adresu, na kterou by ho vnější host mohl vytočit.
Je to problém, od kterého celý návrh okraje začíná: domácí origin je za domácím NAT, takže ho z
internetu nelze dosáhnout přímo.

## Co dělá překlad síťových adres

Domácí nebo kancelářský router provádí **překlad síťových adres (NAT)**. Soukromá síť za ním používá
adresy neroutovatelné na veřejném internetu, takže router přepisuje zdrojovou adresu každého
odchozího paketu na svou jedinou veřejnou adresu a mapu si pamatuje, aby mohl přepsat odpověď zpět.
Mapa vznikne *jen* tehdy, když vnitřní host pošle paket ven. Pro nevyžádaný příchozí paket žádný
stálý záznam není, takže spojení otevřené z internetu nemá kam být doručeno. Proto je server doma ve
výchozím stavu nedosažitelný — a užitečně také bez veřejného útočného povrchu.

## Tři kroky průchodu

<pre class="mermaid">
flowchart TB
  subgraph A["Peer A — za NAT A"]
    a["host A"]
  end
  subgraph B["Peer B — za NAT B"]
    b["host B"]
  end
  S["Pomocník STUN&lt;br/&gt;(vidí veřejnou adresu:port)"]
  Co["Koordinátor&lt;br/&gt;(dosažitelný oběma)"]
  R(("Relé&lt;br/&gt;(záloha)"))
  a --&gt;|"1 · zjisti mou veřejnou adresu"| S
  b --&gt;|"1 · zjisti mou veřejnou adresu"| S
  a --&gt;|"2 · zaregistruj kandidáta"| Co
  b --&gt;|"2 · zaregistruj kandidáta"| Co
  a &lt;--&gt;|"3 · přímá cesta (dovolí-li NAT)"| b
  a &lt;--&gt;|"3' · cesta přes relé (nedovolí-li)"| R
  R &lt;--&gt; b
</pre>


1. **STUN — zjisti svou veřejnou adresu.** Každý peer pošle malý dotaz pomocníkovi **STUN** (Session
   Traversal Utilities for NAT), který ho vidí zvenčí a hlásí zpět veřejnou adresu a port, jež mu NAT
   přidělil. Jinak to o sobě peer nemůže vědět.
2. **Proražení díry — otevři mapu.** **Koordinátor** dosažitelný oběma peery řekne každému, ať v týž
   okamžik pošle odchozí paket proti druhému. Každý router při pohledu na odchozí provoz otevře mapu;
   oba proudy se potkají uprostřed. Ani jeden peer „nepřijal příchozí spojení“ v obvyklém smyslu — oba
   zahájili odchozí.
3. **ICE — vyber cestu, která funguje.** **Interactive Connectivity Establishment (ICE)** posbírá
   každou kandidátní cestu (lokální, reflexivní přes STUN, přes relé), zkouší je v pořadí priority a
   nechá si první, která uspěje.

## Proč přímá cesta není zaručena — a relé, které následuje

Běžná zkratka říká „používá to UDP, tedy je to vždy proražitelné.“ To je nepravda. Zda lze otevřít
přímou cestu, závisí na *chování* zapojených NAT. Symetrický NAT přidělí jiný vnější port na každý
cíl, takže port zjištěný přes STUN neodpovídá tomu, který peer musí dosáhnout; carrier-grade NAT a
přísné firewally maří proražení jinak. Pro ty případy **relé** přeposílá (stále šifrovaný) provoz
mezi peery. V návrhu okraje je relé [DERP](@/academy/glossary/derp-rele.md) a je to podporovaná,
plnohodnotná cesta — ne selhání. Poctivý model jsou dvě rovnocenné cesty: přímá, když to síť dovolí,
a přes relé, když ne.

## Jak se to rozpoznává a analyzuje

Průchod je pozorovatelný, a to je, co ho činí auditovatelným, ne kouzelným. Z vlastní diagnostiky
uzlu lze vidět, kterou kandidátní cestu ICE vybral, zda je přímá nebo přes relé, a jakou
reflexivní adresu STUN používá. Pro dohlížený systém je užitečná analýza obranná: účinná
dosažitelnost mezi uzly se ověřuje skutečnými negativními sondami — pokusem o spojení, které by
politika měla zakázat, s potvrzením, že selže — ne předpokladem z toho, že dva uzly jsou ve stejném
overlayi. To je pochopení a ověření, ne útočný postup: jde o to vědět a umět doložit, které cesty
existují a které ne.

## Příklad krok za krokem

Vezměme proton za NAT P a edge slug za NAT E (ilustrativní adresy). Privátní adresa protonu je
`10.0.0.12:41641`. Dotaz STUN vrátí jeho server-reflexní adresu `203.0.113.7:51820` — mapování,
které NAT P otevřel pro onen odchozí dotaz. Edge se stejně dozví svou reflexní adresu
`198.51.100.9:51820`. Koordinátor předá každému peeru reflexního kandidáta toho druhého. Pokud oba
NATy drží pro nové cíle stejný vnější port (mapování nezávislé na koncovém bodu), současné odchozí
pakety dopadnou na otevřená mapování a vznikne přímá cesta. Pokud NAT P přiděluje *nový* vnější port
pro každý cíl (závislé na adrese a portu, „symetrické"), port, který edge dostal, je v okamžiku
odeslání už neplatný, přímý pokus selže a ICE místo toho ponechá relayovaného kandidáta. Oba výsledky
jsou správné; liší se jen cesta.

## Vyzkoušejte to naživo

Overlay, do něhož uzel vstupuje, vybraná cesta a to, zda je přímá nebo přes relé, jsou pozorovatelné
v běžícím produktu: registr schopností přes [JSON API](@/docs/api-capabilities.md) a
[MCP](@/docs/mcp.md), jeho kontrakt je [dokument OpenAPI](/openapi.json) a dodávka je na
[/ui/](/ui/). Prioritně řazené prohledávání kandidátů je best-first prohledávání malého grafu —
spusťte si [Dijkstru a A* vedle sebe](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
a uvidíte, proč se ponechává první úspěšný kandidát.

## Související práce a reference

- RFC 5389 — *STUN: Session Traversal Utilities for NAT*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 3022 — *Traditional IP Network Address Translator*.
- Tailscale, *How NAT traversal works* (2020).

Viz též paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md),
který na průchodu závisí pro cestu okraj–origin, a [WireGuard](@/academy/glossary/co-je-wireguard.md),
protokol, jehož šifrovaný tunel průchod nese.
{% endraw %}
