+++
title = "Předsazení domácího serveru před okraj PaaS"
description = "MJ-TR-0257. Jak se z jednoho malého, na internet vystaveného slugu platformy stane autentizovaný okraj před domácím serverem za NAT, dosažitelným jen přes šifrovaný overlay — a co je hotové, co je zahrazené a co odložené."
template = "paper.html"
[extra]
lang = "cs"
translated_from = "academy/papers/mj-tr-0257/"
source_digest = "1efcf1a8fc24b0fd9ed07fa2d3cf72bd71f203f4771b1771bec64980d789b631"
tags = ["MJ-TR-0257", "ADR 0257", "okraj", "overlay", "NAT", "WireGuard"]
related = ["academy/glossary/pruchod-nat/", "academy/glossary/co-je-wireguard/", "academy/glossary/derp-rele/", "academy/glossary/vychozi-odepreni/", "academy/glossary/co-je-stun/", "academy/glossary/ice-sestaveni-spojeni/", "academy/glossary/probijeni-der/", "academy/glossary/prekryvova-sit/", "academy/glossary/reverzni-proxy/", "academy/glossary/vyvazovani-zateze/"]
[extra.translations]
en = "academy/papers/mj-tr-0257/"
+++
{% raw %}
**MJ-TR-0257** · návrhový záznam **ADR 0257** · milník `the-edge-is-declared-and-generated` (issues I5172–I5176) · veřejná cesta je **postavená potmě** a nenese žádný internetový provoz, dokud není v produkci ověřena autorizační brána (I5155).

## Abstrakt

Domácí server — zde zvaný *homeserver* — umí provozovat plný řídicí plán Majordomu, a přesto sedí za
domácím NAT a nemá veřejnou adresu. Malý slug platformy na službě typu Platform-as-a-Service
(PaaS) veřejnou adresu má, ale málo paměti a žádný trvalý lokální disk. Tento záznam popisuje, jak
se ty dva spojí tak, že se z veřejného slugu stane **autentizovaný HTTP vstup (ingress)** pro
domácí origin, vedený přes šifrovaný overlay. Architekturu podává jako obrácení rolí — malá,
vystavená krabice předsazuje tu velkou, skrytou — a je záměrně poctivý v rozsahu. Verze jedna je
autentizovaný HTTP ingress přes overlay; **není** to „pět síťových funkcí složených do jedné“.
DNS s rozděleným horizontem a NAT brána jsou v návrhu pojmenovány a odloženy. Cesta k originu je
podána jako dvě rovnocenné varianty — přímá přes overlay a přes relé — protože která je dostupná,
závisí na síti, ne na vlastnosti přenosu. A autorizace, která vstup zabezpečuje, je přijata jako
návrh, ale v produkci ještě neprokázána: okraj je postaven potmě.

## 1 Úvod

Obvyklý způsob, jak dostat domácí službu na internet, je otevřít port na domácím routeru. Tím se
origin vystaví přímo, dostane veřejný útočný povrch, který neubrání, a stane se závislým na
statické nebo dynamické veřejné adrese, kterou mu poskytovatel může odepřít. Alternativa zkoumaná
zde ponechává origin nedosažitelný z internetu a staví před něj minimální, nahraditelný proces.

Obrácení rolí je podstata. Kapacita bydlí doma: jádra, paměť, disk, repozitář, váhy modelu.
Vystavení bydlí na slugu, který nedrží téměř nic a dá se z deklarace přestavět za pár minut. Když
je slug kompromitován, získá útočník autentizovanou proxy s ohraničeným dosahem škod — ne origin.
Celý úkol návrhu je tuto větu učinit pravdivou a prokázat ji, ne ji tvrdit.

Tento záznam zachycuje rozhodnutí (ADR 0257), tvar systému, jeho model hrozeb, jak je deklarován a
generován, a — oddíl po oddílu — kolik z něj dnes běží.

## 2 Proč ani jedna krabice není dosažitelná

