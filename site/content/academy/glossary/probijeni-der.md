+++
title = "Probíjení děr v NAT"
description = "Koordinovaný trik, kterým dva peeri za NAT otevřou přímou cestu: každý pošle ve stejný okamžik odchozí paket k druhému, takže oba routery vytvoří mapování a oba proudy se setkají uprostřed — UDP versus TCP současné otevření, časování, které potřebuje, predikce portu pro symetrický NAT, a proč to některé kombinace neumožní a musí přepnout na relé."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/hole-punching/"
source_digest = "a8b1c90811ece5911c40bfd1b39ed7691e51bf6c27e335919cfbe8c0dac9de6a"
tags = ["probíjení-děr", "NAT", "koordinátor", "současné-otevření", "průchod", "TCP-probíjení", "predikce-portu"]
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
Tato stránka popisuje mechanismus současného otevření, rozdíl mezi UDP a TCP formou, časování, na
němž závod stojí, triky predikce portu pro symetrické NATy a poctivou mez: některé kombinace probít
nelze a musí použít relé.

## Jak to funguje — proč se nikdo nemůže jen tak připojit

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

## Varianty a pokročilé techniky

**UDP versus TCP současné otevření.** Probíjení přes UDP je jednoduchý případ: UDP je bezstavové,
takže mapování routeru je jen záznam přepisu zdroje a oba odchozí datagramy se musí jen zkřížit poté,
co obě mapování existují. TCP je těžší, protože spojení TCP má *handshake* a NAT (i oba jádra) se musí
shodnout na jeho stavu. **TCP současné otevření (simultaneous open)** je standardizovaný případ, kdy
oba konce pošlou naráz `SYN`; korektní stack odpoví na každý `SYN` svým `SYN-ACK` a spojení se otevře
bez naslouchající strany. Potíž je, že mnoho NAT a některé stacky zvládají současné otevření špatně —
router může očekávat, že po *odchozím* `SYN` přijde `SYN-ACK`, a příchozí `SYN` peeru zahodí.
Praktické TCP probíjení proto často přeposílá `SYN`y a spoléhá na sled událostí, ne na adresy; uspěje
řidčeji než UDP, což je jeden z důvodů, proč overlaye preferují datový plán nad UDP a TCP berou jako
záložní transport.

**Časování a synchronizace.** Protože oba odesílané pakety závodí s oběma vytvářenými mapováními, je
postup ze své podstaty citlivý na časování. Koordinátor odhadne okružní dobu každého peeru a vydá
startovní signál tak, aby odchozí pakety letěly zhruba ve stejný okamžik; první pakety často dorazí o
chlup příliš brzy — než vzdálené mapování existuje — a jsou zahozeny, takže každá strana *opakuje*,
dokud paket nedopadne až po vzniku vzdáleného mapování. Okno je malé, ale shovívavé: zpravidla stačí
pár okružních dob, a to, co věc rozpohybuje, jsou opakování, ne dokonalé sladění hodin.

**Predikce portu pro symetrický NAT.** Symetrický NAT přidělí *nový* vnější port na každý cíl, takže
port, který odhalil STUN (použitý vůči STUN serveru), není portem, který peer prezentuje (vůči druhému
peerovi). Když je přidělování *sekvenční*, může peer pozorovat dvě po sobě jdoucí mapování, odvodit
krok a predikovat příští vnější port — a předat ten predikovaný koordinátorovi, aby protějšek mířil
správně. Když je přidělování *náhodné*, dá pravděpodobnostní cestu **narozeninový paradox**: každá
strana otevře mnoho kandidátních portů a druhá rozstříkne odpovídající rozsah, takže kolize se stane
pravděpodobnou zhruba po odmocnině z prostoru portů, ne po celém. Obě techniky jsou nespolehlivé,
zmařené náhodou s vysokou entropií per spojení a berou se striktně jako poslední možnost před relé.
Jsou zde popsány, aby bylo vysvětleno, *proč* několik symetrických případů přesto spojí — ne jako
metoda k provozování proti cizí síti.

**Proč to někdy nejde.** Mapování nezávislé na koncovém bodu na obou stranách se probije čistě;
symetrické mapování na kterékoli straně zpravidla ne a symetrické na obou téměř nikdy. Carrier-grade
NAT (mnoho účastníků za jednou sdílenou veřejnou adresou), záměrně restriktivní firewally, krátké
životnosti mapování a zcela blokované UDP přidávají další režimy selhání. Poctivé shrnutí je
analytické: systém musí mít odpověď, která není „mělo to fungovat“ — a tou odpovědí je relé.

## Když to nejde — relé

Pro kombinace NAT, které probíjení znemožní, overlay neselže — přepošle (stále šifrovaný) provoz přes
relé, na nějž dosáhnou oba peeri. V tomto návrhu je relé [DERP](@/academy/glossary/derp-rele.md) a je
to **rovnocenná, podporovaná cesta**, ne zhoršená. Server je dosažitelný dvěma cestami — přímou, když
to sítě dovolí, a přes relé, když ne — a systém je správný na obou. Vydávat přímou cestu za normu a
relé za výjimku je právě ta zkratka, kterou článek odmítá.

## Řešený příklad

