+++
title = "Překryvová síť / tailnet"
description = "Privátní síť postavená softwarově nad veřejným internetem, kde se dva stroje adresují stabilními identitami overlaye bez ohledu na to, kde sedí — a oddělení jejího řídicího plánu (kdo na koho smí dosáhnout, distribuce klíčů, koordinace průchodu) od datového plánu (šifrované bajty mezi uzly)."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/overlay-tailnet/"
source_digest = "56364bb47c873d036f4d25bcac73007d01b52b2a6f0f953456ab1515678d0c08"
tags = ["překryvová-síť", "tailnet", "řídicí-plán", "datový-plán", "WireGuard"]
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
na tom, že se tyto dva — v úvaze i v důvěře — drží odděleně.

## Co je překryvová síť

Uzel vstoupí do overlaye s klíčem a politika říká, na které jiné uzly smí dosáhnout. Od té chvíle má
stabilní adresu overlaye a může adresovat libovolného povoleného peera podle identity — overlay
skrývá, že peer může být za NAT, v jiné síti nebo čerstvě znovunasazen. Členství je dáno **politikou,
nikoli fyzickým umístěním**: uzel, který se přesune, si identitu overlaye ponechá, a uzlu, který je
nahrazen, lze dát touž identitu nebo novou rozhodnutím, nikoli podle toho, kde zrovna běží. Šifrovaný
přenos mezi libovolnými dvěma uzly je [WireGuard](@/academy/glossary/co-je-wireguard.md); overlay je
to soukolí, které rozdává klíče, přiděluje identity a zařizuje setkání.

## Řídicí plán versus datový plán

Toto je stěžejní rozlišení a je to místo, kde většina vágních tvrzení o overlayích selhává.

- **Řídicí plán** je koordinace. Autentizuje vstupující uzel, distribuuje a rotuje klíče, přiděluje
  identity overlaye, drží politiku řízení přístupu (který uzel smí dosáhnout na který) a *představuje*
  dva peery navzájem — sděluje každému kandidátské koncové body toho druhého, aby se mohli pokusit o
  [průchod NAT](@/academy/glossary/pruchod-nat.md). Rozhoduje o dosažitelnosti; provoz nenese.
- **Datový plán** jsou samotné šifrované pakety, tekoucí od uzlu k uzlu přes WireGuard. Tento tok může
  vzít **přímou** cestu, když sítě dovolí probití, nebo cestu **přes relé** skrze
  [DERP](@/academy/glossary/derp-rele.md), když ne. Tak či tak jsou bajty mezi oběma peery šifrovány
  koncově; relé přeposílá šifrovaný text, který nedokáže přečíst.

Proč na oddělení záleží: je to rozdíl mezi tím, *kdo je oprávněn*, a *jak bajty cestují*, a o obou se
musí uvažovat nezávisle. Přímá cesta odstraní přeskok z *datového* plánu, ale *řídicí* plán stejně
zprostředkoval představení. Obvyklý omyl „overlay z toho dělá jeden přeskok“ platí pro datový plán
mezi dvěma uzly overlaye a neplatí pro požadavek klienta na edge, což je samostatná část, kterou žádné
uspořádání overlaye neodstraní. Článek činí přesně tento bod ve své §3.2 — viz
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).

## Adresování a identita

Protože se uzel dosahuje podle identity, nikoli podle fyzické adresy, zůstává overlay stabilní i při
přesunu. Ukázka z edge návrhu: *proton* (domácí server) a vystavený PaaS slug jsou každý pojmenovaným
uzlem tailnetu. Klient nikdy neadresuje protonovu rezidenční IP — žádnou dosažitelnou nemá. Slug
adresuje proton podle jeho identity overlaye a tato adresa se nemění, když protonův poskytovatel
přeřadí jeho veřejnou adresu nebo když je slug přestavěn na čerstvé replice. Řídicí plán drží vazbu
identita–uzel; datový plán jde tam, kde uzel právě je.

## Diagram

