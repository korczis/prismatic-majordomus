+++
title = "Cibulové směrování a Tor"
description = "Vrstvené šifrování nad vícehopovým okruhem, v němž každé relé zná jen své sousedy, dává Toru jeho anonymitu — a tato stránka vysvětluje ten mechanismus jen natolik, aby ukázala, co smí obránce legitimně pozorovat: veřejný konsensus relé, zveřejněné deskriptory a rodiny relé, čtené a shlukované z otevřených dat, s pevnou čárou u deanonymizace uživatele."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/onion-routing-tor/"
source_digest = "4f2a84b01b2384990283004c2f10ad509cfa9508a4f9c6d8f924b92918ff99d9"
tags = ["Tor", "cibulové-směrování", "anonymita", "OSINT", "konsensus-relé", "veřejná-data"]
related = ["academy/glossary/rychla-rotace-dns/"]
[extra.translations]
en = "academy/glossary/onion-routing-tor/"
+++
{% raw %}
## Perex

**Cibulové směrování** nese zprávu řetězcem relé, zabalenou do vrstvy šifrování na každý hop, takže
každé relé může sloupnout právě jednu vrstvu — zjistí jen, kam poslat výsledek dál — a žádné relé
nevidí zároveň, kdo zprávu poslal i co říká. **Tor** je velké, veřejné nasazení té myšlenky. Jeho
anonymita je skutečná a cenná vlastnost a tato stránka je důrazná v etické čáře, která z toho plyne:
**jde o to, co obránce může pozorovat z Torových vlastních *veřejných* dat, nikdy o prolomení
uživatelovy anonymity.** Mechanismus je vysvětlen jen do hloubky nutné ke čtení veřejných signálů;
skutečným předmětem stránky je, jak vyšetřovatel rozpozná Torovu infrastrukturu, shlukuje relé do rodin
z jejich zveřejněných deskriptorů a poctivě říká, kde legitimní analýza končí.

## Jak technika funguje

Torový klient staví **okruh**, obvykle tři hopy dlouhý:

1. **vstupní (strážní) relé**, které vidí adresu klienta, ne cíl;
2. **prostřední relé**, které nevidí ani jeden konec — jen své dva sousedy;
3. **výstupní relé**, které vidí cíl a (případně nešifrovaný) provoz, ale ne adresu klienta.

Klient zabalí svůj náklad do vnořených vrstev — „cibule" — a šifruje nejprve pro výstup, pak pro
prostředek, pak pro stráž. Každé relé svou vrstvu odstraní a předá dovnitř. Protože žádné relé nedrží
oba konce asociace, korelace odesílatele a cíle vyžaduje pozorovat nebo ovládat oba okraje okruhu
zároveň, což návrh činí nákladným. **Onion služby** (jména `.onion`, nyní schéma v3) jdou dál: služba
nikdy nepotřebuje výstup a klient se službou se potkají v **rendezvous** bodě, takže ani jeden nezjistí
síťové umístění druhého. Množina relé není tajná — právě naopak. Malý počet **directory authorities**
hodinově hlasuje a zveřejňuje podepsaný **konsensus**: seznam relé, jejich klíče, inzerovanou kapacitu,
jejich příznaky (Guard, Exit, Stable) a vlastní metadata v **deskriptoru** každého relé. Tento veřejný
dokument je celou vyšetřovatelovou legitimní pracovní plochou.

**Řešený příklad (ilustrační).** Analytik stáhne aktuální veřejný konsensus a vyfiltruje relé s
příznakem `Exit`, jejichž výstupní politika povoluje port 443 — množinu relé, která mohla daný spoj
původně vypustit, *pokud* přišel z Toru. Čtením deskriptoru každého relé si analytik všímá
vlastnoručně deklarovaného členství v **rodině** (relé, která provozovatel seskupí, aby klienti
nevybrali dvě jeho do jednoho okruhu), sdílených řetězců **contact**, shodných vzorů **uptime** a
původu znovupoužitých podpisových klíčů. Relé, která se navzájem deklarují jako rodina, nebo která
sdílejí kontaktní adresu a objevila se v konsensu ve stejnou hodinu se stejným řetězcem verze, se
shluknou do stopy jednoho provozovatele. To vše se čte z dokumentů, které Tor zveřejňuje záměrně; nic
z toho se nedotýká uživatele.

## Jak to vyšetřovatel rozpozná a shlukuje

Obranné otázky jsou dvě a obě se zodpovídají z veřejných dat.

**Rozpoznání — „je to Tor, a která část?"** Vzdálená adresa spoje se ověří proti **výstupnímu seznamu**
odvozenému z konsensu: vyčíslitelné množině relé, jimž je povolen výstup na daný port. To je test
členství proti zveřejněnému seznamu, obnovovaný každou periodu konsensu; říká obránci, že provoz
*dorazil přes výstup Toru*, což je provozní kontext, ne identita. Strážní a prostřední relé se nikdy
neobjeví jako vzdálený konec běžného provozu, takže jejich rozpoznání je jiné cvičení — čtení konsensu
k pochopení kapacity a rozložení příznaků, ne párování živých toků. Vysokoúrovňové charakteristiky
*časování* okruhu se v odborné literatuře někdy probírají; tato stránka záměrně nepovažuje korelaci
časování za vyšetřovací metodu, protože jejím jediným užitím je deanonymizace, která je mimo rozsah.

