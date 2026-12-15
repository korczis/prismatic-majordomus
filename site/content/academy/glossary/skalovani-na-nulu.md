+++
title = "Škálování na nulu"
description = "Platforma zastaví workload, který nemá provoz, a znovu ho spustí při příštím požadavku — úspora, kterou to koupí, studený start, který to stojí, a proč návrh edge tuto cenu u vystaveného slugu přijme, ale u domácího serveru odmítne."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/scale-to-zero/"
source_digest = "525f550eb55aaed22a7d0db28c43629bf766061fe6820a567c427ec4950afa04"
tags = ["škálování-na-nulu", "studený-start", "latence", "dostupnost", "PaaS"]
related = ["academy/glossary/kontrola-zdravi-a-prepnuti/", "academy/glossary/jediny-bod-selhani/", "academy/glossary/sitovani-v-uzivatelskem-prostoru/"]
[extra.translations]
en = "academy/glossary/scale-to-zero/"
+++
{% raw %}
## Perex

**Škálování na nulu** je chování platformy: workload, který po nějaké nečinné okno nedostal provoz,
se **zastaví** úplně — nula běžících replik, nula účtovaného výpočtu — a znovu se **spustí**, až
dorazí další požadavek. Úspora je reálná a někdy dramatická: endpoint používaný párkrát denně mezitím
nestojí nic. Cena je stejně reálná a platí ji ten, kdo pošle první požadavek po nečinnosti — **studený
start**, čas naplánovat, stáhnout, nabootovat a zahřát workload, než umí odpovědět. Škálování na nulu
tedy není dostupnost zdarma; je to výměna ustálené ceny za latenci prvního požadavku a návrh edge tuto
výměnu činí pro své dvě půlky jinak: vystavený slug smí na nulu, domácí server nesmí.

## Co se při studeném startu vlastně stane

Zahřátý workload odpovídá z procesu, který už běží: požadavek narazí na otevřený socket a načtenou
aplikaci. Studený workload ve chvíli příchodu požadavku neexistuje, takže požadavek čeká, zatímco
platforma v pořadí dělá:

1. **Naplánuje** — umístí workload na hostitele s kapacitou.
2. **Stáhne** — natáhne image, není-li na tom hostiteli v cache.
3. **Nabootuje** — spustí kontejner a runtime.
4. **Zahřeje** — proběhne vlastní start aplikace: otevře overlayového klienta, uplatní
   [efemérní přístupový klíč](@/academy/glossary/efemerni-klice.md), naváže cestu k serveru, naplní
   cache a pooly.

Teprve po čtvrtém kroku může slug autorizovat a předávat. U slugu, jehož síťový zásobník běží v
[uživatelském prostoru](@/academy/glossary/sitovani-v-uzivatelskem-prostoru.md), čtvrtý krok zahrnuje
nastartování `tailscaled` a znovunavázání overlayové konektivity, což není okamžité. Každý krok je
rozdělení, ne konstanta, a bolí ocas: p99 studený start může být několikanásobkem mediánu.

## Slučování, udržování v teple a problém sondy

O tom, zda je škálování na nulu v praxi přežitelné, rozhodují tři fakta a každé je návrhovou volbou,
ne daností platformy.

**Slučování požadavků (fronta při probuzení).** Když je workload na nule a dorazí několik požadavků
najednou, naivní platforma nastartuje studenou kopii pro každý — vlastnoručně způsobená bouře stád,
jež znásobí právě tu cenu, kterou se snažila ušetřit. Správná platforma **slučuje**: první požadavek
spustí jeden boot, ostatní se *zařadí do fronty při probuzení* a uvolní se jediné nové instanci,
jakmile ohlásí připravenost. Vlastnost, kterou chceme, zní „N souběžných prvních požadavků způsobí
jeden studený start, ne N", a stojí za to ji potvrdit, ne předpokládat.

**Strategie udržování v teple vyměňují peníze zpět za latenci ocasu.** Možnosti tvoří spektrum.
Minimum jedné stále zapnuté instance studený start úplně odstraní a odstraní i úsporu — už to není
škálování na *nulu*. Naplánovaný ohřívač (periodický požadavek nebo rezervovaná/předehřátá
souběžnost) udrží instanci naživu přes nečinná okna, na nichž záleží, a přitom přes noc škáluje dolů.
Prediktivní předehřívání boota před očekávaným provozem. Každé kupuje kratší ocas ustálenou útratou a
poctivý návrh řekne, který bod spektra zvolil a proč.

**Problém sondy je důvod, proč kontrola zdraví a škálování na nulu spolu vycházejí špatně.** Sonda
zdraví je provoz. Udeří-li externí sonda na server škálovaný na nulu, buď ho **probudí při každé
sondě** — čímž zmaří úsporu, protože ta věc nikdy nesmí spát — nebo musí být odpovězena bez probuzení
workloadu, a pak sonda testuje vstupní dveře platformy, ne aplikaci. Hůř, sonda *živosti* neumí
rozlišit „spí (zdravý, škálovaný na nulu)" od „mrtvý (nezdravý)". To je konkrétní důvod, proč návrh
edge zakazuje serveru škálovat na nulu: komponenta, jež musí být nepřetržitě sondována na živost,
nesmí zároveň mizet pro nedostatek provozu. Tato interakce se zkoumá ze strany kontrolora v
[kontrole zdraví a přepnutí](@/academy/glossary/kontrola-zdravi-a-prepnuti.md).

## Řešený příklad

*Ilustrační; časy jsou model z uvedených předpokladů, ne měření.*

