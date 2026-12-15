+++
title = "DNS s děleným horizontem"
description = "Poskytnutí jiné odpovědi na stejné jméno podle toho, kdo se ptá, aby interní volající dosáhl serveru přímo a externí dosáhl edge — legitimní horizont oproti klamnému (na úrovni rozpoznání), proč je to ve verzi 1 odloženo a jak pozorovatel pasivního DNS rozpozná, že se dva horizonty neshodují."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/split-horizon-dns/"
source_digest = "8b0d1ef0671cb3c4ad034ba8ef98c59ef26af36bb36f92e61e3669a7e6adafcd"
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

## Legitimní horizont a klamný horizont

Odpovídat na jedno jméno jinak podle tazatele je jediný mechanismus se dvěma velmi odlišnými záměry a
obránce musí umět oba zvenčí rozlišit.

**Legitimní horizont** je deklarovaný a viditelný v auditu: provozovatel *chce*, aby interní i externí
volající dosáhli správné adresy, každý pohled je zdokumentován a externí pohled je striktní podmnožina,
jež zamlčuje jen-interní jména. Před vlastním auditem provozovatele není nic skryto; rozdělení existuje,
aby ušetřilo skok, ne aby klamalo. To je zamýšlené užití edge.

**Klamný horizont** používá tutéž mašinérii k tomu, aby různým volajícím záměrně ukazoval protichůdné
pravdy — klasickou podobou je *cloaking*, kdy se jméno (nebo stránka, k níž vede) přeloží jinak pro
skener, crawler či výzkumníka a jinak pro cílenou návštěvu, takže kdokoli kontroluje vidí něco
neškodného, zatímco skutečné publikum vidí něco jiného. Zkoumáno čistě na úrovni **rozpoznání** je
příznakem týž nesoulad, jejž pozorovatel pasivního DNS už tak sleduje: dvě stanoviště dostanou množiny
odpovědí, jež samo jméno nevysvětluje, a rozdělení koreluje s tím, *kdo se ptá*, spíš než se zátěží či
geografií. Tato stránka zůstává na té úrovni detekce — jde o to rozpoznat, že se dva horizonty
neshodují, a uvažovat *proč*, nikdy ne provozovat kterýkoli druh.

Rozdílem, na němž u dohlíženého systému záleží, je auditovatelnost. Legitimní horizont lze z každého
stanoviště vyčíslit a sondovat a ukázat, že odpovídá jen to, co má; klamný horizont spoléhá na to, že
*nejde* z každého místa vyčíslit stejně. Dokázat, že vlastní rozdělení je ten legitimní druh, je proto
pozitivní závazek — o důvod víc, proč edge funkci odkládá, dokud ten důkaz neunese.

## Řešený příklad

Overlayový resolver (dosahovaný z `100.64.0.0/10`, rozsahu tailnetu) je dotázán na `app.example.org`
a odpoví:

> `app.example.org.  A  100.64.0.12   (TTL 30)`  — overlayová adresa serveru

Veřejný resolver je dotázán na totožné jméno a odpoví:

> `app.example.org.  A  203.0.113.50  (TTL 300)`  — veřejná adresa edge slugu

Interní klient tak otevře přímé overlayové spojení na `100.64.0.12`; externí klient dosáhne
`203.0.113.50`, je na edge autorizován a přeposlán dál. Nic ve jméně ani jednomu klientu neřeklo,
kterou odpověď dostane; povědělo mu to jen jeho stanoviště. Obránce, který obě pozorování porovná,
vidí přesně ten nesoulad, jenž odlišuje dělený horizont od obyčejného jména.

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
  O["Server&lt;br/&gt;100.64.0.12"]
  E["Edge slug&lt;br/&gt;203.0.113.50"]
  IC --&gt;|"app.example.org?"| IR
  IR --&gt;|"A 100.64.0.12 (TTL 30)"| IC
  IC --&gt;|"přímo"| O
  EC --&gt;|"app.example.org?"| ER
  ER --&gt;|"A 203.0.113.50 (TTL 300)"| EC
  EC --&gt;|"autorizováno"| E
  E --&gt;|"přeposláno přes overlay"| O
</pre>

<p class="fig-cap text-sm text-body-subtle">Totéž jméno, dvě stanoviště, dvě odpovědi. Nesoulad, jenž
ušetří internímu klientu vlásenku, je týž nesoulad, který pozorovatel pasivního DNS čte jako signaturu
děleného horizontu.</p>

## Jeho místo v návrhu edge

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
[dokument OpenAPI](/openapi.json); běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md); a úvahu o rozdělení
dosažitelnosti lze spustit v [grafové dílně algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Protože je dělený horizont odložen, jsou jeho přímá čísla *odložena* také — v produkci není horizont,
který by se měřil. Metoda, jež by jej, až bude postaven, řídila, je dvojice sond vázaných na
stanoviště: **externí** sonda, jež musí selhat při překladu každého jen-interního jména (negativní
sonda, která dokazuje, že externí pohled je výchozí odepření), a **interní** sonda, jež musí přeložit
server přímo. Diferenční kontrola pak seskupí pozorované odpovědi podle stanoviště a tvrdí, že
rozdělení odpovídá deklarovaným pohledům, a označí každé jméno, jež prosakuje napříč. Veličiny, které
stojí za sledování — okno rozvratu cache (jak dlouho může zastaralý horizont přežít přepnutí při daném
TTL) a počet úniků napříč jedním průchodem sond — jsou zde pojmenovány jako zamýšlená míra, ne vymyšlená
čísla.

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
