+++
title = "Směrování a cesty"
description = "Jak host a cesta požadavku vyberou backend, který jej obslouží — rozhodnutí vázané na identitu služby, ne na IP adresu — v kontrastu s adresovým směrováním IP a kryptografickým směrováním, jež WireGuard dělá podle veřejného klíče."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/routing/"
source_digest = "b510126637218e2444f26ce9a57a197995d7b7bbb59c4a5eba8caa7debcb3977"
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

## Jak to funguje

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

## Identita uzlu, publikovaná tabulka cest a AllowedIPs jako bod směrování i ACL

Toto je prohloubení: *proč* je stabilní jednotkou směrování na overlayi identita a kde se ta identita
vynucuje.

**Uzel je svůj klíč, ne svá adresa.** Každý uzel na overlayi je pojmenován veřejným klíčem a jeho
overlayová IP (z rozsahu `100.64.0.0/10`) je pouze aktuální index, na nějž ten klíč odpovídá. Adresa
se může změnit — uzel může změnit sítě, dostat nový koncový bod, i být přehostován — a nic, co se na
něj odvolává *identitou*, se hnout nemusí. Proto je stabilní jednotkou identita, ne adresa: fakty,
které mají být trvalé (kdo smí dosáhnout koho, kde žije která služba), se píšou proti klíčům a adresa
je odvozená.

**Tabulku cest publikuje řídicí rovina; uzly si ji nevymýšlejí.** Každý uzel se z koordinační roviny
dozví mapu, která overlayová IP patří kterému klíči peera a které cesty každý peer ohlašuje. Uzel
neobjevuje peery skenováním ani nevěří adrese, kterou jen viděl na drátě; používá publikovanou mapu.
Ta centrální, podepsaná mapa je to, co overlay činí *vyčíslitelným* — každá cesta je publikovaný
fakt, ne emergentní.

**Ohlášené cesty nabývají účinnosti až schválením.** Uzel smí *ohlásit*, že nese podsíť nebo působí
jako exit; cesta je nečinná, dokud ji řídicí rovina **neschválí**. Ohlášení je žádost; schválení je
rozhodnutí — tentýž postoj jako [výchozí odepření](@/academy/glossary/vychozi-odepreni.md). To brání
uzlu vložit se do cest, které mu nebyly uděleny.

**`AllowedIPs` je jediný bod, kde se směrování a řízení přístupu potkávají.** Ve WireGuardu nese
záznam každého peera seznam `AllowedIPs` a dělá **dvě** práce najednou: *odchozí*, rozhoduje, které
cílové adresy se šifrují klíči toho peera (rozhodnutí o směrování); *příchozí*, rozhoduje, které
zdrojové adresy se přijmou jako legitimně přicházející od toho peera (rozhodnutí o řízení přístupu).
Paket, jehož vnitřní zdrojová adresa není v `AllowedIPs` odesílajícího peera, se zahodí. Protože týž
seznam řídí oba směry, nejsou směrování a základní ACL dva systémy, které se mohou rozejít — jsou
jeden seznam, čtený dvakrát. To je mechanismus za „směrování a autorizace jsou dvě čtení téže
identity".

## Řešený příklad

Edge drží tuto tabulku cest, publikovanou řídicí rovinou:

> `Host: app.example` + cesta `/ui/*`  → služba `majordomus-ui`  → overlayová identita `homeserver` → vytoč `100.64.0.12:443`
> `Host: app.example` + cesta `/mcp`    → služba `majordomus-mcp` → overlayová identita `homeserver` → vytoč `100.64.0.12:443`
> cokoli jiného                          → `404`, před jakýmkoli vytočením

