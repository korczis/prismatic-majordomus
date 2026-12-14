+++
title = "TURN"
description = "Traversal Using Relays around NAT: protokol, jímž si stroj pronajme veřejnou adresu relé na serveru, který za něj bude přeposílat provoz, když žádnou přímou cestu nelze otevřít — univerzální záloha, kterou symetrický NAT neporazí, a standard, jejž DERP pro dohlížený overlay zobecňuje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/turn/"
source_digest = "75e680b2e26fc59305f1fab8073b000024fc41439d54a812c8b5ef06eaa76be8"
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

## Proč je relé někdy jediná cesta

[Proražení díry](@/academy/glossary/probijeni-der.md) otevírá přímou cestu tím, že oba peeři pošlou
najednou ven, takže filtrování každého NAT vpustí pakety toho druhého. Funguje to, když je chování
mapování NAT předvídatelné. Nefunguje to proti **symetrickému** NAT, který přiděluje *jiný* vnější
port pro každý odlišný cíl: port, který se peer dozví z STUN dotazu, není portem, jejž ten NAT
použije směrem k peeru, takže není kam prorazit. Sedí-li oba konce za symetrickými NAT, klesá
pravděpodobnost uhodnutí správné dvojice portů k nule. Relé problém zcela obejde. Oba peeři otevřou
obyčejnou odchozí session k serveru, který *má* veřejnou adresu; server obě session sešije. Žádný
peer nikdy nemusí přijmout nevyžádaný příchozí paket, což je ta jediná věc, kterou filtrování NAT
spolehlivě blokuje.

## Mechanismus, krok za krokem

TURN běží přes UDP, TCP nebo TLS a rozšiřuje rámcování zpráv STUN o metody specifické pro relé.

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

**Řešený příklad (ilustrační).** Domácí server za symetrickým NAT nelze dosáhnout přímo. Autentizuje
se k TURN serveru `203.0.113.40:3478` a pošle `Allocate`. Server mu pronajme adresu relé přenosu
`203.0.113.40:49302` a vrátí ji. Server tuto adresu ohlásí jako kandidáta. Edge slug, kterému bylo
řečeno dosáhnout `203.0.113.40:49302`, tam pošle svůj přeposlaný požadavek; relé, jež drží oprávnění
pro adresu slugu, jej přepošle dolů po session serveru. Odpověď se vrátí stejnou cestou. Obě nohy
jsou:

> edge → `203.0.113.40:49302` (relé) → server, a odpověď zpět touž cestou.

Relé nikdy nevidí aplikační data v čitelné podobě — na dohlíženém overlayi je náklad už šifrovaný
WireGuardem — jen přeposílá neprůhledné bajty mezi dvěma adresami, jež mu byly určeny propojit.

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


## Jak se to rozpoznává a analyzuje

Vlastní diagnostika uzlu pojmenuje použitou cestu: vybraný kandidát typu `relay` znamená, že provoz
jde přes TURN/DERP, kde by kandidát `host` nebo `srflx` (server-reflexní) znamenal přímou cestu. U
dohlíženého systému je užitečná analýza o *ověření a ceně*, ne o útoku. Záleží na dvou otázkách.
Zaprvé, **je cesta přes relé zdravá a nutná** — cesta, která tiše spadla na relé, ačkoli přímá cesta
měla být možná, je latenční regrese hodná sondy, a proto se dosažitelnost potvrzuje skutečnými
negativními sondami, ne předpokladem. Zadruhé, **co relé stojí** — každý přeposlaný bajt má skok
navíc, takže cesta přes relé nese vyšší z obou latenčních kotev článku (asi 95 ms na okružní cestu
proti asi 61 ms přímo). Čtení typu kandidáta zpět z diagnostiky uzlu je způsob, jak operátor ví,
která kotva platí. To je měření vlastního overlaye, ne útočný postup.

## Role v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
může domácí server (*proton*) sedět za NAT, který porazí přímou cestu. TURN — ve své dohlížené
podobě [DERP](@/academy/glossary/derp-rele.md) — je to, co návrh činí robustním, ne jen best-effort:
vždy existuje *nějaká* cesta, takže nepřátelský NAT zhorší latenci, ale nikdy ne konektivitu. Relé je
také místo, kde návrh musí být upřímný o [jediných bodech selhání](@/academy/glossary/jediny-bod-selhani.md)
a [přepnutí](@/academy/glossary/kontrola-zdravi-a-prepnuti.md): relé, které je dole, vezme s sebou cestu
přes relé, takže overlay drží více než jedno relé a volič preferuje nejbližší zdravé. Prioritně řazený
výběr mezi přímými a relé kandidáty je strukturálně volba nejkratší cesty, prozkoumatelná v
algoglyphově [porovnání Dijkstry a A*](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## Vyzkoušejte to naživo

Overlay a jeho relé koordinuje řídicí rovina Majordomu, dostupná jako nástroje i jako HTTP. Nástroje
MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na [registru schopností](@/docs/api-capabilities.md);
strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json); a běžící doručení je na [/ui/](/ui/).

## Související práce a reference

- RFC 8656 — *Traversal Using Relays around NAT (TURN)* (nahrazuje RFC 5766).
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, které volí mezi přímými a relé
  kandidáty.
- RFC 5389 / RFC 8489 — *Session Traversal Utilities for NAT (STUN)*, jehož rámcování TURN rozšiřuje.

Viz také [STUN](@/academy/glossary/co-je-stun.md), které adresu jen ohlásí; [proražení díry](@/academy/glossary/probijeni-der.md),
pro které je TURN zálohou; [DERP](@/academy/glossary/derp-rele.md), relé dohlíženého overlaye; a
[průchod NAT](@/academy/glossary/pruchod-nat.md), celou proceduru, kterou relé dokončí.
{% endraw %}
