+++
title = "Výchozí odepření"
description = "Bezpečnostní postoj v srdci okraje: nic není dosažitelné, dokud to rozhodnutí nepovolí, a chybějící rozhodnutí odmítá. Autorizace versus autentizace, chování fail-closed, vazba schopnosti, úvaha o dosahu škod a proč je hranicí brána, ne proxy."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/deny-by-default/"
source_digest = "fcbc5ab753a6eba3e9c0ff9486e6e7b026da01981ef920ac39cc581efd8968bb"
tags = ["výchozí-odepření", "autorizace", "autentizace", "fail-closed", "dosah-škod"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/reverzni-proxy/", "academy/glossary/vyvazovani-zateze/"]
[extra.translations]
en = "academy/glossary/deny-by-default/"
+++
{% raw %}
## Perex

**Výchozí odepření (deny by default)** je postoj, že nic není dovoleno, dokud to výslovné rozhodnutí
nedovolí — a stejně důležité, že *nepřítomnost* rozhodnutí je odmítnutí, ne mezera, kterou je třeba
velkoryse zaplnit. Je to pravidlo, na němž je postavena autorizační brána okraje, a důvod, proč
veřejná cesta zůstává potmě, dokud není ta brána prokázána: při výchozím odepření je „ještě
nerozhodnuto“ bezpečné.

## Pravidlo, přesně řečeno

Systém s výchozím odepřením odpovídá na každý požadavek otázkou „existuje rozhodnutí, které povoluje
přesně toto?“. Pokud ano, povolí; jinak odmítne. Režim selhání, proti němuž je navržen, je opačný
výchozí stav — výchozí povolení — kde projde cokoli, co není výslovně zakázáno, a každá nová schopnost
nebo povrch tiše rozšiřuje to, co útočník dosáhne.

<pre class="mermaid">
flowchart TB
  req["Požadavek dorazí na okraj"]
  q{"Existuje rozhodnutí,&lt;br/&gt;které povoluje přesně toto&lt;br/&gt;(identita · schopnost · účinek · projekt)?"}
  allow["Přeposlat originu"]
  deny["Odmítnout (výchozí)"]
  req --&gt; q
  q --&gt;|"ano, výslovné povolení"| allow
  q --&gt;|"ne / neznámo / ještě nerozhodnuto"| deny
</pre>

<p class="fig-cap text-sm text-body-subtle">Každý požadavek potká tutéž otázku; projde jen výslovné,
přesně odpovídající povolení. „Neznámo“ a „ještě nerozhodnuto“ padá na výchozí stav, jímž je odmítnutí.</p>

## Autorizace, ne autentizace — fail-closed a vazba schopnosti

Výchozí odepření něco znamená teprve tehdy, jsou-li dvě myšlenky, na nichž stojí, drženy odděleně.
**Autentizace** odpovídá na otázku *kdo volá* — váže požadavek k identitě. **Autorizace** odpovídá
na otázku *zda ta identita smí přesně toto* — váže identitu ke schopnosti, účinku a cíli. Požadavek
může být dokonale autentizovaný a přesto odmítnutý; prokázat držení platného tokenu není totéž jako
mít akci povolenu. Zaměnit obojí je klasický způsob, jímž se „autentizovaný“ povrch tiše stane
*autorizovaným*, jímž nikdy být neměl, a je to právě ta čára, kterou článek o okraji vede mezi
přeposlaným bearer tokenem (držení) a rozhodnutím (povolení).

**Fail-closed** je chování, jež činí výchozí stav skutečným pod tlakem. Když je to, co by rozhodnutí
učinilo, nedosažitelné — úložiště politiky je mimo provoz, identitu nelze ověřit, pravidlo chybí —
systém fail-closed **odmítne**, zatímco fail-open by požadavek pustil „aby se předešlo výpadku“. Celý
postoj okraje „potmě, dokud není prokázán“ je fail-closed: chyba kdekoli v autorizační cestě je
odepření, nikdy průchod, takže výpadek může stát dostupnost, ale nikdy nedrženou hranici.

**Vazba schopnosti** je to, co drží rozhodnutí přesné místo hrubého. Místo aby volajícímu udělila
paušální přístup k povrchu, rozhodnutí váže *konkrétní volanou schopnost*, její účinek (čtení versus
mutace) a cílový projekt a runtime — takže token, který smí číst plán jednoho projektu, tím nesmí
měnit plán jiného. Požadavek vlastně nese *co smí dělat* a brána tento nárok kontroluje proti
politice, ne proti pouhé přítomnosti na drátě. Právě tato přesnost dává níže uvedené úvaze o dosahu
škod její sílu.

## Kde to v návrhu okraje kouše

**Objevení nesmí automaticky udělit vystavení.** Zjištění, že povrch nebo schopnost existuje, není
rozhodnutím vystavit je internetu. Deklarace označená pouze jako „public“ je vlastnost prezentace —
jak se stránka popisuje — ne klasifikace internetového vystavení. Při výchozím odepření o vystavení
rozhoduje výslovná publikační politika a schopnost přidaná bez ní veřejný povrch nerozšíří.
Akceptační test je konkrétní: přidání nové schopnosti nebo deklarace povrchu bez politiky vystavení
nesmí nic nově zpřístupnit.

**Hranicí je brána, ne proxy.** Proxy, která přeposílá vše, co dostane, není bezpečnostní hranice; je
to roura. Hranicí je autorizační rozhodnutí, které musí svázat identitu volajícího, schopnost, její
účinek (čtení versus mutace) a cílový projekt a musí dát *stejnou* odpověď napříč každou projekcí
schopnosti — REST, MCP a obalem provádění. Verze jedna smí povolit jen vlastníka a jen čtení; to je
uvedený limit, ne obecný model oprávnění.

**Dosah škod z toho plyne.** Protože výchozím stavem je odmítnutí a každá cesta je vázána takto úzce,
nemůže kompromitovaný okraj dosáhnout toho, co žádné rozhodnutí nepovoluje. Návrh uvádí maximum,
které kompromitovaný okraj dokáže — autentizovanou proxy k jedinému originu, v rámci práv jednoho
vlastníka — a výchozí odepření je to, co tu mez drží, místo aby v ni doufalo.

## Příklad — čtyři požadavky na bráně

Autorizační rozhodnutí váže identitu volajícího, schopnost, její účinek a cílový projekt a runtime.
Ve verzi 1 edge autorizuje pouze vlastníka a pouze čtení. Čtyři ilustrativní požadavky:

<div class="overflow-x-auto" tabindex="0">

| Volající | Schopnost | Účinek | Rozhodnutí |
| --- | --- | --- | --- |
| vlastník | `plan status` | čtení | povolit |
| vlastník | `plan transition` | mutace | odepřít — v1 povoluje jen čtení |
| omezený klient | `plan status` jiného projektu | čtení | odepřít — není jeho projekt |
| anonym | cokoli | cokoli | odepřít — chybějící rozhodnutí odpírá |

</div>


Táž schopnost musí dostat totéž rozhodnutí, ať přijde přes REST, přes MCP, nebo skrze obal
provádění; `401` na edge není důkaz, že k origin nic nedošlo, a proto důkaz brány potřebuje korelaci
na straně originu.

## Jak se to rozpoznává a analyzuje

Výchozí odepření se ověřuje, ne tvrdí. Rozhodujícím důkazem je **negativní sonda**: pokusit se o akci,
kterou by politika měla odmítnout, a potvrdit, že je odmítnuta — anonymní požadavek na citlivou
operaci, platný-ale-omezený token zkoušející mutaci, požadavek na jiný projekt — napříč každou projekcí
téže schopnosti. `401` na okraji je nutné, ne postačující: musí být potvrzeno na originu, že se nic
nevykonalo, protože odmítnutí, které přesto dorazilo k originu, je jiný fakt než odmítnutí, které ne.
Analýza je zde o prokázání, že odmítnutí drží pod uvedenými hrozbami, což je pochopení a testování —
nikdy ne recept, jak je obejít.

## Vyzkoušejte to naživo

Rozhodnutí, které brána dělá, je rozhodnutí registru, a registr je v běžícím produktu otevřený:
registr schopností přes [JSON API](@/docs/api-capabilities.md) a [MCP](@/docs/mcp.md), jeho kontrakt
je [dokument OpenAPI](/openapi.json) a dodávka vykreslená pro člověka je na [`/ui/`](@/docs/ui.md) a
[`/cockpit/`](@/docs/cockpit.md). Každá schopnost nese svůj účinek (čtení versus mutace), což je právě to pole,
které vázané autorizační rozhodnutí testuje.

## Jak se to měří — testy a benchmarky

Poctivou mírou systému s výchozím odepřením je **sada negativních sond**: pro každou citlivou
schopnost test vyšle požadavky, které by politika měla odmítnout — anonymní, na cizí projekt a token
s rozsahem jen pro čtení zkoušející mutaci — napříč REST, MCP a obalem provádění, a tvrdí pokaždé
odmítnutí, potvrzené na straně originu, že se nic nevykonalo. Druhým spočitatelným číslem je *pokrytí
vystavení*: podíl deklarovaných schopností, které nesou výslovnou politiku vystavení, oproti těm,
jež spoléhají na výchozí stav, a měl by směřovat k úplnosti. Latence, kterou vázané rozhodnutí přidá
na požadavek, je benchmark patřící bráně, až bude v produkci, a do té doby je *odložen*.

## Související práce a reference

- Saltzer a Schroeder, *The Protection of Information in Computer Systems* (1975) — „fail-safe
  defaults“, původ principu.
- NIST SP 800-207, *Zero Trust Architecture* — výchozí odepření jako postoj pro síťové systémy.
- OWASP *Application Security Verification Standard* — ověřování řízení přístupu, včetně rozlišení
  mezi autentizací a autorizací.
- Specifikace Model Context Protocol, pro autorizaci téže schopnosti napříč přenosy.

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md),
jehož autorizační brána (I5155) je na tomto postoji postavena a který zůstává potmě, dokud není brána
prokázána v produkci; a [reverzní proxy](@/academy/glossary/reverzni-proxy.md) a
[oprávnění ACL](@/academy/glossary/acl-opravneni.md), kde se totéž výchozí odepření uplatňuje na
vrstvě HTTP a na overlayi.
{% endraw %}