Dva stroje za NAT se spolu nemohou prostě spojit a pochopit proč je základ všeho dalšího. Domácí
router provádí **překlad síťových adres (NAT)**: mapuje mnoho soukromých adres domácí sítě na svou
jedinou veřejnou adresu a tuto mapu vytváří jen tehdy, když vnitřní host pošle paket ven. Pro
nevyžádaný příchozí paket neexistuje žádný stálý záznam, takže spojení zahájené z internetu nemá
kam být doručeno. To celé vysvětluje slovník pod heslem [NAT](@/academy/glossary/pruchod-nat.md).

Peeri to obcházejí **průchodem NAT**. Každý peer se nejdřív dotazem **STUN** na pomocníka, který ho
vidí zvenčí, dozví, jakou veřejnou adresu a port mu NAT přidělil. Koordinátor dosažitelný oběma pak
řekne oběma peerům, ať v týž okamžik pošlou pakety ven proti sobě, takže každý router otevře mapu a
oba proudy se potkají uprostřed. **ICE** je postup, který posbírá každou kandidátní cestu, zkouší
je v pořadí priority a nechá si tu, která funguje.

Zde je důležitá oprava běžné zkratky. Láká se říct „overlay používá UDP, tedy cesta je vždy
proražitelná.“ To je špatně. Zda lze otevřít **přímou** cestu, závisí na chování zapojených NAT;
některé kombinace (symetrický NAT, carrier-grade NAT, přísné firewally) proražení zcela zmaří.
Právě pro ty případy overlay podporuje **relé**: server dosažitelný oběma peery mezi nimi
přeposílá šifrovaný provoz. V tomto návrhu je relé [DERP](@/academy/glossary/derp-rele.md),
podporovaný režim, ne režim selhání. Poctivé tvrzení zní, že origin je dosažitelný **dvěma
rovnocennými cestami** — přímou, když to síť dovolí, a přes relé, když ne — a systém se musí chovat
správně na obou. Obrázky níže kreslí obě.

## 3 Architektura: obrácení rolí

Vystavený slug běží dvě věci v jednom procesním prostoru: klienta overlaye (`tailscaled` v
uživatelském prostoru, takže není potřeba privilegovaný přístup do jádra) a jediný reverzní proxy
server. Požadavek z internetu ukončí TLS na routeru platformy, dorazí ke slugu, je autorizován a
přeposlán originu přes overlay. Odpověď se vrací stejnou cestou. Slug nedrží žádný trvalý stav;
origin drží vše.

