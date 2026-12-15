+++
title = "Efemérní přístupové klíče"
description = "Krátkodobá přihlašovací věc na jedno použití, kterou uzel předloží jednou při vstupu do overlaye — takže klíč přečtený z logu, vrstvy image nebo výpisu pádu je v době, kdy ho někdo najde, už prošlý, a co umožňoval, bylo časově omezené od chvíle vydání."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/ephemeral-auth-keys/"
source_digest = "18cdd27cd4be3a5a7846ae6cd18f8d714189e5e1075f3c3f789301744be4d4e5"
tags = ["efemérní-klíče", "přístupový-klíč", "overlay", "nejmenší-oprávnění", "tajemství"]
related = ["academy/glossary/acl-opravneni/", "academy/glossary/bearer-a-mtls/"]
[extra.translations]
en = "academy/glossary/ephemeral-auth-keys/"
+++
{% raw %}
## Perex

**Efemérní přístupový klíč** je přihlašovací věc se dvěma vlastnostmi, které trvalé tajemství nemá:
na hodinách **prošumí** a **spotřebuje se** při prvním použití. Uzel ho předloží právě jednou — ve
chvíli, kdy vstupuje do šifrovaného overlaye — a výměnou dostane vlastní dlouhodobou identitu (pár
klíčů, který si vygeneruje lokálně a nikdy ho neodešle). Samotný vstupní klíč je pak k ničemu: byl
spotřebován a tak jako tak platil jen krátké okno. Pointa není v tom, že je klíč tajný — každé
tajemství nakonec unikne — ale v tom, že *uniklý* efemérní klíč je skoro vždy *prošlý*, a že cokoli
mohl povolit, bylo časově omezené dřív, než od vydavatele vůbec odešel. V návrhu edge je to způsob,
jímž vystavený slug, nejdosažitelnější a nejzbytnější uzel systému, vstupuje do tailnetu, aniž by
nesl stálé tajemství, které by stálo za krádež.

## Proč je nebezpečné právě vstupní tajemství

Slug je workload Platform-as-a-Service: jeho souborový systém je image, který někdo postavil, jeho
prostředí je blok konfigurace, který platforma vstříkne, a jeho logy se odesílají mimo hostitele.
Každé tajemství, které v tomto prostředí žije, je vystaveno každé vrstvě, která se ho dotkne — build
cache, registru, úložišti tajemství platformy, tabulce procesů, upovídanému startovacímu logu,
výpisu pádu. *Stálá* overlayová přihlašovací věc tam umístěná by byla klíčem, který (a) čte mnoho
stran a (b) uděluje síťový dosah tak dlouho, dokud je platný, což je u stálého klíče donekonečna. To
je nejhorší kombinace: široká expozice a neomezená životnost.

Efemérní klíč rozbije druhou polovinu. Stále je vystaven — na tom se u PaaS nic nemění — ale platí
jen krátké okno a jen na jedno použití, takže expozice útočníkovi koupí skoro nic. Trvalá identita,
s níž uzel nakonec zůstane, se vygenerovala *na uzlu*, z entropie, která nikdy nepřešla přes drát, a
v image, konfiguraci ani logách není. Tajemství, které je široce vystaveno, je krátkodobé; tajemství,
které je dlouhodobé, není široce vystaveno.

## Mechanismus, krok za krokem

1. **Vydání.** Operátor (nebo automatizovaná schopnost řídicí roviny) razí klíč z koordinačního
   serveru overlaye se třemi vazbami: **dobou platnosti**, příznakem **jednoho použití** a sadou
   **tagů**, které rozhodnou o [ACL oprávněních](@/academy/glossary/acl-opravneni.md) nového uzlu.
   Klíč je bearer řetězec — stačí ho mít, aby šel uplatnit — a právě proto musí být jeho moc malá a
   krátká.
2. **Předběžná autorizace.** Tagy umožní klíči uzel předem autorizovat, takže člověk nemusí vstup
   interaktivně schvalovat. To činí klíč použitelným bezobslužným slugem při startu; to je také
   důvod, proč skutečná autorita leží v tazích, ne v klíči.
3. **Uplatnění.** Při startu uzel lokálně vygeneruje vlastní pár klíčů, pošle veřejnou půlku spolu s
   přístupovým klíčem a koordinátor — je-li klíč neprošlý a nespotřebovaný — zaregistruje uzel pod
   tagy klíče a klíč označí za **spotřebovaný**. Uzel teď drží trvalou identitu; vstupní klíč už
   nikdy nelze uplatnit znovu.
4. **Sklizeň.** Registrace *efemérního uzlu* je sama dočasná: když uzel přestane tlouci, koordinátor
   ho odebere, takže slug, který platforma odškáluje, za sebou nenechá zastaralou identitu k
   zneužití.

