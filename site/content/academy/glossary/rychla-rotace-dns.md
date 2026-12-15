+++
title = "Rychlá rotace DNS (fast-flux)"
description = "Technika odolnosti a zatajení, která odpovídá na jedno doménové jméno z velké, rychle rotující množiny adres za velmi nízkými TTL — a mnohem užitečněji zde to, jak vyšetřovatel tu rotaci rozpozná v pasivním DNS, shlukuje domény, které ji sdílejí, a poctivě uvažuje o tom, co sdílená infrastruktura dokazuje a co ne."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/dns-fast-flux/"
source_digest = "df130c12d4c2e1d335a6b3db456ac971e6fe1fcf0f148a974a98576970e3059a"
tags = ["fast-flux", "DNS", "pasivní-DNS", "OSINT", "shlukování", "atribuce"]
related = ["academy/glossary/dns-s-delenym-horizontem/", "academy/glossary/cibulove-smerovani-tor/"]
[extra.translations]
en = "academy/glossary/dns-fast-flux/"
+++
{% raw %}
## Perex

**Rychlá rotace DNS (fast-flux)** je způsob, jak odpovídat na jediné doménové jméno z velké množiny
IP adres, která se mění během minut, ukryté za záměrně drobnými hodnotami TTL (time-to-live), takže
každý resolver je nucen se téměř okamžitě zeptat znovu. Původní účel je odolnost a zatajení: žádná
adresa nezůstane autoritativní dost dlouho na zablokování a stroj, s nímž klient skutečně mluví, je
zřídkakdy ten, který drží obsah. Tato stránka je psána pro **obránce a open-source vyšetřovatele**, ne
pro provozovatele. Mechanismus vysvětluje jen natolik, aby byly *signály* čitelné, a svou délku věnuje
tomu, na čem u dohlíženého systému záleží: **jak se fast-flux rozpozná v pasivním DNS, jak se shlukují
artefakty kolem něj a jak daleko lze výsledný obraz poctivě dovést k atribuci.** Nic zde není provozní
návod; vše zde je pozorování a důkaz.

## Jak technika funguje

Běžná doména zveřejní malou, stabilní množinu `A` (nebo `AAAA`) záznamů s TTL v hodinách. Fast-flux
obě vlastnosti obrátí. Autoritativní odpověď nese TTL v řádu sekund až dvou minut a množina záznamů je
brána z rotujícího členství mnoha strojů — klasicky kompromitovaných domácích nebo malých firemních
strojů, které slouží jako jednorázové reverzní proxy: předají klientův požadavek skrytému back-endu a
vrátí odpověď. Protože je TTL drobné, resolver, který se ptal před třiceti sekundami, se musí zeptat
znovu a další odpověď jmenuje jiné stroje. Obvykle se rozlišují dva stupně:

- **Single-flux** rotuje jen `A` záznamy — adresy, na které se jméno překládá — zatímco name servery
  zůstávají na místě.
- **Double-flux** navíc rotuje `NS` záznamy, takže se pohybuje i *autorita* odpovídající za zónu a mizí
  poslední pevný bod, který by vyšetřovatel mohl zachytit. Double-flux je nákladnější, a tedy
  vzácnější, což je samo o sobě signál, když se objeví.

Vlastnost, která techniku činí funkční, ji také prozrazuje: aby jméno zůstalo dosažitelné, zatímco
jednotlivé stroje odpadávají, musí provozovatel zveřejnit *neobvykle nízké TTL* a *neobvykle velkou a
geograficky rozptýlenou* množinu adres. Právě tato dvě měření vidí pozorovatel pasivního DNS dávno
předtím, než kdokoli ví, kdo za jménem stojí.

