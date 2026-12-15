+++
title = "Průchod NAT"
description = "Jak se dva stroje za překladem síťových adres navzájem dosáhnou: STUN ke zjištění vlastní veřejné adresy, proražení díry k otevření přímé cesty, ICE k jejímu výběru — a relé, když síť přímou cestu zakazuje. Se čtyřmi chováními NAT, proč symetrický NAT maří současné otevření, a triky predikce portu a narozeninového paradoxu, které to někdy zachrání."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/nat-traversal/"
source_digest = "e68478d2afa84c2bb180cda60ee4513d7af8bfa4a7895081bd75cd3dfc32ef6b"
tags = ["NAT", "STUN", "ICE", "proražení-díry", "průchod", "symetrický-NAT", "EIM", "EDM", "predikce-portu"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/derp-rele/", "academy/glossary/co-je-wireguard/", "academy/glossary/co-je-stun/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/probijeni-der/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/nat-traversal/"
+++
{% raw %}
## Perex

**Průchod NAT** je soubor technik, jimiž dva stroje, které oba sedí za překladem síťových adres,
navážou spojení, přestože ani jeden nemá veřejnou adresu, na kterou by ho vnější host mohl vytočit.
Je to problém, od kterého celý návrh okraje začíná: domácí origin je za domácím NAT, takže ho z
internetu nelze dosáhnout přímo. Tři tahy jsou [STUN](@/academy/glossary/co-je-stun.md) ke zjištění
vlastní veřejné adresy, [proražení díry](@/academy/glossary/probijeni-der.md) k otevření přímé cesty
a [ICE](@/academy/glossary/ice-sestaveni-spojeni.md) k volbě mezi cestami — a když síť přímou cestu
zakáže, relé nese (stále šifrovaný) provoz. Tato stránka popisuje mechanismus a pak tu část, která
rozhoduje, zda je přímá cesta vůbec možná: **chování zapojených NAT**, proč *symetrický* NAT maří
naivní proražení, a triky predikce, které to někdy zachrání. Vše zde je na úrovni porozumění a
ověření, nikdy jako provozní recept na vynucení cesty, kterou politika odpírá.

## Jak to funguje

Domácí nebo kancelářský router provádí **překlad síťových adres (NAT)**. Soukromá síť za ním používá
adresy neroutovatelné na veřejném internetu, takže router přepisuje zdrojovou adresu každého
odchozího paketu na svou jedinou veřejnou adresu a mapu si pamatuje, aby mohl přepsat odpověď zpět.
Mapa vznikne *jen* tehdy, když vnitřní host pošle paket ven. Pro nevyžádaný příchozí paket žádný
stálý záznam není, takže spojení otevřené z internetu nemá kam být doručeno. Proto je server doma ve
výchozím stavu nedosažitelný — a užitečně také bez veřejného útočného povrchu.

Průchod přesto zpřístupní dva spolupracující peery jeden druhému, a to ve třech tazích:

<pre class="mermaid">
flowchart TB
  subgraph A["Peer A — za NAT A"]
    a["host A"]
  end
  subgraph B["Peer B — za NAT B"]
    b["host B"]
  end
  S["Pomocník STUN&lt;br/&gt;(vidí veřejnou adresu:port)"]
  Co["Koordinátor&lt;br/&gt;(dosažitelný oběma)"]
  R(("Relé&lt;br/&gt;(záloha)"))
  a --&gt;|"1 · zjisti mou veřejnou adresu"| S
  b --&gt;|"1 · zjisti mou veřejnou adresu"| S
  a --&gt;|"2 · zaregistruj kandidáta"| Co
  b --&gt;|"2 · zaregistruj kandidáta"| Co
  a &lt;--&gt;|"3 · přímá cesta (dovolí-li NAT)"| b
  a &lt;--&gt;|"3' · cesta přes relé (nedovolí-li)"| R
  R &lt;--&gt; b
</pre>


1. **STUN — zjisti svou veřejnou adresu.** Každý peer pošle malý dotaz pomocníkovi **STUN** (Session
   Traversal Utilities for NAT), který ho vidí zvenčí a hlásí zpět veřejnou adresu a port, jež mu NAT
   přidělil. Jinak to o sobě peer nemůže vědět.
2. **Proražení díry — otevři mapu.** **Koordinátor** dosažitelný oběma peery řekne každému, ať v týž
   okamžik pošle odchozí paket proti druhému. Každý router při pohledu na odchozí provoz otevře mapu;
   oba proudy se potkají uprostřed. Ani jeden peer „nepřijal příchozí spojení“ v obvyklém smyslu — oba
   zahájili odchozí.
3. **ICE — vyber cestu, která funguje.** **Interactive Connectivity Establishment (ICE)** posbírá
   každou kandidátní cestu (lokální, reflexivní přes STUN, přes relé), zkouší je v pořadí priority a
   nechá si první, která uspěje.

## Varianty a pokročilé techniky

Zda může tah 2 uspět, rozhoduje výhradně *to, jak se oba NATy chovají*, a právě tady si téma vyslouží
pověst zrádného. Popisují ho dva slovníky — starší taxonomie kužel/symetrický a moderní dvouosý
model — a je třeba je nezaměňovat.

**Čtyři klasická chování NAT (RFC 3489).** Původní STUN RFC klasifikovalo NAT podle toho, jak nakládá
s *druhým* paketem, který host pošle z jednoho lokálního socketu:

- **Plný kužel (full-cone).** Pro vnitřní socket se přidělí jedna vnější dvojice `adresa:port` a
  použije se znovu pro každý cíl (mapování nezávislé na koncovém bodu) a smí na ni poslat *kterýkoli*
  vnější host (filtrování nezávislé na koncovém bodu). Nejsnazší případ: jakmile mapování existuje,
  dosáhne na ně kdokoli.
- **(Adresně) omezený kužel.** Tentýž vnější port se použije pro každý cíl, ale router vpustí příchozí
  pakety jen z *IP adresy*, které už host poslal.
- **Portově omezený kužel.** Jako výše, ale vpuštěný příchozí zdroj musí odpovídat *adrese i portu*,
  na které host poslal. To je běžný případ domácího routeru.
- **Symetrický NAT.** Router přidělí *nový* vnější port pro každou odlišnou cílovou dvojici
  `adresa:port` a vpustí příchozí jen z onoho přesného cíle. Vnější port, který host použil k dosažení
  STUN serveru, tedy *není* portem, který prezentuje, když pošle peerovi.

**Moderní dvouosý model (RFC 4787 / RFC 5780).** Taxonomie kuželů slučovala dvě nezávislé vlastnosti,
takže je behaviorální RFC rozdělily:

- **Chování mapování** — jak se volí vnější port. **Mapování nezávislé na koncovém bodu (EIM)** znovu
  použije jeden vnější port bez ohledu na cíl; **mapování závislé na koncovém bodu (EDM)** — závislé
  na adrese nebo na adrese a portu — přidělí nový na každý cíl. „Symetrický“ je prostě EDM plus
  nejpřísnější filtrování.
- **Chování filtrování** — které příchozí zdroje existující mapování vpustí: nezávisle na koncovém
  bodu, závisle na adrese, nebo závisle na adrese a portu.

**Proč symetrický NAT maří současné otevření.** Proražení díry stojí na nevysloveném předpokladu: že
vnější port, který peer *zjistil ze STUN*, je port, který *prezentuje druhému peerovi*. Při EIM to
platí — STUN server a peer jsou různé cíle, ale mapování je stejné. Při EDM/symetrickém to selže:
když peer pošle k adrese *druhého peera* (nový cíl), router přidělí *čerstvý, neznámý* vnější port.
Adresa, kterou koordinátor předal, je už neplatná, takže každá strana míří na port, který druhá
nikdy nepoužije, a žádný paket nedopadne na živé mapování. Součin situací to upřesní: **EIM × EIM** se
probije čistě; **EIM × symetrický** často ještě zabere, protože port strany EIM je předvídatelný a
nepředvídatelný je jen jeden; **symetrický × symetrický** zpravidla probít nelze a jde se přes relé.

**Predikce portu a narozeninový paradox.** Pro případy EDM existuje pravděpodobnostní záchrana, již
stojí za to chápat přesně, aby byly jasné její meze. Přiděluje-li symetrický NAT vnější porty
*sekvenčně*, může peer pozorovat dvě po sobě jdoucí mapování STUN, odvodit krok a *predikovat* port,
který příští odchozí tok použije — a pak koordinátorovi předat tento predikovaný port místo
neplatného. Je-li přidělování *náhodné* přes 16bitový prostor portů, je predikce jediného portu
marná, ale uplatní se **narozeninový paradox**: otevře-li každá strana naráz mnoho kandidátních portů
a druhá strana rozstříkne pakety přes odpovídající rozsah, stane se kolize pravděpodobnou zhruba po
odmocnině z prostoru, ne po celém — několik set sond na stranu místo desítek tisíc. V praxi je to
zašuměné, pomalé, přímo zmařené přidělovači s vysokou entropií nebo náhodou per spojení a bere se
striktně jako poslední možnost před přepnutím na relé. Je to zde popsáno, aby bylo vysvětleno, *proč*
některé symetrické případy přesto spojí a většina ne — ne jako metoda k nasazení proti cizí síti.

## Řešený příklad

Vezměme homeserver za NAT P a edge slug za NAT E (ilustrativní adresy). Privátní adresa homeserveru je
`10.0.0.12:41641`. Dotaz STUN vrátí jeho server-reflexní adresu `203.0.113.7:51820` — mapování,
které NAT P otevřel pro onen odchozí dotaz. Edge se stejně dozví svou reflexní adresu
`198.51.100.9:51820`. Koordinátor předá každému peeru reflexního kandidáta toho druhého. Pokud oba
NATy drží pro nové cíle stejný vnější port (mapování nezávislé na koncovém bodu), současné odchozí
pakety dopadnou na otevřená mapování a vznikne přímá cesta. Pokud NAT P přiděluje *nový* vnější port
pro každý cíl (závislé na adrese a portu, „symetrické“), port, který edge dostal — `51820` — je v
okamžiku odeslání už neplatný: NAT P otevřel pro tok k edge řekněme `203.0.113.7:52004`, o němž edge
nikdo neřekl. Přímý pokus selže a ICE místo toho ponechá relayovaného kandidáta. Oba výsledky jsou
správné; liší se jen cesta.

## Místo v návrhu edge

V článku [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md)
sedí domácí origin (*homeserver*) za domácím NAT a vystavený slug na něj dosahuje přes šifrovaný overlay.
Průchod NAT je mechanismus, který onen spoj edge–origin umožní bez otevření jakéhokoli portu doma.
Poctivé tvrzení článku jsou dvě rovnocenné cesty — přímá, když to NATy dovolí, a přes
[DERP](@/academy/glossary/derp-rele.md), když ne — a tato stránka vysvětluje přesně, které kombinace
NAT spadají na kterou stranu té čáry. Šifrovaný tunel, který průchod nese, je
[WireGuard](@/academy/glossary/co-je-wireguard.md); jednotlivé tahy jsou
[STUN](@/academy/glossary/co-je-stun.md), [proražení díry](@/academy/glossary/probijeni-der.md) a
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md); celek běží na
[overlayi/tailnetu](@/academy/glossary/prekryvova-sit.md).

