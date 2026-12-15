+++
title = "ICE"
description = "Interactive Connectivity Establishment: procedura, která sesbírá všechny kandidátní cesty mezi dvěma peery, zkouší je v deterministickém pořadí podle priority a ponechá první, která funguje — s přesným vzorcem priority, peer-reflexními kandidáty, regulérní vs agresivní nominací, Trickle ICE a restarty ICE."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/ice/"
source_digest = "575f3d2d7548e596cad59d1d89a59f25e5037901d1a0f4c587588844c852405c"
tags = ["ICE", "kandidát", "kontrola-spojení", "priorita", "RFC-8445", "trickle-ICE", "nominace", "restart-ICE"]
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
přes relé, když ne“ udělá jediný mechanismus, ne dvě oddělené větve kódu. Tato stránka popisuje tři
zdroje kandidátů a pak stroj, který rozhoduje a přizpůsobuje se: přesný vzorec priority, peer-reflexní
kandidáty zjištěné během kontrol, jak se dvojice nominuje, a dvě vylepšení — Trickle ICE a restart
ICE — jež ji činí použitelnou na skutečných, měnících se sítích.

## Jak to funguje — kandidáti: host, server-reflexní, peer-reflexní, relé

*Kandidát* je transportní adresa, kterou peer nabízí jako možný koncový bod. ICE rozeznává čtyři
druhy, každý z jiného zdroje:

- **Host kandidát** — adresa navázaná přímo na některé z vlastních síťových rozhraní peeru. Užitečný,
  když peeri sdílejí síť (dva stroje na jednom LAN žádný průchod nepotřebují).
- **Server-reflexní kandidát** — veřejná dvojice `adresa:port`, kterou odhalil STUN Binding request.
  Tento kandidát umožňuje přímou cestu přes dva NATy. Viz [STUN](@/academy/glossary/co-je-stun.md).
- **Peer-reflexní kandidát** — adresa *zjištěná během samotných kontrol*. Když kontrola spojení dorazí
  ze zdroje, který protějšek nikdy neohlásil (protože jej NAT na cestě přeložil), příjemce se dozví
  novou reflexní adresu a přidá ji jako kandidáta. Tyto nelze sesbírat předem; objeví se až po zahájení
  kontrol, což je jeden z důvodů, proč ICE kontroluje dál, místo aby rozhodlo jen z počátečního seznamu.
- **Relé kandidát** — adresa přidělená na relé (TURN, v tomto návrhu [DERP](@/academy/glossary/derp-rele.md)),
  které oba peeri dosáhnou. Je to záloha, která funguje vždy, když přímou cestu otevřít nelze.

Každý peer sesbírá své kandidáty a pošle je druhému koordinačním kanálem.

## Varianty a pokročilé techniky

**Vzorec priority.** ICE je deterministické, protože každý kandidát i každá dvojice má číslo. Priorita
jednoho kandidáta se řídí RFC 8445 přesně:

```text
priorita = (2^24) × preference_typu
         + (2^8)  × lokální_preference
         + (2^0)  × (256 − id_komponenty)
```

kde `preference_typu` je konvenčně 126 pro host, 110 pro peer-reflexní, 100 pro server-reflexní a 0
pro relé — takže přímá cesta vždy přebije relé — `lokální_preference` (0–65535) řadí vlastní rozhraní
peeru a `id_komponenty` je 1 pro první komponentu (RTP) a 2 pro druhou (RTCP). Priorita *dvojice* pak
kombinuje hodnoty obou peerů, kde `G` je priorita kandidáta řídicího agenta a `D` řízeného:

```text
priorita_dvojice = (2^32) × min(G, D) + 2 × max(G, D) + (G > D ? 1 : 0)
```

Oba agenti z toho spočítají totožný seřazený kontrolní seznam, což je to, co jim umožní sondovat v
zákrytu bez centrálního plánovače.

**Kontrolní seznam a nominace.** Peeri spouštějí *kontroly spojení* — STUN Binding requesty posílané
po každé dvojici kandidátů, nesoucí `MESSAGE-INTEGRITY` klíčované pověřením relace ICE — v pořadí
priority. Jeden peer je **řídicí** (controlling) agent, druhý **řízený** (controlled). Při
**regulérní nominaci** (RFC 8445, jediná forma, kterou definuje) nechá řídicí agent kontroly běžet,
vybere dvojici, která už uspěla, a pošle po ní ještě jednu kontrolu s příznakem `USE-CANDIDATE`, aby ji
nominoval. Starší **agresivní nominace** (RFC 5245, dnes zavržená) nastavila `USE-CANDIDATE` na *každé*
kontrole, takže se implicitně nominovala nejvýše prioritní dvojice, která zrovna uspěla — rychlejší
ustálení, ale s menší kontrolou nad tím, *která* dvojice vyhraje, a náchylné k poblikávání, dokud byly
vyšší kontroly ještě nevyřízené. Kontroly běží na pozadí dál, aby bylo možné přijmout lepší dvojici,
pokud se objeví.

**Trickle ICE (RFC 8838).** Sebrat všechny kandidáty dřív, než se pošle jediný — zvlášť relé kandidáta,
jenž vyžaduje okružní cestu k relé — přidá vteřiny ticha, než kontroly vůbec začnou. **Trickle ICE**
dovolí peerovi posílat kandidáty postupně, jak jsou sbíráni, a začít kontrolovat dvojice, které už umí
sestavit, se signálem *konec kandidátů* po dokončení sběru. Nemění výsledek, jen latenci: první host a
reflexní dvojice se často kontrolují, zatímco se relé kandidát ještě přiděluje.

