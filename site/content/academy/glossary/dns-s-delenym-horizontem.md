+++
title = "DNS s děleným horizontem"
description = "Poskytnutí jiné odpovědi na stejné jméno podle toho, kdo se ptá, aby interní volající dosáhl serveru přímo a externí dosáhl edge — proč je to mocné, proč je to ve verzi 1 odloženo a jak pozorovatel pasivního DNS rozpozná, že se dva horizonty neshodují."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/split-horizon-dns/"
source_digest = "cbd14b06f67d7dc37ce7079b4aa912578ae617f42987719133f98fec9848320a"
tags = ["DNS", "dělený-horizont", "resolver", "směrování", "pasivní-DNS"]
related = ["academy/glossary/smerovani/", "academy/glossary/rychla-rotace-dns/"]
[extra.translations]
en = "academy/glossary/split-horizon-dns/"
+++
{% raw %}
## Perex

**DNS s děleným horizontem** (též *split-view* DNS) je praxe, kdy se na dotaz po *stejném jméně*
odpoví *jiným záznamem* podle toho, kdo se ptal — obvykle podle toho, z jaké sítě či resolveru dotaz
přišel. Kanonické užití je nechat interního klienta přeložit `app.example.org` na privátní overlayovou
adresu serveru a dosáhnout jej jedním skokem, zatímco externí klient, který překládá totožné jméno,
dostane veřejnou adresu edge a je směrován přes autentizovaný slug. Jedno jméno, dvě pravdy, volené
podle stanoviště tazatele. V návrhu edge je to přirozený způsob, jak neposílat interní provoz ven na
veřejný edge a zpět, ale je to **ve verzi 1 odloženo**: jméno, které znamená dvě věci, je jméno, které
může unikat nebo si odporovat, a to potřebuje vlastní sémantiku a důkazy, než se mu začne důvěřovat.

## Jedno jméno, dvě odpovědi

Obyčejné DNS zachází se jménem jako s jediným globálním faktem: ať se po `app.example.org` ptá
kdokoli, autoritativní server vrátí tutéž adresu. Dělený horizont tento předpoklad záměrně boří.
Resolver (nebo autoritativní server za ním) je nakonfigurován s dvěma či více *pohledy*, z nichž každý
je úplnou zónou, a s pravidlem *klasifikace klienta* — obvykle zdrojovou adresou dotazu, někdy
identitou resolveru či tagem — jež pohled vybírá. Interní pohled odpoví overlayovou adresou; externí
pohled adresou edge, nebo jméno zcela zamlčí.

Lákadlem je úspornost směrování. Bez děleného horizontu musí interní klient, který zná jen veřejné
jméno, poslat požadavek na veřejný edge, být tam autentizován a přeposlán zpět přes overlay k serveru,
který byl na témže tailnetu dva skoky daleko — vlásenka. S děleným horizontem překládá interní klient
rovnou na server a edge se u provozu, který jej nikdy nepotřeboval, obejde. Cenou je, že jméno už není
jediným faktem a oba fakty se mohou rozejít.

## Mechanismus, krok za krokem

1. **Dvě zóny pro jedno jméno.** Autoritativní konfigurace nese *interní* a *externí* zónu, z nichž
   každá definuje `app.example.org`. Záznamy se liší: interní → overlayová adresa; externí → adresa
   edge (nebo `NXDOMAIN`).
2. **Klasifikátor.** Každý příchozí dotaz je klasifikován — nejčastěji podle zdrojové podsítě
   (`match-clients` v BINDu, *view* v Unboundu, tailnetový resolver oproti veřejnému) — a směrován do
   zóny, kterou jeho třída vlastní.
3. **TTL podle pohledu.** Každá odpověď nese dobu platnosti. Krátké TTL brání tomu, aby se oba pohledy
   dlouho rozcházely v cache; dlouhé TTL riskuje, že klient drží odpověď nesprávného horizontu i po
   přepnutí.
4. **Výchozí odepření na edge.** Externí pohled by měl odpovídat jen jména, která *mají* být veřejná.
   Jméno existující jen interně nesmí být zvenčí přeložitelné, jinak unikne už jeho pouhá existence (a
   často i adresa).

**Řešený příklad (ilustrační).** Overlayový resolver (dosahovaný z `100.64.0.0/10`, rozsahu tailnetu)
je dotázán na `app.example.org` a odpoví:

> `app.example.org.  A  100.96.0.12   (TTL 30)`  — overlayová adresa serveru

Veřejný resolver je dotázán na totožné jméno a odpoví:

> `app.example.org.  A  203.0.113.50  (TTL 300)`  — veřejná adresa edge slugu

