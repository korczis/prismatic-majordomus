+++
title = "Jediný bod selhání"
description = "Komponenta, jejíž ztráta položí celou cestu. Kde návrh edge soustřeďuje riziko — jediný vystavený slug, relé na relé cestě, jediný server — a kde záměrně ne; a jak se jediný bod selhání najde, místo aby se předpokládal."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/single-point-of-failure/"
source_digest = "815f6b163d91117f52573549b25b7308400b6311f6baeb000875c047445fe262"
tags = ["SPOF", "dostupnost", "spolehlivost", "režimy-selhání", "odolnost"]
related = ["academy/glossary/skalovani-na-nulu/", "academy/glossary/kontrola-zdravi-a-prepnuti/", "academy/glossary/turn-rele/"]
[extra.translations]
en = "academy/glossary/single-point-of-failure/"
+++
{% raw %}
## Perex

**Jediný bod selhání** (single point of failure, SPOF) je jedna komponenta, jejíž ztráta položí celou
cestu, která na ní závisí: když se zastaví, zastaví se vše po proudu, ať je cokoli dalšího sebezdravější.
Pojmenovat SPOFy návrhu není pesimismus — je to jediný upřímný způsob, jak říci, na čem dostupnost
návrhu vlastně stojí. Vzor edge v této akademii některé jediné body selhání záměrně *zavádí* výměnou za
jiné vlastnosti a jiné zavést odmítá. Hodnota pojmu je, že otázku „je to spolehlivé?" promění na
konkrétní, kontrolovatelnou: *vyjmenuj komponenty na cestě a u každé se zeptej, co stojí její ztráta.*

## SPOF je vlastnost cesty, ne krabice

Spolehlivost není číslo, které lze přilepit k serveru; je to vlastnost *cesty*, kterou požadavek jde.
Komponenta je SPOF **pro danou cestu**, pokud ta cesta nemá alternativu, která se jí vyhne. Táž krabice
může být SPOF na jedné cestě a ne na jiné: relé je SPOF pro relé cestu a pro přímou cestu nepodstatné.
Metoda je tedy vždy: zafixuj cestu, vyjmenuj její skoky a u každého skoku se zeptej, zda cesta přežije
jeho ztrátu. Návrh bez SPOFu na cestě má někde druhý způsob, jak udělat každý skok — což stojí peníze a
koordinaci, takže je to volba, ne výchozí stav.

## Kde edge soustřeďuje riziko

Vzor edge dělá některá záměrná soustředění rizika a článek je výslovně pojmenovává:

<div class="overflow-x-auto rounded-base border border-default my-6" tabindex="0" role="region" aria-label="Komponenty edge a zda je každá jediným bodem selhání v první verzi">
<table class="w-full min-w-[40rem] text-left text-sm">
<thead class="bg-neutral-secondary-soft font-mono text-xs uppercase tracking-wide text-body-subtle"><tr><th scope="col" class="px-4 py-3">Komponenta</th><th scope="col" class="px-4 py-3">Co stojí její ztráta</th><th scope="col" class="px-4 py-3">SPOF v první verzi?</th></tr></thead>
<tbody class="divide-y divide-default">
<tr class="align-top"><td class="px-4 py-3 text-heading">Vystavený slug (edge)</td><td class="px-4 py-3 text-body">Žádný vstup; server je z internetu nedosažitelný.</td><td class="px-4 py-3 font-mono text-xs">ano</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">Jediný server</td><td class="px-4 py-3 text-body">Není co obsloužit; edge nemá kam přeposlat.</td><td class="px-4 py-3 font-mono text-xs">ano</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">DERP relé</td><td class="px-4 py-3 text-body">Zlomí se jen <em>relé</em> cesta; přímá cesta je nedotčena.</td><td class="px-4 py-3 font-mono text-xs">jen cesta</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">Řídicí rovina</td><td class="px-4 py-3 text-body">Žádná nová seznámení; navázané session datové roviny pokračují.</td><td class="px-4 py-3 font-mono text-xs">částečně</td></tr>
</tbody>
</table>
</div>

Dva z nich jsou v první verzi přijaté SPOFy: jediný slug a jediný server. To je záměrné rozhodnutí o
rozsahu, ne opomenutí — vyvažování platí jen pro prokazatelně zaměnitelné servery a první verze má po
jednom. Relé je SPOF jen pro relé cestu, a proto je funkční *přímá* cesta vlastností odolnosti, ne jen
latence.