Požadavek `GET https://app.example/ui/sessions` odpovídá prvnímu pravidlu, vyřeší se na službu
`majordomus-ui`, jejíž identita je `homeserver`, a vytočí se přes overlay na `100.64.0.12:443`. Adresa se
objeví až v posledním kroku a jen jako aktuální koncový bod pojmenované identity; změňte, kde
`homeserver` žije, a první tři sloupce se nehnou. Na drátě se paket na `100.64.0.12` zašifruje klíči
`homeserveru`, protože `100.64.0.12` je v `AllowedIPs` `homeserveru`, a odpověď se přijme jen proto, že její
zdroj je v témž seznamu — cesta a ACL jsou jedno rozhodnutí.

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
  SVC["identita služby&lt;br/&gt;homeserver (veřejný klíč)"]
  DIAL(["vytoč přes overlay&lt;br/&gt;AllowedIPs ∋ 100.64.0.12:443"])
  REQ --&gt; RT
  R1 --&gt; SVC
  R2 --&gt; SVC
  SVC --&gt; DIAL
</pre>

<p class="fig-cap text-sm text-body-subtle">Host a cesta vyberou službu, služba pojmenuje
klíč-identitu a jen poslední krok je adresa — a ta adresa je záznam v peerově <code>AllowedIPs</code>,
kde směrování a příchozí ACL jsou jedno rozhodnutí.</p>

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je jedinou doručenou funkcí edge autentizovaný vstup: ukončit klienta, autorizovat jej a přeposlat na
server. Směrování je ta půlka „přeposlat na server" a navázání na identitu je to, co přeposlání drží
upřímným — proxy vytočí pojmenovanou službu přes overlay, nikdy ne holou adresu, kterou by klient
mohl ovlivnit. Stojí vedle [hygieny hlaviček](@/academy/glossary/hygiena-hlavicek.md) (co smí proxy
předat), [DNS s děleným horizontem](@/academy/glossary/dns-s-delenym-horizontem.md) (jak se jméno řeší
jinak uvnitř a vně), [síťování v uživatelském prostoru](@/academy/glossary/sitovani-v-uzivatelskem-prostoru.md)
(které provádí vytočení na proces, na něž se cesta vyřeší) a [reverzní proxy](@/academy/glossary/reverzni-proxy.md),
která to nese. Shoda nejdelšího prefixu a priority, kterou tabulka cest provádí, je týž vrstvený,
uspořádaný výběr jako ten prozkoumatelný interaktivně na [algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Vyzkoušejte to naživo

Služby, na něž edge směruje, jsou samy plochy Majordomu: nástroje MCP na [ploše MCP](@/docs/mcp.md),
[registr schopností](@/docs/api-capabilities.md), [dokument OpenAPI](/openapi.json), jenž vyjmenuje
každou směrovatelnou operaci, a běžící doručení na [`/ui/`](@/docs/ui.md). Publikovaná mapa cest je graf uzlů a
hran — identity a adresy, jež každá nese — který lze rozložit a prozkoumat v
[algoglyphově ploše grafů](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Směrování se kontroluje *trasováním rozřešení*: u daného požadavku, které pravidlo odpovídalo, kterou
službu pojmenovalo, na kterou identitu se ta služba vyřešila a který koncový bod se vytočil.
Rozhodujícím testem je **negativní sonda** — požadavek, který neodpovídá žádné cestě, musí dostat
`404` na edge a nedosáhnout žádného serveru, ověřeno sondou, ne předpokládáno z nepřítomnosti
pravidla. V dohlíženém návrhu se tabulka cest a její testovací matice *generují z politiky* a krok
`generate --check` odmítne odkloněnou projekci, takže testované cesty jsou servírované cesty. Latence
shody na pravidlo a časy trasy rozřešení pod zátěží jsou *odloženy* — dosud nezaznamenány.

## Související práce a reference

- RFC 7230 — *HTTP/1.1 Message Syntax and Routing*, o směrování požadavku podle hostu a cesty.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), §2, o cryptokey routing a
  `AllowedIPs`.
- RFC 4271 — *A Border Gateway Protocol (BGP-4)*, pro adresové směrování, které tento návrh nedělá.

Viz také [reverzní proxy](@/academy/glossary/reverzni-proxy.md), která cesty vyhodnocuje;
[síťování v uživatelském prostoru](@/academy/glossary/sitovani-v-uzivatelskem-prostoru.md), které provádí
vytočení, na něž se cesta vyřeší; a [WireGuard](@/academy/glossary/co-je-wireguard.md), jehož cryptokey
routing váže overlayovou adresu na klíč.
{% endraw %}
