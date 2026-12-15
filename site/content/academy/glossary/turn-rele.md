+++
title = "TURN"
description = "Traversal Using Relays around NAT: protokol, jímž si stroj pronajme veřejnou adresu relé na serveru, který za něj bude přeposílat provoz, když žádnou přímou cestu nelze otevřít — univerzální záloha, kterou symetrický NAT neporazí, a standard, jejž DERP pro dohlížený overlay zobecňuje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/turn/"
source_digest = "e20724d5e8a6594ab2235c5eabadb28e24595faa9b94cd5902ac63b10714b6a3"
tags = ["TURN", "relé", "NAT", "průchod", "RFC-8656"]
related = ["academy/glossary/kontrola-zdravi-a-prepnuti/", "academy/glossary/jediny-bod-selhani/"]
[extra.translations]
en = "academy/glossary/turn/"
+++
{% raw %}
## Perex

**TURN** (Traversal Using Relays around NAT) je protokol, jímž si stroj *pronajme veřejnou adresu
relé* od serveru, který pak pakety přeposílá jeho jménem. Zatímco [STUN](@/academy/glossary/co-je-stun.md)
jen *ohlásí* adresu, kterou NAT přidělil — fakt k ničemu, pokud NAT vrácený provoz nevpustí — TURN
poskytne dosažitelnou adresu, u níž je zaručeno, že funguje, protože patří relé, ne stroji za NAT.
Je to **univerzální záloha** konektivity: když přímou cestu vůbec nelze otevřít, relé lze vždy, za
cenu jednoho skoku. V návrhu edge není cesta přes relé chybovým stavem, nýbrž rovnocennou cestou,
kterou overlay volí záměrně; relé dohlíženého systému je [DERP](@/academy/glossary/derp-rele.md),
které zobecňuje přesně to, co TURN standardizuje.

## Jak to funguje

TURN běží přes UDP, TCP nebo TLS a rozšiřuje rámcování zpráv [STUN](@/academy/glossary/co-je-stun.md)
o metody specifické pro relé. Životní cyklus cesty přes relé má čtyři kroky:

1. **Allocate.** Klient pošle požadavek `Allocate` (autentizovaný — TURN vždy vyžaduje přihlašovací
   údaje, protože relé je zdroj, který někdo platí). Server rezervuje **adresu relé přenosu** na
   svém veřejném rozhraní a vrátí ji. Od této chvíle se cokoli zaslaného na tuto adresu přepošle
   klientovi po jeho existující session.
2. **Oprávnění.** Ve výchozím stavu relé zahazuje příchozí pakety od peerů, za které se klient
   nezaručil. Klient nainstaluje **oprávnění** pro každou adresu peera, od něhož čeká provoz
   (`CreatePermission`), takže relé není otevřeným přeposílačem pro celý internet.
3. **Send / Data, nebo kanály.** Provoz lze nést v indikacích `Send`/`Data`, které každý datagram
   obalí adresou peera, nebo — aby se této režii na paket vyhnuli — navázat na **kanál**,
   čtyřbajtovou rukojeť, jež po dohodě zastupuje adresu peera (`ChannelBind`).
4. **Refresh.** Alokace má životnost a zahodí se, přestane-li ji klient obnovovat, takže spadlý
   klient nedrží port relé navěky.

Relé nikdy nevidí aplikační data v čitelné podobě — na dohlíženém overlayi je náklad už šifrovaný
WireGuardem — jen přeposílá neprůhledné bajty mezi dvěma adresami, jež mu byly určeny propojit.

## Alokace, channel-bind, relé přes TLS a proč je to univerzální záloha

Toto je látka, která TURN vynáší na samostatnou stránku, místo jediné řádky u hesla STUN.

