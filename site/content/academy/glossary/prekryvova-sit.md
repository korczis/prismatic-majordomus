+++
title = "Překryvová síť / tailnet"
description = "Privátní síť postavená softwarově nad veřejným internetem, kde se dva stroje adresují stabilními identitami overlaye bez ohledu na to, kde sedí. Oddělení řídicího a datového plánu, role koordinačního serveru, uzlové klíče versus disco klíče, model politiky ACL/tagů, vypršení klíčů a MagicDNS — a proč datový plán nikdy neprochází koordinátorem."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/overlay-tailnet/"
source_digest = "d6f31ce7f3b891b01032a817ef6720d3d9612bd0c6fca17232917ea2a9351cf9"
tags = ["překryvová-síť", "tailnet", "řídicí-plán", "datový-plán", "ACL", "WireGuard"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/co-je-wireguard/", "academy/glossary/derp-rele/", "academy/glossary/pruchod-nat/", "academy/glossary/reverzni-proxy/"]
[extra.translations]
en = "academy/glossary/overlay-tailnet/"
+++
{% raw %}
## Perex

**Překryvová síť** (overlay) — v podobě *tailnetu*, kterou tento návrh používá — je privátní síť
postavená softwarově nad veřejným internetem. Její členové se navzájem adresují stabilními identitami
overlaye bez ohledu na to, kde fyzicky sedí nebo jak se mění jejich adresy. Nejdůležitější věcí, již
je třeba pochopit, je jedno oddělení: **řídicí plán**, který rozhoduje, *kdo na koho smí dosáhnout* a
zařizuje představení, je odlišný od **datového plánu**, který nese šifrované bajty. Edge návrh stojí
na tom, že se tyto dva — v úvaze i v důvěře — drží odděleně, a nejostřejším důsledkem toho oddělení
je, že **datový plán nikdy neprochází koordinátorem**.

## Jak to funguje

Uzel vstoupí do overlaye s klíčem a politika říká, na které jiné uzly smí dosáhnout. Od té chvíle má
stabilní adresu overlaye a může adresovat libovolného povoleného peera podle identity — overlay
skrývá, že peer může být za NAT, v jiné síti nebo čerstvě znovunasazen. Členství je dáno **politikou,
nikoli fyzickým umístěním**: uzel, který se přesune, si identitu overlaye ponechá, a uzlu, který je
nahrazen, lze dát touž identitu nebo novou rozhodnutím, nikoli podle toho, kde zrovna běží. Šifrovaný
přenos mezi libovolnými dvěma uzly je [WireGuard](@/academy/glossary/co-je-wireguard.md); overlay je
to soukolí, které rozdává klíče, přiděluje identity a zařizuje setkání.

- **Řídicí plán** je koordinace. Autentizuje vstupující uzel, distribuuje a rotuje klíče, přiděluje
  identity overlaye, drží politiku řízení přístupu (který uzel smí dosáhnout na který) a *představuje*
  dva peery navzájem — sděluje každému kandidátské koncové body toho druhého, aby se mohli pokusit o
  [průchod NAT](@/academy/glossary/pruchod-nat.md). Rozhoduje o dosažitelnosti; provoz nenese.
- **Datový plán** jsou samotné šifrované pakety, tekoucí od uzlu k uzlu přes WireGuard. Tento tok může
  vzít **přímou** cestu, když sítě dovolí probití, nebo cestu **přes relé** skrze
  [DERP](@/academy/glossary/derp-rele.md), když ne. Tak či tak jsou bajty mezi oběma peery šifrovány
  koncově; relé přeposílá šifrovaný text, který nedokáže přečíst.

Obvyklý omyl „overlay z toho dělá jeden přeskok“ platí pro datový plán mezi dvěma uzly overlaye a
neplatí pro požadavek klienta na edge, což je samostatná část, kterou žádné uspořádání overlaye
neodstraní.

## Klíče, politika a jména

Zde je to prohloubení: součásti, které z tailnetu dělají víc než hromadu ručně udělaných tunelů
WireGuard, a ona jediná invarianta, která drží koordinátora mimo datovou cestu.

- **Role koordinačního serveru — a její mez.** Koordinátor (server řídicího plánu) je bod setkání a
  politiky: uzly se k němu přihlašují, zveřejňují koncové body, na nichž by mohly být dosažitelné,
  stahují si aktuální klíč a politiku pro své povolené peery a dozvídají se o změnách. Je
  autoritativní pro to, *kdo je v tailnetu a kdo na koho smí dosáhnout*. Rozhodně **není** na datové
  cestě: jakmile dva peeri mají navzájem klíče a koncové body, běží jejich tunel WireGuard přímo
  (nebo přes relé) a koordinátor, který by vypadl, by zastavil nová připojení a změny politiky,
  zatímco existující tunely by provoz dál nesly. Koordinátor nikdy nedrží soukromé klíče, které
  provoz dešifrují, takže nemůže ani v principu číst, co datový plán nese.
- **Uzlové klíče versus disco klíče.** Uzel nese víc než jeden pár klíčů, každý s jednou úlohou.
  **Uzlový klíč** (jeho identita ve WireGuardu) je to, vůči čemu ostatní uzly autentizují a šifrují —
  dlouhodobá identita, kterou politika jmenuje. Samostatný **objevovací („disco“) klíč** se používá
  jen pro řídicí komunikaci průchodu NAT: zkoušení kandidátských cest, výměnu drobných zpráv, které
  koordinují probíjení. Jejich oddělení znamená, že identita, která *hýbe bajty*, není totéž tajemství
  jako to, jímž se *hledá cesta*, takže o objevování cesty lze uvažovat a rotovat je, aniž by se
  sáhlo na identitu datového plánu.
- **Model politiky ACL / tagů.** Dosažitelnost se vyjadřuje politikou, nikoli ručním zadrátováním.
  Uzly nesou **tagy** (role jako „edge“ nebo „origin“) a **seznam řízení přístupu (ACL)** říká, které
  tagy smějí otevírat spojení na které a na kterých portech. Efektivní oprávnění mezi dvěma uzly je
  výsledek vyhodnocení té politiky — proto jsou udělení v overlayi **aditivní a musí se číst, ne
  předpokládat**: otázku „dosáhne edge na cokoli jiného než origin?“ zodpoví vyhodnocení ACL a
  negativní sondování, nikdy důvěra v úmysl za ním.
- **Vypršení a rotace klíčů.** Uzlové klíče **vyprší** podle rozvrhu; vypršelý uzel se musí znovu
  autentizovat ke koordinátorovi, aby si udržel místo, což ohraničí, jak dlouho zůstane ztracený nebo
  ukradený klíč užitečný. Rotace je událost řídicího plánu — nový klíč se rozdistribuuje a starý
  vypadne z tabulek peerů — a je to jedna z věcí, u nichž recenzent potvrzuje, že se skutečně dějí,
  místo aby předpokládal, že výchozí nastavení platí.
- **MagicDNS.** Řídicí plán umí také obsluhovat jména: každý uzel dostane stabilní, lidsky čitelné
  jméno, které se v rámci tailnetu překládá na jeho adresu overlaye. To je pohodlí řídicího plánu
  (rozdává jména a mapování), nikoli nová schopnost datového plánu — bajty stále tečou od uzlu k uzlu
  přes WireGuard, jakmile se jméno přeloží na adresu overlaye.

## Příklad

Protože se uzel dosahuje podle identity, nikoli podle fyzické adresy, zůstává overlay stabilní i při
přesunu. *homeserver* (domácí server) a vystavený PaaS slug jsou každý pojmenovaným, otagovaným uzlem
tailnetu. Klient nikdy neadresuje homeserverovu rezidenční IP — žádnou dosažitelnou nemá. Slug adresuje
homeserver podle jeho identity overlaye (nebo podle jeho jména MagicDNS, které se na tu identitu
překládá) a tato adresa se nemění, když homeserverův poskytovatel přeřadí jeho veřejnou adresu nebo když
je slug přestavěn na čerstvé replice.

Vysledujme jednu změnu: homeserverův poskytovatel mu dá novou veřejnou adresu. homeserver oznámí koordinátorovi
své nové kandidátské koncové body; koordinátor je předá slugu (jedinému peeru, jemuž politika dovolí
na homeserver dosáhnout); stávající relace WireGuard slugu na homeserverův *klíč* prostě následuje na nový
koncový bod. Žádný provoz se nedotkl koordinátora — ten jen znovu představil koncové body. ACL stále
říká, že slug smí dosáhnout na homeserver a na nic jiného, takže dosah škody při kompromitaci slugu je
ohraničen politikou, nikoli náhodou toho, kde homeserver teď sedí.

## Diagram

<pre class="mermaid">
flowchart TB
  subgraph CP["Řídicí plán — kdo na koho smí (nikdy na datové cestě)"]
    direction LR
    K["Koordinátor&lt;br/&gt;(přihlášení, koncové body, distribuce klíčů,&lt;br/&gt;jména MagicDNS)"]
    ACL["Politika ACL / tagů&lt;br/&gt;který tag smí dosáhnout na který"]
    K --- ACL
  end
  subgraph DP["Datový plán — šifrované bajty (WireGuard)"]
    direction LR
    N1["Uzel: edge slug&lt;br/&gt;tag:edge"]
    N2["Uzel: homeserver (server)&lt;br/&gt;tag:origin"]
    REL(("Relé DERP"))
    N1 &lt;--&gt;|"přímá cesta (probitá)"| N2
    N1 -.-&gt;|"cesta přes relé (přísný NAT)"| REL
    REL -.-&gt; N2
  end
  CP --&gt;|"představuje peery, rozdává klíče a jména"| DP
</pre>

<p class="fig-cap text-sm text-body-subtle">Koordinátor rozhoduje o členství, politice a jménech a
představuje peery; provoz nikdy nenese ani nemůže číst. Bajty tečou od uzlu k uzlu, přímo nebo přes
relé, pod klíči, které koordinátor nikdy nedrží.</p>

## Jeho role v edge návrhu

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je overlay *jediným* způsobem, jak vystavený slug dosáhne skrytého serveru: homeserver nemá veřejnou
adresu, takže bez tailnetu nemá slug kam přeposílat. ACL overlaye je to, co ohraničuje dosah škody
při kompromitaci slugu — dosáhne jen na to, co politika uděluje — jenže protože jsou udělení aditivní,
musí se efektivní politika ověřovat skutečnými negativními sondami, nikoli předpokládat. Oddělení
řídicího a datového plánu je také důvod, proč `401` na [reverzní proxy](@/academy/glossary/reverzni-proxy.md)
není důkaz, že na server nic nedorazilo: datový plán mohl požadavek přenést dříve, než padlo
autorizační rozhodnutí — proto §3.2 článku trvá na korelaci na straně serveru. Viz
[WireGuard](@/academy/glossary/co-je-wireguard.md) pro přenos a [DERP](@/academy/glossary/derp-rele.md)
pro cestu přes relé.

## Jak se to rozpozná a analyzuje

Overlay je auditovatelný, protože jeho struktura je vyčíslitelná: seznam uzlů, klíč a allowed-IPs
každého uzlu, ACL a jeho tagy a stav přímo-či-přes-relé pro každého peera jsou vše k nahlédnutí z
vlastní diagnostiky uzlu. Pro bezpečnostní přezkum jsou užitečné otázky defenzivní — je členství
známé a ohraničené, zmizel klíč odebraného uzlu, vypršel a zrotoval každý klíč podle rozvrhu a
odpovídá *efektivní* dosažitelnost politice při negativním sondování. Tailnet je graf (uzly, povolené
hrany), takže otázky dosažitelnosti a nejkratší cesty nad ním jsou obyčejné grafové algoritmy;
[interaktivní grafový pohled](https://korczis.github.io/algoglyph/#/graph) algoglyphu a jeho
[porovnání hledání cest](https://korczis.github.io/algoglyph/#/p/pathfinding-compare) jsou praktický
způsob, jak si k takové analýze dosažitelnosti vybudovat intuici. Cílem je znát a prokázat tvar
overlaye, ne jej obcházet.

## Vyzkoušejte to naživo

Seznam uzlů, efektivní dosažitelnost podle ACL a stav přímo/přes relé pro každého peera vystavují
běžící rozhraní Majordomu: [MCP rozhraní](@/docs/mcp.md) pro připojeného klienta,
[registr schopností](@/docs/api-capabilities.md) a jeho [dokument OpenAPI](/openapi.json) pro JSON
API, pohled delivery na [`/ui/`](@/docs/ui.md) a živý provozní pohled na [`/cockpit/`](@/docs/cockpit.md). Otázka
efektivní dosažitelnosti je grafový výpočet, který si lze spustit v
[grafovém pracovišti algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Bezpečnostní tvrzení overlaye se ověřují vyčíslením a negativním sondováním, nikoli tvrzením. Testy
členství přečtou seznam uzlů a tvrdí, že jsou přítomny jen otagované uzly, které politika očekává, a
že klíč odebraného uzlu zmizel. **Test ACL** je matice pozitivních a negativních sond dosažitelnosti:
tvrdí, že slug umí otevřít to jediné spojení, které politika uděluje, a *selže*, uspěje-li jakékoli
jiné. Test životního cyklu klíče potvrdí, že uzlový klíč vyprší a zrotuje podle rozvrhu. Cesta
přímá-versus-přes-relé pro každého peera se čte z diagnostiky uzlu a tvrdí proti povoleným relé
politiky. Rozdíly latence a propustnosti mezi přímou a relayovanou cestou jsou benchmark; konkrétní
čísla jsou *odložena* do měření na nasazených uzlech.

## Související práce a odkazy

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — datový plán.
- Architektonická dokumentace Tailscale — rozdělení řídicího a datového plánu, model koordinace,
  uzlové versus disco klíče, model politiky ACL/tagů a MagicDNS.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, průchod, který řídicí plán koordinuje.
- ADR 0202 (cesta k identitě; adresy jako pozorování) a ADR 0204 (tailnet jako první; veřejně přes
  spravovaný tunel a vrstvu přístupu), na něž článek odkazuje.

Viz také [WireGuard](@/academy/glossary/co-je-wireguard.md), [DERP](@/academy/glossary/derp-rele.md),
[průchod NAT](@/academy/glossary/pruchod-nat.md) a [reverzní proxy](@/academy/glossary/reverzni-proxy.md),
kterou edge nad tímto overlayem provozuje.
{% endraw %}
