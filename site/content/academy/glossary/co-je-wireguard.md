+++
title = "WireGuard"
description = "Moderní VPN protokol za overlayem: malý, rychlý, založený na klíčích a schopný běžet celý v uživatelském prostoru. Jak handshake Noise_IK, kryptoklíčové směrování, obrana cookie-reply proti DoS a roaming koncového bodu dělají z WireGuardu tichý, autentizovaný datový plán okraje."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/wireguard/"
source_digest = "1dce83541154a4a7a75e7d70d78f8d359a1eda7c315651145d26075abbc07f85"
tags = ["WireGuard", "overlay", "VPN", "userspace", "kryptoklíčové-směrování", "Noise-protokol"]
related = ["academy/papers/predsazeni-domaciho-serveru/", "academy/glossary/pruchod-nat/", "academy/glossary/derp-rele/", "academy/glossary/prekryvova-sit/"]
[extra.translations]
en = "academy/glossary/wireguard/"
+++
{% raw %}
## Perex

**WireGuard** je moderní VPN protokol: malý, rychlý, šifrovaný tunel mezi dvěma peery, z nichž každý
je identifikován veřejným klíčem. V návrhu okraje je **datovým plánem** — šifrovanými byty, které
tečou mezi vystaveným slugem a domácím originem — a hlavně umí běžet v uživatelském prostoru, takže
i omezený slug platformy může být uzlem overlaye bez privilegovaného přístupu do jádra. Tato stránka
je psána pro **obránce a recenzenta**: vysvětluje protokol jen natolik, aby byly čitelné jeho
*pozorovatelné* vlastnosti — jak se ověřuje členství, proč neautentizovaný cizinec nedostane vůbec
žádnou odpověď a jak peer přežije změnu své adresy — a vše to bere jako něco, co máme *znát a doložit
o vlastním overlayi*, nikdy jako postup, jak nějaký prolomit.

## Jak to funguje

WireGuard je záměrně minimální. Pevně stanoví jedinou moderní šifrovací sadu — ChaCha20-Poly1305 pro
data, Curve25519 pro dohodu klíčů, BLAKE2s pro hašování — místo aby ji vyjednával, takže není žádný
tanec o snížení verze a je mnohem méně kódu k auditu než u starších VPN. Peer je jen **veřejný klíč**
a seznam adres; nejsou účty, certifikační autorita ani stav relace.

Jádrem je **kryptoklíčové směrování (cryptokey routing)**: každý peer má nastavenou množinu IP adres,
které *smějí* přijít od daného veřejného klíče (a být mu poslány). Příchozí paket je přijat jen tehdy,
je-li správně autentizován pro ten klíč a nese zdrojovou adresu, kterou klíč smí použít. Směrování a
ověření jsou totéž rozhodnutí — není tu žádný samostatný řídicí kanál, který by šlo podvrhnout,
protože klíč *je* identita. Legitimní tunel je proto krátká, vyčíslitelná tabulka: veřejný klíč peera
→ povolené IP → (volitelně) aktuální koncový bod. Tato tabulka je celé členství overlaye a je to to,
co recenzent čte.

## Handshake, roaming a ticho

Zde si protokol zaslouží svou pověst a je to část, kterou se pro dohlížený systém vyplatí pochopit.

- **Handshake Noise_IK (1-RTT).** Handshake WireGuardu je instancí vzoru `IK` z rámce protokolů
  Noise: *I*niciátor už *zná* (*K*nows) statický veřejný klíč odpovídajícího, než promluví. Každá
  strana mísí svůj **statický** klíč (dlouhodobá identita) s čerstvým **efemérním** klíčem
  vygenerovaným pro každý handshake, takže každá relace odvodí nové symetrické klíče a dřívější
  provoz zůstane tajný, i kdyby statický klíč později unikl (dopředné utajení). Výměna je **jeden
  round-trip**: inicializační zpráva a odpověď, po nichž tečou data. Žádné parsování certifikátů,
  žádné vyjednávání šifry, žádný vícekrokový stavový automat, který by se zasekl.
- **Ticho vůči neautentizovaným.** Inicializace handshaku, která není autentizovaná pod nastaveným
  klíčem peera, se zahodí **bez jakékoli odpovědi** — žádná chyba, žádný reset, nic. Pro
  neautentizovaného skenera je port k nerozeznání od portu, na němž nic neposlouchá. To je záměrná
  vlastnost: odebírá protokolu jeho vlastní otisk a upírá sondujícímu signál, který potřebuje. Pro
  obránce to znamená, že *nepřítomnost* odpovědi je očekávané, správné chování, a odpověď na
  neautentizovanou sondu by sama byla anomálií hodnou prošetření.
