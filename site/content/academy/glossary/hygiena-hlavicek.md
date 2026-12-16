+++
title = "Hygiena hlaviček"
description = "Odstraňování a přepisování hlaviček, které reverzní proxy přeposílá, aby klient nemohl zfalšovat důvěru, jíž by server jinak uvěřil — které hlavičky jsou nebezpečné, řetěz důvěryhodných proxy a proč připojení není totéž co přepsání, útoky na hlavičku Host a jak provozovatel dokáže, že server dostal jen to, co proxy nastavila."
template = "page.html"
[extra]
lang = "cs"
translated_from = "academy/glossary/header-hygiene/"
source_digest = "06b64a5928bce939caa897f133cb34c661ce799e6a23fdb51b903bbeca5eb464"
tags = ["hlavičky", "reverzní-proxy", "X-Forwarded-For", "podvržení", "hranice-důvěry"]
related = ["academy/glossary/smerovani/", "academy/glossary/bearer-a-mtls/", "academy/glossary/acl-opravneni/"]
[extra.translations]
en = "academy/glossary/header-hygiene/"
+++
{% raw %}
## Perex

**Hygiena hlaviček** je kázeň, kterou reverzní proxy uplatňuje na HTTP hlavičky, jež přeposílá:
**odstraní** hlavičky nesoucí důvěru, které mohl klient poslat, **nastaví** vlastní z faktů, jež zná
jen ona, a nikdy nenechá hodnotu naťukanou klientem dorazit k serveru v rouše hodnoty, za niž proxy
ručí. Hlavičky, které říkají „tento požadavek přišel z adresy *X*", „tento požadavek je už TLS" nebo
„tento volající je už autentizovaný", jsou právě ty, které zlovolný klient zfalšuje. Přepošle-li je
proxy nezměněné — nebo hůř, *připojí* k nim své vlastní — čte server klientovu lež jako svědectví
proxy. Hygiena hlaviček je drobný, nevzhledný mechanismus, na němž stojí celá hranice důvěry edge.

## Proč je přeposlaná hlavička tvrzením o důvěře

Server za proxy nevidí skutečného klienta přímo; spojení, které přijímá, je spojení proxy. Fakty o
klientu se tedy dozvídá jen z toho, co mu proxy *řekne*, a říká mu je hlavičkami: `X-Forwarded-For`
(adresa klienta), `X-Forwarded-Proto` (bylo vnější spojení HTTPS), `Forwarded` (standardizovaná
kombinace, RFC 7239) a jakákoli aplikační hlavička, kterou server znamená „už autorizováno". Každá je
tvrzením, jemuž je server zván důvěřovat.

Nebezpečí je, že jsou to obyčejné hlavičky v obyčejném požadavku, takže je klient může poslat také.
Klient nastavující `X-Forwarded-For: 10.0.0.1` tvrdí, že je interní stroj; klient nastavující trust
hlavičku aplikace tvrdí, že je už autentizovaný. Server nemá jak rozlišit hodnotu nastavenou proxy od
hodnoty nastavené klientem — ledaže proxy zaručí, že jediné takové hodnoty, které server kdy uvidí,
jsou ty, které proxy napsala. Tou zárukou je hygiena hlaviček.

## Mechanismus, krok za krokem

1. **Odstranit na vstupu.** Před směrováním proxy z příchozího požadavku odebere každou hlavičku
   nesoucí důvěru: `X-Forwarded-For`, `X-Real-IP`, `X-Forwarded-Proto`, `X-Forwarded-Host`,
   `Forwarded` a jakoukoli aplikační hlavičku s autorizačním významem. Kopie dodaná klientem se maže,
   neuchovává.
2. **Nastavit z faktů známých proxy.** Proxy pak tyto hlavičky nastaví z faktů, jež drží jen ona:
   skutečná adresa protějšku spojení, které přijala, skutečné schéma, jež terminovala, identita, již
   autentizovala. To jsou pozorování, ne opakování klientova vstupu.
3. **Přepsat, nikdy nepřipojit.** `X-Forwarded-For` je definována jako seznam, aby mohly
   mezičlánky připojovat. To je právě past: připojení zachová klientem zfalšovaný první prvek a naivní
   server, který čte „první záznam XFF", přečte podvrh. Na hranici důvěry proxy hlavičku *přepíše*
   jedinou hodnotou, za niž ručí, místo aby ji připojila ke klientově.