**Proč je relé někdy jediná cesta.** [Proražení díry](@/academy/glossary/probijeni-der.md) otevírá
přímou cestu tím, že oba peeři pošlou najednou ven, takže filtrování každého NAT vpustí pakety toho
druhého. Funguje to, když je chování mapování NAT předvídatelné. Nefunguje to proti **symetrickému**
NAT, který přiděluje *jiný* vnější port pro každý odlišný cíl: port, který se peer dozví z STUN
dotazu, není portem, jejž ten NAT použije směrem k peeru, takže není kam prorazit. Sedí-li oba konce
za symetrickými NAT, klesá pravděpodobnost uhodnutí správné dvojice portů k nule. Relé problém zcela
obejde — oba peeři otevřou obyčejnou *odchozí* session k serveru, který už má veřejnou adresu, a
server obě session sešije. Žádný peer nikdy nepřijme nevyžádaný příchozí paket, což je ta jediná věc,
kterou filtrování NAT spolehlivě blokuje. Proto je TURN *univerzální* zálohou: neexistuje topologie
NAT, kterou by neprošla, protože od NAT nežádá nic víc než odchozí tok.

**Oprávnění a channel-bind jsou řízení ceny.** Krok `CreatePermission` brání tomu, aby se relé stalo
otevřeným přeposílačem; `ChannelBind` vymění adresovou hlavičku na datagram (36 bajtů rámcování STUN)
za čtyřbajtové číslo kanálu, což se počítá, nese-li cesta mnoho malých paketů. Obojí je o tom udržet
sdílené relé levné a účtovatelné, ne o dosažitelnosti.

**TURN přes TLS na 443 projde restriktivními firewally.** Firemní či zajatá síť často blokuje odchozí
UDP a všechny porty kromě 80 a 443. TURN umí vést řízení i data přes TLS na TCP 443, kde je provoz
nerozlišitelný od obyčejné HTTPS session a téměř vždy povolený. Proto relé dosáhne na hosty, na které
ani proražení díry přes UDP nedosáhne: jede po tom jediném egressu, který každá síť nechává otevřený.
Relé [DERP](@/academy/glossary/derp-rele.md) dohlíženého overlaye sleduje tutéž myšlenku — mluví
HTTPS, aby přežilo nepřátelské middleboxy.

**Relé versus přímá cesta je otázka ceny, ne správnosti.** Cesta přes relé je vždy správná; je jen
dražší, protože každý bajt má skok navíc přes relé. V návrhu edge volič preferuje přímou cestu, když
existuje, a jinak spadne na relé, takže nepřátelský NAT zhorší latenci, ale nikdy ne konektivitu. Obě
kotvy, které článek modeluje, jsou asi **61 ms** na okružní cestu přímo a asi **95 ms** přes relé —
rozdíl, s nímž je třeba počítat, ne důvod relé se vyhýbat.

## Řešený příklad

Domácí server za symetrickým NAT nelze dosáhnout přímo. Autentizuje se k TURN serveru
`203.0.113.40:3478` a pošle `Allocate`. Server mu pronajme adresu relé přenosu `203.0.113.40:49302`
a vrátí ji. Server tuto adresu ohlásí jako kandidáta. Edge slug, kterému bylo řečeno dosáhnout
`203.0.113.40:49302`, tam pošle svůj přeposlaný požadavek; relé, jež drží oprávnění pro adresu slugu,
jej přepošle dolů po session serveru. Odpověď se vrátí stejnou cestou. Obě nohy jsou:

> edge → `203.0.113.40:49302` (relé) → server, a odpověď zpět touž cestou.

Kdyby firewall před serverem blokoval i odchozí UDP, server by provedl svůj `Allocate` a veškerý
následný provoz přes **TLS na TCP 443** a nic výše by se nezměnilo kromě transportu pod tím. Relé i
tak přeposílá jen neprůhledné bajty šifrované WireGuardem.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph HOME["Domácí server — za symetrickým NAT"]
    O["server&lt;br/&gt;bez dosažitelné adresy"]
  end
  subgraph NET["Veřejný internet"]
    T["TURN / DERP relé&lt;br/&gt;203.0.113.40:49302"]
  end
  subgraph EDGE["PaaS edge"]
    E["vystavený slug"]
  end
  O --&gt;|"1 · Allocate (autentizovaně)"| T
  T --&gt;|"2 · adresa relé 203.0.113.40:49302"| O
  E --&gt;|"3 · přepošli na adresu relé"| T
  T --&gt;|"4 · přepošli dolů po session serveru"| O