- **Obrana cookie-reply proti DoS.** Ověření handshaku stojí drahou asymetrickou operaci, takže
  záplava podvržených inicializací by mohla vyčerpat CPU. Pod zátěží může odpovídající místo toho
  vrátit **cookie** — klíčovaný token vázaný na pozorovanou zdrojovou adresu odesílatele — a žádat,
  aby jej příští inicializace zopakovala. Odesílatel, který nedokáže přijímat na adrese, již si
  nárokuje, nemůže platnou cookie vyrobit, takže se drahá práce vynaloží jen na odesílatele, kteří
  prokázali, že svou adresu drží. Cookie je sama šifrovaná, takže pasivnímu pozorovateli nic o
  zátěži neprozradí.
- **Roaming podle poslední autentizované zdrojové adresy.** Peer je pevně dán svým *klíčem*, nikoli
  adresou. Když dorazí **autentizovaný** datový paket z nové zdrojové adresy, WireGuard aktualizuje
  koncový bod toho peera na novou adresu. To je, co dovolí homeserveru změnit síť, nebo mobilnímu uzlu
  přejít z Wi-Fi na mobilní data, aniž by se cokoli obnovovalo — tunel jde za klíčem. Bezpečnostním
  pantem je slovo *autentizovaný*: koncový bod smí posunout jen paket, který už se dešifruje a ověří
  pod relačními klíči peera, takže podvodník mimo cestu nemůže peera přesměrovat podvržením zdrojové
  adresy.
- **Časovače rekey.** Relace se obnovují podle rozvrhu — nový handshake poté, co se klíč používá
  pár minut, a reinicializace, nepřijde-li odpověď — takže se klíčový materiál průběžně rotuje, aniž
  by operátor cokoli dělal. Tunel, který ztichl, prostě přestane posílat; nedrží žádnou těžkou
  relaci, která by hlučně vypršela.

Pro dohlížený systém jsou tyto vlastnosti **kontrolovatelné, ne tajné**: veřejný klíč každého uzlu a
jeho povolené IP jsou vyčíslitelné, takže lze auditovat, *které* klíče smějí dosáhnout originu, a
potvrdit, že klíč odstraněného uzlu už se neobjevuje. Připojovací přihlášení má být
[efemérní](@/academy/glossary/efemerni-klice.md) — krátkodobé, na jedno použití — aby
uniklý klíč vypršel, místo aby udělil trvalý přístup; odvolání připojovacího klíče však samo o sobě
neodstraní uzly, které se už připojily, což je vlastnost k ověření, ne k předpokladu. Cílem je znát
a doložit členství overlaye, ne jej obcházet.

## Příklad

WireGuard rozhoduje, kterému peeru paket patří, podle klíče, nikoli podle spojení — to je
*kryptoklíčové směrování*. Každý peer si pro každý vzdálený peer nastaví veřejný klíč a množinu
povolených IP. Edge slug uvádí veřejný klíč homeserveru proti overlay adrese `100.64.0.12/32`; homeserver
uvádí klíč edge proti `100.64.0.9/32`. Příchozí šifrovaný paket je přijat jen tehdy, autentizuje-li
se pod klíčem svázaným s jeho zdrojem, a odchozí paket na `100.64.0.12` se šifruje jen klíčem
homeserveru. Paket, jehož vnitřní zdrojová adresa není v povolených IP odesílatele, se zahodí, takže
ukradená relace si nemůže nárokovat jinou overlay adresu.

Předpokládejme teď, že homeserverův poskytovatel přeřadí jeho veřejnou adresu uprostřed relace. První
datový paket z nové adresy se stále autentizuje pod homeserverovými stávajícími relačními klíči, takže
edge slug aktualizuje homeserverův koncový bod na novou adresu a tunel pokračuje — žádný nový handshake,
žádné přerušené spojení. Paket, který by si novou adresu nárokoval, ale *neautentizoval* se, by se
zahodil a nic by nezměnil. Roaming a ověření jsou opět totéž rozhodnutí.

## Diagram