S ilustrativními koncovými body: NAT peera A prezentuje `203.0.113.7:51820`, NAT peera B prezentuje
`198.51.100.4:51820`. Na signál koordinátora posílá A na `198.51.100.4:51820` a otevírá mapování A;
B posílá na `203.0.113.7:51820` a otevírá mapování B. První paket A dorazí na router B dřív, než je
mapování B živé, a je zahozen; obě strany opakují a během několika okružních dob dorazí paket od
každého až po tom, co existuje mapování druhého, a cesta drží. Předpokládejme teď, že NAT A je
symetrický a přiděluje sekvenčně: vůči STUN serveru použil `51820`, takže vůči B se predikuje
`51821`. A sdělí koordinátorovi `51821`; drží-li predikce, B míří tam a probití přesto uspěje. Pokud
NAT A porty náhodně rozhodí, predikce selže, rozstřik narozeninového paradoxu je jediná zbývající
přímá možnost, a když selže i ten, peeri se ustálí na relé [DERP](@/academy/glossary/derp-rele.md).
Čísla jsou ilustrativní — podstatná je sekvence, ne adresy.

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


## Místo v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
jsou vystavený slug a skrytý server (*homeserver*) dva uzly overlaye, které se musí navzájem dosáhnout
přes internet. Probíjení děr dává jejich spoji **přímou cestu datového plánu**, když to domácí NAT
dovolí: žádný přeskok přes relé, nižší latence, o jednu stranu na cestě méně. Zařizuje jej řídicí
plán overlaye (představení) a nese jej jeho datový plán (šifrované pakety). Když domácí síť přímou
cestu zakáže, týž řídicí plán místo toho zařídí relé — proto článek kreslí obě a neměří ani jednu
jako „tu“ cestu. Reflexivní koncové body, k nimž každý peer probíjí, pocházejí ze
[STUN](@/academy/glossary/co-je-stun.md); samotné probití plánuje [ICE](@/academy/glossary/ice-sestaveni-spojeni.md).

## Jak se to rozpozná a analyzuje

Probíjení děr je pozorovatelné, což je to, co jej činí auditovatelným, nikoli magickým. Vlastní
diagnostika spoje uzlu hlásí pro každého peera, zda je zvolená cesta **přímá** (mapování bylo
probito), nebo **přes relé**, a přes které relé. Pro dohlížený systém je užitečná analýza defenzivní:
*efektivní* dosažitelnost mezi uzly se ověřuje skutečnými negativními sondami — pokusem o cestu, již
by politika měla zakázat, a potvrzením, že selže — nikoli odvozením z toho, že dva uzly sdílejí
overlay. Rozhodnout, která zkřížení jsou vůbec možná, je otázka dosažitelnosti nad grafem kandidátů;
tentýž tvar úlohy zkoumá algoglyph interaktivně v
[prohledávání dosažitelnosti](https://korczis.github.io/algoglyph/#/p/depth-first-search) a v
[porovnání hledání cest](https://korczis.github.io/algoglyph/#/p/pathfinding-compare), v
[grafovém workbenchi](https://korczis.github.io/algoglyph/#/graph), kde se mezi kandidáty vybírá
nejlepší cesta podle ceny. Smyslem je po celou dobu *vědět a prokázat*, které cesty existují —
porozumění a ověření, nikdy postup pro vynucení cesty, kterou politika odpírá.

## Vyzkoušejte to naživo

Stav přímo/přes relé pro každého peera i ACL, který jej řídí, jsou k nahlédnutí přes běžící rozhraní
Majordomu: [MCP rozhraní](@/docs/mcp.md) pro připojeného klienta, [registr schopností](@/docs/api-capabilities.md)
a jeho [dokument OpenAPI](/openapi.json) pro JSON API a pohled delivery na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Zda probíjení zabere, je měřitelné metodou, ne domněnkou. Sestavte **matici úspěšnosti přes dvojice
typů NAT** — úspěšnost přímého probití podle třídy (mapování, filtrování) na každé straně — která má
být téměř úplná pro nezávislé na koncovém bodu × nezávislé na koncovém bodu a téměř nulová pro
symetrický × symetrický. Vedle ní zaznamenejte **počet opakování do prvního zkřížení**, **dobu do
přímé cesty** a **podíl relací přinucených na relé**. Konkrétní hodnoty pro toto nasazení jsou
*odloženy*, dokud se matice nezměří přes skutečné dvojice NAT; tvrzením je metoda, ne vymyšlené
procento.

## Související práce a odkazy

- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — kanonický popis UDP i TCP hole punchingu a predikce portu.
- RFC 5128 — *State of Peer-to-Peer (P2P) Communication across NATs*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, který probíjení plánuje mezi
  prioritizovanými kandidáty.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, který pojmenovává výše uvedená chování
  mapování a filtrování.
- RFC 5382 — *NAT Behavioral Requirements for TCP*, který řídí TCP současné otevření.
- Tailscale, *How NAT traversal works* (2020).

Viz také [průchod NAT](@/academy/glossary/pruchod-nat.md) pro okolní postup,
[STUN](@/academy/glossary/co-je-stun.md), jak každý peer zjistí svůj reflexivní bod,
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md), jak se probíjení plánuje, a
[DERP](@/academy/glossary/derp-rele.md) pro cestu zvolenou, když probití není možné.
{% endraw %}