Dejme tomu, že zahřátý požadavek na přímé cestě trvá nominálních
~101 ms z konce na konec. Stejný požadavek dorazivší na slug odškálovaný na nulu po nečinném okně by
mohl přidat, ilustračně: naplánování 150 ms, image v cache takže stažení ≈ 0, boot 400 ms, zahřátí
overlaye 650 ms — asi **1200 ms** studeného startu před prvním bajtem skutečné práce, tj. zhruba
`1200 + 101 ≈ 1300 ms` pro ten jeden požadavek, načež je každý další opět zahřátý na ~101 ms. Tato
čísla jsou **model z uvedených předpokladů, ne měření**; pointa, kterou dělají, je strukturální:
studený start zastíní ustálenou latenci, takže průměr napříč zahřátými a studenými požadavky nic
neznamená a pouze rozdělení, které je oddělí, cokoli užitečného říká.

## Proč server nesmí na nulu

Spolehlivostní argument článku stojí na tom, že domácí server (*homeserver*) je **nepřetržitě přítomen**:
drží řídicí rovinu, trvalý stav a dlouhodobou overlayovou identitu. Kdyby šel server pro nedostatek
provozu zastavit, platil by každý první požadavek studený start měřený ne stovkami milisekund, ale
tím, co zabere obnova stavového domácího serveru — a hůř, zmizení serveru je výpadek cesty, ne pomalý
požadavek. Návrh je proto záměrně asymetrický. **Edge slug** je zbytný a smí na nulu: jeho ztráta
stojí studený start a studený start je událost latence, ne korektnosti. **Server** zbytný není a na
nulu nejde: jeho nepřítomnost je výpadek a návrh na jeho dostupnost rozpočtuje přímo, místo aby cenu
schoval do daně z prvního požadavku.

## Diagram

<pre class="mermaid">
flowchart LR
  REQ["První požadavek&lt;br/&gt;po nečinnosti"] --&gt; SCHED["Naplánovat"]
  SCHED --&gt; PULL["Stáhnout image&lt;br/&gt;(cache ≈ 0)"]
  PULL --&gt; BOOT["Nabootovat runtime"]
  BOOT --&gt; WARM["Zahřát: overlay nahoře,&lt;br/&gt;pooly, cache"]
  WARM --&gt; ANSWER["Odpovědět&lt;br/&gt;(už zahřátý)"]
  ANSWER -.-&gt;|"další požadavky"| ANSWER
</pre>


## Jak se to rozpoznává a analyzuje

Škálování na nulu se pozná v **tvaru** rozdělení latence, ne v jeho průměru. Workload, který na nulu
škáluje, ukazuje dvouvrcholové rozdělení: těsný zahřátý vrchol a dlouhý studený ocas, jehož hmota
sleduje nečinná okna. Užitečná analýza oba oddělí — každý požadavek označí jako zahřátý nebo studený
(platforma obvykle signál studeného startu vystaví, nebo se dá odvodit z mezery v logu požadavků) — a
vrcholy ohlásí nezávisle. U dohlíženého systému je poctivým tvrzením dvojice čísel (zahřátý p95,
studený p95) a míra studených požadavků, nikdy jediný smíchaný údaj. Falešné shrnutí tady je
klasický způsob, jak systém vypadá na dashboardu rychle a člověku, jenž zrovna pošle požadavek
platící za cizí nečinnost, se zdá pomalý.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je graf latence *ilustrační model* právě proto, že efekty jako studený start nejsou dosud změřeny;
tato stránka je důvodem, proč model vůbec musí zahřáté od studených odlišit. Škálování na nulu je
důvodem, proč může být edge levný, i proč může být jeho latence prvního požadavku špatná, a je
přispěvatelem k [jediným bodům selhání](@/academy/glossary/jediny-bod-selhani.md) systému: slug, jenž
je na nule, když dorazí požadavek, je pro ten požadavek na okamžik nepřítomný. Návrh to u edge přijme
a u serveru odmítne — a řekne, co dělá.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje
i jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Škálování na nulu se měří v *tvaru* rozdělení latence, nikdy v jediném průměru. Metoda označí každý
požadavek jako zahřátý, nebo studený — ze signálu studeného startu platformy, nebo odvozením z mezery
v logu požadavků — a oba vrcholy ohlásí nezávisle: zahřátý p95, studený p95 a míru studených
požadavků. Smíchaný průměr napříč zahřátými a studenými požadavky nic neznamená a odmítá se. Test
slučování vystřelí N souběžných požadavků na studený workload a potvrdí, že nastal přesně jeden
studený start, ne N. Čísla v grafu latence článku jsou **ilustrační model z uvedených předpokladů,
ne měření**; skutečné rozdělení zahřátý/studený na nasazeném slugu a křivka ustálené ceny proti míře
studených požadavků u každé strategie udržování v teple se **dosud neměří a jsou *odloženy*.**

## Související práce a reference

- Knative, AWS Lambda, Fly.io Machines a Cloud Run — platformy, jejichž chování škálování na nulu a
  studeného startu tato stránka zobecňuje.
- Úvaha o latenci rozšiřuje model článku
  [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md), §6.

Viz také [kontrola zdraví a přepnutí](@/academy/glossary/kontrola-zdravi-a-prepnuti.md), jež
rozhodne, kdy nepřítomný či pomalý backend obejít; [jediný bod selhání](@/academy/glossary/jediny-bod-selhani.md),
jímž se odškálovaná komponenta nakrátko stane; a
[síťování v uživatelském prostoru](@/academy/glossary/sitovani-v-uzivatelskem-prostoru.md), jehož
zahřátí je součástí studeného startu.
{% endraw %}