<figure id="paper-architecture" data-academy-graph="architecture" class="not-format my-8">
  <div class="overflow-hidden rounded-base border border-default bg-neutral-primary-soft">
    <div class="flex flex-wrap items-center gap-2 border-b border-default px-4 py-3">
      <span class="font-mono text-xs uppercase tracking-wide text-body-subtle">Celý systém jako vrstvený graf</span>
      <div class="ms-auto flex flex-wrap items-center gap-2">
        <div class="inline-flex" role="group" aria-label="Přiblížení">
          <button type="button" data-academy-graph-zoom="out" hidden aria-label="Oddálit" title="Oddálit" class="rounded-s-base border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">&minus;</button>
          <button type="button" data-academy-graph-zoom="in" hidden aria-label="Přiblížit" title="Přiblížit" class="-ms-px border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">+</button>
          <button type="button" data-academy-graph-fit hidden title="Vejít celý graf" class="-ms-px rounded-e-base border border-default bg-neutral-primary-soft px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:z-10 focus:outline-none focus:ring-2 focus:ring-brand">Vejít</button>
        </div>
        <button type="button" data-academy-graph-expand hidden aria-pressed="false" class="rounded-base border border-default px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:outline-none focus:ring-2 focus:ring-brand">Zvětšit</button>
      </div>
    </div>
    <div class="relative min-w-0"><div class="h-80 min-w-0 sm:h-96 lg:h-[32rem]" data-academy-graph-canvas aria-hidden="true"></div></div>
    <p class="border-t border-default px-4 py-2 text-xs text-body-subtle" data-academy-graph-note>Načítá se interaktivní vrstvený graf; textová mapa níže je tentýž obrázek.</p>
  </div>
  <p class="fig-cap mt-3 text-sm text-body-subtle">Obrázek 1 — celý systém, oba směry a obě cesty. Požadavek teče klient &rarr; okraj &rarr; origin a odpověď se vrací po týchž hranách; okraj dosáhne originu přímo, když to síť dovolí, a přes relé DERP, když ne. Vykresleno pomocí Cytoscape a rozvrženo vrstveným algoritmem ELK, takže hrany mají směr a nekříží se; stiskněte <kbd>Zvětšit</kbd> (nebo <kbd>f</kbd>) pro maximalizaci a každý box odkazuje na svůj pojem glosáře.</p>
  <details class="mt-4 rounded-base border border-default bg-neutral-primary-soft"><summary class="cursor-pointer px-4 py-3 text-sm font-medium text-heading">Tentýž systém jako text — 6 uzlů, 6 hran</summary><ul class="divide-y divide-default border-t border-default text-sm"><li class="px-4 py-3"><strong class="text-heading">Klient</strong> (internet) — HTTPS požadavek / odpověď &rarr; Reverzní proxy</li><li class="px-4 py-3"><strong class="text-heading">Reverzní proxy</strong> (okraj PaaS, axum jeden proces) &rarr; Klient overlaye (userspace)</li><li class="px-4 py-3"><strong class="text-heading">Klient overlaye (userspace)</strong> (okraj PaaS) — přímá cesta overlaye &rarr; domácí klient overlaye; cesta přes relé (NAT brání přímé) &rarr; relé DERP</li><li class="px-4 py-3"><strong class="text-heading">Relé DERP</strong> (šifrovaný overlay) — přeposláno, stále šifrované &rarr; domácí klient overlaye</li><li class="px-4 py-3"><strong class="text-heading">Klient overlaye</strong> (domov, tailscaled) &rarr; Aplikace Majordomus</li><li class="px-4 py-3"><strong class="text-heading">Aplikace Majordomus</strong> (domácí origin homeserver, za NAT, řídicí plán)</li></ul></details>
  <script type="application/json" class="academy-graph-data">{"direction":"RIGHT","nodes":[{"id":"net","label":"Internet","kind":"group"},{"id":"edge","label":"Okraj PaaS — vystavený slug","kind":"group"},{"id":"overlay","label":"Šifrovaný overlay (WireGuard tailnet)","kind":"group"},{"id":"home","label":"Domov — origin (homeserver), za NAT","kind":"group"},{"id":"client","parent":"net","label":"Klient — prohlížeč · curl · MCP klient"},{"id":"r","parent":"edge","label":"Reverzní proxy (axum, jeden proces)","route":"/academy/glossary/reverzni-proxy/"},{"id":"ts","parent":"edge","label":"Klient overlaye (tailscaled, userspace)","route":"/academy/glossary/sitovani-v-uzivatelskem-prostoru/"},{"id":"d","parent":"overlay","label":"Relé DERP","route":"/academy/glossary/derp-rele/"},{"id":"to","parent":"home","label":"Klient overlaye (tailscaled)","route":"/academy/glossary/prekryvova-sit/"},{"id":"a","parent":"home","label":"Aplikace Majordomus (řídicí plán)","route":"/docs/ui/"}],"edges":[{"source":"client","target":"r","label":"HTTPS požadavek / odpověď"},{"source":"r","target":"ts","label":""},{"source":"ts","target":"to","label":"přímá cesta overlaye"},{"source":"ts","target":"d","label":"cesta přes relé (NAT brání přímé)"},{"source":"d","target":"to","label":"přeposláno, stále šifrované"},{"source":"to","target":"a","label":""}]}</script>
</figure>

### 3.1 Co okraj dělá a co ne

Slug se často popisuje jako složení několika síťových funkcí do jednoho procesu. To je ambice, ne
dodávka. Verze jedna dodává přesně jednu z nich jako autentizovanou, autorizovanou funkci; zbytek
je buď vedlejším produktem proxy, nebo výslovně odložen s dosud nedořešenou sémantikou.