**Restart ICE.** Cesta, která fungovala, se může přerušit — změní se rozhraní, ztratí se mapování NAT,
síť přepne z Wi-Fi na mobilní. ICE relaci nebourá; provede **restart ICE**: agent vygeneruje čerstvý
username fragment a heslo (`ufrag`/`pwd`), znovu sesbírá kandidáty a projede nový kontrolní seznam,
zatímco média dál tečou po staré zvolené dvojici, dokud neuspěje nová. Restart je také způsob, jak se
znovu rozhodnou role, kdyby se oba konce nějak domnívaly, že jsou řídicí.

## Řešený příklad

Dva peeri nabízejí každý hosta, server-reflexního a relé kandidáta a ICE sestaví kontrolní seznam:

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
na relé dvojici — ne jako chyba, ale jako další položka v pořadí priority. Kdyby NAT během kontroly
dvojice 2 přeložil zdroj jednoho peeru, protějšek by zaznamenal *peer-reflexního* kandidáta a přidal
novou, možná vyšší prioritní dvojici k vyzkoušení, než by se přímé cesty vzdal.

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
  N["4 · Nominuj první dvojici,&lt;br/&gt;která odpoví (USE-CANDIDATE)"]
  DIR(("přímá cesta&lt;br/&gt;(dvojice host / srflx)"))
  REL(("relé cesta&lt;br/&gt;(relé dvojice — záloha)"))
  HC --&gt; P
  SC --&gt; P
  RC --&gt; P
  P --&gt; CK
  CK --&gt;|"zjištěn peer-reflexní → nová dvojice"| P
  CK --&gt;|"přímá dvojice odpoví"| DIR
  CK --&gt;|"žádná přímá dvojice neodpoví"| REL
  DIR --&gt; N
  REL --&gt; N
</pre>


## Místo v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
zní poctivé tvrzení tak, že server je dosažitelný dvěma **rovnocennými cestami** — přímou a přes
relé. ICE je to, co z toho dělá jediný mechanismus: obě cesty jsou dvojice kandidátů na jednom
kontrolním seznamu a která z nich nese provoz, rozhoduje chování sítě, ne větev v aplikaci. Uzel
„nezkouší přímo a pak nepřepadá na zálohu“; spouští jedno seřazené hledání, v němž je relé prostě
dvojice s nižší prioritou. Proto se systém chová správně, ať je domácí server dosažitelný přímo,
nebo jen přes [DERP](@/academy/glossary/derp-rele.md), a proto [průchod NAT](@/academy/glossary/pruchod-nat.md)
celou věc popisuje jako volbu cesty, ne její otevírání. Reflexní kandidáty, které ICE spotřebovává,
pocházejí ze [STUN](@/academy/glossary/co-je-stun.md); úspěch přímé dvojice závisí na
[proražení díry](@/academy/glossary/probijeni-der.md).

## Jak se to rozpoznává a analyzuje

Diagnostika uzlu ukazuje zvolenou dvojici kandidátů, zda je přímá, nebo přes relé, a které kontroly
byly zkoušeny a selhaly — takže zvolená cesta je auditovatelná, ne neprůhledná. U dohlíženého
systému je analýza obranná: efektivní dosažitelnost se potvrzuje skutečnými negativními sondami
(cesta, kterou politika zakazuje, se zkusí a potvrdí se, že selže), ne předpokladem z toho, že by
se dva uzly spárovat mohly. Porozumět tomu, které dvojice existují a které ne, je smyslem; je to
ověření, ne útočný postup.

Strukturálně je ICE **hledání nejlepší-první** v prostoru dvojic kandidátů: každá dvojice má
prioritu (její „cenu“ obrácenou), seznam se prochází v pořadí priority a hledání končí u první
dvojice, která splní cíl — úspěšnou kontrolu spojení. Je to stejný tvar výpočtu jako hledání
nejkratší cesty nad váženým grafem, interaktivně prozkoumatelný v algoglyphově
[porovnání nejlepší-první a nejkratší cesty](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
a v [Dijkstře](https://korczis.github.io/algoglyph/#/p/dijkstra), v
[grafovém workbenchi](https://korczis.github.io/algoglyph/#/graph), kde se prioritně řazená hranice
ustálí na nejlepší dostupné cestě.

## Vyzkoušejte to naživo

Overlay, který tito kandidáti popisují, koordinuje řídicí rovina Majordomu. Její nástroje MCP jsou
popsány na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na
[`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Cena procedury je měřitelná, ne prohlášená. Spočtěte **dvojice kandidátů** sebrané na relaci a **dobu
do první nominované dvojice** (latenci navázání, kterou uživatel cítí) a porovnejte ji s Trickle ICE a
bez něj, abyste vyčíslili, co postupný sběr ušetří. Zaznamenejte **podíl relací, které nominují přímou
dvojici** oproti relé, členěný podle dvojice typů NAT, jako poctivé měřítko toho, jak často se průchod
relé vyhne. Čtenář, který chce konkrétní čísla pro toto nasazení, ať onu sondu projede přes skutečné
peery; konkrétní počty dvojic a latence jsou zde *odloženy*, ne vymyšleny.

## Související práce a reference

- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 5245 — *ICE (původní)*, včetně dnes zavržené agresivní nominace.
- RFC 8838 — *Trickle ICE: inkrementální výměna kandidátů*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 5389 / RFC 8489 — *Session Traversal Utilities for NAT (STUN)*, formát zpráv kontrol.

Viz také [STUN](@/academy/glossary/co-je-stun.md), který ICE dodává reflexní kandidáty;
[průchod NAT](@/academy/glossary/pruchod-nat.md), problém, který ICE řeší;
[proražení díry](@/academy/glossary/probijeni-der.md), tah, na němž přímá dvojice stojí;
[DERP](@/academy/glossary/derp-rele.md), relé, které je zálohovým kandidátem ICE; a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
