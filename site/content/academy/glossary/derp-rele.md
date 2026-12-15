+++
title = "DERP (relé)"
description = "Designated Encrypted Relay for Packets: záloha, která přeposílá šifrovaný provoz overlaye, když dva peeri nemohou otevřít přímou cestu. Šifrované rámcování relé, výběr domovského regionu podle latence, cesta nejdřív-relé-pak-povýšení-na-přímou a proč je spojení přes relé rovnocenný režim, ne selhání. Koncové šifrování zůstává; relé vidí šifrovaný text, ne obsah."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/derp/"
source_digest = "f79df306a0a41dd22ec30a91d819698704dc03dffa368dc469c2b63b8acd6787"
tags = ["DERP", "relé", "TURN", "záloha", "domovský-region", "řídicí-plán"]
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
zakazuje — je to podporovaný, rovnocenný režim, ne selhání.

## Jak to funguje

[Průchod NAT](@/academy/glossary/pruchod-nat.md) otevře přímou cestu peer-to-peer, když to zapojené
NAT dovolí. Nedovolí vždy: symetrické NAT, carrier-grade NAT a přísné firewally mohou
[probíjení](@/academy/glossary/probijeni-der.md) zcela zmařit. Místo selhání overlay nasměruje
šifrovaný provoz přes relé, které oba peeri *dosáhnout* mohou — obvykle proto, že oba otevřeli spojení
odchozí, což každý NAT dovolí. Je to táž role, jakou plní standard TURN v rámci
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md); DERP je vlastní forma overlaye.

Relé je důvěryhodné jen k *přeposílání*, ne ke čtení. Protože je šifrování koncové mezi dvěma peery
WireGuardu, relé zachází se šifrotextem: dozví se, že dva uzly komunikují, kolik a kdy (metadata),
ne však obsah. To činí konkrétním rozdíl **řídicí plán versus datový plán**: relé je na datové cestě,
ale data jsou pro ně neprůhledná a rozhodnutí *kdo smí komu přeposílat* patří politice přístupu
řídicího plánu.

## Rámcování, regiony a cesta k povýšení

Zde je to prohloubení — mechanika, která dělá relé dost rychlým, aby bylo rovnocenné, a důvod, proč
se spojení přes relé nikdy nepovažuje za druhořadé selhání.

- **Šifrované rámcování relé.** Relé nepřeposílá syrové pakety naslepo. Peer se k relé připojí přes
  odchozí relaci TLS a mluví malým rámcovaným protokolem: každý rámec je adresován na *cílový veřejný
  klíč* a celá práce relé je doručit ten rámec tomu připojenému peeru, který drží odpovídající klíč.
  Relé tedy směruje podle klíče, nikoli podle IP — nepotřebuje znát adresaci overlaye — a protože je
  náklad už zašifrovaný WireGuardem, rámec, který nese, je šifrotext uvnitř relace TLS. Relé vidí
  obálky (který klíč mluví s kterým a kolik), nikdy dopisy.
- **Výběr domovského regionu podle latence.** Relé jsou uspořádána do **regionů** a každý peer změří
  svůj round-trip k kandidátským regionům a zvolí ten s nejnižší latencí jako svůj **domovský region**
  — region, na němž je dosažitelný a který oznámí řídicímu plánu. Dva peeri, kteří musí jet přes relé,
  se potkají v regionu, na němž se oba shodnou, obvykle v domovském regionu jednoho z nich. Volba podle
  naměřené latence, nikoli podle statického seznamu, je to, co brání, aby přeskok přes relé přidal víc
  zpoždění, než musí.
- **Nejdřív relé, pak povýšení na přímou.** Když relace začne, cestu přes relé lze použít *okamžitě* —
  oba peeri už jsou připojeni ke svým domovským relé, takže funkční cesta existuje dřív, než uspěje
  jakékoli probití. Na pozadí se peeri dál pokoušejí o přímý [průchod NAT](@/academy/glossary/pruchod-nat.md);
  ve chvíli, kdy se přímá cesta otevře, provoz na ni přejde a relé se zahodí. Spojení nikdy nečeká na
  probití a nikdy nezůstane přes relé déle, než musí. Pokud se přímá cesta později poruší (převázání
  NAT, změna sítě), relace může spadnout zpět na relé stejně hladce.
- **Proč je relé rovnocenné, ne selhání.** Protože jsou bajty tak či tak identicky šifrované a
  povýšení je automatické, je spojení přes relé správný provozní režim, ne degradovaný. Poctivým
  rozdílem je **latence a závislost na kapacitě relé**, ne bezpečnost. Dohlížený návrh proto stanoví
  chování *pod relé* — pomalý klient na vynuceném relé, relé na své kapacitě, přijatelné zhoršení, když
  existuje jen cesta přes relé — místo aby s relé zacházel jako s chybou k odstranění. Jediné relé je
  potenciální **jediný bod selhání**, takže produkční overlaye jich provozují několik.

## Příklad

