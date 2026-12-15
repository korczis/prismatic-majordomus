+++
title = "Vyvažování zátěže"
description = "Rozprostření požadavků mezi zaměnitelné backendy — a proč návrh edge odmítá považovat nezaměnitelná běhová prostředí za fond: v1 stojí před jediným jmenovaným originem, vyvažování platí jen pro prokazatelně bezpečně opakovatelné operace a pravdivé 503 nebo neznámý výsledek je někdy jedinou správnou odpovědí."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/load-balancing/"
source_digest = "9f0db6738153838169a942bf7b2a30b119ae0026beb891460882d5db30d85c5b"
tags = ["vyvažování-zátěže", "health-check", "failover", "idempotence", "odloženo"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/reverzni-proxy/", "academy/glossary/vychozi-odepreni/"]
[extra.translations]
en = "academy/glossary/load-balancing/"
+++
{% raw %}
## Perex

**Vyvažování zátěže** rozprostírá požadavky mezi několik backendů tak, aby žádný z nich nenesl celou
zátěž a aby výpadek jednoho neshodil službu. Je to standardní funkce čelní proxy — a v návrhu edge je
záměrně **odložená, nikoli dodaná**. Verze jedna stojí před jediným jmenovaným originem; nepovažuje
běhová prostředí za zaměnitelný fond, protože zaměnitelná nejsou. Pojmenovat vyvažování jako odložené,
místo aby bylo tiše naznačeno, je součástí poctivosti článku o tom, čím edge je a čím není.

## Co vyvažování předpokládá

Každý vyvažovač stojí na jednom předpokladu, který se snadno nechá nevyřčený: **zaměnitelnosti**.
Požadavek může být poslán na *kterýkoli* zdravý backend a dostane rovnocennou odpověď, protože
backendy jsou repliky jedné bezstavové služby. Když to platí, je rozprostření požadavků zadarmo
získanou správností a lepší propustností. Když to neplatí — když jsou backendy odlišná běhová
prostředí s odlišným stavem, odlišnými projekty nebo odlišnými efekty — „vyvažování" se tiše stane
*směrováním požadavku na špatné místo* a slib rovnocenné odpovědi je porušen. Návrh edge nepřizná
zaměnitelnost jako výchozí, a proto jako výchozí nevyvažuje.

## Strategie výběru, od round-robinu po konzistentní hashování

Běžné strategie se liší jen tím, jak vybírají mezi backendy považovanými za zaměnitelné, a volba
mění rovnoměrnost rozprostření za lokalitu a snášenlivost měnícího se fondu:

- **Round-robin** — každý backend po řadě; nejjednodušší, ignoruje zátěž, předpokládá rovnou cenu i
  kapacitu.
- **Nejméně spojení** — backend s nejméně probíhajícími požadavky; přizpůsobí se nerovnoměrné ceně
  požadavků, aniž by ji musel modelovat.
- **Vážené** — backendy dostávají podíly úměrné deklarované kapacitě; round-robin je jeho instancí
  s rovnými vahami.
- **Hashování / afinita** — klíč (adresa klienta, relace) je zahashován na pevný backend, takže
  klient dopadá stále na týž; mění rovnoměrnost za lokalitu a teplo cache.

Prosté modulo hashování má osudovou vlastnost, jakmile se fond může měnit: přidání či odebrání
jediného backendu přemapuje téměř každý klíč, vyhodí cache a všem rozbije afinitu. Techniky, jež to
napravují, jsou pokročilým jádrem tématu a všechny tři minimalizují *rozvrat* — kolik klíčů se při
změně členství přesune:

- **Konzistentní hashování** umístí backendy i klíče na jeden hashovací kruh; klíč obslouží nejbližší
  backend po směru hodin, takže přidání či odebrání backendu přemapuje jen klíče v jeho oblouku —
  zhruba `1/N` z nich — místo všech. Virtuální uzly (několik pozic na kruhu na jeden backend)
  vyhladí jinak hrbolaté rozprostření. Je to standardní odpověď na „udrž afinitu stabilní, zatímco
  se fond mění".
- **Rendezvous (highest-random-weight) hashování** oboduje každou dvojici `(klíč, backend)` hashem a
  zvolí nejvýše bodovaný backend. Nepotřebuje kruh, dává tutéž vlastnost minimálního rozvratu a čistě
  váží podle kapacity — za cenu obodování každého kandidáta při každém vyhledání.
- **Maglev hashování** staví vyhledávací tabulku pevné velikosti, jež je zároveň rovnoměrně vyvážená
  a při výpadku backendu téměř bez rozvratu; kompromisem je větší předpočítaná tabulka za vyhledání
  v `O(1)`, proto je oblíbená při velmi vysokých frekvencích požadavků, kde je bodování na vyhledání
  příliš drahé.

**Vyvažování podle zdraví** stojí nad kteroukoli z nich. Místo aby „v rotaci" bral jako binární stav,
vyzrálý vyvažovač se *odklání* od pomalých či rozkolísaných backendů, dokud se zotaví: *detekce
odlehlých* vyřadí backend, jehož míra chyb či latence překročí práh, a zkusmo jej znovu připustí;
*EWMA* latence každého backendu nechá vyvažovač upřednostnit trvale rychlejší; a *power-of-two-choices*
náhodně navzorkuje dva backendy a pošle požadavek méně zatíženému z dvojice — levná aproximace
nejméně-spojení, jež se vyhýbá stádnímu efektu, kdy se každý požadavek najednou vrhne na jediný
„nejlepší" backend.

## Kontroly zdraví a failover

Vyvažovač musí rozhodnout, které backendy jsou zdravé, a zde jsou ostré hrany. **Kontrola zdraví**
(health check) prověří každý backend a nezdravý odebere z rotace. Převažují dva režimy selhání:

- **Falešné „zdravé"** — backend, který odpoví na sondu, ale nedokáže obsloužit skutečné požadavky —
  posílá živý provoz do díry, což je často horší než backend čistě označený za mimo provoz.
- **Nebezpečné opakování při failoveru** — když backend selže uprostřed požadavku a vyvažovač jej
  přehraje na jiném — je správné jen tehdy, je-li operace **idempotentní**. Přehrání neidempotentní
  *mutace* ji může provést dvakrát.

Idempotence tedy není detailem logiky opakování; je *předpokladem* toho, aby byl failover vůbec
bezpečný. Vyvažovač, který nerozezná čtení od mutace, nemůže opakovat nic bez rizika dvojího efektu,
a právě proto edge před jakýmkoli zvažovaným přehráním čte efekt každého volání z registru.

## Řešený příklad — co smí a co nesmí být opakováno

Uvažme dva požadavky na Majordoma přes edge:

- **Čtení** — „vypiš otevřené issues". Nemá vedlejší účinek; pokud jej první backend zahodí, přehrání
  na druhém je bezpečné a klient o ničem neví.
- **Mutace** — „přiděl další číslo ADR" nebo „zaznamenej rozhodnutí". Má vedlejší účinek; pokud ji
  první backend mohl provést, než spojení spadlo, přehrání riskuje *druhé* přidělení nebo zdvojený
  záznam. Správné chování **není** slepě opakovat: vrátit pravdivé selhání, nebo ohlásit **neznámý
  výsledek** a nechat klienta srovnat podle id.

Pravidlo, které edge drží, zní: vyvažovač smí automaticky opakovat jen operace prokazatelně bezpečné
k opakování; u všeho ostatního je čistá chyba nebo poctivé „neznámo" lepší než tiché přesměrování.

## Proč to edge odkládá — a co by to postavilo

Článek je výslovný (§3.1 a §8): verze jedna stojí před **jedním** originem — jmenovaným běhovým
prostředím *homeserver* — a backendy *nejsou* zaměnitelné. Vyvažování tedy platí jen pro prokazatelně
bezpečně opakovatelné operace a pravdivé `503` nebo `unknown_outcome` je někdy jedinou správnou
odpovědí, nikoli přesměrováním, které skryje problém nebo mutaci provede dvakrát. Poctivě odložit
vyvažování znamená: je v návrhu pojmenováno, jeho sémantika je uvedena a **není** tvrzeno, že je
dodáno. Postoj, který zde činí „dosud nerozhodnuto" bezpečným, je týž, který střeží ingress —
[výchozí odepření](@/academy/glossary/vychozi-odepreni.md): nic se nevyvažuje, nepřesměrovává ani
neopakuje, dokud rozhodnutí neřekne, že je to v pořádku.

Odloženo není trvalé. Proměnit vyvažování z *odloženého* v *postavené* vyžaduje, aby se staly
pravdivými a prokazatelnými, ne předpokládanými, čtyři věci: (1) **deklarovaná množina rovnocenných
backendů** — více než jedno běhové prostředí, jež prokazatelně vrací na týž požadavek tutéž odpověď;
(2) **bezpečnost opakování podle schopnosti** čtená z efektu registru (čtení versus mutace), aby
vyvažovač věděl, co smí přehrát; (3) **kontroly zdraví, jež chytí falešně zdravý** backend, ne jen
ten mrtvý; a (4) **protokol výsledku**, jenž nechá klienta srovnat neznámý výsledek podle id, místo
aby byl tiše opakován. Dokud to neplatí, není co poctivě vyvažovat.

## Diagram

<pre class="mermaid">
flowchart TB
  C["Požadavek klienta"]
  LB{"Vyvažovač zátěže&lt;br/&gt;vyber zdravý backend"}
  B1["Backend A&lt;br/&gt;(zaměnitelná replika)"]
  B2["Backend B&lt;br/&gt;(zaměnitelná replika)"]
  B3["Backend C&lt;br/&gt;(zaměnitelná replika)"]
  H["Sondy zdraví&lt;br/&gt;odeberou nezdravé"]
  NOTE["v1 edge: ODLOŽENO —&lt;br/&gt;jediný jmenovaný origin (homeserver),&lt;br/&gt;backendy NEJSOU fond"]
  C --&gt; LB
  LB --&gt;|"round-robin / nejméně spojení / vážené"| B1
  LB --&gt;|"konzistentní / rendezvous / Maglev hash"| B2
  LB --&gt;|"failover (opakovat jen je-li idempotentní)"| B3
  H -.-&gt;|"označí mimo provoz / vyřadí odlehlé"| LB
  NOTE -.-&gt; LB
</pre>

<p class="fig-cap text-sm text-body-subtle">Vyvažovač před zaměnitelnými backendy, se sondami zdraví a
šipkou failoveru — a poznámka, na které návrh edge trvá: v1 je toto odloženo, protože jediný origin
není fond. Failover smí opakovat jen operace prokazatelně idempotentní.</p>

## Jeho místo v návrhu edge

V tabulce edge funkcí v článku je vyvažování zátěže **pojmenované, ale odložené** — jedna z funkcí,
které edge ve v1 *nedodává*, uvedená tak, aby nebyla propašována. Poctivě ji odložit je samo o sobě
návrhovým aktem: zaznamenává, jakou zaměnitelnost edge ještě nemá a co by muselo platit (bezpečně
opakovatelné operace, deklarované rovnocenné backendy), než by vyvažování šlo zapnout. Abstraktně
viděno je výběr backendu **výběrem podle ceny nad váženým grafem** — téhož tvaru jako hledání nejkratší
cesty, kde každý kandidát nese cenu a vyhrává nejlevnější schůdný. Algoritmy, které ten výběr činí
konkrétním, lze prozkoumat v [algoglyphu](https://korczis.github.io/algoglyph/#/p/dijkstra) a kompromis
mezi hladovým a informovaným hledáním je ukázán vedle sebe v jeho
[srovnání hledání cest](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## Jak se rozpozná a analyzuje

Vyvažování je pozorovatelné na čelní straně: který backend požadavek obsloužil, které byly označeny za
mimo provoz a zda došlo k failoveru. Bezpečnostně významná analýza je obranná a konkrétní — potvrdit, že
neidempotentní volání se **nikdy** automaticky neopakuje, že falešně zdravý backend je odhalen místo
krmení živým provozem a že pravdivé selhání je ohlášeno jako selhání (nebo poctivé neznámo) namísto
přesměrování do ticha. Jako jinde je to ověřování uvedeného chování za uvedených podmínek, nikoli
postup, jak chybné chování vyvolat.

## Vyzkoušejte to naživo

- [MCP povrch](@/docs/mcp.md) — nástroje, které připojení klienti volají.
- [Registr schopností](@/docs/api-capabilities.md) — každá schopnost s jejím efektem (čtení versus
  mutace), což přesně rozhoduje, zda je volání bezpečné k opakování.
- [Dokument OpenAPI](/openapi.json) — smlouva, z níž je generováno JSON API.
- [Rozhraní pro dodávku](@/docs/ui.md) — rozhraní, které člověk otevírá.
- [Srovnání hledání cest v algoglyphu](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
  — výběr backendu jako hledání podle ceny, interaktivně.

## Jak se to měří — testy a benchmarky

Protože je vyvažování odloženo, je většina jeho čísel poctivě *odložena* také — není fond, který by
se měřil. Co *je* dnes testovatelné, je bezpečnostní předpoklad: test čte efekt každé schopnosti z
registru a tvrdí, že neidempotentní (mutační) volání se při failoveru nikdy automaticky neopakuje a
že backend, jenž odpoví na sondu, ale selže na skutečné práci, by byl vyřazen místo krmení provozem.
Čísla, jež by existovala, až bude vyvažování *postaveno* — rovnoměrnost rozprostření (variační
koeficient zátěže napříč backendy), latence failoveru a podíl klíčů přemapovaných při změně členství
u konzistentního oproti modulo hashování — jsou zde pojmenována jako zamýšlená metoda, k měření nad
skutečným fondem, ne vymýšlena. Všechna tři zůstávají *odložena*.

## Související práce a reference

- Dokumentace HAProxy a Envoy — vyvažování na L4 versus L7, kontrola zdraví a detekce odlehlých
  backendů tak, jak je zavedeno v produkčních proxy.
- D. Karger a kol., *Consistent Hashing and Random Trees* — konstrukce kruhu, jež omezuje, kolik
  klíčů se přesune při změně fondu.
- D. Thaler a C. Ravishankar, *Using Name-Based Mappings to Increase Hit Rates* — rendezvous
  (highest-random-weight) hashování.
- D. Eisenbud a kol., *Maglev: A Fast and Reliable Software Network Load Balancer* — schéma
  vyhledávací tabulky pro vysoké frekvence požadavků.
- M. Mitzenmacher, *The Power of Two Choices in Randomized Load Balancing* — proč navzorkování dvou
  backendů obchází stádní efekt.
- Literatura o idempotenci a opakování — proč smějí být přehrány jen bezpečné/idempotentní metody, a
  pojem efektu „nejvýše jednou" versus „alespoň jednou".
- Specifikace Model Context Protocol — sémantika zrušení a výsledku, díky níž může klient srovnat
  neznámý výsledek podle id, místo aby byl pod ním opakován.

Viz také [reverzní proxy](@/academy/glossary/reverzni-proxy.md), dodaný mechanismus, vedle nějž by
vyvažování stálo; [výchozí odepření](@/academy/glossary/vychozi-odepreni.md), postoj; a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
