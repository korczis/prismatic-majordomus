+++
title = "Bearer a mTLS"
description = "Dva způsoby, jak požadavek prokáže, kým je: bearer token prokazuje držení — kdo řetězec drží, je považován za subjekt — zatímco vzájemné TLS prokazuje identitu na obou koncích certifikáty. Edge přijme jeden z nich; proč je to autentizace, ne ještě autorizace na serveru."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/bearer-mtls/"
source_digest = "11f574a4133d4c4a635113ce362b6cbac023023da88e3fc0253864cabb0f0af9"
tags = ["bearer", "mTLS", "autentizace", "autorizace", "TLS"]
related = ["academy/glossary/hygiena-hlavicek/", "academy/glossary/efemerni-klice/", "academy/glossary/acl-opravneni/"]
[extra.translations]
en = "academy/glossary/bearer-mtls/"
+++
{% raw %}
## Perex

Požadavek, který chce být obsloužen, musí nejdřív zodpovědět jednu otázku: *kdo se ptá?* Existují dva
běžné způsoby odpovědi a prokazují velmi odlišné věci. **Bearer token** je řetězec, který volající
předloží — `Authorization: Bearer <opaque>` — a server považuje *toho, kdo jej drží*, za subjekt.
**Vzájemné TLS** (mTLS) je TLS handshake, při němž oba konce předloží certifikát, takže klient
autentizuje server *a* server autentizuje klienta vůči známé certifikační autoritě. Rozdíl je pro
návrh edge zásadní, protože obě odpovědi nesou jiné záruky a protože zodpovědět „kdo" na edge není
totéž co rozhodnout „smí" na serveru. Smíchat obojí je nejběžnější způsob, jak edge vypadá bezpečně a
není.

## Bearer token prokazuje držení

Bearer token je *schopnost v řetězci*: jeho bezpečnostní model zní „kdo jej nese, smí". Server se o
volajícím nedozví nic kromě toho, že drží hodnotu, kterou server kdysi vydal nebo přijme. To má dva
důsledky a oba jsou strukturální, ne náhodné.

Za prvé je bearer token **přehratelný**: kopie je stejně dobrá jako originál, takže token zachycený z
logu, z proxy, z historie prohlížeče nebo ze špatně nastaveného přesměrování dá stejný přístup tomu,
kdo jej zachytil, po celou dobu jeho platnosti. Musí se proto chránit při přenosu i v klidu stejně
jako heslo — nikdy nelogovat, nikdy nedávat do URL, posílat jen přes TLS.

Za druhé bearer token **nic neříká o kanálu**, kterým dorazil. Server z tokenu samotného nepozná, zda
je spojení to, pro které byl vydán. Proto bearer, který edge přijme, nemá sám o sobě žádnou vazbu na
konkrétní uzel, session ani efekt požadavku — je to propustka, ne identita.

## mTLS prokazuje identitu na obou koncích

Vzájemné TLS přesune důkaz do transportu. V běžném HTTPS handshaku předkládá certifikát jen *server*;
klient jej ověří vůči důvěryhodné autoritě a ví, že dosáhl správného serveru. U mTLS předloží
certifikát i *klient* a server jej ověří vůči autoritě, které důvěřuje. Po dokončení handshaku má
každý konec kryptografický důkaz identity druhého, který je **svázaný se spojením**: privátní klíč
nikdy nepřejde přes drát, takže zachycený přepis nelze přehrát jako novou autentizovanou session.
Identita zde není řetězec, který by volající mohl někomu předat; je to držení klíče prokázané naživo.

Cena je provozní: certifikáty se musí vydávat, distribuovat, rotovat a odvolávat a odvolání musí ke
kontrolujícímu konci skutečně dorazit. mTLS odpovídá na „kdo" mnohem silnějším důkazem než bearer, za
cenu infrastruktury veřejných klíčů, kterou někdo musí provozovat.

**Řešený příklad (ilustrační).** Klient volá edge dvěma způsoby. V prvním předloží
`Authorization: Bearer k2f9…` přes TLS; edge token ověří (kontrola podpisu nebo introspekční dotaz) a
dozví se *token je platný*. Vložíte-li tentýž řetězec do druhého klienta na jiném stroji, edge jej
přijme identicky — nemá jak oba rozlišit. Ve druhém otevře klient TLS spojení s certifikátem pro
`CN=edge-prober, O=majordomus`; handshake edge ověří řetězec k autoritě a teď ví *toto spojení je ta
identita*, a kopie veřejného certifikátu samotná bez privátního klíče nic neprokáže. První odpověď je
přenosná; druhá je svázaná.

## Autentizace na edge není autorizace na serveru

