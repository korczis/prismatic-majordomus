+++
title = "DERP (relé)"
description = "Designated Encrypted Relay for Packets: záloha, která přeposílá šifrovaný provoz overlaye, když dva peeri nemohou otevřít přímou cestu. Koncové šifrování zůstává; relé vidí šifrovaný text, ne obsah."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/derp/"
source_digest = "b573bdcd5765bd267047464a2ba36d6c836724aca779630350857bdf0b48ca03"
tags = ["DERP", "relé", "TURN", "záloha", "řídicí-plán"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/co-je-wireguard/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/probijeni-der/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/derp/"
+++
{% raw %}
## Perex

**DERP** — Designated Encrypted Relay for Packets — je relé, které overlay použije, když dva peeri
nemohou otevřít přímou cestu. Přeposílá jejich provoz přes server dosažitelný oběma. Provoz zůstává
koncově šifrovaný [WireGuardem](@/academy/glossary/co-je-wireguard.md); relé přenáší šifrovaný text a
nemůže ho číst. DERP je důvod, proč návrh okraje umí slíbit dosažitelnost, i když síť přímé spojení
zakazuje — je to podporovaný režim, ne selhání.

## Proč je relé někdy jediná cesta

[Průchod NAT](@/academy/glossary/pruchod-nat.md) otevře přímou cestu peer-to-peer, když to zapojené
NAT dovolí. Nedovolí vždy: symetrické NAT, carrier-grade NAT a přísné firewally mohou proražení
zcela zmařit. Místo selhání overlay nasměruje šifrovaný provoz přes relé, které oba peeri *dosáhnout*
mohou — obvykle proto, že oba otevřeli spojení odchozí, což každý NAT dovolí. Je to táž role, jakou
plní standard TURN v rámci ICE; DERP je vlastní forma overlaye.

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Slug okraje"]
    e["tailscaled"]
  end
  subgraph HOME["Origin: proton (přísný NAT)"]
    o["tailscaled"]
  end
  D(("Relé DERP&lt;br/&gt;(veřejné, dosažitelné oběma)"))
  e --&gt;|"šifrované pakety ven"| D
  D --&gt;|"přeposlaný šifrotext"| o
  o --&gt;|"šifrovaná odpověď ven"| D
  D --&gt;|"přeposlaný šifrotext"| e
</pre>


## Co relé vidí a nevidí

Relé je důvěryhodné jen k *přeposílání*, ne ke čtení. Protože je šifrování koncové mezi dvěma peery
WireGuardu, relé zachází se šifrotextem: dozví se, že dva uzly komunikují, kolik a kdy (metadata),
ne však obsah. To činí konkrétním rozdíl **řídicí plán versus datový plán**: relé je na datové cestě,
ale data jsou pro ně neprůhledná a rozhodnutí *kdo smí komu přeposílat* patří politice přístupu
řídicího plánu.

## Cena a chování

Relayovaná cesta přidá latenci a závislost na kapacitě relé. Overlay se proto na pozadí stále pokouší
povýšit na přímou cestu a relé používá, jen dokud musí. Dohlížený návrh musí přesto definovat chování
pod relé: pomalý klient na vynuceném relé, relé na své kapacitě a přijatelné zhoršení, když existuje
jen relayovaná cesta. Relé je také potenciální **jediný bod selhání**, je-li jen jedno, takže
produkční overlaye jich provozují několik.

## Jak se to rozpoznává a analyzuje

Zda je spojení přímé, nebo přes relé, je vidět ve vlastní diagnostice spojení uzlu, což to činí
auditovatelným: lze potvrdit, že daný tok je přes relé, přes které relé, a že relé je takové, které
politika povoluje. Pro bezpečnostní přezkum jsou užitečné otázky obranné — vidí relé jen šifrotext
(mělo by), je množina relé známá a ohraničená a neobjeví se nečekané relé — a všechny se odpovídají
pozorováním, ne zkoušením relé na slabiny.

## Příklad — výběr regionu a záloha

Předpokládejme, že přímý pokus mezi edge a protonem selže (symetrický NAT na straně protonu). Oba
peeři už drží seznam regionů DERP, každý s odhadem round-tripu: region `fra` 18 ms, `ams` 24 ms,
`lhr` 29 ms (ilustrativní). Každý peer si zvolí region s nejnižší latencí jako svůj domovský a
oznámí jej; relayovaná cesta vede regionem, na němž se oba shodnou. Bajty zůstávají end-to-end
šifrované pod klíči WireGuardu peerů, takže relé přeposílá šifrovaný text, který nedokáže přečíst.
Zhorší-li se zvolený region, volič přejde na druhý nejlepší — tentýž podle ceny řazený výběr, jaký
dělá hledání nejkratší cesty.

## Vyzkoušejte to naživo

Zda je cesta peeru přímá nebo přes relé a který region relé zvolilo, je pozorovatelné v běžícím
produktu: registr schopností přes [JSON API](@/docs/api-capabilities.md) a [MCP](@/docs/mcp.md),
jeho kontrakt je [dokument OpenAPI](/openapi.json) a dodávka je na [/ui/](/ui/). Výběr regionu je
podle ceny vedená volba nad váženým grafem — viz
[Dijkstra a A* porovnané](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## Související práce a reference

- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, standardní relé, jemuž DERP odpovídá.
- RFC 8445 — *ICE*, které kandidáty přes relé řadí pod přímé.
- Tailscale, dokumentace *DERP* a *How NAT traversal works* (2020).

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md)
pro relayovanou cestu okraj–origin a [průchod NAT](@/academy/glossary/pruchod-nat.md), proč přímá
cesta není vždy dostupná.
{% endraw %}
