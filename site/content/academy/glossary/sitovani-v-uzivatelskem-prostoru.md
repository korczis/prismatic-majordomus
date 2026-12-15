+++
title = "Síťování v uživatelském prostoru"
description = "Provoz zásobníku TCP/IP a WireGuardu jako obyčejného procesu místo v jádře — bez zařízení TUN, bez roota, bez NET_ADMIN — což je přesně způsob, jak overlay běží uvnitř jediného neprivilegovaného PaaS slugu, a jaký kompromis v propustnosti to stojí."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/userspace-networking/"
source_digest = "0b01d0d83080e95d7159587108be1a8c83b0270ce93416f471486b60dc80aff5"
tags = ["uživatelský-prostor", "netstack", "WireGuard", "tailscaled", "neprivilegovaný"]
related = ["academy/glossary/skalovani-na-nulu/", "academy/glossary/smerovani/"]
[extra.translations]
en = "academy/glossary/userspace-networking/"
+++
{% raw %}
## Perex

**Síťování v uživatelském prostoru** znamená provoz síťového zásobníku — stavového automatu TCP/IP a
zde i tunelu [WireGuard](@/academy/glossary/co-je-wireguard.md) — jako obyčejného, neprivilegovaného
procesu místo uvnitř jádra operačního systému. Běžný VPN klient si od jádra vyžádá virtuální síťové
rozhraní (*zařízení TUN*) a oprávnění konfigurovat cesty; k tomu potřebuje `root` nebo schopnost
`NET_ADMIN`. PaaS slug nemá ani jedno: je to jeden proces v sandboxu, který nemůže vytvářet zařízení
ani sahat na routovací tabulku hostitele. Síťování v uživatelském prostoru je to, co overlayi dovolí
běžet tam přesto. Celý zásobník — sestavení paketů, handshake WireGuardu, tabulka spojení — žije
uvnitř vlastní paměti procesu a jediné, oč platformu žádá, je obyčejný odchozí socket.

## Jak to funguje

V běžném uspořádání zavolá aplikace `connect()` a zbytek obstará jádro: nahlédne do routovací
tabulky, rozhodne, že paket patří na VPN rozhraní, předá jej zařízení TUN, z něhož jej VPN démon
přečte, zašifruje a pošle šifrovaný text ven skutečným rozhraním. Tři z těchto kroků vyžadují
oprávnění, které slug nemá: **vytvoření** zařízení TUN, **zápis** routovací tabulky, aby byl provoz
na ně nasměrován, a **navázání** nízkoúrovňových socketů. V uzamčeném kontejneru tyto operace rovnou
selžou.

Klient v uživatelském prostoru (v dohlíženém overlayi `tailscaled` v režimu *userspace-networking*)
nese vlastní implementaci TCP/IP — **netstack** — a nikdy se nedotkne zařízení TUN. Spojení se
naváže přes vlastní API klienta, ne přes jádro:

1. Aplikace požádá klienta, aby vytočil peera na overlayi (`Dial`), místo aby zavolala `connect()`
   jádra.
2. Netstack sestaví segmenty IP a TCP v paměti procesu, přesně jak by to udělalo jádro, a vede si
   vlastní tabulku spojení.
3. Každý odchozí segment předá do procesu vestavěnému enginu WireGuardu, zašifruje jej a zapíše na
   **obyčejný UDP socket** — tu jednu věc, kterou sandbox dovolí.
4. Příchozí šifrovaný text dorazí na týž UDP socket, dešifruje se a vrátí do netstacku, který proud
   znovu sestaví a doručí aplikaci.

Jádro vidí jen šifrovaný UDP na jednu adresu a z ní. Nikdy se nedozví, že vůbec existuje nějaký
overlay, což je přesně důvod, proč není potřeba žádné oprávnění.

## Směrování na proces, subnet routery a exit uzly a kompromis proti WireGuardu v jádře

Toto je prohloubení — důsledky toho, že je zásobník v procesu, ne v jádře.

**Směrování je na proces, ne celosystémové.** Protože není zařízení TUN ani hostitelská cesta,
overlay nezachytává provoz celého stroje; po overlayi jedou jen spojení vytočená *přes API klienta*.
Ve slugu je to přednost: reverzní proxy záměrně vytočí server přes overlay, zatímco její obyčejné
odchozí HTTPS k platformě jde normální cestou. Není žádná nejasnost o tom, který provoz je
tunelován, protože aniž rozhodovala hostitelská routovací tabulka za každý proces na stroji, zvolila
to aplikace volání po volání.

**Subnet routery a exit uzly rozšiřují dosažitelnost, pod výslovným schválením.** Uzel může ohlásit,
že bude přeposílat provoz pro celou podsíť za sebou (**subnet router**) nebo pro veškerý egress
(**exit uzel**). Obranně je třeba pochopit, že ohlášená cesta nenabývá účinnosti na ničí slovo:
řídicí rovina musí ohlášené cesty **schválit**, než je peeři použijí. Ohlášení je žádost; schválení
je rozhodnutí. To brání jedinému kompromitovanému či chybně nastavenému uzlu tiše se vložit do cest,
které nikdy nést neměl — tentýž postoj „nic není důvěryhodné, dokud to politika neudělí" jako
[výchozí odepření](@/academy/glossary/vychozi-odepreni.md).

