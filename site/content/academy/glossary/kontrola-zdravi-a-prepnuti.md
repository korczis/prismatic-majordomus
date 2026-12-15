+++
title = "Kontrola zdraví a přepnutí"
description = "Jak edge rozhodne, že je backend nezdravý, a co udělá dál — proč je falešné „zdravý“ i nebezpečné opakování horší než poctivá chyba, a proč v1 s jediným serverem dluží správné 502, ne přepnutí, které nemá."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/health-check-failover/"
source_digest = "7250970d3f11605cf7b5f676d5fd827e8a39028110f2050d0a3108eb69c2b128"
tags = ["kontrola-zdraví", "přepnutí", "idempotence", "opakování", "spolehlivost"]
related = ["academy/glossary/skalovani-na-nulu/", "academy/glossary/jediny-bod-selhani/", "academy/glossary/turn-rele/"]
[extra.translations]
en = "academy/glossary/health-check-failover/"
+++
{% raw %}
## Perex

**Kontrola zdraví** je způsob, jímž si edge utvoří přesvědčení, zda backend umí obsloužit, a
**přepnutí** je to, co udělá, když se toto přesvědčení obrátí na záporné — přestane posílat provoz na
nezdravý backend a pošle ho jinam. Obojí se dá nenápadně a nebezpečně zkazit. Kontrola zdraví, jež
hlásí *zdravý*, když backend ve skutečnosti obsloužit nemůže, je horší než žádná, protože s jistotou
směruje reálný provoz do díry. Přepnutí, které **zopakuje** požadavek, jenž už backend možná provedl,
umí z jednoho selhaného zápisu udělat dva dokončené. Poctivá verze tohoto strojírenství ví, co neví:
bere *zdravý* jako tvrzení, jež se musí znovu a znovu zasloužit, opakuje jen požadavky, které je
bezpečné opakovat, a nemá-li kam přepnout, vrátí jasnou chybu, místo aby předstírala.

## Aktivní kontroly, pasivní kontroly a co každá dokáže

Zdraví backendu se dá zjistit dvěma způsoby a každý dokazuje něco jiného.

- **Aktivní sondování** posílá na kadenci syntetický požadavek — levný endpoint, který backend
  odpoví jen tehdy, když opravdu umí obsloužit. Jeho předností je nezávislost na uživatelském provozu;
  jeho pastí je, že sonda může uspět, zatímco reálné požadavky selhávají, protože sonda procvičí míň
  systému (žádná autorizace, žádná databáze, triviální cesta). Mělký endpoint zdraví, jenž vrátí `200`
  z procesu, který nedosáhne na vlastní závislosti, je kanonické *falešné zdravý*.
- **Pasivní detekce odlehlých hodnot** sleduje reálný provoz a vyřadí backend, který začne chybovat
  nebo zpomalovat. Jeho předností je, že měří přesně to, co zažívají uživatelé; jeho pastí je, že k
  všimnutí potřebuje reálná selhání, takže první vlna uživatelů je tím detektorem.

Zdravý edge používá obojí: smysluplnou aktivní sondu (jež se dotkne závislostí, které backend
potřebuje) k propouštění provozu a pasivní detekci k zachycení toho, co je sonda příliš mělká, aby
viděla.

## Past opakování: idempotence

Přepnutí obvykle znamená opakování — selhal-li jeden backend, zkus další — a opakování je bezpečné
jen u **idempotentního** požadavku, jehož účinek je stejný, ať běží jednou, nebo vícekrát. `GET` je
idempotentní; `PUT` na pevný zdroj obvykle je; `POST`, jenž založí záznam nebo přesune peníze, obvykle
**není**. Nebezpečný je požadavek, jenž *vypršel časovým limitem*: edge neví, zda ho backend dokončil,
než spadlo spojení. Jeho opakování umí zdvojit neidempotentní účinek. Pravidlo je tedy úzké: opakuj
jen metody prohlášené za idempotentní, cti klíč idempotence, dodá-li jej klient, a ohranič pokusy
**rozpočtem na opakování**, aby se bojující backend nezasypal opakováními, jež zesilují jeho zátěž —
mechanismus, který z krátkého zakolísání udělá bouři opakování a celou cestu položí.

