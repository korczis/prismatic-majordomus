+++
title = "Směrování a cesty"
description = "Jak host a cesta požadavku vyberou backend, který jej obslouží — rozhodnutí vázané na identitu služby, ne na IP adresu — v kontrastu s adresovým směrováním IP a kryptografickým směrováním, jež WireGuard dělá podle veřejného klíče."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/routing/"
source_digest = "6d59461297834e16c3c27622cec87f2fbc391bb32c75011570905076ff862c53"
tags = ["směrování", "cesty", "reverzní-proxy", "identita-služby", "cryptokey-routing"]
related = ["academy/glossary/sitovani-v-uzivatelskem-prostoru/", "academy/glossary/dns-s-delenym-horizontem/", "academy/glossary/hygiena-hlavicek/"]
[extra.translations]
en = "academy/glossary/routing/"
+++
{% raw %}
## Perex

**Cesta** je pravidlo, které mapuje příchozí požadavek na backend, jenž jej má obsloužit, a
**směrování** je akt vyhodnocení těchto pravidel. V návrhu edge není zajímavé směrování to síťové —
ne „po kterém drátu jde tento paket" — nýbrž to proxy: *který server, která služba, která cesta*
požadavku náleží, rozhodnuto z jeho **hostu** a **cesty** a vázáno na **identitu služby** místo na
adresu. To navázání je celá pointa. Adresu lze přepřidělit, podvrhnout či znovu použít; identita
služby je stabilní jméno, na nějž se může odvolat i autorizační rozhodnutí, takže směrování a
autorizace požadavku jsou dvě čtení téže identity, ne dvě nesouvisející vyhledání.

## Směrování podle identity, ne podle adresy

Tři vrstvy nazývají svou práci „směrováním" a jejich zaměňování plodí ta zmatená tvrzení, před nimiž
článek varuje:

- **IP směrování** posouvá paket k adrese nejdelší shodou prefixu v routovací tabulce. O službách
  neví nic; zná podsítě a další skoky.
- **Cryptokey routing** je pravidlo [WireGuardu](@/academy/glossary/co-je-wireguard.md), že
  overlayová IP je vázána na **veřejný klíč** peera: paket pro `100.64.0.12` se zašifruje klíči, jenž
  tuto adresu vlastní, a paket, který dorazí, se buď dešifruje pod tím klíčem, nebo se zahodí.
  Rozhodujícím faktem je identita, ne adresa — adresa je jen index do tabulky klíčů.
- **Směrování požadavku** je to, co dělá reverzní proxy edge: přečte host a cestu požadavku a vybere
  backend. Ve v1 je jeden server, takže tabulka je malá, ale záleží na *tvaru* — cesta pojmenuje
  službu a služba pojmenuje overlayovou identitu, kterou proxy vytočí.

Návrh záměrně drží směrování požadavku vázané na identitu, aby táž identita řídila
[autorizaci](@/academy/glossary/vychozi-odepreni.md) i vytočení. Cesta, která by se vyřešila na holou
IP, by znovu zavedla přesně tu důvěru v adresu, kterou overlay existuje odstranit.

**Řešený příklad (ilustrační).** Edge drží tuto tabulku cest:

> `Host: app.example` + cesta `/ui/*`  → služba `majordomus-ui`  → overlayová identita `proton` → vytoč `100.64.0.12:443`
> `Host: app.example` + cesta `/mcp`    → služba `majordomus-mcp` → overlayová identita `proton` → vytoč `100.64.0.12:443`
> cokoli jiného                          → `404`, před jakýmkoli vytočením

Požadavek `GET https://app.example/ui/sessions` odpovídá prvnímu pravidlu, vyřeší se na službu
`majordomus-ui`, jejíž identita je `proton`, a vytočí se přes overlay na `100.64.0.12:443`. Adresa se
objeví až v posledním kroku a jen jako aktuální koncový bod pojmenované identity; změňte, kde
`proton` žije, a první tři sloupce se nehnou.

## Diagram

<pre class="mermaid">
flowchart LR
  REQ["požadavek&lt;br/&gt;Host + cesta"]
  subgraph RT["Tabulka cest (edge proxy)"]
    direction TB
    R1["/ui/* → majordomus-ui"]
    R2["/mcp → majordomus-mcp"]
    R3["jinak → 404"]
  end
  SVC["identita služby&lt;br/&gt;proton"]
  DIAL(["vytoč přes overlay&lt;br/&gt;100.64.0.12:443"])
  REQ --&gt; RT
  R1 --&gt; SVC
  R2 --&gt; SVC
  SVC --&gt; DIAL
</pre>


## Jak se to rozpoznává a analyzuje

Směrování se rozpozná *trasováním rozřešení*: u daného požadavku, které pravidlo odpovídalo, kterou
službu pojmenovalo, na kterou identitu se ta služba vyřešila a který koncový bod se vytočil. Dohlížený
systém to vystavuje, aby operátor potvrdil, že se cesta řeší tam, kam politika říká — a hlavně, že
cesta, kterou politika zakazuje, se vyřeší na odmítnutí *před* jakýmkoli vytočením. Užitečná kontrola
je negativní: požadavek, který neodpovídá žádné cestě, musí dostat `404` na edge a nedosáhnout
žádného serveru, ověřeno sondou, ne předpokládáno z nepřítomnosti pravidla. Čtení trasy rozřešení je
také způsob, jak lokalizovat otázku latence — pomalá odpověď se přičte vytočení, serveru, nebo samotné
shodě. To je inspekce vlastní tabulky cest, ne útočná technika.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je jedinou doručenou funkcí edge autentizovaný vstup: ukončit klienta, autorizovat jej a přeposlat na
server. Směrování je ta půlka „přeposlat na server" a navázání na identitu je to, co přeposlání drží
upřímným — proxy vytočí pojmenovanou službu přes overlay, nikdy ne holou adresu, kterou by klient
mohl ovlivnit. Stojí vedle [hygieny hlaviček](@/academy/glossary/hygiena-hlavicek.md) (co smí proxy
předat), [DNS s děleným horizontem](@/academy/glossary/dns-s-delenym-horizontem.md) (jak se jméno řeší
jinak uvnitř a vně) a [reverzní proxy](@/academy/glossary/reverzni-proxy.md), která to nese. Shoda
nejdelšího prefixu a priority, kterou tabulka cest provádí, je týž vrstvený, uspořádaný výběr jako ten
prozkoumatelný interaktivně na [algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Vyzkoušejte to naživo

Služby, na něž edge směruje, jsou samy plochy Majordomu: nástroje MCP na [ploše MCP](@/docs/mcp.md),
[registr schopností](@/docs/api-capabilities.md), [dokument OpenAPI](/openapi.json), jenž vyjmenuje
každou směrovatelnou operaci, a běžící doručení na [/ui/](/ui/).

## Související práce a reference

- RFC 7230 — *HTTP/1.1 Message Syntax and Routing*, o směrování požadavku podle hostu a cesty.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), §2, o cryptokey routing.
- RFC 4271 — *A Border Gateway Protocol (BGP-4)*, pro adresové směrování, které tento návrh nedělá.

Viz také [reverzní proxy](@/academy/glossary/reverzni-proxy.md), která cesty vyhodnocuje;
[síťování v uživatelském prostoru](@/academy/glossary/sitovani-v-uzivatelskem-prostoru.md), které provádí
vytočení, na něž se cesta vyřeší; a [WireGuard](@/academy/glossary/co-je-wireguard.md), jehož cryptokey
routing váže overlayovou adresu na klíč.
{% endraw %}
