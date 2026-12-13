+++
title = "Probíjení děr v NAT"
description = "Koordinovaný trik, kterým dva peeri za NAT otevřou přímou cestu: každý pošle ve stejný okamžik odchozí paket k druhému, takže oba routery vytvoří mapování a oba proudy se setkají uprostřed — proč je potřeba koordinátor a proč některé kombinace NAT trik znemožní."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/hole-punching/"
source_digest = "b6c2a181a0c8fbf793e7aff876364ad594468e83dd44cc586e3e2258864a06a8"
tags = ["probíjení-děr", "NAT", "koordinátor", "současné-otevření", "průchod"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/co-je-stun/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/derp-rele/"]
[extra.translations]
en = "academy/glossary/hole-punching/"
+++
{% raw %}
## Perex

**Probíjení děr** (hole punching) je koordinovaný manévr, kterým dva stroje, každý za vlastním
překladem síťových adres, otevřou *přímou* cestu k sobě navzájem, přestože ani jeden nedokáže
přijmout nevyžádané příchozí spojení. Myšlenka je neintuitivní: místo aby jedna strana druhou
„vytočila“, posílají obě strany odchozí provoz ve stejný okamžik, každý router otevře mapování pro
provoz, o němž věří, že jej sám inicioval, a oba proudy se setkají uprostřed. Je to krok, který dává
edge návrhu jeho přímou cestu datového plánu k domácímu serveru — pokud to zúčastněné sítě dovolí.

## Proč se nikdo nemůže jen tak připojit

NAT si drží stav jen pro spojení, která zahájí vnitřní host. Když stroj za routerem pošle paket ven,
router přepíše zdroj na svou vlastní veřejnou adresu a port a mapování si zapamatuje, aby mohl
odpověď přepsat zpět. Pro nevyžádaný příchozí paket žádný záznam neexistuje, takže spojení otevřené
zvenčí dorazí na router a nemá kam pokračovat — je zahozeno. Ta asymetrie je celý problém:
*odchozí provoz vytváří dosažitelnost, příchozí žádnou nenajde.* Dva peeri, každý za takovým
routerem, se proto nemohou spojit tak, že jeden druhého „zavolá“ — na žádné straně není stálé dveře,
kam by hovor dorazil. Celý mechanismus je v [průchodu NAT](@/academy/glossary/pruchod-nat.md).

## Současné otevření, krok za krokem

Probíjení děr tuto asymetrii obrací v nástroj. Závisí na dvou předem ustavených faktech: každý peer
už pomocí dotazu [STUN](@/academy/glossary/co-je-stun.md) zjistil veřejnou adresu a port, který mu
jeho NAT přidělil (svůj *reflexivní* koncový bod), a **koordinátor**, na nějž dosáhnou oba peeri —
oba k němu otevřeli spojení odchozím směrem, což každý NAT povoluje — má reflexivní koncové body obou
a umí předat startovní signál.

1. **Výměna kandidátů.** Peer A a Peer B oznámí koordinátorovi své reflexivní koncové body.
   Koordinátor předá bod A peerovi B a bod B peerovi A.
2. **Vyslat odchozí ve stejný okamžik.** Na signál koordinátora pošle A paket na reflexivní bod B a
   B paket na reflexivní bod A. Každý router, který vidí paket odcházet k onomu cíli, otevře
   mapování — přesně jako by hovor zahájil jeho vlastní host.
3. **Proudy se zkříží.** Paket od A dorazí na router B *poté*, co router B své mapování otevřel (a
   naopak), takže je doručen, nikoli zahozen. Ani jeden peer „nepřijal příchozí spojení“; oba
   zahájili odchozí a obě zahájení se setkala.

Protože oba odesílané pakety závodí s oběma vytvářenými mapováními, je postup ze své podstaty citlivý
na časování a *opakuje se*: první pakety často dorazí o chlup příliš brzy a jsou zahozeny, a peeri
posílají dál, dokud paket nedopadne až po vzniku vzdáleného mapování. Ukázka s ilustrativními
koncovými body: NAT peera A prezentuje `203.0.113.7:51820`, NAT peera B prezentuje
`198.51.100.4:51820`. A posílá na `198.51.100.4:51820` a otevírá mapování A; B posílá na
`203.0.113.7:51820` a otevírá mapování B; během několika okružních dob dorazí paket od každého až
po tom, co je živé mapování druhého, a cesta drží. Čísla jsou ilustrativní — podstatná je sekvence,
ne adresy.

## Chování mapování a filtrování

Zda trik zabere, rozhodují dvě nezávislá chování každého NAT, a jejich zaměňování je obvyklý zdroj
mylného tvrzení, že „UDP se dá vždy probít“.

- **Mapování** — jak router volí vnější port pro odchozí tok. Při *mapování nezávislém na koncovém
  bodu* dostane tentýž vnitřní host:port *stejný* vnější port bez ohledu na to, kam posílá. To je
  přesně to, co probíjení potřebuje: port, který zjistil STUN, je port, na nějž peer musí dosáhnout.
  Při *mapování závislém na adrese či portu* (**symetrický NAT**) volí router pro každý cíl *nový*
  vnější port, takže port, který byl peerovi sdělen, už neodpovídá tomu, na nějž musí posílat, a
  předpoklad z kroku 2 padá.
- **Filtrování** — které příchozí pakety router pro otevřené mapování vpustí. Filtrování nezávislé na
  koncovém bodu vpustí libovolný zdroj; filtrování závislé na adrese/portu vpustí jen přesně toho
  peera, k němuž bylo mapování otevřeno. Přísnější filtrování zužuje, co se počítá jako úspěšné
  zkřížení.

Carrier-grade NAT (mnoho účastníků za jednou sdílenou veřejnou adresou) a záměrně restriktivní
firewally přidávají další režimy selhání — sdílené fondy portů, krátké životnosti mapování,
blokované UDP. Poctivé shrnutí je analytické: mapování nezávislé na koncovém bodu na obou stranách
se probije čistě; symetrické mapování na kterékoli straně zpravidla ne, a systém musí mít odpověď,
která není „mělo to fungovat“.

## Když to nejde — relé

Pro kombinace NAT, které probíjení znemožní, overlay neselže — přepošle (stále šifrovaný) provoz přes
relé, na nějž dosáhnou oba peeri. V tomto návrhu je relé [DERP](@/academy/glossary/derp-rele.md) a je
to **rovnocenná, podporovaná cesta**, ne zhoršená. Server je dosažitelný dvěma cestami — přímou, když
to sítě dovolí, a přes relé, když ne — a systém je správný na obou. Vydávat přímou cestu za normu a
relé za výjimku je právě ta zkratka, kterou článek odmítá.

## Diagram

<pre class="mermaid">
flowchart TB
  Co["Koordinátor&lt;br/&gt;(dosažitelný oběma, mimo pásmo)"]
  subgraph NA["NAT A"]
    A["Peer A"]
  end
  subgraph NB["NAT B"]
    B["Peer B"]
  end
  R(("Relé DERP&lt;br/&gt;(záloha, dosažitelná oběma)"))
  Co --&gt;|"1 · reflexivní bod B"| A
  Co --&gt;|"1 · reflexivní bod A"| B
  A --&gt;|"2 · odchozí → otevře mapování A"| NB
  B --&gt;|"2 · odchozí → otevře mapování B"| NA
  A &lt;--&gt;|"3 · přímá cesta drží (mapování nezávislé na bodu)"| B
  A -.-&gt;|"3' · symetrický NAT → přes relé"| R
  R -.-&gt; B
</pre>


## Jeho role v edge návrhu

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
jsou vystavený slug a skrytý server (*proton*) dva uzly overlaye, které se musí navzájem dosáhnout
přes internet. Probíjení děr dává jejich spoji **přímou cestu datového plánu**, když to domácí NAT
dovolí: žádný přeskok přes relé, nižší latence, o jednu stranu na cestě méně. Zařizuje jej řídicí
plán overlaye (představení) a nese jej jeho datový plán (šifrované pakety). Když domácí síť přímou
cestu zakáže, týž řídicí plán místo toho zařídí relé — proto článek kreslí obě a neměří ani jednu
jako „tu“ cestu.

## Jak se to rozpozná a analyzuje

Probíjení děr je pozorovatelné, což je to, co jej činí auditovatelným, nikoli magickým. Vlastní
diagnostika spoje uzlu hlásí pro každého peera, zda je zvolená cesta **přímá** (mapování bylo
probito), nebo **přes relé**, a přes které relé. Pro dohlížený systém je užitečná analýza defenzivní:
*efektivní* dosažitelnost mezi uzly se ověřuje skutečnými negativními sondami — pokusem o cestu, již
by politika měla zakázat, a potvrzením, že selže — nikoli odvozením z toho, že dva uzly sdílejí
overlay. Rozhodnout, která zkřížení jsou vůbec možná, je otázka dosažitelnosti nad grafem kandidátů;
tentýž tvar úlohy zkoumá algoglyph interaktivně v
[prohledávání dosažitelnosti](https://korczis.github.io/algoglyph/#/p/depth-first-search) a v
[porovnání hledání cest](https://korczis.github.io/algoglyph/#/p/pathfinding-compare), kde se mezi
kandidáty vybírá nejlepší cesta podle ceny. Smyslem je po celou dobu *vědět a prokázat*, které cesty
existují — porozumění a ověření, nikdy postup pro vynucení cesty, kterou politika odpírá.

## Vyzkoušejte to naživo

Stav přímo/přes relé pro každého peera i ACL, který jej řídí, jsou k nahlédnutí přes běžící rozhraní
Majordomu: [MCP rozhraní](@/docs/mcp.md) pro připojeného klienta, [registr schopností](@/docs/api-capabilities.md)
a jeho [dokument OpenAPI](/openapi.json) pro JSON API a pohled delivery na [/ui/](/ui/).

## Související práce a odkazy

- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — kanonický popis UDP hole punchingu.
- RFC 5128 — *State of Peer-to-Peer (P2P) Communication across NATs*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, který probíjení plánuje mezi
  prioritizovanými kandidáty.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, který pojmenovává výše uvedená chování
  mapování a filtrování.
- Tailscale, *How NAT traversal works* (2020).

Viz také [průchod NAT](@/academy/glossary/pruchod-nat.md) pro okolní postup,
[STUN](@/academy/glossary/co-je-stun.md), jak každý peer zjistí svůj reflexivní bod,
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md), jak se probíjení plánuje, a
[DERP](@/academy/glossary/derp-rele.md) pro cestu zvolenou, když probití není možné.
{% endraw %}