**Kompromis proti WireGuardu v jádře je přenositelnost a laditelnost za propustnost.** WireGuard v
jádře je rychlejší: zpracovává pakety v optimalizované cestě jádra bez kopie na paket do
uživatelského prostoru. Netstack v uživatelském prostoru kopíruje a zpracovává každý paket v procesu,
takže má nižší strop propustnosti a vyšší CPU na paket. Co za to získá, je pro tento návrh rozhodující:
běží **bez modulu jádra, bez roota a bez `NET_ADMIN`**, na jakékoli platformě, která udělí odchozí
socket, a celý zásobník je obyčejný proces, k němuž lze připojit debugger, trasovat jej a uvažovat o
něm bez nástrojů jádra. Pro edge, jehož úkolem je autentizovaný vstup, ne hromadný přenos, mají
přenositelnost a auditovatelnost větší cenu než propustnost, kterou by tunel v jádře přidal.

## Řešený příklad

Edge slug běží jako PID 1 v kontejneru bez přidaných schopností (`CAP_NET_ADMIN` chybí, `/dev/net/tun`
není). Dorazí požadavek, který musí dosáhnout serveru na overlayové adrese `100.64.0.12:443`.
Reverzní proxy k ní nevolá `connect()`; požádá klienta v uživatelském prostoru, aby vytočil
`100.64.0.12:443`. Netstack zarámuje SYN, engine WireGuardu jej zašifruje do UDP datagramu adresovaného
na objevený koncový bod serveru `198.51.100.7:41641` a jeden povolený socket slugu jej pošle. Pro
platformu je slug normální proces dělající normální odchozí UDP tok. Kdyby server ohlásil subnet
cestu pro hosty za sebou, slug by do té podsítě mohl vytočit až *poté*, co řídicí rovina ohlášenou
cestu schválila — použitelnou ji učinilo schválení, ne ohlášení.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph SLUG["Neprivilegovaný slug (jeden proces)"]
    direction TB
    APP["reverzní proxy"]
    NS["netstack&lt;br/&gt;(TCP/IP v uživatelském prostoru)"]
    WG["engine WireGuardu"]
    APP --&gt;|"Dial 100.64.0.12:443"| NS
    NS --&gt;|"segmenty IP/TCP"| WG
  end
  SOCK(["obyčejný UDP socket&lt;br/&gt;(bez oprávnění)"])
  WG --&gt;|"šifrovaný datagram"| SOCK
  SOCK --&gt;|"na 198.51.100.7:41641"| NET["peer overlaye"]
</pre>

<p class="fig-cap text-sm text-body-subtle">Zásobník žije v procesu: aplikace vytáčí přes API
klienta, netstack zarámuje segmenty, engine WireGuardu je zašifruje a jeden obyčejný UDP socket nese
šifrovaný text. Jádro vidí jen UDP.</p>

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je edge jediný proces na platformě, která neuděluje žádné síťové oprávnění. Síťování v uživatelském
prostoru je ten umožňující fakt: je to důvod, proč „slug je uzel tailnetu" platí, aniž by slug byl
privilegovaný. Zpřesňuje to i jedno upřímné tvrzení článku — slug je *aplikace plus její klient
overlaye v uživatelském prostoru v jednom procesu*, takže jeho spotřeba zdrojů se musí měřit přes
celý běh, což přímo souvisí se studenými starty [škálování na nulu](@/academy/glossary/skalovani-na-nulu.md)
a s tím, jak se overlay staví v [tailnetu](@/academy/glossary/prekryvova-sit.md). Vytáčení na proces,
jež umožňuje, je přesně to, co [směrování](@/academy/glossary/smerovani.md) váže na identitu služby, a
schválení cest, jež vyžaduje, je tentýž postoj jako [výchozí odepření](@/academy/glossary/vychozi-odepreni.md).

## Vyzkoušejte to naživo

Klient overlaye, jejž řídicí rovina koordinuje, je dostupný přes plochy Majordomu: nástroje MCP na
[ploše MCP](@/docs/mcp.md), [registr schopností](@/docs/api-capabilities.md), [dokument OpenAPI](/openapi.json)
a běžící doručení na [`/ui/`](@/docs/ui.md). Graf schválených cest, jejž overlay tvoří — uzly a podsítě, jež
každý smí nést — je ten druh struktury uzlů a hran, který lze rozložit a prozkoumat v
[algoglyphově ploše grafů](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Dvě věci se ověřují, ne předpokládají. Zaprvé, **že slug je opravdu neprivilegovaný** — metodou je
přečíst množinu schopností procesu a potvrdit, že `CAP_NET_ADMIN` chybí a `/dev/net/tun` není, místo
aby se věřilo nasazovacímu souboru. Zadruhé, **cena propustnosti** — nižší strop a vyšší CPU na paket
zásobníku v uživatelském prostoru se čtou z vlastních čítačů běhu přes celý proces. Skutečný strop
propustnosti, CPU na paket a režie proti základní lince WireGuardu v jádře jsou *odloženy* — dosud
nezaznamenány pod zátěží.

## Související práce a reference

- *gVisor netstack* — implementace TCP/IP v uživatelském prostoru, na níž se vzor běžně staví.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), jehož protokol běží stejně dobře v
  enginu v uživatelském prostoru.
- Tailscale — režim *userspace networking*, nasazovací tvar, na nějž tento návrh ve slugu spoléhá; a
  jeho model schvalování cest subnet routerů a exit uzlů.

Viz také [WireGuard](@/academy/glossary/co-je-wireguard.md), tunel, který netstack nese;
[overlay / tailnet](@/academy/glossary/prekryvova-sit.md), do nějž se připojí; a
[směrování](@/academy/glossary/smerovani.md), které rozhoduje, kam vytočené spojení jde.
{% endraw %}