</pre>

<p class="fig-cap text-sm text-body-subtle">Cesta přes relé: server si na relé pronajme adresu a
ohlásí ji; edge na tu adresu dosáhne a relé obě odchozí session přemostí. Žádný konec nepřijme
nevyžádaný příchozí paket.</p>

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
může domácí server (*homeserver*) sedět za NAT, který porazí přímou cestu. TURN — ve své dohlížené
podobě [DERP](@/academy/glossary/derp-rele.md) — je to, co návrh činí robustním, ne jen best-effort:
vždy existuje *nějaká* cesta, takže nepřátelský NAT zhorší latenci, ale nikdy ne konektivitu. Relé je
také místo, kde návrh musí být upřímný o [jediných bodech selhání](@/academy/glossary/jediny-bod-selhani.md)
a [přepnutí](@/academy/glossary/kontrola-zdravi-a-prepnuti.md): relé, které je dole, vezme s sebou cestu
přes relé, takže overlay drží více než jedno relé a volič preferuje nejbližší zdravé. Prioritně řazený
výběr mezi přímými a relé kandidáty je strukturálně volba nejkratší cesty, prozkoumatelná v
algoglyphově [porovnání Dijkstry a A*](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).
Stojí vedle [STUN](@/academy/glossary/co-je-stun.md), [proražení díry](@/academy/glossary/probijeni-der.md)
a [průchodu NAT](@/academy/glossary/pruchod-nat.md), procedury, kterou relé dokončí.

## Vyzkoušejte to naživo

Overlay a jeho relé koordinuje řídicí rovina Majordomu, dostupná jako nástroje i jako HTTP. Nástroje
MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení je na [`/ui/`](@/docs/ui.md).
Prioritně řazená volba mezi přímým a relé kandidátem je výpočet nejkratší cesty, který lze spustit a
sledovat v [algoglyphově ploše grafů](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Skutečně použitou cestu čte vlastní diagnostika uzlu: vybraný kandidát typu `relay` znamená, že
provoz jde přes TURN/DERP, kde by `host` nebo `srflx` znamenaly přímou cestu. Upřímná metoda je
potvrdit dosažitelnost skutečnými negativními sondami — tichý pád na relé, když byla možná přímá
cesta, je latenční regrese hodná odhalení — ne cestu předpokládat. Kotvy latence relé versus přímo
(≈61 ms přímo, ≈95 ms přes relé) jsou **model**, ne měření: skutečná rozdělení okružní cesty, režie
cesty přes relé pod zátěží a doba přepnutí relé jsou *odloženy* — dosud nezaznamenány.

## Související práce a reference

- RFC 8656 — *Traversal Using Relays around NAT (TURN)* (nahrazuje RFC 5766).
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, které volí mezi přímými a relé
  kandidáty.
- RFC 5389 / RFC 8489 — *Session Traversal Utilities for NAT (STUN)*, jehož rámcování TURN rozšiřuje.
- RFC 7350 — *DTLS as Transport for STUN*, a TURN přes TLS/DTLS, transport, jenž projde firewally
  blokujícími UDP.

Viz také [STUN](@/academy/glossary/co-je-stun.md), které adresu jen ohlásí; [proražení díry](@/academy/glossary/probijeni-der.md),
pro které je TURN zálohou; [DERP](@/academy/glossary/derp-rele.md), relé dohlíženého overlaye; a
[průchod NAT](@/academy/glossary/pruchod-nat.md), celou proceduru, kterou relé dokončí.
{% endraw %}