<div class="overflow-x-auto rounded-base border border-default my-6" tabindex="0" role="region" aria-label="Funkce okraje a jejich stav">
<table class="w-full min-w-[40rem] text-left text-sm">
<thead class="bg-neutral-secondary-soft font-mono text-xs uppercase tracking-wide text-body-subtle"><tr><th scope="col" class="px-4 py-3">Funkce</th><th scope="col" class="px-4 py-3">Stav ve v1</th><th scope="col" class="px-4 py-3">Co to znamená</th></tr></thead>
<tbody class="divide-y divide-default">
<tr class="align-top"><td class="px-4 py-3 text-heading">Autentizovaný HTTP ingress</td><td class="px-4 py-3 font-mono text-xs">dodáno, zahrazeno autorizací</td><td class="px-4 py-3 text-body">Jediná pojmenovaná funkce: ukončit klientské spojení, autorizovat je, přeposlat originu přes overlay.</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">Reverzní proxy</td><td class="px-4 py-3 font-mono text-xs">dodáno</td><td class="px-4 py-3 text-body">Mechanismus ingressu; zachovává upgrade WebSocketu, SSE, zrušení a hygienu hlaviček.</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">Přenos přes overlay</td><td class="px-4 py-3 font-mono text-xs">dodáno</td><td class="px-4 py-3 text-body">Přímá nebo relayovaná cesta k originu; slug je uzlem tailnetu.</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">DNS s rozděleným horizontem</td><td class="px-4 py-3 font-mono text-xs">odloženo (§8)</td><td class="px-4 py-3 text-body">Odpovídat na jméno jinak pro vnitřní a vnější volající potřebuje vlastní sémantiku a důkazy.</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">NAT brána / výstupní uzel</td><td class="px-4 py-3 font-mono text-xs">odloženo (§8)</td><td class="px-4 py-3 text-body">Maskování provozu podsítě je samostatná funkce se samostatným modelem hrozeb.</td></tr>
<tr class="align-top"><td class="px-4 py-3 text-heading">Rozkládání zátěže</td><td class="px-4 py-3 font-mono text-xs">odloženo (§8)</td><td class="px-4 py-3 text-body">v1 je jediný origin. Rozkládání platí jen pro prokazatelně zaměnitelné operace.</td></tr>
</tbody>
</table>
</div>

Titulek tedy není „pět funkcí v jedné“. Je to: jeden autentizovaný ingress, poctivě ohraničený, se
zbytkem pojmenovaným tak, aby nebyl propašován.

### 3.2 Řídicí plán versus datový plán

Overlay má **řídicí plán** — koordinaci, která rozhoduje, jak se uzly najdou a ověří, rozdá klíče a
zařídí průchod — a **datový plán**, šifrované byty, které mezi uzly skutečně tečou. Jsou oddělené a
to oddělení je důležité pro výkon i důvěru. Přímá cesta ubere skok z *datového* plánu, ale *řídicí*
plán stejně zprostředkoval seznámení; a požadavek klienta na okraj je skok, který žádné uspořádání
overlaye neubere. Záměna obou plodí tvrzení jako „overlay z toho dělá jeden skok“, které je pravdivé
o datovém plánu mezi slugem a originem a nepravdivé o úseku klient–okraj.

## 4 Model hrozeb a bezpečnost

Bezpečnost návrhu stojí na jednom tvrzení: neautorizovaný požadavek z internetu neudělá na originu
nic a kompromitovaný okraj má ohraničený dosah škod. Aby to tvrzení platilo, musí platit několik věcí.

**Hranicí je brána, ne proxy.** Nastavit příznak jako `BEHIND_PROXY=true` nepřidá autorizační
model; jen to aplikaci řekne, že před ní je proxy. Skutečné autorizační rozhodnutí musí svázat
identitu volajícího, volanou schopnost (capability), její účinek (čtení versus mutace), cílový
běh a projekt, a platnost s odvoláním — a musí dosáhnout sdíleného vykonavatele, aby *táž* schopnost
dostala *totéž* rozhodnutí, ať přijde přes REST, přes MCP, nebo přes obal provádění. Verze jedna smí
autorizovat jen vlastníka; to je uvedený limit, ne obecný model oprávnění. Akceptační test je
konkrétní: omezený klient může provést dovolené čtení, ale nemůže vyvolat mutaci žádnou projekcí
téže schopnosti ani číst jiný projekt. Tato brána je souběžnou prací ADR 0257 (I5155); je
**návrhově přijatá, ale v produkci neprokázaná**, proto je veřejná cesta potmě. Postoj vysvětluje
heslo [výchozí odepření](@/academy/glossary/vychozi-odepreni.md).

