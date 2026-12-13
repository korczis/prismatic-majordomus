+++
title = "WireGuard"
description = "Moderní VPN protokol za overlayem: malý, rychlý, založený na klíčích a schopný běžet celý v uživatelském prostoru. Jak kryptoklíčové směrování váže veřejný klíč na adresy, které smí použít, a proč je z něj datový plán okraje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/wireguard/"
source_digest = "8e58b4448bd088e572a2bdac8baab90f1e9b712863274c3203aec35e0d6f3586"
tags = ["WireGuard", "overlay", "VPN", "userspace", "kryptoklíčové-směrování"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/derp-rele/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/wireguard/"
+++
{% raw %}
## Perex

**WireGuard** je moderní VPN protokol: malý, rychlý, šifrovaný tunel mezi dvěma peery, z nichž každý
je identifikován veřejným klíčem. V návrhu okraje je **datovým plánem** — šifrovanými byty, které
tečou mezi vystaveným slugem a domácím originem — a hlavně umí běžet v uživatelském prostoru, takže
i omezený slug platformy může být uzlem overlaye bez privilegovaného přístupu do jádra.

## Čím je malý

WireGuard je záměrně minimální. Pevně stanoví jedinou moderní šifrovací sadu, místo aby ji
vyjednával, takže není žádný tanec o snížení verze a je mnohem méně kódu k auditu než u starších
VPN. Peer je jen **veřejný klíč** a seznam adres; nejsou účty, certifikační autorita ani stav relace.
Jádrem je **kryptoklíčové směrování (cryptokey routing)**: každý peer má nastavenou množinu IP adres,
které *smějí* přijít od daného veřejného klíče (a být mu poslány). Příchozí paket je přijat jen tehdy,
je-li správně podepsán pro ten klíč a nese zdrojovou adresu, kterou klíč smí použít. Směrování a
ověření jsou totéž rozhodnutí.

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Slug okraje (userspace)"]
    ke["klíč: veřejný okraje"]
  end
  subgraph HOME["Origin: proton"]
    ko["klíč: veřejný originu"]
  end
  ke &lt;==&gt;|"šifrovaný tunel&lt;br/&gt;(ChaCha20-Poly1305)"| ko
  ke -. "povolené IP ↔ klíč originu" .- ko
</pre>


## Overlay, ne jen tunel

Holý tunel WireGuard spojuje dva peery, které nastavíte ručně. **Overlay** (*tailnet*) přidá navrch
řídicí plán: rozdá klíče, přidělí každému uzlu stabilní adresu overlaye, koordinuje
[průchod NAT](@/academy/glossary/pruchod-nat.md), aby se peeri našli, a spadne na
[relé](@/academy/glossary/derp-rele.md), když přímou cestu otevřít nelze. Datový plán zůstává
WireGuardem po celou dobu; overlay jen zařizuje, kdo smí s kým mluvit a jak se potkají. To je ono
oddělení **řídicího a datového plánu**, o které se paper opírá: relayovaná cesta mění trasu datového
plánu, ne jeho šifrování, a seznámení řídicího plánu je stejné tak či tak.

## Proč tu záleží na uživatelském prostoru

WireGuard byl nejdřív modul jádra, ale implementace v uživatelském prostoru mu dovolí běžet jako
běžný proces. To je, co umožňuje slugu PaaS — který nemá privilegovaný přístup do jádra — být plným
uzlem overlaye v jednom procesu vedle reverzní proxy. Cenou je trocha propustnosti a CPU; přínosem je,
že vystavená, nahraditelná krabice nepotřebuje od svého hostitele nic zvláštního.

## Jak se to rozpoznává a analyzuje

Pro dohlížený systém záleží na hygieně klíčů a inventáři uzlů, obojí je kontrolovatelné, ne tajné.
Veřejný klíč každého uzlu a jeho povolené IP jsou vyčíslitelné, takže lze auditovat, *které* klíče
smějí dosáhnout originu, a potvrdit, že klíč odstraněného uzlu už se neobjevuje. Připojovací
přihlášení má být **efemérní** — krátkodobé, na jedno použití — aby uniklý klíč vypršel, místo aby
udělil trvalý přístup; odvolání připojovacího klíče však samo o sobě neodstraní uzly, které se už
připojily, což je vlastnost k ověření, ne k předpokladu. To je obranné pochopení: znát a doložit
členství overlaye, ne ho obcházet.

## Příklad — kryptoklíčové směrování

WireGuard rozhoduje, kterému peeru paket patří, podle klíče, nikoli podle spojení — to je
*kryptoklíčové směrování*. Každý peer si pro každý vzdálený peer nastaví veřejný klíč a množinu
povolených IP. Edge slug uvádí veřejný klíč protonu proti overlay adrese `100.64.0.12/32`; proton
uvádí klíč edge proti `100.64.0.9/32`. Příchozí šifrovaný paket je přijat jen tehdy, autentizuje-li
se pod klíčem svázaným s jeho zdrojem, a odchozí paket na `100.64.0.12` se šifruje jen klíčem
protonu. Paket, jehož vnitřní zdrojová adresa není v povolených IP odesílatele, se zahodí, takže
ukradená relace si nemůže nárokovat jinou overlay adresu. Není tu žádný samostatný řídicí kanál,
který by šlo podvrhnout: klíč *je* identita.

## Vyzkoušejte to naživo

Identity uzlů overlaye a efektivní dosažitelnost mezi nimi jsou pozorovatelné v běžícím produktu:
registr schopností přes [JSON API](@/docs/api-capabilities.md) a [MCP](@/docs/mcp.md), jeho kontrakt
je [dokument OpenAPI](/openapi.json) a dodávka je na [/ui/](/ui/). Tailnet je graf; otázky jeho
dosažitelnosti jsou [grafové algoritmy](https://korczis.github.io/algoglyph/#/graph), které si lze
interaktivně spustit.

## Související práce a reference

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017.
- Tailscale, *How NAT traversal works* (2020) a dokumentace DERP.
- RFC 8445 — *ICE*, pro průchod, který overlay nad tunelem provádí.

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md),
jak tunel nese autentizovaný ingress, a [DERP](@/academy/glossary/derp-rele.md) pro relayovanou cestu,
kterou použije, když přímá není možná.
{% endraw %}