Interní klient tak otevře přímé overlayové spojení na `100.96.0.12`; externí klient dosáhne
`203.0.113.50`, je na edge autorizován a přeposlán dál. Nic ve jméně ani jednomu klientu neřeklo,
kterou odpověď dostane; povědělo mu to jen jeho stanoviště.

## Jak se to rozpoznává a analyzuje

Dělený horizont je z podstaty z jediného stanoviště neviditelný — a právě proto je pro obránce
zajímavý. Dataset pasivního DNS agreguje pozorované odpovědi na jméno napříč mnoha resolvery a v čase.
Když je *totéž* jméno pozorováno, jak se překládá na dvě disjunktní množiny adres korelující s
*pozicí* pozorovatele — jednu množinu viděnou jen zevnitř, druhou jen zvenčí — je tento nesoulad
signaturou děleného horizontu. Analýza je seskup-a-porovnej: seskup pozorování podle odpovědi, pak
podle stanoviště, a hledej rozdělení, které samo jméno nevysvětluje.

U dohlíženého systému je užitečný postoj *ověření*, ne překvapení: oba horizonty jsou deklarovaný fakt
a kontrolou je, že každý pohled odpovídá jen to, co má. Externí pohled se sonduje zvenčí a **nesmí**
překládat jen-interní jména (negativní sonda — pokus o překlad, který politika zakazuje, a záznam, že
selže); interní pohled se sonduje z overlaye a musí přeložit server přímo. Únik horizontu — interní
jméno odpovězené na externím pohledu — je nález, čtený stejně jako
[oprávnění ACL](@/academy/glossary/acl-opravneni.md): efektivní chování potvrzené sondou, nikdy
předpokládané z konfigurace. Strukturní otázka „který klient dosáhne které odpovědi" je rozdělení
dosažitelnosti nad grafem, druh seskupení, jejž lze interaktivně zkoumat na
[algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph IN["Interní stanoviště — overlay"]
    IC["Interní klient"]
    IR["Overlayový resolver&lt;br/&gt;(interní pohled)"]
  end
  subgraph OUT["Externí stanoviště — veřejný internet"]
    EC["Externí klient"]
    ER["Veřejný resolver&lt;br/&gt;(externí pohled)"]
  end
  O["Server&lt;br/&gt;100.96.0.12"]
  E["Edge slug&lt;br/&gt;203.0.113.50"]
  IC --&gt;|"app.example.org?"| IR
  IR --&gt;|"A 100.96.0.12 (TTL 30)"| IC
  IC --&gt;|"přímo"| O
  EC --&gt;|"app.example.org?"| ER
  ER --&gt;|"A 203.0.113.50 (TTL 300)"| EC
  EC --&gt;|"autorizováno"| E
  E --&gt;|"přeposláno přes overlay"| O
</pre>


## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je DNS s děleným horizontem mezi funkcemi edge, které jsou **odloženy**, ne dodány. Důvodem je právě
jeho moc: odpovídat na jméno jinak interním a externím volajícím „potřebuje vlastní sémantiku a
důkazy". Jméno, které znamená dvě věci, násobí způsoby, jak se systém může mýlit — cache nesoucí
odpověď jednoho horizontu do druhého, interní jméno unikající do veřejného pohledu, přepnutí, během
nějž se oba pohledy neshodují — a každý z nich je selhání, jehož zvládnutí článek zatím netvrdí. Dokud
horizont nemá ověřený externí pohled s výchozím odepřením a sondu, která jej dokazuje, směruje návrh
vše přes jedinou pojmenovanou autorizovanou funkci na edge a vlásenku přijme. Poctivý postoj je, že
dělený horizont je žádoucí a nepostavený, a proto je zde pojmenován, ne propašován. Stojí vedle
[směrování](@/academy/glossary/smerovani.md): oba rozhodují, *kam požadavek jde*, jeden překladem
jména a druhý podle hostitele a cesty.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje i
jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [/ui/](/ui/).

## Související práce a reference

- RFC 1034 / RFC 1035 — *Domain Names — Concepts and Facilities / Implementation and Specification*.
- RFC 8499 — *DNS Terminology* (slovník pohledů, zón a resolverů).
- *views* v BINDu 9 a Unboundu — dvě běžné implementace odpovědí tříděných podle klienta.
- RFC 9076 — *DNS Privacy Considerations*, o tom, co může pozorovatel resolveru odvodit a co ne.

Viz také [směrování](@/academy/glossary/smerovani.md), které rozhoduje, kam přeložený požadavek jde;
[rychlá rotace DNS](@/academy/glossary/rychla-rotace-dns.md), nepřátelský bratranec, jejž pozorovatel
pasivního DNS studuje týmiž nástroji; a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md), který
tuto funkci odkládá.
{% endraw %}