**Nositel (bearer) na okraji nemá na originu zatím definovaný význam.** Token přijatý slugem
dokládá držení, ne oprávnění; dokud výše uvedená brána neexistuje, je přeposlaný bearer jen byty.
Návrh nic jiného nepředstírá.

**Objevení nesmí automaticky udělit vystavení.** Zjištění, že povrch existuje, není rozhodnutím ho
vystavit. Schopnost či deklarace povrchu označená pouze jako „public“ (vlastnost prezentace) nesmí
rozšířit to, co internet dosáhne; o tom rozhoduje výslovná publikační politika a chybějící
rozhodnutí odepírá. Routy, granty a testovací matice se odvozují z politiky, ne z pouhé přítomnosti.

**Jediný bod autorizace funguje, jen když je to jediný vstup.** Je-li okraj PaaS jediné místo, kde
se autorizace vynucuje, pak jakýkoli jiný veřejný vstup — funnel přes relé, přímo dosažitelný uzel
overlaye, ukradená identita okraje — ji obejde. Model hrozeb proto zahrnuje platný-ale-omezený
token, ukradené klientské přihlášení, kompromitovaný proces okraje a nedůvěryhodný uzel overlaye;
granty overlaye jsou aditivní, takže se účinná politika ověřuje skutečnými negativními sondami, ne
předpokladem. Podepsaný požadavek v meshi je jiná autentizace, ne veřejná výjimka.

**Dosah škod.** Návrh uvádí jako požadavek maximum, které kompromitovaný okraj dokáže: může nabídnout
autentizovanou proxy k jedinému originu, který předsazuje, v rámci práv jednoho vlastníka, a nic víc
— žádný druhý projekt, žádnou mutaci, kterou brána odmítá, žádný boční dosah napříč overlayem, který
ACL už neuděluje.

## 5 Implementace

Okraj je **deklarovaný, ne ručně konfigurovaný**. Jediný blok `edge:` uvádí veřejnou tvář, backend,
který předsazuje, routy a publikační politiku; routy, síťové granty i testovací matice se z něj
generují a krok `generate --check` odmítne odchýlenou projekci — táž kázeň jedné deklarace, jakou
používá zbytek Majordomu (ADR 0004).

```yaml
edge:
  public:
    host: edge.example.dev          # router platformy zde ukončuje TLS
    behind_proxy: true              # fakt o topologii, NE autorizační model
  origin:
    runtime: homeserver                 # pojmenovaný běh, ne zaměnitelný fond
    via: overlay                    # přímo, když to jde, přes relé (DERP), když ne
  authorize:
    gate: I5155                     # návrhově přijato; potmě do ověření v produkci
    default: deny                   # výchozí odepření; chybějící rozhodnutí odmítá
    allow:
      - subject: owner
        effect: read                # v1: jen vlastník, čtení; mutace stále odmítnuty
  routes:
    - match: /mcp*                  # MCP nese vlastní session id
      preserve: [websocket, sse, cancellation]
    - match: /api/*
      forward: origin
  expose:
    policy: explicit                # objevení nikdy automaticky neudělí vystavení
```

Samotná proxy je jediný proces `axum`. Zachovává, co skuteční klienti Majordomu potřebují: upgrade
WebSocketu pro živý kanál Cockpitu (s ponechanou kontrolou Origin, ne odebranou), vyprázdnění a
nečinnost SSE, zrušení požadavku a dohledání výsledku, i správné zacházení s `Host`/`Origin`/
přesměrováním. Nepropašovává do okraje změnu protokolu: MCP se mluví tak, jak ho mluví klient, s
jeho session id, ve verzi, kterou origin skutečně podporuje.

## 6 Vyhodnocení a simulátory

Dvě věci lze dnes poctivě ukázat a jednu ne.

**Cesty lze nakreslit.** Obrázek 1 výše a sekvence níže jsou věrné návrhu: ukazují požadavek i
odpověď v obou směrech a jak přímou, tak relayovanou cestu.