## Škálování na nulu a jediný server upřímně přidávají riziko

Dvě rozhodnutí jinde v návrhu dostupnostní riziko *zvyšují* a účetnictví to musí přiznat.
[Škálování na nulu](@/academy/glossary/skalovani-na-nulu.md) znamená, že edge může být při nečinnosti
zastaven, takže první požadavek po nečinnosti zaplatí studený start a edge je krátce fakticky nedostupný,
než se probudí. Jediný server znamená, že není druhý server, na nějž by se dalo
[přepnout](@/academy/glossary/kontrola-zdravi-a-prepnuti.md); nezdravý server je výpadek, ne degradovaný
režim. Ani jedno není špatně — obojí něco kupuje — ale návrh, který by tvrdil vysokou dostupnost, a
přitom stál na slugu škálovaném na nulu před jediným serverem, by tvrdil něco, co nepostavil.

## Dopad a vzory redundance, které SPOF odstraní

SPOF je začátek otázky, ne její konec; další otázkou je **dopad** (blast radius) — jak daleko se
selhání rozšíří, jakmile jediný bod padne. Dvě komponenty mohou být každá SPOF, a přitom se dopadem
divoce lišit: ztráta slugu položí jednu cestu, zatímco ztráta pověření, sdíleného hostitele, regionu
nebo řídicí roviny umí položit *mnoho* cest naráz, protože jsou **sdíleným osudem**. Zúžit dopad je
práce **přepážek** — izolovat komponenty tak, aby jedno selhání nemohlo kaskádovat do sousedů — a
proto tabulka výše zaznamenává nejen *je to SPOF*, ale i *co stojí její ztráta*.

Odstranit SPOF znamená přidat druhý způsob, jak udělat její skok, a standardní vzory se liší cenou i
tím, co vyžadují:

- **Aktivní–pasivní.** Záskok převezme, když primár selže. Snadné na úvahu, ale samo přepnutí stojí
  čas *detekce + povýšení* a připravenost záskoku se musí prokázat, ne předpokládat.
- **Aktivní–aktivní.** Dva či více členů obsluhuje naráz. Odstraní zpoždění přepnutí, ale vyžaduje
  **prokazatelně zaměnitelné** členy a obranu proti
  [split-brain](@/academy/glossary/kontrola-zdravi-a-prepnuti.md).
- **N+1 / N+k.** Dost rezervní kapacity, aby vstřebala jednu (nebo k) ztrát, aniž by se přeživší
  přetížili — redundance dimenzovaná na zátěž, ne jen na počet.
- **Kvórum.** Lichá sada, jež zůstane správná, dokud přežívá většina, vzor pro stav, jenž se nesmí
  rozdělit.

Každý z nich potřebuje členy, kteří jsou opravdu zaměnitelní, což je přesně ta předběžná podmínka,
již první verze dosud nesplňuje — a tak jsou SPOFy jediného slugu a jediného serveru **pojmenovány a
jejich zmírnění označeno jako *odložené***, místo aby se tiše zalepily. V té upřímnosti je pointa:
pojmenovaný SPOF s odloženým zmírněním je pravdivý návrh, s nímž čtenář počítá; *nepojmenovaný* je
skrytý výpadek, jenž někoho čeká překvapit. Tabulka na této stránce je ta upřímnost učiněná čitelnou.

## Řešený příklad

*Ilustrační; skoky a jejich SPOF status se čtou z topologie první verze, ne z měření dostupnosti.*

Vystopuj jeden požadavek a označ každý skok, který je pro něj SPOF.
Klient dosáhne slugu přes HTTPS (slug je SPOF — bez slugu žádný vstup); slug autentizuje a přepošle přes
overlay; je-li přímá cesta otevřená, server je další a jediný další SPOF; je-li přímá cesta blokovaná a
požadavek jde přes relé, relé se pro *tento* požadavek přidá na seznam. Relé cesta má tedy tři SPOFy
(slug, relé, server) a přímá cesta dva (slug, server). Upřímná výsledná dostupnost je omezena *součinem*
dostupností jednotlivých skoků na té cestě, která se právě používá — a proto odstranit relé z běžného
případu udržením zdravé přímé cesty má pro dostupnost stejnou cenu jako pro latenci.

## Diagram

