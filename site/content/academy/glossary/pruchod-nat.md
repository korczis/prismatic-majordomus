+++
title = "Průchod NAT"
description = "Jak se dva stroje za překladem síťových adres navzájem dosáhnou: STUN ke zjištění vlastní veřejné adresy, proražení díry k otevření přímé cesty, ICE k jejímu výběru — a relé, když síť přímou cestu zakazuje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/nat-traversal/"
source_digest = "9ddc0b4b250bcc825a8f11f810861dfbdb1499f07063de4e4093847c323c5fa1"
tags = ["NAT", "STUN", "ICE", "proražení-díry", "průchod"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/derp-rele/", "academy/glossary/co-je-wireguard/"]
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