4. **Hop-by-hop hlavičky odstranit.** `Connection`, `Keep-Alive`, `Transfer-Encoding`, `Upgrade` a
   hlavičky, jež `Connection` jmenuje, mají rozsah spojení a nesmějí se slepě přeposílat — jejich
   chybné zacházení je kořenem tříd chyb pašování požadavků.

## Řetěz důvěryhodných proxy a útoky na hlavičku Host

Dvě upřesnění oddělují pouze správné pravidlo odstranění od hygienického edge.

**Kolika skokům důvěřovat.** `X-Forwarded-For` je seznam právě proto, že požadavek může legitimně
projít několika proxy, z nichž každá připojí protějšek, jejž viděla. Skutečnou adresou klienta je pak
*záznam přidaný posledním nedůvěryhodným skokem* — což znamená, že server musí vědět, přesně kolik
důvěryhodných proxy před ním stojí, a počítat dovnitř zprava, ignoruje vše, co klient mohl umístit
vlevo. Důvěřovat nejlevějšímu záznamu znamená důvěřovat klientu; důvěřovat pevnému odstupu zprava
znamená důvěřovat jen infrastruktuře, kterou provozovatel ovládá. Na edge je řetěz krátký a známý —
router platformy, pak slug — takže hygienické pravidlo je ze všech nejprostší: první skok, který
provozovatel ovládá, hlavičku **přepíše** jedinou adresou, již pozoroval, a nic, co klient poslal,
nepřežije.

**Hlavička Host je také vstup důvěry.** `Host` (a jeho přeposlaný bratranec `X-Forwarded-Host`)
rozhoduje, pro který web je požadavek určen, jaké absolutní URL aplikace staví a často pod jakým
klíčem je odpověď uložena do cache. Odrazí-li server útočníkem zvolený `Host` do generovaného odkazu
— řekněme URL pro reset hesla — nebo cache uloží odpověď pod otráveným klíčem, zfalšovaná hlavička
dosáhla za proxy do aplikační logiky. Na úrovni detekce je příznakem týž tvar jako u každého jiného
selhání hygieny: hodnota, kterou klient zvolil, přežívající na místo, jež má kdy držet jen hodnotu,
kterou provozovatel ustavil. Hygienický edge `Host` připne k tomu, co server očekává, místo aby
přeposlal cokoli dorazilo, takže aplikace nikdy nemusí rozhodovat, zda mu věřit.

## Řešený příklad

Klient otevře prostý požadavek na edge a přiloží zfalšovanou hlavičku:

> `X-Forwarded-For: 10.0.0.1`

se záměrem, aby server uvěřil, že požadavek vznikl na interní síti `10.0.0.0/8`. Hygienická proxy,
jež přijala TCP spojení z veřejného protějšku `203.0.113.77`, klientovu hlavičku smaže a nastaví svou:

> `X-Forwarded-For: 203.0.113.77`

Server teď čte pravou veřejnou adresu. Proxy, která by místo toho *připojovala*, by přeposlala
`X-Forwarded-For: 10.0.0.1, 203.0.113.77`, a server důvěřující nejlevějšímu záznamu by byl oklamán —
klientova lež přežila. Rozdíl mezi bezpečným a podvrhnutelným edge je jediné slovo *přepsat*.

## Jak se to rozpoznává a analyzuje

Hygiena hlaviček se ověřuje ze *serverova* místa, ne z konfigurace proxy. Zkouškou je poslat z
externího klienta požadavek nesoucí baterii zfalšovaných trust hlaviček a zaznamenat na serveru přesně
to, které hlavičky dorazily a s jakými hodnotami. Hygienický edge ukáže serveru jen vlastní hodnoty
proxy; únik ukáže hodnotu dodanou klientem, jak přežívá. Je to pozitivně-negativní dvojice: legitimní
hodnota musí dorazit (server potřebuje pravou adresu klienta) a zfalšovaná nesmí. Protože jediné
autoritativní pozorování je to, co server dostal, kontrola patří na server, kam požadavek konečně
dopadne.

Táž úvaha se vztahuje na autorizační hlavičku: bearer token či aplikační trust hlavička přijatá na
edge nemá zatím na serveru definovaný autorizační význam ([bearer a mTLS](@/academy/glossary/bearer-a-mtls.md)
tuto čáru vytyčuje), takže hygienickým výchozím chováním je odstranit jakoukoli příchozí kopii a nechat
server považovat spojení za neautentizované, dokud se neváže skutečná identita. Porozumění a ověření,
nikdy návod k obcházení: nálezem je hlavička, která přežít neměla, a opravou je pravidlo odstranění.

## Diagram