## Živost, připravenost, start — a opakování, jež se nezbláznila

Jediné slovo „zdraví" skrývá tři různé otázky a jejich smíchání je klasická chyba.

- **Sonda startu** — *dokončil boot?* Propouští druhé dvě a musí snést pomalý studený start, aby se
  backend, který se teprve zahřívá, nespletl s rozbitým.
- **Sonda připravenosti** — *umí obsloužit požadavek právě teď?* Její výsledek propouští provoz:
  backend, jenž připravenost nesplní, se vyřadí z rotace, ale **nezabije**, takže okamžitá neschopnost
  (plný pool spojení, zakolísání závislosti) shodí zátěž a pak se sama zotaví.
- **Sonda živosti** — *zasekl se nad možnost zotavení?* Selhání živosti proces **restartuje**.
  Nebezpečím je sonda živosti, která je tajně sondou připravenosti: restartuje zaneprázdněný, ale
  zdravý backend pod zátěží a z přechodného zpomalení udělá smyčku pádů. Kontrola živosti má testovat
  jen to, že proces není zablokován, nic hlubšího.

**Opakování musí couvat a jitterovat, jinak se stanou výpadkem.** Okamžitá opakování s pevným
intervalem od mnoha klientů se zarovnají do synchronizované vlny, jež udeří na zotavující se backend
naráz. **Exponenciální backoff** rozprostře vlastní pokusy každého klienta v čase; **jitter** —
náhodný posun přičtený ke každému intervalu — klienty navzájem rozsynchronizuje, takže se jejich vlny
nikdy nezarovnají. Backoff a jitter dohromady, ohraničené rozpočtem na opakování z předchozí části,
jsou to, co brání krátkému zakolísání zesílit v bouři opakování.

**Split-brain je selhání, jež umí způsobit samo přepnutí.** Rozhodují-li dva edge o zdraví serveru
nezávisle, mohou se neshodnout — jeden směruje na backend A, druhý na backend B — nebo, hůř, oba
naráz „povýší" záskok a dva servery přijímají zápisy. Vyhnutím je jediný autoritativní pohled na
zdraví, nebo **fencing token**, jenž nechá jednat na povýšení vždy jen jednoho rozhodovatele. V první
verzi je to bezpředmětné — je jeden server a není co povyšovat — ale je to předběžná podmínka, kterou
každý skutečný návrh přepnutí musí splnit, než je bezpečný, což je součást toho, proč se přepnutí
odkládá.

## Řešený příklad

*Ilustrační; endpoint, interval a stavové kódy zastupují skutečnou politiku, ne měření.*

Edge sonduje server každých 5 s na `/__health` (jenž sám kontroluje
databázi serveru). Tři selhání za sebou (≈15 s) překlopí přesvědčení na *nezdravý*. Klientův rozběhlý
`GET /report/42`, jenž selže, je bezpečné opakovat — ale s jedním serverem není kam, takže edge vrátí
`502 Bad Gateway`. Klientův `POST /transfer`, jenž vypršel, se **neopakuje**, s klíčem idempotence či
bez, protože jeho účinek na serveru je neznámý; edge vrátí `504 Gateway Timeout` a nechá rozhodnout
klienta. Patnáct sekund poctivých `502` je lepší výsledek než jeden tiše zdvojený převod.

## Diagram

<pre class="mermaid">
flowchart TD
  PROBE["Aktivní sonda&lt;br/&gt;každých 5 s"] --&gt; OK{"3 za sebou&lt;br/&gt;selhaly?"}
  OK --&gt;|"ne"| HEALTHY["Směrovat provoz&lt;br/&gt;na server"]
  OK --&gt;|"ano"| UNHEALTHY["Označit nezdravý"]
  UNHEALTHY --&gt; ALT{"Jiný zdravý&lt;br/&gt;backend?"}
  ALT --&gt;|"ano (idempotentní)"| FAILOVER["Přepnout + opakovat"]
  ALT --&gt;|"ne"| ERROR["Poctivé 502 / 504"]