**Shlukování — „která relé se pohybují spolu?"** Vyšetřovatel sestaví graf, jehož uzly jsou relé a
jehož hrany pocházejí výhradně ze **zveřejněných polí deskriptorů**:

- hrany **deklarované rodiny** (vzájemné položky `family`) — nejsilnější a nejpoctivější vazba, protože
  ji provozovatel sám uvedl;
- sdílený **contact** a sdílená metadata provozovatele;
- původ **klíče a verze** — relé podepsaná příbuznými klíči nebo objevující se spolu se shodnými
  verzemi softwaru a konzistentními kroky uptime;
- **síťová lokalita** — souběh ASN a podsítě, slabý sám o sobě, ale potvrzující.

Nad tím grafem dávají **komponenty souvislosti** kandidátské stopy provozovatelů a **detekce komunit**
odděluje velké rodiny do soudržných podskupin; **skóre překryvu** nad poli deskriptorů seřadí, jak
jistá každá vazba je. Tatáž analýza komponent, komunit a nejkratších cest je interaktivní v algoglyphově
[grafové dílně](https://korczis.github.io/algoglyph/#/graph), dobrém způsobu, jak vycítit, jak práh
jistoty přetváří rodinu relé, dřív než se o jednu opřete.

**Kde poctivost končí.** Shlukování relé z jejich veřejných deskriptorů je legitimní OSINT a je to
způsob, jímž sám projekt Tor studuje zdraví sítě a odhaluje zlobící skupiny relé. Říká, která relé
provozuje *provozovatel*. Neříká nic o tom, kteří *uživatelé* jimi prošli, a nikdy to tím směrem nesmí
být rozšiřováno. Korelovat oba konce okruhu, sondovat kvůli deanonymizaci nebo považovat výstupní
adresu za identitu uživatele nejsou vyšetřovací upřesnění — jsou to útok, jemuž má návrh zabránit, a
leží mimo cokoli zde popsané. Obhájitelný výstup je vždy ohraničen na infrastrukturu: „tato relé tvoří
jednu deklarovanou rodinu," nikdy „tato osoba použila Tor."

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph CIRCUIT["Okruh (co návrh skrývá)"]
    direction LR
    C["Klient"] --&gt; G["Stráž&lt;br/&gt;(vidí klienta, ne cíl)"]
    G --&gt; M["Prostředek&lt;br/&gt;(nevidí ani jeden konec)"]
    M --&gt; X["Výstup&lt;br/&gt;(vidí cíl, ne klienta)"]
    X --&gt; D["Cíl"]
  end
  subgraph PUBLIC["Co smí obránce číst (veřejný konsensus)"]
    direction TB
    CONS["Hodinový podepsaný konsensus&lt;br/&gt;relé · příznaky · deskriptory"]
    CONS --&gt; FAM["Graf rodin relé&lt;br/&gt;(family · contact · klíče)"]
    FAM --&gt; CLU["Komponenty + komunity&lt;br/&gt;= stopy provozovatelů"]
  end
</pre>


## Role v návrhu edge

Overlay v článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
sdílí s cibulovým směrováním *slovník* — relé, vrstvené šifrování, cesta volená mezi hopy — zatímco
jeho *cíl* obrací. Tor maximalizuje anonymitu tím, že žádné relé nedrží oba konce a žádná identita není
deklarována; dohlížený edge dělá záměrně opak, s malou množinou **autentizovaných, deklarovaných,
auditovaných** uzlů, jejichž identity a dosažitelnost se dokazují skutečnými negativními sondami místo
zatajení. Jeho záložní [DERP relé](@/academy/glossary/derp-rele.md) předává šifrovaný provoz jako
torový prostředek, ale je to jeden známý, politikou vázaný hop, ne vrstva anonymity. Studium Toru
obranným způsobem činí ten kontrast přesným: edge je čitelný z návrhu a čitelnost je přesně to, co jej
nechá ověřit. Protějškem této stránky v oblasti nepřátelského zatajení je
[rychlá rotace DNS](@/academy/glossary/rychla-rotace-dns.md).

## Vyzkoušejte to naživo

Výše uvedené shlukování rodin relé je grafový výpočet nad veřejnými daty a řídicí rovina Majordomu
vystavuje své schopnosti jako nástroje i HTTP, takže analýzy se řídí a zaznamenávají spíš než dělají
ručně: nástroje MCP jsou na [ploše MCP](@/docs/mcp.md), registr na
[registru schopností](@/docs/api-capabilities.md), strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json) a běžící doručení je na [`/ui/`](@/docs/ui.md). Analýzy komponent a komunit
jsou spustitelné a vizuální v [algoglyphově grafové dílně](https://korczis.github.io/algoglyph/#/graph).

## Související práce a reference

- D. Goldschlag, M. Reed, P. Syverson — *Hiding Routing Information* (původní návrh cibulového směrování).
- R. Dingledine, N. Mathewson, P. Syverson — *Tor: The Second-Generation Onion Router*.
- The Tor Project — specifikace directory protokolu a deskriptorů relé a zveřejňovaný hodinový konsensus.
- Tor Metrics — veřejný dataset za legitimní analýzou relé a zdraví sítě.

Viz také [rychlá rotace DNS](@/academy/glossary/rychla-rotace-dns.md), techniku zatajení studovanou
stejně obranně; a návrhový kontext, článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
