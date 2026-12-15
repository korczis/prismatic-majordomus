+++
title = "Reverzní proxy"
description = "Server, který přijme požadavek klienta a přepošle jej origin serveru jménem klienta — role, kterou vystavený slug na PaaS hraje pro skrytý domácí server — a co musí správná reverzní proxy zachovat: ukončení TLS, hygienu hlaviček, upgrade na WebSocket, SSE, zrušení a správné zacházení s Host/Origin/přesměrováním, které skuteční klienti potřebují."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/reverse-proxy/"
source_digest = "1b6dbe17ac4d45a9e65b8c12c2c18ee9fb69c443b7552b681791d2ffa10ca381"
tags = ["reverzní-proxy", "ingress", "hygiena-hlaviček", "websocket", "edge"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/vyvazovani-zateze/", "academy/glossary/vychozi-odepreni/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/reverse-proxy/"
+++
{% raw %}
## Perex

**Reverzní proxy** je server, který přijme požadavek klienta a přepošle jej *origin* serveru
jménem klienta, a poté vrátí odpověď originu, jako by ji vytvořila sama. V návrhu edge je to jediný
proces na slugu obrácený do internetu: ukončí veřejné spojení, autorizuje je a přepošle přes
šifrovaný overlay na domácí origin (*homeserver*), který není nikdy dosažitelný přímo. Origin zůstává
skrytý a drží veškerý stav; proxy nedrží téměř nic a lze ji z deklarace znovu postavit během minut.

## Dopředná proxy versus reverzní proxy

Jsou to zrcadlové obrazy a jejich záměna je první chybou, které je třeba se vyhnout. **Dopředná
proxy** jedná za *klienta*: prohlížeč nebo firemní brána skrz ni směruje odchozí požadavky uživatele
a servery na druhé straně vidí proxy, nikoli uživatele. **Reverzní proxy** jedná za *server*: stojí
před jedním či více originy a klienti na bližší straně vidí proxy, nikoli origin za ní. Edge slug je
jednoznačně reverzní proxy — stojí před *homeserverem*, je adresován veřejným jménem hosta a klienti se
nikdy nedozvědí overlay adresu originu. Rozlišení je důležité, protože otázky důvěry a autorizace
jsou zcela odlišné: reverzní proxy je to, co nasadí *provozovatel originu*, aby řídil, kdo origin
dosáhne — přesně to, co návrh edge potřebuje.

## Co musí správná reverzní proxy zachovat

Proxy, která jen kopíruje bajty, je snadná; proxy, která zachová *sémantiku*, na níž skuteční
klienti závisí, je to inženýrství. Každý z následujících bodů je nosný a vynechání kteréhokoli z
nich tiše rozbije skutečného klienta Majordoma:

- **Ukončení TLS na routeru platformy.** Veřejné TLS spojení končí na edge routeru platformy; slug
  přijme dešifrovaný požadavek a odpovídá za vše další. Zde je veřejná útočná plocha, a proto je
  vystavenou krabicí slug — nikoli origin.
- **Hygiena hlaviček.** Proxy musí odstranit nebo přepsat hlavičky, jimiž by klient mohl předstírat
  důvěru, kterou by origin jinak uvěřil: příchozí `X-Forwarded-For`, `X-Forwarded-Proto` a
  `X-Forwarded-Host` nahradí hodnotami, které tvrdí sama proxy, a `Host`/`Origin` přepíše na to, co
  origin očekává. Klient, který pošle `X-Forwarded-For: 10.0.0.1`, se tím nesmí originu jevit jako
  vnitřní volající.
- **Upgrade na WebSocket.** Živý kanál Cockpitu je WebSocket. Proxy musí respektovat handshake
  `Upgrade: websocket` a poté po dobu spojení přenášet rámce oběma směry — a musí *řídit origin*,
  tedy ověřovat hlavičku `Origin`, nikoli ji odstraňovat, protože její odstranění by vyřadilo vlastní
  ochranu prohlížeče proti cizímu původu.
- **Server-Sent Events.** Živý kanál běhů streamuje události přes SSE. Proxy musí každou událost
  rychle vyprázdnit (flush) a stream nevyrovnávat do „dokončení", a musí respektovat chování při
  nečinnosti, aby dlouho žijící stream nebyl smeten jako mrtvé spojení.
- **Zrušení požadavku a dohledání výsledku.** Když klient zruší, musí zrušení dojít až na origin, aby
  se práce zastavila; a protože přerušené spojení není totéž co dokončený požadavek, musí výsledek
  probíhajícího běhu zůstat dohledatelný podle jeho id.
- **Správné zacházení s Host/Origin/přesměrováním.** `3xx` z originu, které jmenuje vnitřní adresu,
  musí být přepsáno na veřejnou, jinak jej klient následuje do prázdna.

### Řešený příklad — jeden požadavek, před hygienou a po ní

Klient z internetu pošle mimo jiné:

```console
Host: edge.example.dev
Origin: https://edge.example.dev
X-Forwarded-For: 10.0.0.1          ← podvrženo: klient NENÍ vnitřní
Authorization: Bearer <token>
```

Po hygieně proxy přejde přes overlay na origin toto:

```console
Host: origin.example              ← přepsáno na to, co origin obsluhuje
Origin: https://edge.example.dev   ← ověřeno, zachováno pro kontroly cizího původu
X-Forwarded-For: 203.0.113.9       ← nahrazeno skutečnou adresou klienta, kterou proxy viděla
Authorization: Bearer <token>      ← přeposláno, viz „brána není proxy" níže
```

Podvržené `X-Forwarded-For` je přepsáno, nikoli uvěřeno; `Host` je normalizován; `Origin` je
zachován, aby si origin mohl učinit vlastní rozhodnutí o cizím původu.

## Brána není proxy

Reverzní proxy přeposílající požadavek **není** autorizační model, a to je třeba říci na rovinu.
Nastavení příznaku jako `BEHIND_PROXY=true` řekne aplikaci, že před ní stojí proxy — fakt o
topologii — a nic víc. Bezpečnostní hranicí je **autorizační brána**, která musí vázat identitu
volajícího, volanou schopnost, její efekt (čtení versus mutace), cílový projekt a běhové prostředí a
platnost s odvoláním, a musí dát *stejné* rozhodnutí, ať požadavek přijde přes REST, přes MCP, nebo
skrz obal běhu. Tato brána (issue I5155) je návrhově přijatá, ale **dosud neprokázaná v produkci**,
a proto je veřejná cesta postavena „na temno": token, který proxy přepošle, dokazuje držení, nikoli
autorizaci, a dokud brána neexistuje, jsou to „jen bajty". Postoj, který činí chybějící rozhodnutí
bezpečným, je [výchozí odepření](@/academy/glossary/vychozi-odepreni.md); celý argument je v modelu
hrozeb v článku.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph NET["Internet"]
    C["Klient&lt;br/&gt;prohlížeč · curl · MCP klient"]
  end
  subgraph EDGE["Reverzní proxy — vystavený slug"]
    direction TB
    T["Ukončené TLS&lt;br/&gt;(router platformy)"]
    AUTH{"Autorizovat?&lt;br/&gt;identita · schopnost&lt;br/&gt;efekt · projekt"}
    HY["Hygiena hlaviček&lt;br/&gt;+ přepis Host / Origin"]
    T --&gt; AUTH
    AUTH --&gt;|"ne / neznámé"| DENY["401 — končí zde"]
    AUTH --&gt;|"ano (v1: vlastník, čtení)"| HY
  end
  subgraph HOME["Domácí origin (homeserver), přes overlay"]
    O["Řídicí plán Majordoma"]
  end
  C --&gt;|"HTTPS požadavek"| T
  HY --&gt;|"přeposláno přes WireGuard"| O
  O --&gt;|"odpověď (upgrady/SSE zachovány)"| C
</pre>

<p class="fig-cap text-sm text-body-subtle">Cesta požadavku skrz reverzní proxy. Krok autorizace je
místem, kde neautorizovaný požadavek končí; vše za ním zachovává upgrade, stream a hlavičky, které
skutečný klient potřebuje. <code>401</code> zde sám o sobě není důkazem, že na origin nic nedošlo —
viz níže.</p>

## Jeho role v návrhu edge

Z funkcí, o nichž se někdy říká, že je edge slévá do jednoho procesu, je ve verzi jedna dodána
přesně **jedna** jako autentizovaná, autorizovaná funkce: **autentizovaný HTTP ingress**. Reverzní
proxy je *mechanismem* toho ingressu — je tím, jak se ta jediná jmenovaná funkce provádí — zatímco
overlay přenos pod ním je vedlejší a split-horizon DNS, NAT brána a vyvažování zátěže jsou výslovně
odloženy. Tabulka edge funkcí v §3.1 článku toto vymezení uvádí přesně, aby odložené funkce byly
jmenovány, nikoli propašovány. Stručně: reverzní proxy je skutečná a dodaná; co ji činí *bezpečnou*,
je brána, která dodaná není.

## Jak se rozpozná a analyzuje

Reverzní proxy je auditovatelná pozorováním, což odlišuje správnou od ztrátové. Užitečné kontroly
jsou behaviorální a obranné: že upgrade na WebSocket proxy přežije (živý kanál zůstane otevřený a
obousměrný), že SSE stream je vyprazdňován událost po události a nevyrovnáván, že zrušení se šíří a
probíhající výsledek zůstává dohledatelný, a že žádná přeposlaná hlavička neúnikem nepodsune důvěru,
kterou by klient mohl podvrhnout. Rozhodujícím bezpečnostním pozorováním je, že `401` na edge je
**nutné, nikoli postačující**: musí být potvrzeno na originu, že se nic neprovedlo, protože odepření,
které přesto došlo na origin, je jiný fakt než odepření, které nedošlo. Toto je ověřování — dokázat,
že proxy zachovává, co musí, a odepírá, co musí — nikoli postup, jak cokoli porazit.

## Vyzkoušejte to naživo

Ingress, který článek popisuje, je veřejnou tváří týchž povrchů Majordoma, jichž lze dosáhnout
přímo: MCP nástroje, registr schopností přes HTTP, jeho smlouva OpenAPI a rozhraní pro dodávku a
provoz.

- [MCP povrch](@/docs/mcp.md) — nástroje, které připojení klienti volají.
- [Registr schopností](@/docs/api-capabilities.md) — každá schopnost a povrchy, jichž dosáhne.
- [Dokument OpenAPI](/openapi.json) — smlouva, z níž je generováno JSON API a Swagger UI.
- [Rozhraní pro dodávku](@/docs/ui.md) a [Cockpit](@/docs/cockpit.md) — rozhraní, která člověk otevírá.

## Související práce a reference

- Dokumentace nginx, Envoy a HAProxy — chování reverzní proxy, zpracování upgradu a přepis hlaviček
  v široce nasazených proxy.
- Cloudflare *Tunnel* a *Access* — řízená reverzní proxy s vrstvou přístupu vědomou identity;
  nejbližší analogie k edge a vzor pro „autorizaci na edge".
- RFC 6455, *The WebSocket Protocol* — upgrade, který správná proxy musí zachovat.
- RFC 7230–7235, *sémantika HTTP/1.1* — rámcování zpráv, přeposílané hlavičky a přesměrování.
- Specifikace Model Context Protocol — proxy musí mluvit MCP tak jako klient, nesouc jeho id relace,
  v revizi, kterou origin podporuje.

Viz také [vyvažování zátěže](@/academy/glossary/vyvazovani-zateze.md), odloženou funkci, kterou proxy
*není*; [výchozí odepření](@/academy/glossary/vychozi-odepreni.md), postoj, na němž brána stojí;
[překryvovou síť / tailnet](@/academy/glossary/prekryvova-sit.md), kterou přeposlaný požadavek
přechází; a článek [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
