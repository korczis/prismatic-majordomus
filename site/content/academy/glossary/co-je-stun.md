+++
title = "STUN"
description = "Session Traversal Utilities for NAT: dotaz, který stroj pošle pomocníkovi na veřejném internetu, aby zjistil veřejnou adresu a port, jež mu přidělil vlastní NAT — první fakt, který každý průchod potřebuje — a jak si stroj z odpovědí odvodí chování mapování a filtrování svého NAT, udrží mapování naživu a dosáhne STUN serveru i přes blokované UDP."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/stun/"
source_digest = "72e2b34838256a27559f7538bfcd59f3a102fc92c94a31739ef26bcd28aaaa7a"
tags = ["STUN", "NAT", "reflexní-adresa", "průchod", "RFC-5389", "RFC-5780", "keepalive", "STUN-přes-TLS"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/probijeni-der/"]
[extra.translations]
en = "academy/glossary/stun/"
+++
{% raw %}
## Perex

**STUN** (Session Traversal Utilities for NAT) je malý dotaz, který stroj pošle pomocníkovi na
veřejném internetu, aby zjistil veřejnou adresu a port, jež jeho vlastní překladač síťových adres
přidělil danému lokálnímu socketu. Stroj za NAT tento fakt nemůže zjistit introspekcí — mapování
existuje jen uvnitř routeru — takže STUN je *první tah* každého průchodu: bez reflexní adresy nemá
peer co nabídnout koordinátorovi a žádnou přímou cestu nelze ani navrhnout. V návrhu edge je to
to, co domácímu serveru i vystavenému slugu umožní popsat se overlayové koordinaci dřív, než
proteče jediný paket skutečného provozu. Kromě onoho jediného dotazu je STUN také malý *rámec* —
znovu použitý TURNem i kontrolami spojení [ICE](@/academy/glossary/ice-sestaveni-spojeni.md) — který
stroj může řídit, aby si odvodil chování svého NAT, udržel mapování naživu a přežil firewall, jenž
blokuje obyčejné UDP.

## Jak to funguje — co o sobě stroj nemůže vědět

Stroj za NAT má nakonfigurovanou privátní adresu — `10.x`, `172.16–31.x` nebo `192.168.x`, adresy,
které nejsou na veřejném internetu směrovatelné. Když pošle paket ven, router přepíše zdrojovou
dvojici `adresa:port` na jednu ze své veřejné adresy a překlad si zapamatuje, aby jej u odpovědi
obrátil. Zásadní asymetrie je, že **stroji se nikdy neoznámí veřejná dvojice `adresa:port`, kterou
router zvolil.** Zevnitř socket stále hlásí privátní dvojici; veřejné mapování je fakt, který drží
jen middlebox. Peer, který chce být dosažitelný, tak čelí problému zavedení: musí ohlásit
dosažitelnou adresu, kterou nemá jak pozorovat. STUN to řeší přesně. Stroj se zeptá serveru, který
přeloženou zdrojovou adresu *vidí* — protože dotaz k němu dorazil z veřejného internetu — a server
jednoduše ohlásí, co viděl. Tato ohlášená dvojice je **server-reflexní adresa** stroje.

## Mechanismus, krok za krokem

STUN je drobný protokol dotaz/odpověď, obvykle přes UDP, který může běžet i přes TCP nebo TLS.

1. **Binding request.** Stroj pošle STUN *Binding request* právě z toho socketu, jehož mapování
   chce zjistit. Na tom záleží: mapování NAT jsou per-flow, takže reflexní adresa platí jen pro
   socket, který dotaz odeslal.
2. **Transaction id.** Dotaz nese 96bitové náhodné transaction id. Odpověď jej zopakuje, takže
   stroj přiřadí odpověď k dotazu, který vydal, a odmítne nevyžádaný nebo podvržený datagram, jenž
   očekávané id nenese.
3. **XOR-MAPPED-ADDRESS.** Server ohlásí pozorovaný zdroj v atributu `XOR-MAPPED-ADDRESS`. Adresa a
   port se neposílají v čitelné podobě: jsou XORovány s pevným *magic cookie* protokolu
   (`0x2112A442`) a u IPv6 i s transaction id. Důvod je praktický, ne kryptografický — některé
   middleboxy „pomáhají“ tím, že přepíšou jakýkoli obsah, který vypadá jako IP adresa, a XORování
   hodnoty zabrání tomu, aby ji naivní přepisovač za letu poškodil. Stroj atribut odXORuje a
   dvojici získá.
4. **Transport.** Obyčejný STUN přes UDP ke zjištění reflexní adresy stačí; STUN přes TLS se
   používá tam, kde sám dotaz musí být důvěrný nebo autentizovaný, nebo kde je UDP blokováno.

## Čtení chování NAT

Jeden Binding request dá jednu reflexní adresu. Vydáním *více* dotazů — na různé adresy a různé
porty serverů — a porovnáním odpovědí si stroj odvodí, jak jeho NAT funguje, slovníkem, který
definuje RFC 5780:

- **Chování mapování** — používá router stejnou vnější dvojici `adresa:port` pro pakety, které
  stroj posílá z jednoho lokálního socketu na *různé* cíle (*mapování nezávislé na koncovém bodu*),
  nebo přiděluje nový vnější port na každý cíl (*mapování závislé na adrese a portu*)? Hlásí-li dva
  STUN servery *stejný* reflexní port, je mapování nezávislé na koncovém bodu a přímá cesta je
  pravděpodobná. Hlásí-li *různé* porty, je NAT **symetrický** a port, který by peer musel
  dosáhnout, není portem, jejž odhalil kterýkoli jediný STUN dotaz. Symetrické mapování je
  klasickým důvodem, proč naivní přímou cestu vůbec nelze otevřít.
- **Chování filtrování** — jakmile mapování existuje, které příchozí zdroje je ochoten přijmout?
  *Filtrování nezávislé na koncovém bodu* přijme kohokoli; *filtrování závislé na adrese* a *na
  adrese a portu* přijmou jen zdroje, kterým už stroj odeslal. Filtrování je to, co musí
  proražení díry splnit, a proto oba peeri posílají nejdřív ven.

Toto odvození je pozorování, ne manipulace: stroj měří své vlastní prostředí, aby procedura
sestavení spojení zvolila realistickou cestu.

## Varianty a pokročilé techniky

Jediný Binding request je viditelným vrcholkem malého, znovupoužitelného protokolu. V praxi na něm
záleží čtyři rozšíření.

**STUN jako rámec (RFC 5389 / RFC 8489).** Metoda *Binding* je jen jednou metodou STUN; formát zprávy
— 20bajtová hlavička (typ, délka, magic cookie, transaction id) následovaná atributy typu
type-length-value — sdílí TURN (`Allocate`, `Refresh`) i kontroly spojení ICE, jež jsou samy Binding
requesty posílané *po dvojici kandidátů*. Kde musí být odpovědi důvěřováno, nese STUN pověření:
**krátkodobý** mechanismus (heslo na relaci) nebo **dlouhodobý** mechanismus (realm a nonce), s
atributem `MESSAGE-INTEGRITY` nesoucím HMAC-SHA1 přes zprávu a volitelným `FINGERPRINT` (CRC-32), aby
příjemce rozlišil STUN paket multiplexovaný na témž portu jako skutečná média. Kontroly spojení ICE
stojí přesně na tomto atributu integrity — proto reflexní adresa zjištěná anonymním Bindingem stačí
k *objevení* kandidáta, ale ne k *autentizaci* kontroly.

**Objevování chování NAT (RFC 5780).** Obyčejný Binding odhalí jedno mapování; objevování chování
přidává atributy potřebné k záměrnému sondování NAT. Server ohlásí druhou adresu a port v
`OTHER-ADDRESS` a klient může — v rámci politiky — požádat přes `CHANGE-REQUEST`, aby odpověď přišla
z jiné adresy či portu, a čtením `MAPPED-ADDRESS`/`RESPONSE-ORIGIN` klasifikovat mapování a filtrování
zvlášť. To je formální postup za metodou „vydej víc dotazů a porovnej“ výše; nahradil klasický test
kužel/symetrický z RFC 3489.

**Udržovací pakety (keepalives).** Mapování NAT je měkký stav a při nečinnosti vyprší — mapování UDP
často už po ~30 sekundách. Spojení, které musí zůstat dosažitelné, proto posílá periodické
**STUN Binding indication** (typ dotazu bez očekávané odpovědi) jako keepalive; ICE doporučuje zhruba
15sekundový interval. Keepalive nedělá nic než obnovuje časovač mapování v routeru a jeho absence je
běžná, tichá příčina cesty, která „fungovala a pak přestala“.

**STUN přes TLS, TCP a port 443.** Když restriktivní firewall blokuje UDP nebo zahazuje provoz na
výchozí STUN port `3478`, může stroj provozovat STUN (a TURN) přes TCP a přes **TLS na portu 443**,
kde je pro portový filtr k nerozeznání od běžného HTTPS. To je transport poslední záchrany, který
udrží průchod funkční z nepřátelských sítí; vyměňuje lehkost UDP dotazu za dosažitelnost a relé
dosažené touto cestou je pomalejší, ale spojí.

## Řešený příklad

Socket stroje je navázán na privátní dvojici `192.168.1.20:51012`. Pošle Binding request na STUN
server `203.0.113.9:3478`. Router cestou ven přepíše zdroj na `198.51.100.7:40231`. Server tento
zdroj vidí, XORuje jej s magic cookie a vrátí. Stroj atribut odXORuje a zjistí:

> server-reflexní adresa = `198.51.100.7:40231`

K roztřídění NAT pošle stroj druhý Binding request na *jiný* server, `192.0.2.50:3478`. Vrátí-li
odpověď opět port `40231`, je mapování nezávislé na koncovém bodu a přímá cesta je pravděpodobná.
Vrátí-li řekněme `40298`, je NAT symetrický: port, který peer musí dosáhnout, závisí na cíli a žádný
jediný dotaz jej neodhalil. Stroj teď má kandidáta, kterého by svět v principu mohl dosáhnout — za
předpokladu, že filtrování vrácený provoz vpustí — a změřené očekávání, zda se přímá cesta otevře.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph HOST["Domácí stroj — za NAT"]
    H["socket stroje&lt;br/&gt;192.168.1.20:51012"]
  end
  subgraph NET["Veřejný internet"]
    S["STUN server&lt;br/&gt;203.0.113.9:3478"]
    CO["Koordinátor / ICE&lt;br/&gt;(sbírá kandidáty)"]
  end
  H --&gt;|"1 · Binding request (z mapovaného socketu)"| S
  S --&gt;|"2 · XOR-MAPPED-ADDRESS = 198.51.100.7:40231"| H
  H --&gt;|"3 · nabídne server-reflexního kandidáta"| CO
</pre>


## Místo v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
nemá ani domácí server (*homeserver*), ani vystavený slug stálou veřejnou adresu, kterou by ten druhý
vytočil. STUN je první fakt, jímž každý uzel přispěje overlayové koordinaci: je to způsob, jak uzel
objeví server-reflexního kandidáta, kterého může ohlásit. Vše ostatní v
[průchodu NAT](@/academy/glossary/pruchod-nat.md) — [proražení díry](@/academy/glossary/probijeni-der.md)
k otevření mapování, [ICE](@/academy/glossary/ice-sestaveni-spojeni.md) k výběru mezi kandidáty —
závisí na tom, že toto jediné měření bylo provedeno nejdřív. STUN o cestě nerozhoduje; dodává
surovinu, z níž se cesta volí.

## Jak se to rozpoznává a analyzuje

Vlastní diagnostika uzlu ukazuje, co STUN zjistil: aktuálně používanou reflexní adresu, odvozenou
třídu mapování a filtrování a — jakmile je spojení navázáno — kterého kandidáta procedura vybrala a
zda je přímý, nebo přes relé. U dohlíženého systému je užitečná analýza obranná a je o *ověření*:
efektivní dosažitelnost mezi uzly se potvrzuje skutečnými negativními sondami — pokusem o cestu,
kterou by politika měla zakázat, a záznamem, že selže — spíš než předpokladem z toho, že dva uzly
sdílejí overlay. To je porozumění a důkaz, ne útočný postup.

Prioritně řazené hledání kandidátů, které [ICE](@/academy/glossary/ice-sestaveni-spojeni.md) nad
těmito reflexními a relé kandidáty provádí, je strukturálně výběr nejlepší-první / nejkratší cesty:
každá dvojice kandidátů nese prioritu a ponechá se první dvojice, která uspěje v pořadí priority.
Stejný tvar výpočtu lze interaktivně prozkoumat v algoglyphově
[porovnání Dijkstry a A*](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) v
[grafovém workbenchi](https://korczis.github.io/algoglyph/#/graph), kde se prioritně řazené hledání
ustálí na nejlepší dostupné cestě malým grafem.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako
nástroje i jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Tvrzení výše jsou měřitelná metodou, ne jen prohlášená. Vydejte z jednoho socketu *N* Binding requestů
na *různé* STUN servery a zaznamenejte, zda je reflexní port stabilní — stabilní port dokazuje
mapování nezávislé na koncovém bodu, měnící se dokazuje symetrické — čímž vznikne **měření třídy NAT**
pro uzel. Změřte okružní dobu každého Bindingu jako **RTT STUN** a proměřte interval keepalive, abyste
našli **životnost mapování**, při níž dříve otevřená cesta začne selhávat. Čtenář, který chce
konkrétní čísla pro toto nasazení, ať onu sondu projede; konkrétní RTT a životnosti jsou zde
*odloženy*, ne vymyšleny.

## Související práce a reference

- RFC 5389 — *Session Traversal Utilities for NAT (STUN)*.
- RFC 8489 — *Session Traversal Utilities for NAT (STUN)* (revize, která 5389 nahrazuje).
- RFC 5780 — *NAT Behavior Discovery Using STUN*.
- RFC 3489 — *STUN (klasické)*, původní klasifikační test kužel/symetrický.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, včetně doporučení ke keepalive.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*, který znovu používá formát zpráv STUN.

Viz také [průchod NAT](@/academy/glossary/pruchod-nat.md), který STUN otevírá;
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md), které kandidáty STUN spotřebuje;
[proražení díry](@/academy/glossary/probijeni-der.md), které otevírá mapování, jež STUN změřil; a
článek [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