## Jak se to rozpoznává a analyzuje

Průchod je pozorovatelný, a to je, co ho činí auditovatelným, ne kouzelným. Z vlastní diagnostiky
uzlu lze vidět, kterou kandidátní cestu ICE vybral, zda je přímá nebo přes relé, a jakou
reflexivní adresu STUN používá. Pro dohlížený systém je užitečná analýza obranná: účinná
dosažitelnost mezi uzly se ověřuje skutečnými negativními sondami — pokusem o spojení, které by
politika měla zakázat, s potvrzením, že selže — ne předpokladem z toho, že dva uzly jsou ve stejném
overlayi. To je pochopení a ověření, ne útočný postup: jde o to vědět a umět doložit, které cesty
existují a které ne.

## Vyzkoušejte to naživo

Overlay, do něhož uzel vstupuje, vybraná cesta a to, zda je přímá nebo přes relé, jsou pozorovatelné
v běžícím produktu: registr schopností přes [JSON API](@/docs/api-capabilities.md) a
[MCP](@/docs/mcp.md), jeho kontrakt je [dokument OpenAPI](/openapi.json) a dodávka je na
[`/ui/`](@/docs/ui.md). Prioritně řazené prohledávání kandidátů je best-first prohledávání malého grafu —
spusťte si [Dijkstru a A* vedle sebe](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) v
[grafovém workbenchi algoglyph](https://korczis.github.io/algoglyph/#/graph) a uvidíte, proč se
ponechává první úspěšný kandidát.

## Jak se to měří — testy a benchmarky

Čtenář nemusí tvrzení brát na víru; jsou měřitelná metodou. Klasifikujte NAT každého uzlu objevováním
chování přes STUN (EIM vs EDM a třídu filtrování) a sestavte matici **úspěšnosti přímého spojení podle
dvojice typů NAT** — to je nejvýmluvnější číslo, protože pro EIM × EIM má být téměř úplná a pro
symetrický × symetrický téměř nulová. Vedle ní měřte **dobu do první funkční cesty** (okružní doba
navázání, přímo vs přes relé) a **podíl relací přinucených na relé**. Konkrétní hodnoty pro toto
nasazení jsou *odloženy*, dokud se sonda neprojede přes skutečné dvojice NAT; tvrzením je metoda, ne
vymyšlené procento.

## Související práce a reference

- RFC 5389 — *STUN: Session Traversal Utilities for NAT*.
- RFC 3489 — *STUN (klasické)*, zdroj taxonomie plný kužel / omezený / symetrický.
- RFC 4787 — *NAT Behavioral Requirements for Unicast UDP*, slovník EIM/EDM a filtrování.
- RFC 5780 — *NAT Behavior Discovery Using STUN*.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*.
- RFC 8656 — *Traversal Using Relays around NAT (TURN)*.
- RFC 3022 — *Traditional IP Network Address Translator*.
- B. Ford, P. Srisuresh, D. Kegel, *Peer-to-Peer Communication Across Network Address Translators*,
  USENIX ATC, 2005 — včetně pozorování o predikci portu.
- Tailscale, *How NAT traversal works* (2020).

Viz také [STUN](@/academy/glossary/co-je-stun.md), který dodává reflexní adresu;
[proražení díry](@/academy/glossary/probijeni-der.md), tah, který otevírá mapování;
[ICE](@/academy/glossary/ice-sestaveni-spojeni.md), které volí cestu; [DERP](@/academy/glossary/derp-rele.md),
relé, jež následuje, když přímá cesta neexistuje; [WireGuard](@/academy/glossary/co-je-wireguard.md),
tunel, který průchod nese; a paper
[Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md), který
na průchodu závisí pro cestu okraj–origin.
{% endraw %}
