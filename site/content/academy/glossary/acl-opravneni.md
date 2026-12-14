+++
title = "Oprávnění ACL"
description = "Pravidla přístupového seznamu overlaye: který uzel smí dosáhnout kterého, na kterých portech, vázaná na identitu služby místo na adresu — a proč návrh edge potvrzuje dosažitelnost skutečnými negativními sondami, nikdy ji nepředpokládá z přítomnosti na tailnetu."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/acl-grants/"
source_digest = "b58aaddb6da82134f6daaa6809ec751e200163214b03bea36ec82375814d3d00"
tags = ["ACL", "řízení-přístupu", "nejmenší-oprávnění", "overlay", "negativní-sonda"]
related = ["academy/glossary/hygiena-hlavicek/", "academy/glossary/bearer-a-mtls/", "academy/glossary/efemerni-klice/"]
[extra.translations]
en = "academy/glossary/acl-grants/"
+++
{% raw %}
## Perex

**Oprávnění ACL** jsou pravidla přístupového seznamu overlaye: výroky tvaru *tato identita smí
dosáhnout oné identity, na těchto portech*, vyhodnocované pro každé spojení, jež overlay nese. Důležité
slovo je **oprávnění** — seznam je výchozím odepřením, takže spojení je odmítnuto, pokud je nějaké
pravidlo nepovolí, a každé pravidlo je kladným oprávněním nejmenšího rozsahu vázaným na *identitu
služby* (tag nebo jméno uzlu) místo na adresu, která se může změnit či být vypůjčena. V návrhu edge je
ACL to, co činí, že „slug je na tailnetu" není totéž co „slug dosáhne na všechno": být uzlem overlaye
sám o sobě nic neuděluje. A protože nakonfigurované pravidlo je jen tvrzením o chování, návrh ACL
potvrzuje **skutečnými negativními sondami** — pokusem o cestu, kterou by politika měla zakázat, a
záznamem, že selže — spíš než důvěrou, že konfigurace znamená, co říká.

## Identita, ne adresa

Obyčejné pravidlo firewallu jmenuje adresy: povol `10.0.0.5` dosáhnout `10.0.0.9:443`. Adresy jsou
chabým základem důvěry na overlayi, kde je přiděluje koordinátor, mohou být znovu použity a neříkají
nic o tom, *co* uzel je. ACL overlaye místo toho jmenují **identity**: tagy jako `tag:edge` a
`tag:origin`, nebo jména uzlů, přidělené při vstupu uzlu a kryptograficky autentizované. Oprávnění pak
zní `tag:edge → tag:origin:443` — edge slug smí dosáhnout serveru na 443, a to je vše, co smí. Je-li
edge kompromitován, je dosah omezen jeho oprávněními, ne jeho pozicí v síti: dosáhne `tag:origin:443` a
nic jiného, protože nic jiného oprávněno nebylo.

## Mechanismus, krok za krokem

1. **Tagy přidělené při vstupu.** Když uzel vstoupí do overlaye, jsou mu vydány jeden či více tagů,
   vázaných ke klíči koordinátorem. Slug nese `tag:edge`; domácí server nese `tag:origin`.
2. **Oprávnění, výchozí odepření.** ACL je seznam pravidel povolení nad trojicí
   `(zdrojová identita, cílová identita, porty)`. Cokoli žádné pravidlo nepovolí, je odepřeno;
   neexistuje žádné implicitní „táž síť, tedy dosažitelné".
3. **Vyhodnoceno při spojení.** Každý pokus o spojení je kontrolován proti oprávněním. Rozhoduje
   overlay, ne vlastní firewall cíle, takže uzel nemůže být dosažen protějškem, jemuž ACL nepovolila
   ani otevřít socket.
4. **Nejmenší oprávnění.** Oprávnění jmenuje nejužší porty, jež funkce potřebuje. Edge potřebuje HTTPS
   port serveru; nepotřebuje SSH port serveru, takže jej žádné oprávnění nezmiňuje.

**Řešený příklad (ilustrační).** ACL uděluje přesně jednu cestu edge-server:

> `grant: src = tag:edge, dst = tag:origin, ports = [443]`