<pre class="mermaid">
flowchart LR
  subgraph EDGE["Slug okraje (userspace)"]
    ke["klíč: veřejný okraje&lt;br/&gt;povolené IP: 100.64.0.12/32"]
  end
  subgraph HOME["Origin: homeserver"]
    ko["klíč: veřejný originu&lt;br/&gt;povolené IP: 100.64.0.9/32"]
  end
  ke &lt;==&gt;|"Noise_IK · handshake 1-RTT&lt;br/&gt;pak data ChaCha20-Poly1305"| ko
  X["neautentizovaná sonda"] -. "žádná odpověď (ticho)" .-x ke
</pre>

<p class="fig-cap text-sm text-body-subtle">Tunel je dvojice klíčovaných peerů, každý svázaný s
adresami, které smí ten druhý použít. Neautentizovaný paket nedostane žádnou odpověď — to ticho je
navržené chování a odpověď na něj by byla anomálií.</p>

## Jeho místo v návrhu okraje

V článku [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md)
je WireGuard datovým plánem a ničím víc: nese bajty mezi vystaveným slugem a skrytým originem,
zatímco řídicí plán [překryvové sítě/tailnetu](@/academy/glossary/prekryvova-sit.md) rozhoduje, *kdo
na koho smí dosáhnout*, a zařizuje představení. Cesta přes relé skrze [DERP](@/academy/glossary/derp-rele.md)
mění trasu datového plánu, ne jeho šifrování — relé přeposílá šifrotext, který nedokáže přečíst — a
[průchod NAT](@/academy/glossary/pruchod-nat.md) je to, jak se dva peeri nejprve pokusí o přímou
cestu. Běh v uživatelském prostoru je to, co dovolí slugu PaaS být plným uzlem overlaye v jednom
procesu vedle [reverzní proxy](@/academy/glossary/reverzni-proxy.md), bez privilegovaného přístupu do
jádra. Článek se opírá právě o ono čisté oddělení řídicího a datového plánu: WireGuard dokazuje
*kdo*, a politika overlaye ohraničuje, na *co* ten kdo smí dosáhnout.

## Vyzkoušejte to naživo

Identity uzlů overlaye a efektivní dosažitelnost mezi nimi jsou pozorovatelné v běžícím produktu,
nikoli jen tvrzené: registr schopností přes [JSON API](@/docs/api-capabilities.md) a
[MCP rozhraní](@/docs/mcp.md), jeho strojově čitelný kontrakt je [dokument OpenAPI](/openapi.json) a
dodávka je na [`/ui/`](@/docs/ui.md). Tailnet je graf klíčovaných peerů a povolených hran, takže otázky jeho
dosažitelnosti a nejkratší cesty jsou obyčejné grafové algoritmy, které si čtenář může interaktivně
spustit v [grafovém pracovišti algoglyphu](https://korczis.github.io/algoglyph/#/graph).

## Jak se to měří — testy a benchmarky

Vlastnosti členství a ticha se ověřují pozorováním, nikoli tvrzením. Testy inventáře uzlů připojí
peer a tvrdí, že se jeho veřejný klíč a povolené IP objeví v tabulce peerů a že se odstraněný klíč
už neobjevuje. Negativní sonda potvrdí vlastnost *ticha*: neautentizovaná inicializace handshaku
nedostane odpověď (správný výsledek) a jakákoli odpověď by test neprošla. Vlastnost roamingu se
procvičí přesunem zdrojové adresy peera a tvrzením, že tunel pokračuje jen pro autentizovaný paket.
**Propustnost a cena CPU** datové cesty v uživatelském prostoru skrze slug jsou benchmark (trvalý
přenos, bajty/s a CPU měřené na skutečné velikosti slugu); konkrétní čísla jsou *odložena* do měření
na nasazeném hardwaru a nejsou zde vymýšlena.

## Související práce a reference

- J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS 2017 — protokol včetně
  handshaku Noise_IK, cookie reply a kryptoklíčového směrování.
- T. Perrin, *The Noise Protocol Framework* — vzor handshaku, který WireGuard instancuje.
- Tailscale, *How NAT traversal works* (2020) a dokumentace DERP.
- RFC 8445 — *Interactive Connectivity Establishment (ICE)*, pro průchod, který overlay nad tunelem
  provádí.

Viz paper [Předsazení domácího serveru před okraj PaaS](@/academy/papers/predsazeni-domaciho-serveru.md),
jak tunel nese autentizovaný ingress, [překryvovou síť/tailnet](@/academy/glossary/prekryvova-sit.md)
pro řídicí plán nad ním a [DERP](@/academy/glossary/derp-rele.md) pro relayovanou cestu, kterou
použije, když přímá není možná.
{% endraw %}