<pre class="mermaid">
sequenceDiagram
  autonumber
  participant C as Klient
  participant E as Okraj (slug)
  participant D as Relé DERP
  participant O as Origin (homeserver)
  C-&gt;&gt;E: HTTPS požadavek (TLS ukončeno na routeru platformy)
  Note over E: autorizace — identita, schopnost, účinek, projekt
  alt přímá cesta overlaye dostupná
    E-&gt;&gt;O: přeposlat přes WireGuard (přímo)
    O--&gt;&gt;E: odpověď
  else NAT brání přímé → relé
    E-&gt;&gt;D: přeposlat (šifrovaně)
    D-&gt;&gt;O: přeposláno (stále šifrované)
    O--&gt;&gt;D: odpověď
    D--&gt;&gt;E: odpověď
  end
  E--&gt;&gt;C: HTTPS odpověď
</pre>

<p class="fig-cap text-sm text-body-subtle">Obrázek 2 — cesta požadavku, oba směry a oba režimy. Krok autorizace je místo, kde se neautorizovaný požadavek zastaví; <code>401</code> na okraji není důkaz, že k originu nic nedorazilo, proto důkaz brány potřebuje korelaci na straně originu.</p>

<figure id="paper-requestpath" data-p5-figure="request-path" class="not-format my-8">
  <div class="overflow-hidden rounded-base border border-default bg-neutral-primary-soft">
    <div class="flex flex-wrap items-center gap-2 border-b border-default px-4 py-3">
      <span class="font-mono text-xs uppercase tracking-wide text-body-subtle">Obrázek 2b — cesta požadavku, animovaně</span>
      <div class="ms-auto flex flex-wrap items-center gap-2">
        <button type="button" data-p5-play hidden class="rounded-base border border-default px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:outline-none focus:ring-2 focus:ring-brand">Pozastavit</button>
        <button type="button" data-p5-mode hidden aria-pressed="false" class="rounded-base border border-default px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:outline-none focus:ring-2 focus:ring-brand">Ukázat cestu přes relé</button>
        <button type="button" data-p5-expand hidden aria-pressed="false" class="rounded-base border border-default px-2.5 py-1 text-xs font-medium text-body hover:bg-neutral-secondary-medium hover:text-heading focus:outline-none focus:ring-2 focus:ring-brand">Zvětšit</button>
      </div>
    </div>
    <div class="relative min-w-0"><div class="min-h-[16rem] min-w-0" data-p5-canvas aria-hidden="true"></div></div>
    <p class="border-t border-default px-4 py-2 text-xs text-body-subtle" data-p5-note>Zde se načte interaktivní animace cesty požadavku. Bez ní: požadavek vyjde od klienta, je autorizován na okraji a pak dosáhne originu buď přímo přes overlay (&approx;61&nbsp;ms), nebo — když NAT brání přímé cestě — přeposlán přes relé DERP (&approx;95&nbsp;ms) &mdash; cesta přes relé je ta delší.</p>
  </div>
  <figcaption class="mt-3 text-sm text-body-subtle">Obrázek 2b — tatáž cesta požadavku, řízená. Přehrajte nebo pozastavte paket, přepínejte mezi přímým režimem a režimem přes relé DERP a stiskněte <kbd>Zvětšit</kbd> (nebo <kbd>Escape</kbd> pro opuštění) pro maximalizaci. Cesta přes relé je viditelně delší, což je celý ten rozdíl &approx;61&nbsp;ms vs &approx;95&nbsp;ms, na němž model níže stojí. Vykresleno pomocí p5.js; respektuje motiv a pro čtenáře s preferencí omezeného pohybu kreslí jediný statický snímek.</figcaption>
</figure>

**Latenci lze modelovat, ne měřit.** Jeden okružní čas — kotva návrhu je kolem 61 ms — **neurčuje**
HTTP p95. Latence HTTP závisí na studeném versus teplém slugu, přímé versus relayované cestě,
souběžnosti, streamování, chybovosti a vlastním zpracování originu. Graf níže je proto
**ilustrativní model** z uvedených předpokladů, ne měření. Existuje, aby ukázal, *kde* latence
vzniká podél potrubí, aby čtenář viděl, že skok přes overlay je jedna složka z několika.