Pozitivní sonda z edge otevře `tag:origin:443` a uspěje — autorizovaná cesta funguje. **Negativní
sonda** z téhož edge zkusí `tag:origin:22` (SSH) a je **odmítnuta na overlayi**, dřív než se vůbec
zapojí vlastní `sshd` serveru:

> `tag:edge → tag:origin:22  →  ODEPŘENO (žádné oprávnění)`

Negativní sonda je důkazem. Nepředvádí útok; předvádí, že cesta, kterou politika zakazuje, skutečně
nejde otevřít — ACL je efektivní, ne jen napsaná.

## Jak se to rozpoznává a analyzuje

Selháním, jež analýza ACL loví, je *mezera mezi konfigurací a účinkem*: pravidlo, které zní správně,
ale neváže (tag nikdy nepřidělený, rozsah portů širší, než se zamýšlelo, zastaralé oprávnění pro dávno
pryč uzel). Metodou je pojmout oprávnění jako orientovaný graf — identity jsou uzly, oprávnění jsou
hrany označené porty — a porovnat graf, který konfigurace *deklaruje*, s grafem, který sondy
*pozorují*. Každá deklarovaná hrana dluží pozitivní sondu, že funguje; každá nehrana, na níž záleží,
dluží negativní sondu, že selže. Dosažitelný cíl bez udělující hrany je únik; udělená hrana, již žádná
sonda nepotvrdila, je neověřené tvrzení. Tato analýza dosažitelnosti nad označeným grafem je týž tvar
výpočtu, jenž lze interaktivně zkoumat na [algoglyphu](https://korczis.github.io/algoglyph/#/graph),
kde se hledají a porovnávají cesty grafem. Postojem je ověření a nejmenší oprávnění — porozumět, co je
dosažitelné, a dokázat, co není — nikdy postup k nalezení průchodu cizí ACL.

## Diagram

<pre class="mermaid">
flowchart LR
  E["tag:edge&lt;br/&gt;(vystavený slug)"]
  O["tag:origin&lt;br/&gt;(domácí server)"]
  X["tag:origin:22&lt;br/&gt;(SSH — neuděleno)"]
  E --&gt;|"oprávnění: 443 ✓ (sondováno, funguje)"| O
  E -.-&gt;|"bez oprávnění: 22 ✗ (sondováno, ODEPŘENO)"| X
</pre>


## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je ACL to, co dává tvrzení „kompromitovaný edge má omezený dosah" jeho zuby. Článek trvá na tom, aby
efektivní dosažitelnost mezi uzly byla *potvrzena skutečnými negativními sondami* spíš než předpokládána
z toho, že dva uzly sdílejí overlay — oprávnění ACL jsou právě tam, kde to trvání žije. Přítomnost na
[overlayi / tailnetu](@/academy/glossary/prekryvova-sit.md) je nutná, ne postačující; oprávnění je to,
co mění přítomnost v povolení, a sonda je to, co mění povolení v důkaz. Je to
[výchozí odepření](@/academy/glossary/vychozi-odepreni.md) uplatněné na datovou rovinu: overlay odmítá
každou cestu, kterou žádné oprávnění nepovolí, a návrh to dokazuje tím, že jednu zkusí a sleduje, jak
selže.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje i
jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [/ui/](/ui/).

## Související práce a reference

- Model ACL / *grants* Tailscale — politika přístupu na základě tagů s výchozím odepřením nad overlayí
  WireGuard.
- *Zero Trust Architecture* (NIST SP 800-207) — přístup vázaný na identitu a „nikdy nedůvěřuj, vždy
  ověřuj".
- *Princip nejmenšího oprávnění* (Saltzer & Schroeder, 1975).

Viz také [výchozí odepření](@/academy/glossary/vychozi-odepreni.md), jež ACL uplatňuje na datovou
rovinu; [hygienu hlaviček](@/academy/glossary/hygiena-hlavicek.md), totéž odmítnutí důvěřovat
příchozímu tvrzení na vrstvě HTTP; [efemérní přístupové klíče](@/academy/glossary/efemerni-klice.md),
jak uzel tag získá; [bearer a mTLS](@/academy/glossary/bearer-a-mtls.md); a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