## Klíče na jedno použití, opakovatelné klíče a odvolání

Vstupní klíč z ukázky je **na jedno použití** a to je bezpečný výchozí stav, ale koordinační server
umí vyrazit i **opakovatelný** předautorizační klíč — takový, který lze týmž řetězcem uplatnit
mnohokrát, dokud neprošumí nebo není odvolán. Oba odpovídají jiným potřebám a nesou velmi odlišný
dopad:

- **Jedno použití.** Jednou uplatněn, pak mrtvý. Ideální pro jeden pojmenovaný uzel (edge slug)
  nastartovaný automatizovaným krokem, který umí při každém bootu vyrazit čerstvý klíč. Uniklý klíč
  na jedno použití, jenž už byl uplatněn, nepovoluje nic; jediným oknem nebezpečí je mezera mezi
  vyražením a prvním uplatněním, kterou TTL omezuje shora.
- **Opakovatelný.** Pohodlný pro zápis *flotily* z jednoho klíče — škálovací skupiny, dávky
  totožných workerů — ale opakovatelný klíč, který unikne, dovolí útočníkovi zapsat se **opakovaně**
  pod jeho tagy, dokud si toho někdo nevšimne a neodvolá ho, nebo dokud neprošumí. Pohodlí se platí
  dopadem, takže opakovatelný klíč chce obzvlášť krátké TTL, těsné tagy a aktivní sledování toho, co
  zapisuje.

Každý klíč bez ohledu na typ omezují dvoje hodiny. **Prošumění** je pasivní: TTL je dáno při
vyražení a klíč prostě přestane být uplatnitelný, jakmile uplyne, bez jakékoli akce — záchrana,
která zapomenutý klíč nakonec zneškodní. **Odvolání** je aktivní: operátor nebo automatizovaná
politika označí klíč za mrtvý *dřív* než jeho TTL, což je to, na čem záleží ve chvíli podezření na
únik — ale odvolání je jen tak dobré jako jeho **propagace**, protože klíč, který koordinátor
odvolal, je stále nebezpečný na každé replice, jež se to ještě nedozvěděla. Prošumění nepotřebuje
nikoho; odvolání potřebuje, aby zpráva dorazila.

**Tagy se přidělují při zápisu a ony — ne klíč — drží autoritu.** Klíč nese sadu tagů; při uplatnění
koordinátor zaregistruje uzel *pod těmi tagy* a [ACL oprávnění](@/academy/glossary/acl-opravneni.md)
uzlu se odvozují z tagů, ne z řetězce klíče ani z názvu uzlu. Proto může být klíč malý a krátký,
zatímco skutečná, trvalá autorita leží v politice tag-na-ACL: rotace klíče nemění nic na tom, co smí
`tag:edge` dosáhnout, a úprava politiky znovu řídí každý uzel, který tag už drží, bez vyražení
jediného klíče.

Závěr, který z toho návrh edge vyvozuje, je úzký a pevný: **nejvíce vystavený uzel má držet
nejméně trvalé pověření.** Stálý klíč na slugu by uložil dlouhodobé tajemství do nejméně důvěryhodné
krabice systému; klíč na jedno použití s krátkým TTL a těsnými tagy je opak — pověření, jehož únik je
skoro vždy neudálost, protože je už spotřebované, už prošlé a nikdy neudělilo víc, než dovolily jeho
tagy.

## Řešený příklad

*Ilustrační; řetězec klíče i časy jsou vymyšlené, aby ukázaly životní cyklus, ne změřené.*

Operátor vyrazí klíč pro edge slug:

> `tskey-auth-k7Q…`  · ttl = 90m · jedno-použití = ano · tagy = `tag:edge` · efemérní = ano

Slug nabootuje, vygeneruje lokální pár klíčů a klíč uplatní o 40 sekund později. Koordinátor
zaregistruje uzel jako `edge-slug` pod `tag:edge`, naváže ACL, jenž `tag:edge` pustí na `tag:origin`
jen na portu 443, a klíč označí za spotřebovaný. Devadesát minut po vydání by klíč tak jako tak
prošel; ve skutečnosti byl mrtvý během minuty, v okamžiku, kdy byl použit. Kopie toho klíče nalezená
později v build logu nepovoluje nic: je spotřebovaná i, podle jakékoli reálné časové osy, prošlá.
Když platforma slug odškáluje na nulu, jeho efemérní registrace se sklidí, takže příští studený start
uplatní *čerstvý* klíč, místo aby znovu použil identitu, jež přežila svůj workload.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph CP["Koordinace overlaye"]
    ISS["Vydat klíč&lt;br/&gt;ttl · jedno-použití · tagy"]
    REG["Zaregistrovat uzel&lt;br/&gt;pod tagy klíče"]
    ISS --&gt;|"předem autorizováno"| REG
  end
  subgraph SLUG["Edge slug (start)"]
    GEN["Vygenerovat lokální&lt;br/&gt;pár klíčů"]
    RED["Uplatnit přístupový klíč&lt;br/&gt;+ veřejný klíč"]
    GEN --&gt; RED
  end
  ISS --&gt;|"1 · přístupový klíč (bearer)"| RED
  RED --&gt;|"2 · veřejný klíč + klíč"| REG
  REG --&gt;|"3 · trvalá identita + ACL tagy"| SLUG