Toto je upřímná otevřená otázka, kterou článek pojmenovává, a důvod existence této stránky. Požadavek,
který se autentizuje na edge, prokázal edge *kým* je. **Nezískal** tím žádnou autorizaci na serveru. V
první verzi server z bearer tokenu, který edge přijal, zatím neodvozuje rozhodnutí o tom, které
schopnosti smí volající vyvolat, na kterém projektu a s jakým efektem. Edge, který přeposílá
autentizovaný požadavek, není server, který jej autorizuje.

Nastavení příznaku jako `BEHIND_PROXY=true` tuto mezeru nezavře: jen serveru řekne, že je před ním
proxy. Skutečné rozhodnutí musí **svázat** identitu volajícího s vyvolávanou schopností, s efektem té
schopnosti (čte, nebo zapisuje?) a s projektem, jehož se dotýká — a musí se učinit, nebo alespoň
zkontrolovat, tam, kde se efekt skutečně odehrává. Dokud server tuto vazbu neudělá, je
„autentizováno na edge" pravdivým tvrzením o užší věci, než jak zní.

## Diagram

<pre class="mermaid">
flowchart LR
  C["Klient"]
  subgraph EDGE["PaaS edge"]
    V{"autentizace:&lt;br/&gt;platný bearer?&lt;br/&gt;nebo identita mTLS?"}
  end
  subgraph ORIGIN["Server (proton)"]
    Z{"autorizace:&lt;br/&gt;identita × schopnost&lt;br/&gt;× efekt × projekt"}
    A["efekt se děje tady"]
  end
  C --&gt;|"Authorization: Bearer … / certifikát klienta"| V
  V --&gt;|"autentizováno (kdo)"| Z
  Z --&gt;|"autorizováno (smí)"| A
  V -. "401 zde ≠ důkaz, že na server nic nedorazilo" .-&gt; C
</pre>


## Jak se to rozpoznává a analyzuje

Užitečná analýza je ověření, ne padělání. U dohlíženého systému znějí otázky: *došlo k vzájemné
autentizaci skutečně, nebo byla předpokládána?* U mTLS to znamená přečíst vyjednaný certifikátový
řetězec protistrany ze spojení a potvrdit, že se ověřil k očekávané autoritě — ne věřit hlavičce, která
*tvrdí*, že byl certifikát klienta viděn. U bearer to znamená potvrdit, že token byl ověřen (podpis
nebo introspekce), a zaznamenat *co ověření prokázalo* — platnost není identita a platnost není
autorizace. Nejsilnější kontrolou je **negativní sonda**: požadavek bez pověření nebo s pozměněným
pověřením musí být odmítnut a odmítnutí zaznamenáno, aby se ukázalo, že brána nese zátěž, a ne že se
jen předpokládá. `401` na edge je důkaz, že edge požadavek zastavil; není důkazem, že server nebyl
nikdy osloven, a proto důkaz brány potřebuje korelaci na straně serveru.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
edge ukončí spojení klienta, autentizuje jej a přepošle na server přes overlay. Bearer a mTLS jsou dva
tvary, které může autentizace na té hranici mít. Návrh záměrně drží tvrzení úzké: edge prokáže *kdo*,
[výchozí odepření](@/academy/glossary/vychozi-odepreni.md) zajistí, že neprokázaný volající nedostane
nic, [hygiena hlaviček](@/academy/glossary/hygiena-hlavicek.md) zabrání klientovi padělat signály
důvěry, které by server mohl číst, a [efemérní klíče](@/academy/glossary/efemerni-klice.md) omezily,
jak dlouho žije *uzlové* pověření pro připojení. Co stále chybí, je vazba na straně serveru od
autentizované identity k autorizovanému efektu; pojmenovat tu mezeru patří k udržení návrhu upřímným.

## Vyzkoušejte to naživo

Řídicí rovina, která edge zprostředkovává, je dostupná jako nástroje i jako HTTP. Nástroje MCP jsou
popsány na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na
[/ui/](/ui/).

## Související práce a reference

- RFC 6750 — *The OAuth 2.0 Authorization Framework: Bearer Token Usage*.
- RFC 8446 — *The Transport Layer Security (TLS) Protocol Version 1.3*, který specifikuje autentizaci
  klienta.
- RFC 7235 — *Hypertext Transfer Protocol (HTTP/1.1): Authentication*.
- RFC 8705 — *OAuth 2.0 Mutual-TLS Client Authentication and Certificate-Bound Access Tokens*, který
  sváže bearer s identitou TLS, a tak zúží mezeru přehrání popsanou výše.

Viz také [hygiena hlaviček](@/academy/glossary/hygiena-hlavicek.md), která zabrání padělané hlavičce
důvěry; [oprávnění ACL](@/academy/glossary/acl-opravneni.md), vlastní kdo-smí-dosáhnout-koho overlaye;
a článek [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
