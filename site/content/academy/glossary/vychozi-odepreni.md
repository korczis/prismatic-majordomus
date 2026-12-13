+++
title = "Výchozí odepření"
description = "Bezpečnostní postoj v srdci okraje: nic není dosažitelné, dokud to rozhodnutí nepovolí, a chybějící rozhodnutí odmítá. Proč objevení nesmí automaticky udělit vystavení a proč je hranicí brána, ne proxy."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/deny-by-default/"
source_digest = "ff919091b7d147b463e60ccc3b979b881460157e7197e7b9160bc17ecb0a90da"
tags = ["výchozí-odepření", "autorizace", "politika-vystavení", "dosah-škod", "bezpečnost"]
related = ["academy/papers/predsazeni-domaciho-serveru/"]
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

**Dosah škod z toho plyne.** Protože výchozím stavem je odmítnutí, nemůže kompromitovaný okraj
dosáhnout toho, co žádné rozhodnutí nepovoluje. Návrh uvádí maximum, které kompromitovaný okraj
dokáže — autentizovanou proxy k jedinému originu, v rámci práv jednoho vlastníka — a výchozí odepření
je to, co tu mez drží, místo aby v ni doufalo.

## Jak se to rozpoznává a analyzuje

Výchozí odepření se ověřuje, ne tvrdí. Rozhodujícím důkazem je **negativní sonda**: pokusit se o akci,
kterou by politika měla odmítnout, a potvrdit, že je odmítnuta — anonymní požadavek na citlivou
operaci, platný-ale-omezený token zkoušející mutaci, požadavek na jiný projekt — napříč každou projekcí
téže schopnosti. `401` na okraji je nutné, ne postačující: musí být potvrzeno na originu, že se nic
nevykonalo, protože odmítnutí, které přesto dorazilo k originu, je jiný fakt než odmítnutí, které ne.
Analýza je zde o prokázání, že odmítnutí drží pod uvedenými hrozbami, což je pochopení a testování —
nikdy ne recept, jak je obejít.

## Související práce a reference

- Saltzer a Schroeder, *The Protection of Information in Computer Systems* (1975) — „fail-safe
  defaults“, původ principu.
- NIST SP 800-207, *Zero Trust Architecture* — výchozí odepření jako postoj pro síťové systémy.
- Specifikace Model Context Protocol, pro autorizaci téže schopnosti napříč přenosy.

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md),
jehož autorizační brána (I5155) je na tomto postoji postavena a který zůstává potmě, dokud není brána
prokázána v produkci.
{% endraw %}