<pre class="mermaid">
flowchart TB
  subgraph CP["Řídicí plán — kdo na koho smí dosáhnout"]
    direction LR
    K["Koordinátor / klíčová služba&lt;br/&gt;(identita, distribuce klíčů)"]
    ACL["Politika přístupu (ACL)&lt;br/&gt;kdo smí dosáhnout na který"]
    K --- ACL
  end
  subgraph DP["Datový plán — šifrované bajty (WireGuard)"]
    direction LR
    N1["Uzel: edge slug"]
    N2["Uzel: proton (server)"]
    REL(("Relé DERP"))
    N1 &lt;--&gt;|"přímá cesta (probitá)"| N2
    N1 -.-&gt;|"cesta přes relé (přísný NAT)"| REL
    REL -.-&gt; N2
  end
  CP --&gt;|"představuje peery, rozdává klíče"| DP
</pre>


## Jeho role v edge návrhu

V edge návrhu je overlay *jediným* způsobem, jak vystavený slug dosáhne skrytého serveru: proton nemá
veřejnou adresu, takže bez tailnetu nemá slug kam přeposílat. ACL overlaye je to, co ohraničuje
dosah škody při kompromitaci slugu — dosáhne jen na to, co politika uděluje — jenže udělení v overlayi
jsou **aditivní**, takže se efektivní politika musí ověřovat, nikoli předpokládat, skutečnými
negativními sondami. Oddělení řídicího a datového plánu je také důvod, proč `401` na edge není důkaz,
že na server nic nedorazilo: datový plán mohl požadavek přenést dříve, než padlo autorizační
rozhodnutí — proto článek trvá na korelaci na straně serveru. Viz
[WireGuard](@/academy/glossary/co-je-wireguard.md) pro přenos, [DERP](@/academy/glossary/derp-rele.md)
pro cestu přes relé a [reverzní proxy](@/academy/glossary/reverzni-proxy.md) pro klientskou polovinu
slugu.

## Jak se to rozpozná a analyzuje

Overlay je auditovatelný, protože jeho struktura je vyčíslitelná: seznam uzlů, klíč a allowed-IPs
každého uzlu, ACL a stav přímo-či-přes-relé pro každého peera jsou vše k nahlédnutí z vlastní
diagnostiky uzlu. Pro bezpečnostní přezkum jsou užitečné otázky defenzivní — je členství známé a
ohraničené, zmizel klíč odebraného uzlu, odpovídá *efektivní* dosažitelnost politice při negativním
sondování. Tailnet je graf (uzly, povolené hrany), takže otázky dosažitelnosti a nejkratší cesty nad
ním jsou obyčejné grafové algoritmy; [interaktivní grafový pohled](https://korczis.github.io/algoglyph/#/graph)
algoglyphu a jeho [porovnání hledání cest](https://korczis.github.io/algoglyph/#/p/pathfinding-compare)
jsou praktický způsob, jak si k takové analýze dosažitelnosti vybudovat intuici. Cílem je znát a
prokázat tvar overlaye, ne jej obcházet.

## Vyzkoušejte to naživo

Seznam uzlů, efektivní dosažitelnost podle ACL a stav přímo/přes relé pro každého peera vystavují
běžící rozhraní Majordomu: [MCP rozhraní](@/docs/mcp.md) pro připojeného klienta,
[registr schopností](@/docs/api-capabilities.md) a jeho [dokument OpenAPI](/openapi.json) pro JSON
API, pohled delivery na [/ui/](/ui/) a živý provozní pohled na [/cockpit/](/cockpit/).

## Související práce a odkazy

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — datový plán.
- Architektonická dokumentace Tailscale — rozdělení řídicího a datového plánu a model koordinace.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, průchod, který řídicí plán koordinuje.
- ADR 0202 (cesta k identitě; adresy jako pozorování) a ADR 0204 (tailnet jako první; veřejně přes
  spravovaný tunel a vrstvu přístupu), na něž článek odkazuje.

Viz také [WireGuard](@/academy/glossary/co-je-wireguard.md), [DERP](@/academy/glossary/derp-rele.md),
[průchod NAT](@/academy/glossary/pruchod-nat.md) a [reverzní proxy](@/academy/glossary/reverzni-proxy.md),
kterou edge nad tímto overlayem provozuje.
{% endraw %}