</pre>


## Jak se to rozpoznává a analyzuje

Efemérní klíč zanechává jasnou auditní stopu a její čtení je tou analýzou. Koordinační server
zaznamená, kdy byl každý klíč **vydán**, s jakou dobou platnosti a tagy, kdy byl **uplatněn** a kterým
uzlem, a každý **pokus o opakování** — druhé uplatnění klíče na jedno použití, jež by mělo být vždy
odmítnuto a je silným signálem, že klíč unikl. U dohlíženého systému jsou užitečné kontroly: každý
uzel na overlayi se dá zpětně dohledat ke klíči, jehož tagy odpovídají skutečným oprávněním uzlu;
žádný klíč v aktivní sadě nepřežívá svou deklarovanou platnost; a záměrná **negativní sonda** —
uplatnění už spotřebovaného klíče — se zaznamená jako odmítnutá. To je ověření životního cyklu
vydávání, ne útok: dokazuje vlastnost, na niž návrh spoléhá (že nalezený klíč je mrtvý klíč), místo
aby ji předpokládal. Stejná úvaha je v [ACL oprávněních](@/academy/glossary/acl-opravneni.md), kde se
dosažitelnost potvrzuje sondou, ne předpokladem z členství.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je slug uzlem nejvíce vystaveným internetu a tím nejčastěji restartovaným, přestavovaným a
přemísťovaným platformou. Dát mu stálou overlayovou přihlašovací věc by znamenalo uložit
nejtrvalejší tajemství overlaye na jeho nejméně důvěryhodné místo. Efemérní klíče to obracejí: slug
nese při startu jen krátký klíč na jedno použití a vyslouží si trvalou identitu, kterou si sám
vygeneruje, na [tailnetu](@/academy/glossary/prekryvova-sit.md), jehož členství pak omezí
[ACL oprávnění](@/academy/glossary/acl-opravneni.md). Přihlašovací věc, která je široce vystavena, je
ta, co prošumí; přihlašovací věc, která vydrží, uzel nikdy neopustí.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje
i jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Vlastnost pod testem zní *nalezený klíč je mrtvý klíč* a kontroluje se tvrzením, ne předpokladem.
Test vyrazí klíč na jedno použití, jednou ho uplatní a potvrdí úspěch, pak uplatní tentýž klíč znovu
a potvrdí, že je druhý pokus **odmítnut a zaznamenán** — signál opakování, na němž auditní stopa
stojí. Druhý test vyrazí klíč s krátkým TTL, počká za něj a potvrdí, že je uplatnění odmítnuto kvůli
prošumění. Tvrzení o dosažitelnosti pak potvrdí, že tagy každého zapsaného uzlu odpovídají jeho
skutečným ACL oprávněním, takže se přetagovaný klíč zachytí. Cena, na níž provozně záleží, je latence
uplatnění, položka studeného startu [škálování na nulu](@/academy/glossary/skalovani-na-nulu.md) a
měřená tam, ne zde; **čas propagace odvolání napříč replikami se dosud neměří a je *odložen*.**

## Související práce a reference

- Tailscale — *auth keys* a *ephemeral nodes* (model předem autorizovaného uzlu sklizeného při
  odpojení, který tato stránka popisuje).
- WireGuard — trvalá identita uzlu je pár klíčů Curve25519 vygenerovaný lokálně; viz
  [WireGuard](@/academy/glossary/co-je-wireguard.md).
- Obecný princip je nejmenší oprávnění omezené v čase: přihlašovací věc má udělovat co nejméně, na co
  nejkratší dobu.

Viz také [ACL oprávnění](@/academy/glossary/acl-opravneni.md), jež rozhodnou, co smí nově vstoupivší
uzel dosáhnout; [bearer a mTLS](@/academy/glossary/bearer-a-mtls.md), další místo, kde se váží držení
a identita; a [overlay / tailnet](@/academy/glossary/prekryvova-sit.md), do něhož klíč uzel vpustí.
{% endraw %}
