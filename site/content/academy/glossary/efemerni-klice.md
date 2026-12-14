+++
title = "Efemérní přístupové klíče"
description = "Krátkodobá přihlašovací věc na jedno použití, kterou uzel předloží jednou při vstupu do overlaye — takže klíč přečtený z logu, vrstvy image nebo výpisu pádu je v době, kdy ho někdo najde, už prošlý, a co umožňoval, bylo časově omezené od chvíle vydání."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/ephemeral-auth-keys/"
source_digest = "29113a11ab9d9f906660f59cc8e900163606aa4ded91b65e3ba980889469237c"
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

**Řešený příklad (ilustrační).** Operátor vyrazí klíč pro edge slug:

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
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [/ui/](/ui/).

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