**Řešený příklad (ilustrační).** Dejme tomu, že záznam pasivního DNS pro jedno jméno eviduje odpovědi
s `TTL = 120`. Za jedinou hodinu se jméno přeloží na zhruba třicet různých adres; za den na několik
stovek. Adresy jsou rozprostřeny přes dvanáct autonomních systémů na čtyřech kontinentech, většina v
rozsazích spotřebitelského širokopásma spíš než u poskytovatelů hostingu, a málokterá se opakuje víc
než jednou dvakrát. Sourozenecké jméno ve stejném feedu vykazuje téměř stejnou hodinovou obměnu a
sdílí devět svých adres s prvním. Žádný fakt sám o sobě nic nedokazuje — i velká CDN odpovídá z mnoha
adres — ale jejich *kombinace* (drobné TTL, domácí adresní prostor, vysoká obměna, rozptyl přes ASN a
překryv adres mezi dvěma jinak nesouvisejícími jmény) je ten tvar, který odlišuje flux od legitimního
rozkládání zátěže.

## Jak to vyšetřovatel rozpozná a shlukuje

Toto je část, která stránku ospravedlňuje. Vyšetřovatel nikdy nevidí provozovatelovu infrastrukturu
přímo; vidí její **stín v DNS**, zaznamenaný v čase, a uvažuje o něm grafem.

**Hlavním zdrojem je pasivní DNS (pDNS).** Sonda pDNS zaznamenává překlady, které se skutečně staly —
*jméno → adresa, poprvé viděno, naposledy viděno, počet* — spíš než aby jméno sama sondovala (což by
provozovatele varovalo a stejně by vždy ukázalo jen aktuální odpověď). Vyšetřovatel se dotáže na
historii jména a čte čtyři měřitelné signály:

1. **Anomálie TTL.** TTL v řádu sekund až dvou minut na `A` záznamu, jehož jméno není známá CDN ani
   anycastový koncový bod. Měřením je prostě zveřejněné TTL, čtené ze záznamu pDNS.
2. **Velikost a obměna množiny adres.** Počet různých adres, na které se jméno přeložilo za jednotku
   času, a rychlost obměny členství. Flux ukazuje velkou množinu s nízkou opakovaností; CDN ukazuje
   velkou množinu s *vysokou* opakovaností (týchž pár set hraničních uzlů se vrací).
3. **Rozptyl infrastruktury.** Mapování každé adresy na její autonomní systém (ASN) a typ sítě. Flux
   upřednostňuje mnoho ASN a domácí/mobilní rozsahy; legitimní škála upřednostňuje hrstku hostingových
   ASN, které organizace skutečně ovládá.
4. **Pohyb autority.** Zda rotují i samotné `NS` záznamy (double-flux), čtené z historie pDNS stejně.

**Shlukování mění jednotlivá jména ve stopu aktéra.** Vyšetřovatel sestaví **bipartitní graf**: jedna
množina uzlů pro doménová jména, druhá pro adresy (nebo ASN či name servery), na které se přeložila, s
hranou pro každý pozorovaný překlad. Nad tímto grafem platí standardní analýzy přímo:

- **Komponenty souvislosti** seskupí každé jméno dosažitelné z jiného přes sdílené adresy. Komponenta
  je kandidátská stopa: jména, která se bez ohledu na registrační údaje opírají o tentýž pool strojů.
- **Detekce komunit** (shlukování podle modularity) rozdělí velkou komponentu na podstruktury sdílející
  infrastrukturu nejhustěji, což často odpovídá odlišným kampaním na jednom podloží.
- **Skóre překryvu** — Jaccardův index množin adres dvou jmen nebo jeho časově vážená varianta, která
  diskontuje adresy viděné daleko od sebe — seřadí, jak silně jsou dvě jména svázána, aby analytik
  mohl nastavit práh místo odhadu od oka.

