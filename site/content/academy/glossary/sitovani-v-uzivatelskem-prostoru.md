+++
title = "Síťování v uživatelském prostoru"
description = "Provoz zásobníku TCP/IP a WireGuardu jako obyčejného procesu místo v jádře — bez zařízení TUN, bez roota, bez NET_ADMIN — což je přesně způsob, jak overlay běží uvnitř jediného neprivilegovaného PaaS slugu, a jaký kompromis v propustnosti to stojí."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/userspace-networking/"
source_digest = "130e19e14636ba16b5c7d1b8532f006e019778bcbb75c0fd5b90551fb571f7e7"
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

## Co jádro normálně dělá a proč o to slug nemůže žádat

V běžném uspořádání zavolá aplikace `connect()` a zbytek obstará jádro: nahlédne do routovací
tabulky, rozhodne, že paket patří na VPN rozhraní, předá jej zařízení TUN, z něhož jej VPN démon
přečte, zašifruje a pošle šifrovaný text ven skutečným rozhraním. Tři z těchto kroků vyžadují
oprávnění, které slug nemá: **vytvoření** zařízení TUN, **zápis** routovací tabulky, aby byl provoz
na ně nasměrován, a **navázání** nízkoúrovňových socketů. V uzamčeném kontejneru tyto operace rovnou
selžou. Návrh nemůže vyžadovat, aby platforma udělila `NET_ADMIN`, jednak protože mnohé platformy
odmítnou, jednak protože proces, který *umí* přepsat routovací tabulku hostitele, má mnohem větší
dosah škod, než by autentizovaný edge mít měl.

## Mechanismus: netstack v procesu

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

**Řešený příklad (ilustrační).** Edge slug běží jako PID 1 v kontejneru bez přidaných schopností
(`CAP_NET_ADMIN` chybí, `/dev/net/tun` není). Dorazí požadavek, který musí dosáhnout serveru na
overlayové adrese `100.64.0.12:443`. Reverzní proxy k ní nevolá `connect()`; požádá klienta v
uživatelském prostoru, aby vytočil `100.64.0.12:443`. Netstack zarámuje SYN, engine WireGuardu jej
zašifruje do UDP datagramu adresovaného na objevený koncový bod serveru `198.51.100.7:41641` a jeden
povolený socket slugu jej pošle. Pro platformu je slug normální proces dělající normální odchozí UDP
tok.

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


## Jak se to rozpoznává a analyzuje

Cestu, kterou spojení prošlo, lze přečíst z vlastní diagnostiky klienta: klient v uživatelském
prostoru hlásí svá netstacková spojení a objevené koncové body, na nichž jedou, odlišně od jakéhokoli
rozhraní v režimu jádra. Dvě věci stojí za ověření, ne za předpoklad. Zaprvé, **že slug je opravdu
neprivilegovaný** — návrh, který tiše spadl zpět k vyžadování `NET_ADMIN`, by měl větší hrozbovou
plochu, než se tvrdí, takže se nepřítomnost schopnosti kontroluje, nevěří se jí. Zadruhé, **cena
propustnosti** — zásobník v uživatelském prostoru kopíruje a zpracovává každý paket v procesu, ne v
optimalizované cestě jádra, takže má nižší strop a vyšší CPU na paket; to se čte z vlastních čítačů
běhu, neodvozuje se. Analýza je o vlastním slugu, na úrovni porozumění a měření.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je edge jediný proces na platformě, která neuděluje žádné síťové oprávnění. Síťování v uživatelském
prostoru je ten umožňující fakt: je to důvod, proč „slug je uzel tailnetu" platí, aniž by slug byl
privilegovaný. Zpřesňuje to i jedno upřímné tvrzení článku — slug je *aplikace plus její klient
overlaye v uživatelském prostoru v jednom procesu*, takže jeho spotřeba zdrojů se musí měřit přes
celý běh, což přímo souvisí se studenými starty [škálování na nulu](@/academy/glossary/skalovani-na-nulu.md)
a s tím, jak se overlay staví v [tailnetu](@/academy/glossary/prekryvova-sit.md).

## Vyzkoušejte to naživo

Klient overlaye, jejž řídicí rovina koordinuje, je dostupný přes plochy Majordomu: nástroje MCP na
[ploše MCP](@/docs/mcp.md), [registr schopností](@/docs/api-capabilities.md), [dokument OpenAPI](/openapi.json)
a běžící doručení na [/ui/](/ui/).

## Související práce a reference

- *gVisor netstack* — implementace TCP/IP v uživatelském prostoru, na níž se vzor běžně staví.
- WireGuard — *Next Generation Kernel Network Tunnel* (Donenfeld), jehož protokol běží stejně dobře v
  enginu v uživatelském prostoru.
- Tailscale — režim *userspace networking*, nasazovací tvar, na nějž tento návrh ve slugu spoléhá.

Viz také [WireGuard](@/academy/glossary/co-je-wireguard.md), tunel, který netstack nese;
[overlay / tailnet](@/academy/glossary/prekryvova-sit.md), do nějž se připojí; a
[směrování](@/academy/glossary/smerovani.md), které rozhoduje, kam vytočené spojení jde.
{% endraw %}