<pre class="mermaid">
flowchart LR
  C["Klient"]
  S["Slug edge&lt;br/&gt;(SPOF)"]
  R(["DERP relé&lt;br/&gt;(SPOF pro relé cestu)"])
  O["Server (homeserver)&lt;br/&gt;(SPOF)"]
  C --&gt; S
  S --&gt;|"přímá cesta"| O
  S -. "relé cesta (přidá SPOF)" .-&gt; R
  R -.-&gt; O
</pre>


## Jak se to rozpoznává a analyzuje

SPOF se najde, ne hádá, dvěma doplňujícími se metodami. **Analýza závislostí** projde cestu staticky:
vyjmenuj každou komponentu, které se požadavek dotkne, a u každé se zeptej, zda existuje alternativa —
odpověď se čte z topologie, ne z optimismu. **Injektáž poruch** to prokáže dynamicky: *negativní sonda*
záměrně odstraní nebo zablokuje komponentu a zaznamená, co se zlomí a jak daleko dosáhne dopad. Negativní
sonda je upřímný test, protože o návrhu víme, že snese ztrátu, teprve jakmile se ztráta nasimuluje a
systém se pozoruje, jak degraduje tak, jak návrh tvrdil — tatáž disciplína, jakou overlay používá pro
dosažitelnost, kde se zakázaná cesta prokáže, že selže, místo aby se předpokládala. U dohlíženého systému
je to porozumění a důkaz odolnosti, nikdy pozvánka způsobit výpadek v produkci.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md) je
účetnictví SPOFů částí toho, co brání návrhu v nadsazování. Relé, [TURN](@/academy/glossary/turn-rele.md) a
zobecněné [DERP relé](@/academy/glossary/derp-rele.md) existují právě proto, aby ztráta *přímé* cesty nebyla
ztrátou spojení — relé cesta je odpovědí návrhu na jeden režim selhání, i když sama zavádí vlastní SPOF.
[Vyvažování zátěže](@/academy/glossary/vyvazovani-zateze.md) je mechanismus, který by SPOF jediného serveru
odstranil, a odkládá se, dokud není prokazatelně zaměnitelný druhý server, přes který vyvažovat. Návrh
říká, které SPOFy přijímá a proč, místo aby tvrdil, že žádné nemá.

## Vyzkoušejte to naživo

Řídicí rovina, která koordinuje edge a jeho overlay, je dostupná jako nástroje i jako HTTP. Nástroje MCP
jsou na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na
[`/ui/`](@/docs/ui.md). Procházení závislostí, které tato stránka popisuje, je samo grafem — komponenty jako
uzly, „závisí na" jako hrany — a úvahu o cestách a dosažitelnosti nad ním lze interaktivně prozkoumat
v [grafové dílně algoglyph](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

SPOF se najde dvěma doplňujícími se metodami a pak se kontroluje, ne tvrdí. **Analýza závislostí**
projde cestu staticky — vyjmenuj každou komponentu, které se požadavek dotkne, a u každé přečti z
topologie, zda existuje alternativa — což dá kandidátní SPOFy a jejich dopad. **Injektáž poruch** ten
seznam prokáže dynamicky: negativní sonda záměrně odstraní nebo zablokuje jednu komponentu a
zaznamená, co se zlomí a jak daleko škoda dosáhne, čímž potvrdí, že návrh degraduje tak, jak tvrdil.
Upřímná výsledná dostupnost je omezena **součinem** dostupností jednotlivých skoků na té cestě, která
se právě používá, takže metoda měří každý skok, místo aby součin tvrdila. Čísla dostupnosti
jednotlivých skoků a středního času do zotavení pro nasazený slug, relé a server se **dosud neměří a
jsou *odložena***; účetnictví je zde strukturální a jeho čísla ilustrační.

## Související práce a reference

- *Patterns for Fault Tolerant Software* — standardní slovník redundance, přepnutí a přepážek, z nějž
  analýza SPOFů čerpá.
- RFC 2119 — jazyk „MUST/SHOULD", jímž se požadavky na dostupnost obvykle vyjadřují.
- Disciplína dosažitelnosti z modelu hrozeb článku (§4), kde se zakázaná cesta prokáže, že selže,
  negativní sondou — tatáž metoda aplikovaná na odolnost.

Viz také [škálování na nulu](@/academy/glossary/skalovani-na-nulu.md) a
[kontrolu zdraví a přepnutí](@/academy/glossary/kontrola-zdravi-a-prepnuti.md), dvě návrhová rozhodnutí,
jejichž dostupnostní cenu tato stránka účtuje; a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