Stejný tvar výpočtu — komponenty, komunity a nejkratší cesty nad grafem uzlů a hran — lze interaktivně
prozkoumat v algoglyphově [grafové dílně](https://korczis.github.io/algoglyph/#/graph), což je dobrý
způsob, jak získat cit pro to, co práh shlukování se stopou skutečně dělá, dřív než mu v šetření
důvěřujete.

**Atribuce je místo, kde je poctivost povinná.** Shluk dokazuje, že jména *sdílejí infrastrukturu*;
nedokazuje, že sdílejí *vlastníka*. Sdílený hosting, společný neprůstřelný poskytovatel, znovu
pronajatá proxy síť nebo prostá náhoda v domácím rozsahu — to vše spojí jména patřící různým aktérům.
Infrastruktura je důkaz, ne identita. Obhájitelné tvrzení je vždy ohraničené — „tato jména se v tomto
okně překládala do téhož poolu strojů s tímto překryvem" — a atribuce k osobě či skupině potřebuje
potvrzení mimo DNS (vzory registrace, opakované TLS certifikáty, otisky obsahu a nakonec neveřejné
záznamy). Graf zúží pole a seřadí stopy; případ neuzavře.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph OBS["Co sonda zaznamená (pasivní DNS)"]
    direction TB
    N1["jméno A&lt;br/&gt;TTL 120 s"]
    N2["jméno B&lt;br/&gt;TTL 90 s"]
  end
  subgraph POOL["Pozorovaný pool adres (vysoká obměna, mnoho ASN)"]
    direction TB
    H1["stroj · ASN 1 · domácí"]
    H2["stroj · ASN 2 · domácí"]
    H3["stroj · ASN 3 · mobilní"]
    H4["stroj · ASN 4 · domácí"]
  end
  N1 --&gt; H1
  N1 --&gt; H2
  N1 --&gt; H3
  N2 --&gt; H2
  N2 --&gt; H3
  N2 --&gt; H4
  POOL -. "komponenta souvislosti&lt;br/&gt;= kandidátská stopa" .-&gt; CL["Shluk + skóre překryvu&lt;br/&gt;(Jaccard, detekce komunit)"]
</pre>


## Role v návrhu edge

Dohlížený overlay jako ten v článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
používá několik mechanismů, které se s fast-fluxem *rýmují* a jsou zcela neškodné:
[DERP relé](@/academy/glossary/derp-rele.md) předává provoz za provozovatele a
[efemérní klíče](@/academy/glossary/efemerni-klice.md) záměrně rotují přístupové údaje. Hodnota studia
nepřátelské podoby je v tom, že zostřuje obráncovo oko pro *rozdíl*: relé edge je malá, deklarovaná,
autentizovaná množina uzlů se stabilními identitami a auditovanými oprávněními, zatímco flux je
nedeklarovaný pool s vysokou obměnou, jehož celým smyslem je nemít pevný bod. Rozpoznání tvaru zatajení
je také to, co obránci umožní dokázat, že jeho vlastní infrastruktura ten tvar *nemá* — stabilní,
vyčíslitelný, politikou prověřovaný overlay — což je přesně ten druh tvrzení, na jehož prokázání, ne
jen vyhlášení, článek trvá. Otázka horizontů DNS je probrána zvlášť v
[DNS s děleným horizontem](@/academy/glossary/dns-s-delenym-horizontem.md).

## Vyzkoušejte to naživo

Výše uvedená úvaha o shlukování je grafový výpočet a řídicí rovina Majordomu, která overlay koordinuje,
vystavuje své schopnosti jako nástroje i jako HTTP, takže analýzy lze řídit a zaznamenávat spíš než
dělat ručně: nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md), registr na
[registru schopností](@/docs/api-capabilities.md), strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json) a běžící doručení je na [`/ui/`](@/docs/ui.md). Analýzy komponent, komunit a
nejkratších cest jsou spustitelné a vizuální v [algoglyphově grafové dílně](https://korczis.github.io/algoglyph/#/graph).

## Související práce a reference

- P. Holz a kol. — *Measuring and Detecting Fast-Flux Service Networks* (kanonická studie detekce).
- The Honeynet Project — *Know Your Enemy: Fast-Flux Service Networks*.
- Pasivní DNS jako disciplína — F. Weimer, *Passive DNS Replication* (technika, na níž rozpoznání stojí).
- Feedy SIE / pDNS a obecná literatura o bipartitním shlukování domén a IP a o detekci komunit.

Viz také [DNS s děleným horizontem](@/academy/glossary/dns-s-delenym-horizontem.md), neškodný případ
odpovídání na jméno různě podle tazatele; a [cibulové směrování a Tor](@/academy/glossary/cibulove-smerovani-tor.md),
jinou techniku zatajení studovanou stejně obranně. Návrhový kontext je článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
