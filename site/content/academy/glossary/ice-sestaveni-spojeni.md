+++
title = "ICE"
description = "Interactive Connectivity Establishment: procedura, která sesbírá všechny kandidátní cesty mezi dvěma peery, zkouší je v deterministickém pořadí podle priority a ponechá první, která funguje — vyjednávání řídicí roviny, jež z faktů STUN a z relé udělá jednu zvolenou cestu."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/ice/"
source_digest = "4bc1c2e83b8dccc7a0e5c283e229f521d8771b501d24a84f91353f36d364a02f"
tags = ["ICE", "kandidát", "kontrola-spojení", "priorita", "RFC-8445"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/co-je-stun/", "academy/glossary/probijeni-der/", "academy/glossary/derp-rele/"]
[extra.translations]
en = "academy/glossary/ice/"
+++
{% raw %}
## Perex

**ICE** (Interactive Connectivity Establishment) je procedura, která vezme hrubé fakty, jež o sobě
dva peeri nasbírali — své lokální adresy, své reflexní adresy ze [STUN](@/academy/glossary/co-je-stun.md)
a případné přidělené relé — a udělá z nich jednu funkční cestu. Dělá to bez hádání: vyjmenuje
každou dvojici kandidátů, přiřadí jí deterministickou prioritu, sondu je v tomto pořadí a ponechá
první dvojici, která uspěje. ICE je vyjednávání řídicí roviny, které z „přímo, když to síť dovolí,
přes relé, když ne" udělá jediný mechanismus, ne dvě oddělené větve kódu.

## Kandidáti: host, server-reflexní, relé

*Kandidát* je transportní adresa, kterou peer nabízí jako možný koncový bod. ICE rozeznává tři
druhy, každý z jiného zdroje:

- **Host kandidát** — adresa navázaná přímo na některé z vlastních síťových rozhraní peeru. Užitečný,
  když peeri sdílejí síť (dva stroje na jednom LAN žádný průchod nepotřebují).
- **Server-reflexní kandidát** — veřejná dvojice `adresa:port`, kterou odhalil STUN Binding request.
  Tento kandidát umožňuje přímou cestu přes dva NATy. Viz [STUN](@/academy/glossary/co-je-stun.md).
- **Relé kandidát** — adresa přidělená na relé (TURN, v tomto návrhu [DERP](@/academy/glossary/derp-rele.md)),
  které oba peeri dosáhnou. Je to záloha, která funguje vždy, když přímou cestu otevřít nelze.

Každý peer sesbírá své kandidáty a pošle je druhému koordinačním kanálem.

## Vzorec priority a kontrolní seznam

ICE spáruje každého kandidáta peeru s každým kandidátem protějšku a vytvoří *kontrolní seznam*
(check list). Každá dvojice dostane prioritu spočtenou ze tří věcí: z **preference typu** (host se
preferuje před server-reflexním, ten před relé, protože přímá cesta je levnější než přes relé), z
**lokální preference** (k uspořádání vlastních rozhraní peeru) a z **komponenty** datového toku.
Dvojice se seřadí podle priority a peeri spouštějí *kontroly spojení* — STUN Binding requesty
posílané *po samotné dvojici kandidátů* — v tomto pořadí. Jeden peer je **řídicí** (controlling)
agent, druhý **řízený** (controlled); řídicí agent *nominuje* dvojici, která uspěla, a jakmile se
oba shodnou, tato dvojice nese média. Kontroly běží na pozadí dál, aby bylo možné přijmout lepší
dvojici, pokud se objeví.

**Řešený příklad (ilustrační).** Dva peeri nabízejí každý hosta, server-reflexního a relé kandidáta:

<div class="overflow-x-auto" tabindex="0">

| Dvojice | Lokální druh | Vzdálený druh | Priorita (ilustrační) | Zkoušeno |
|---------|-------------|---------------|-----------------------|----------|
| 1 | host | host | nejvyšší | první — selže (různé sítě) |
| 2 | srflx | srflx | vysoká | druhá — uspěje, dovolí-li NATy |
| 3 | srflx | relé | střední | třetí — jen selže-li dvojice 2 |
| 4 | relé | relé | nejnižší | poslední — vždy dosažitelná |

</div>


Seřazený seznam se zkouší shora dolů; ponechá se první dvojice, která odpoví na svou kontrolu
spojení. V tomto příkladu symetrický NAT na kterékoli straně shodí dvojice 1 a 2 a peeri se ustálí
na relé dvojici — ne jako chyba, ale jako další položka v pořadí priority.

## Proč je to hledání nejlepší-první

Strukturálně je ICE **hledání nejlepší-první** v prostoru dvojic kandidátů: každá dvojice má
prioritu (její „cenu" obrácenou), seznam se prochází v pořadí priority a hledání končí u první
dvojice, která splní cíl — úspěšnou kontrolu spojení. Relé je na dně pořadí právě proto, že je
nejdražší, ale nejspolehlivější hranou. Je to stejný tvar výpočtu jako hledání nejkratší cesty nad
váženým grafem a lze jej interaktivně prozkoumat v algoglyphově
[porovnání nejlepší-první a nejkratší cesty](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
a v [Dijkstře](https://korczis.github.io/algoglyph/#/p/dijkstra), kde se prioritně řazená hranice
ustálí na nejlepší dostupné cestě.

## Diagram

<pre class="mermaid">
flowchart TB
  subgraph GATHER["1 · Sběr kandidátů (každý peer)"]
    HC["host kandidát&lt;br/&gt;(lokální rozhraní)"]
    SC["server-reflexní&lt;br/&gt;(přes STUN)"]
    RC["relé&lt;br/&gt;(přes DERP / TURN)"]
  end
  P["2 · Párování a priorita&lt;br/&gt;(typ · lokální · komponenta)"]
  CK["3 · Seřazené kontroly spojení&lt;br/&gt;(STUN po každé dvojici)"]
  N["4 · Nominuj první dvojici,&lt;br/&gt;která odpoví"]
  DIR(("přímá cesta&lt;br/&gt;(dvojice host / srflx)"))
  REL(("relé cesta&lt;br/&gt;(relé dvojice — záloha)"))
  HC --&gt; P
  SC --&gt; P
  RC --&gt; P
  P --&gt; CK
  CK --&gt;|"přímá dvojice odpoví"| DIR
  CK --&gt;|"žádná přímá dvojice neodpoví"| REL
  DIR --&gt; N
  REL --&gt; N
</pre>


## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
zní poctivé tvrzení tak, že server je dosažitelný dvěma **rovnocennými cestami** — přímou a přes
relé. ICE je to, co z toho dělá jediný mechanismus: obě cesty jsou dvojice kandidátů na jednom
kontrolním seznamu a která z nich nese provoz, rozhoduje chování sítě, ne větev v aplikaci. Uzel
„nezkouší přímo a pak nepřepadá na zálohu"; spouští jedno seřazené hledání, v němž je relé prostě
dvojice s nižší prioritou. Proto se systém chová správně, ať je domácí server dosažitelný přímo,
nebo jen přes [DERP](@/academy/glossary/derp-rele.md), a proto [průchod NAT](@/academy/glossary/pruchod-nat.md)
celou věc popisuje jako volbu cesty, ne její otevírání.

## Jak se to rozpoznává a analyzuje

Diagnostika uzlu ukazuje zvolenou dvojici kandidátů, zda je přímá, nebo přes relé, a které kontroly
byly zkoušeny a selhaly — takže zvolená cesta je auditovatelná, ne neprůhledná. U dohlíženého
systému je analýza obranná: efektivní dosažitelnost se potvrzuje skutečnými negativními sondami
(cesta, kterou politika zakazuje, se zkusí a potvrdí se, že selže), ne předpokladem z toho, že by
se dva uzly spárovat mohly. Porozumět tomu, které dvojice existují a které ne, je smyslem; je to
ověření, ne útočný postup.

## Vyzkoušejte to naživo

Overlay, který tito kandidáti popisují, koordinuje řídicí rovina Majordomu. Její nástroje MCP jsou
popsány na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na
[/ui/](/ui/).

## Související práce a reference

- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8838 — *Trickle ICE: inkrementální výměna kandidátů*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 5389 — *Session Traversal Utilities for NAT (STUN)*.

Viz také [STUN](@/academy/glossary/co-je-stun.md), který ICE dodává reflexní kandidáty;
[průchod NAT](@/academy/glossary/pruchod-nat.md), problém, který ICE řeší;
[proražení díry](@/academy/glossary/probijeni-der.md), tah, na němž přímá dvojice stojí;
[DERP](@/academy/glossary/derp-rele.md), relé, které je zálohovým kandidátem ICE; a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