<figure id="chart-mjtr0257-latency" class="not-format m-0 my-6 min-w-0" data-chart="line" data-chart-unit="ms" data-chart-label="Ilustrativní modelovaná latence nakumulovaná podél potrubí požadavku, přímá cesta versus cesta přes relé">
<figcaption class="mb-3 text-sm text-body-subtle"><strong class="text-heading">Ilustrativní model — ne měření.</strong> Předpoklady: teplý slug; jeden okružní čas ≈ 61 ms mezi okrajem a originem na přímé cestě a ≈ 95 ms přes relé; TLS a autorizace jsou pevné malé náklady; zpracování originu je nominálních 20 ms; žádná souběžnost, žádné streamování, žádné opakování při chybě. Skutečné p95 potřebuje měřená rozdělení pod zátěží a ještě není zaznamenáno.</figcaption>
<div class="overflow-x-auto" tabindex="0" role="region" aria-label="Ilustrativní modelovaná latence podle fáze potrubí">
<table class="w-full text-left text-sm">
<thead><tr><th scope="col" class="p-2">Fáze potrubí</th><th scope="col" class="p-2" data-series="primo">Přímá cesta</th><th scope="col" class="p-2" data-series="rele">Cesta přes relé</th></tr></thead>
<tbody>
<tr><td class="p-2">TLS k okraji</td><td class="p-2 font-mono" data-value="8">8</td><td class="p-2 font-mono" data-value="8">8</td></tr>
<tr><td class="p-2">Autorizace</td><td class="p-2 font-mono" data-value="12">12</td><td class="p-2 font-mono" data-value="12">12</td></tr>
<tr><td class="p-2">Okraj → origin</td><td class="p-2 font-mono" data-value="73">73</td><td class="p-2 font-mono" data-value="107">107</td></tr>
<tr><td class="p-2">Zpracování originu</td><td class="p-2 font-mono" data-value="93">93</td><td class="p-2 font-mono" data-value="127">127</td></tr>
<tr><td class="p-2">Odpověď klientovi</td><td class="p-2 font-mono" data-value="101">101</td><td class="p-2 font-mono" data-value="135">135</td></tr>
</tbody>
</table>
</div>
</figure>

**Nasazení zatím tvrdit nelze.** Slug je aplikace plus `tailscaled`, ne jeden proces, takže se
spotřeba zdrojů musí měřit přes celý běh, ne číst z nasazovacího souboru; YAML, který uvádí 256 MB,
je hypotéza o replice, ne její důkaz. Uzavřená issue není důkazem běžícího artefaktu. Brána proto
potřebuje životní cyklus — *potmě → kandidát → ověřeno → publikováno → staženo* — kde každé tvrzení
nese commit, otisk artefaktu, účinnou konfiguraci, revizi politiky, identitu originu, prostředí, čas,
příkaz k reprodukci a výsledek. Dokud to pro tuto kombinaci neexistuje, zůstává okraj potmě.

## 7 Související práce

Vzor — vystavit minimální veřejný endpoint a tunelovat ke skrytému originu — je dobře prošlapaný.
Návrh si z každého bere a liší se v tom, kam váže autorizaci.

- **Cloudflare Tunnel + Access** — řízený okraj s vrstvou přístupu podle identity; nejbližší obdoba
  a vzor pro „autorizaci na okraji“. Tento návrh drží okraj self-hostovaný a váže autorizaci na
  schopnost ve vykonavateli samotného originu, ne na vnější politiku.
- **ngrok** — veřejné tunely pro vývojáře; pohodlné, ale rozhodnutí o důvěře a vystavení bydlí u
  třetí strany.
- **inlets** — self-hostovaný tunel, který jako tento návrh klade malý výstup na veřejný host a
  službu nechává doma.
- **frp** a **rathole** — reverzní proxy tunely, kde klient doma vytáčí ven k veřejnému serveru; totéž
  obrácení rolí, bez autentizované meshe overlaye.
- **Tailscale Funnel** — vystaví službu tailnetu přímo na internet; mocné a přesně ten „jiný veřejný
  vstup“, s nímž model hrozeb musí počítat, protože dokáže obejít okraj, který je jediným místem
  vynucení autorizace.

Proti všem těmto je rozlišujícím závazkem zde to, že autorizační rozhodnutí je originovo, vázané na
schopnost a stejné napříč REST, MCP a obalem provádění.

## 8 Omezení a budoucí práce