</pre>


## Jak se to rozpoznává a analyzuje

Ověřit je třeba, že je kontrola **smysluplná** a politika opakování **bezpečná**. Endpoint zdraví se
analyzuje otázkou, co vlastně procvičí: selže `/__health`, když je závislost, kterou backend
potřebuje, dole, nebo vrátí `200` z prázdného handleru? Politika opakování se analyzuje podle metody
požadavku: které metody se smějí opakovat, ctí se klientův klíč idempotence a je tu rozpočet, jenž
zesílení zastropuje? U dohlíženého systému je rozhodujícím důkazem **sonda s vstřikem poruchy** —
backend záměrně udělej nezdravým a potvrď, že na něj edge přestane směrovat a vrátí správný stav, a
neidempotentní požadavek záměrně nech vypršet a potvrď, že ho edge **neopakuje**. To dokazuje
bezpečnostní vlastnost, místo aby ji předpokládalo, stejnou kázní negativního důkazu, jaká se v návrhu
používá všude.

## Role v návrhu edge

[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md) výslovně
uvádí, že v1 má **jediný server**, takže není kam *přepnout*: kontrola zdraví přesto důležitá je
(rozhodne, zda vrátit rychlou, poctivou chybu místo zaseknutí), ale skutečné přepnutí se odkládá,
dokud nebude víc než jeden prokazatelně zaměnitelný backend — stejná předběžná podmínka, jakou
vyžaduje [vyvažování zátěže](@/academy/glossary/vyvazovani-zateze.md). Do té doby je úkolem edge
rychle rozpoznat nezdravý server a selhat **čistě**, ne vymýšlet redundanci, kterou nemá. Cesta, jež
musí spadnout zpět na [DERP relé](@/academy/glossary/derp-rele.md) nebo relé [TURN](@/academy/glossary/turn-rele.md),
když se přímá cesta rozbije, je příbuznou formou přepnutí na transportní vrstvě, se stejným
požadavkem, aby byl záskok skutečný, ne předpokládaný.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje
i jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Vlastnosti pod testem jsou, že je kontrola *smysluplná* a politika opakování *bezpečná*, prokázané
**injektáží poruch**, ne předpokladem. Jeden test shodí závislost, kterou backend potřebuje, a
potvrdí, že `/__health` selže (ne `200` z prázdného handleru); jiný udělá backend nezdravým a potvrdí,
že na něj edge přestane směrovat a vrátí správný stav v detekčním okně. Test opakování nechá vypršet
neidempotentní požadavek a potvrdí, že ho edge **neopakuje**, a že se klientův klíč idempotence ctí
tam, kde je dodán. Test backoffu potvrdí, že po sobě jdoucí intervaly opakování rostou a nesou jitter
a že rozpočet na opakování zastropuje celkový počet pokusů. Detekční latence je přímou funkcí
intervalu sondy krát práh selhání a je měřitelná; skutečná korektnost přepnutí a chování split-brain
se **v první verzi necvičí — jeden server, není kam přepnout — a jsou *odloženy*.**

## Související práce a reference

- Health checking a detekce odlehlých hodnot v Envoy / HAProxy — aktivní/pasivní model, jejž tato
  stránka zobecňuje.
- RFC 7231 — bezpečnost a idempotence metod HTTP, základ pravidla opakování.
- Rozsah jednoho serveru je uveden v
  [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md), §3 a §8.

Viz také [škálování na nulu](@/academy/glossary/skalovani-na-nulu.md), jehož studený start si kontrola
zdraví nesmí splést se selháním; [jediný bod selhání](@/academy/glossary/jediny-bod-selhani.md), jímž
jediný server je; a [TURN](@/academy/glossary/turn-rele.md), záskok na transportní vrstvě.
{% endraw %}