<pre class="mermaid">
flowchart LR
  C["Klient&lt;br/&gt;falšuje X-Forwarded-For: 10.0.0.1"]
  subgraph P["Reverzní proxy — hranice důvěry"]
    S["Odstranit příchozí trust hlavičky&lt;br/&gt;(XFF, Proto, Host, Forwarded, auth)"]
    W["Nastavit X-Forwarded-For: 203.0.113.77&lt;br/&gt;připnout Host (přepsat, nepřipojovat)"]
    S --&gt; W
  end
  O["Server&lt;br/&gt;čte jen hodnoty proxy"]
  C --&gt;|"požadavek + zfalšované hlavičky"| S
  W --&gt;|"přeposláno přes overlay"| O
</pre>

<p class="fig-cap text-sm text-body-subtle">Hranice odstranit-pak-nastavit. Každá hlavička nesoucí
důvěru, kterou klient poslal, je smazána a nahrazena tou, již proxy pozorovala; jediné slovo, jež činí
edge nepodvrhnutelným, je <em>přepsat</em>.</p>

## Jeho místo v návrhu edge

V článku [Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md)
je reverzní proxy *dodanou* funkcí a hygiena hlaviček je jmenována jako součást toho, co „reverzní
proxy" ve verzi 1 znamená — vedle zachování WebSocket upgrade, SSE a zrušení. Je to mechanismus, který
brání proxy stát se *pračkou* klientem zfalšované důvěry. Článek dbá na to, že hranicí bezpečnosti je
**brána**, ne proxy: nastavení příznaku jako `BEHIND_PROXY=true` jen řekne aplikaci, že je před ní
proxy; žádnou autorizaci nepřidá. Hygiena hlaviček je druhou polovinou té poctivosti — proxy nesmí
bráně ani serveru podat fakt, jejž klient vyrobil. Je to přímá aplikace role
[reverzní proxy](@/academy/glossary/reverzni-proxy.md) a
[výchozího odepření](@/academy/glossary/vychozi-odepreni.md): nedůvěřuj ničemu příchozímu, co proxy
sama neustavila.

## Vyzkoušejte to naživo

Edge a jeho overlay koordinuje řídicí rovina Majordomu, jejíž schopnosti jsou dostupné jako nástroje i
jako HTTP. Nástroje MCP jsou popsány na [ploše MCP](@/docs/mcp.md) a registr na
[registru schopností](@/docs/api-capabilities.md); strojově čitelný kontrakt je
[dokument OpenAPI](/openapi.json); a běžící doručení pro člověka je na [`/ui/`](@/docs/ui.md).

## Jak se to měří — testy a benchmarky

Hygiena hlaviček se měří ze serverova místa **baterií zfalšovaných hlaviček**: externí klient pošle
požadavek nesoucí `X-Forwarded-For`, `X-Forwarded-Proto`, `X-Forwarded-Host`, `Forwarded`, zvolený
`Host` a aplikační trust hlavičku, vše nastavené na útočníkem zvolené hodnoty, a test zaznamená přesnou
množinu hlaviček, již server dostal. Tvrzením je pozitivně-negativní dvojice — legitimní hodnota, již
proxy pozorovala, musí dorazit, a každá zfalšovaná hodnota musí chybět — takže měřitelným číslem je
počet úniků, jenž musí být napříč baterií nulový. Doplňkový diferenční test pašování požadavků (čelní
a zadní strana parsují tytéž bajty shodně) patří také sem. Cena odstranění a nastavení hlaviček na
požadavek je zanedbatelná a jako benchmark je *odložena*, dokud nebude důvod ji sledovat.

## Související práce a reference

- RFC 7239 — *Forwarded HTTP Extension* (standard, jejž hlavičky `X-Forwarded-*` předešly).
- RFC 9110 — *HTTP Semantics*, o hlavičkách hop-by-hop oproti end-to-end.
- RFC 7230 §6.1 — zacházení s hlavičkami v rozsahu spojení, kořen tříd pašování požadavků.
- OWASP — *HTTP Request Smuggling* a *Host header injection* (otrava cache a otrava resetu hesla) jako
  pozadí hrozeb.

Viz také [reverzní proxy](@/academy/glossary/reverzni-proxy.md), jejíž hranici toto vynucuje;
[bearer a mTLS](@/academy/glossary/bearer-a-mtls.md), identitu, kterou odstraněné hlavičky nesmějí
zfalšovat; [oprávnění ACL](@/academy/glossary/acl-opravneni.md); a článek
[Předsazení domácího serveru před PaaS edge](@/academy/papers/predsazeni-domaciho-serveru.md).
{% endraw %}