- **Autorizace je celé riziko.** Dokud není I5155 ověřena v produkci — ne jen uzavřena — zůstává
  veřejná cesta potmě. Bearer na okraji nemá na originu zatím definovaný význam.
- **DNS a NAT brána jsou odloženy.** DNS s rozděleným horizontem a maskování podsítě/výstupního uzlu
  jsou pojmenované, ne postavené; každé potřebuje vlastní sémantiku, model hrozeb a důkazy.
- **Jeden origin, žádné obecné rozkládání.** v1 předsazuje jediný pojmenovaný běh. Backendy nejsou
  zaměnitelné; rozkládání platí jen pro prokazatelně opakovatelné operace a pravdivé `503` nebo
  `unknown_outcome` je někdy správná odpověď.
- **Bootstrap při selhání je neprokázaný.** Čistý restart po ztrátě lokálního stavu, překrývající se
  repliky při nasazení, jedinečná identita instance, získání nového přihlášení, skutečné odstranění
  kompromitovaného uzlu a přijatelný výpadek domácího originu — vše je třeba uvést a otestovat.
  Odvolání připojovacího klíče neodstraní uzly, které se už připojily.
- **Chybí měření.** Graf latence je model. Studený/teplý, přímý/relé, souběžnost, streamování,
  chybovost, propustnost a paměť přes celý běh zatím nejsou zaznamenány.

Souběžné rozhodnutí je **ADR 0257** a milník je `the-edge-is-declared-and-generated` (I5172–I5176);
vztahuje se k [ADR 0202](@/adrs/adr-0202.md) (routa k identitě, adresy jako pozorování),
[ADR 0204](@/adrs/adr-0204.md) (tailnet především; veřejně přes řízený tunel a vrstvu přístupu) a
[ADR 0251](@/adrs/adr-0251.md) (prohlížeč se připojí do meshe přes WebRTC skrze důvěryhodný hub).
Autorizační brána je I5155.

## 9 Otevřete běžící systém

Akademie popisuje systém, který si čtenář může otevřít. Registr schopností je dostupný jako
[JSON API a nástroje MCP](@/academy/glossary/reverzni-proxy.md), které edge předsazuje — popsáno v
[registru schopností](@/docs/api-capabilities.md) a na [ploše MCP](@/docs/mcp.md) — jeho strojový
kontrakt je [dokument OpenAPI](/openapi.json) a dodávka se pro člověka vykresluje na
[`/ui/`](@/docs/ui.md) a [`/cockpit/`](@/docs/cockpit.md). Tokové obrázky výše jsou orientované, vrstvené grafy;
prioritně řazené prohledávání kandidátů, které provádí ICE, a výběr podle ceny, který dělá volič
relé, jsou tytéž best-first a shortest-path algoritmy, jež si lze interaktivně vyzkoušet na
[algoglyphu](https://korczis.github.io/algoglyph/#/p/pathfinding-compare).

## Reference

1. J. Rosenberg a kol., *STUN — Session Traversal Utilities for NAT*, RFC 5389, 2008.
2. A. Keränen, C. Holmberg, J. Rosenberg, *Interactive Connectivity Establishment (ICE)*, RFC 8445, 2018.
3. T. Reddy a kol., *Traversal Using Relays around NAT (TURN)*, RFC 8656, 2020.
4. P. Srisuresh, K. Egevang, *Traditional IP Network Address Translator (Traditional NAT)*, RFC 3022, 2001.
5. J. A. Donenfeld, *WireGuard: Next Generation Kernel Network Tunnel*, NDSS, 2017.
6. Tailscale, *How NAT traversal works*, technický článek, 2020.
7. Tailscale, *DERP: Designated Encrypted Relay for Packets*, dokumentace.
8. Cloudflare, dokumentace *Cloudflare Tunnel* a *Cloudflare Access*.
9. inlets, *inlets: self-hosted tunnels*, dokumentace projektu.
10. fatedier, *frp: a fast reverse proxy*, dokumentace projektu.
11. rapiz1, *rathole: a lightweight reverse proxy*, dokumentace projektu.
12. Model Context Protocol, *Specifikace* (revize 2026-07-28), modelcontextprotocol.io.
{% endraw %}