Předpokládejme, že přímý pokus mezi edge a homeserverem selže (symetrický NAT na straně homeserveru). Oba
peeři už drží seznam regionů DERP, každý s odhadem round-tripu: region `fra` 18 ms, `ams` 24 ms,
`lhr` 29 ms (ilustrativní). Každý peer si zvolí region s nejnižší latencí jako svůj domovský a oznámí
jej; relayovaná cesta vede regionem, na němž se oba shodnou. Provoz teče *okamžitě* po té cestě přes
relé — relace nečeká. Bajty zůstávají end-to-end šifrované pod klíči WireGuardu peerů, takže relé
přeposílá šifrovaný text, který nedokáže přečíst. Mezitím peeri dál zkoušejí přímou cestu; uspěje-li
probití, tok tiše přejde na přímou cestu a relé se uvolní. Zhorší-li se místo toho zvolený region,
volič přejde na druhý nejlepší — tentýž podle ceny řazený výběr, jaký dělá hledání nejkratší cesty.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Slug okraje"]
    e["tailscaled"]
  end
  subgraph HOME["Origin: homeserver (přísný NAT)"]
    o["tailscaled"]
  end
  D(("Relé DERP · domovský region&lt;br/&gt;(směruje podle cílového klíče)"))
  e --&gt;|"TLS · rámcované, šifrované pakety ven"| D
  D --&gt;|"přeposlaný šifrotext"| o
  o --&gt;|"šifrovaná odpověď ven"| D
  D --&gt;|"přeposlaný šifrotext"| e
  e -. "stále zkoušet — povýšit na přímou, až uspěje probití" .-&gt; o
</pre>

<p class="fig-cap text-sm text-body-subtle">Oba peeri dosáhnou relé odchozí; to směruje každý rámec
ke klíči, který jej vlastní, a nese šifrotext, který nedokáže přečíst. Na pozadí peeri dál zkoušejí
přímou cestu a přejdou na ni ve chvíli, kdy uspěje probití.</p>

## Jeho role v edge návrhu

V článku [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md)
je cesta přes relé zárukou, že vystavený slug vždy dosáhne skrytého serveru, i když homeserver sedí za
NAT, který přímé probití zakazuje. Relé mění *trasu* datového plánu, nikdy jeho šifrování, což je
přesně ono oddělení [řídicího a datového plánu](@/academy/glossary/prekryvova-sit.md), o které se
článek opírá — relé je na datové cestě, ale data jsou pro ně neprůhledná, a *kdo smí komu přeposílat*
je stále rozhodnutí řídicího plánu. Cesta k povýšení na přímou je důvod, proč návrh může přijmout
start přes relé, aniž by navždy přijal latenci relé. Viz [WireGuard](@/academy/glossary/co-je-wireguard.md)
pro šifrování, které relé nikdy neprotne, a [průchod NAT](@/academy/glossary/pruchod-nat.md) pro
přímou cestu, z níž spadá a na niž povyšuje.

## Jak se to rozpoznává a analyzuje

Zda je spojení přímé, nebo přes relé, je vidět ve vlastní diagnostice spojení uzlu, což to činí
auditovatelným: lze potvrdit, že daný tok je přes relé, přes který region, a že relé je takové, které
politika povoluje. Pro bezpečnostní přezkum jsou užitečné otázky obranné — vidí relé jen šifrotext
(mělo by), je množina relé známá a ohraničená, neobjeví se nečekané relé a povýší tok na přímý, když
se přímá cesta zpřístupní. Všechny se odpovídají pozorováním, ne zkoušením relé na slabiny. Výběr
regionu je podle ceny řazená volba nad váženým grafem odhadů round-tripu, což je tentýž tvar výpočtu
jako hledání nejkratší cesty.

## Vyzkoušejte to naživo

Zda je cesta peeru přímá nebo přes relé a který region relé zvolilo, je pozorovatelné v běžícím
produktu: registr schopností přes [JSON API](@/docs/api-capabilities.md) a [MCP rozhraní](@/docs/mcp.md),
jeho kontrakt je [dokument OpenAPI](/openapi.json) a dodávka je na [`/ui/`](@/docs/ui.md). Výběr regionu je
podle ceny vedená volba nad váženým grafem — prozkoumejte ji v
[Dijkstra a A* porovnané](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) v pracovišti
algoglyphu.

## Jak se to měří — testy a benchmarky

Tvrzení relé se ověřují pozorováním diagnostiky, nikoli tvrzením. Test cesty přečte stav spojení
peera a tvrdí, že je přes *povolený* region a že nečekané relé by test neprošlo. Test povýšení
vynutí start přes relé a pak tvrdí, že tok přejde na přímou cestu, jakmile uspěje probití (a čistě
spadne zpět, poruší-li se přímá cesta). Kontrola důvěrnosti potvrdí, že relé zachází jen se
šifrotextem — náklad se na relé nikdy nedešifruje. **Přidaná latence cesty přes relé oproti přímé** a
propustnost, kterou jediné relé udrží pod zátěží, jsou benchmarky; konkrétní čísla jsou *odložena* do
měření proti nasazeným relé a nejsou zde vymýšlena.

## Související práce a reference

- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, standardní relé, jemuž DERP odpovídá.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, které kandidáty přes relé řadí pod přímé.
- Tailscale, dokumentace *DERP* a *How NAT traversal works* (2020).

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md)
pro relayovanou cestu okraj–origin, [překryvovou síť/tailnet](@/academy/glossary/prekryvova-sit.md)
pro řídicí plán, který relé volí, a [průchod NAT](@/academy/glossary/pruchod-nat.md), proč přímá
cesta není vždy dostupná.
{% endraw %}
