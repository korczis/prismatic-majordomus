+++
title = "Každý runtime na stroji"
description = "Stroj, který hostí mnoho checkoutů, provozuje mnoho serverů Majordomus, a až do I3184 se každý dal zeptat jen na vlastní repozitář. Jak jedno čtení, spustitelné z libovolného adresáře bez checkoutu a bez serveru, vypíše každý runtime uživatele na stroji ze dvou zdrojů, kterým nevěří, aniž by se samo stalo registrem."
template = "page.html"
[extra]
lang = "cs"
translated_from = "every-runtime-on-the-host/"
source_digest = "6f81a4d23a0da0fcf2081acf9301beeca722c0044003e53fc33b921c039bb461"
related = ["jedna-vetev-jedno-misto/", "session-skonci-prace-ne/"]
[extra.translations]
en = "every-runtime-on-the-host/"
+++
{% raw %}

Stroj, který hostí mnoho checkoutů, provozuje mnoho serverů Majordomus. Každý worktree má svůj, každý repozitář svou sadu a starší vydání může pořád obsluhovat checkout, který od upgradu nikdo neotevřel. Každý server toho umí o svém repozitáři říct hodně: [`docs/MCP.md`](@/docs/mcp.md) popisuje, jak `server.status` vypíše každý checkout, který git pro repozitář eviduje, s jeho leasem a s tím, jak si stojí jeho server. Žádný z nich ale neuměl odpovědět na otázku, kterou člověk klade stroji: které runtimy Majordomus tu běží, pro které repozitáře, v jakých verzích a které z nich jsou mrtvé?

## Jedno čtení, odkudkoli

I3184 na ni odpovědělo jednou schopností, `server.runtimes`. Na příkazové řádce je to [`majordomus runtimes --host`](@/docs/cli/runtimes.md), který běží z libovolného adresáře a nepotřebuje checkout ani server. Stejná odpověď je `GET /api/v1/runtimes`, MCP nástroj `majordomus_runtimes` a zdroj `majordomus://runtimes`.

Každá položka je checkout: jeho kořen, git repozitář, ke kterému patří, verze, kterou běží, a odkud byla verze přečtena, port, který jmenuje jeho lease, procesy, které na něm pracují, a jeho postavení v pěti slovech, která lease už měl:

<div class="overflow-x-auto" tabindex="0">

| postavení | význam |
|---|---|
| `absent` | žádný lease: checkout nic neobsluhuje |
| `starting` | lease bez adresy, dost mladý na to, že se jeho vlastník ještě váže |
| `ready` | server za tento checkout odpovídá, ve verzi tohoto spustitelného souboru |
| `outdated` | odpovídá, ale z jiné verze nebo z nahrazeného souboru |
| `stale` | lease jmenuje server, který neodpovídá |

</div>


Živé jsou jen `ready` a `outdated`. Lease, jehož proces zmizel, je `stale` a nikdy živý, takže mrtvý server se nemůže vydávat za běžící. Odpověď nese i id uzlu stroje, přečtené z meshového `node.json` a nikdy nevytvořené tím, že se někdo zeptá.

## Dva zdroje, žádnému se nevěří

Žádný seznam runtimů ke čtení neexistuje a rozhodnutí znělo žádný nezakládat. Kritika z 18. října 2026 to řekla přímo: index, do kterého se servery registrují, by byl nový registr a minul by každý vydaný runtime, který se nikdy nezaregistruje. Odpověď se proto skládá ze dvou zdrojů a ani jednomu se samotnému nevěří.

Prvním je soubor kořenů checkoutů, `checkout-roots`, vedle `node.json` ve stavovém adresáři uživatele. Server, který publikuje svůj lease, tam přidá svůj kořen. Čtenář souboru nevěří: lease každého kořene přečte znovu. Soubor je cache a jeho smazání nestojí nic než rychlost. Kořen, jehož server se čistě zastavil, se počítá pod `not_running` a nevypisuje se.

Druhým je tabulka procesů: každý `majordomus serve` a `majordomus mcp` na stroji, nalezený podle cesty ke spustitelnému souboru a podpříkazu, ne podle holého jména, s checkoutem vzatým z `--repo` nebo z pracovního adresáře. Tak se objeví i runtime starší než index, vydání 0.29.0 a dřívější, nebo runtime spuštěný s jiným stavovým adresářem. Proces, jehož checkout nejde najít, se vypíše pod `unplaced`, nezahodí se.

Když některý ze zdrojů nejde přečíst, odpověď to řekne ve vlastním poli, místo aby stroj prohlásila za prázdný.

## Čtení a nic jiného

Schopnost nic nespouští, nic nezastavuje a nic nepřebírá. Nemá vlastní proces a nevede žádný registr serverů: index je cache kořenů, nikdy runtimů, a peeři zůstávají registru meshe. Case 4665 čtení dokazuje se dvěma servery dvou repozitářů, z nichž jeden do čtenářova indexu nikdy nepíše. Hranici zaznamenává [ADR 0199](@/adrs/adr-0199.md) ve svém dodatku z 24. listopadu 2026.

## Co hotové není

Odpověď se týká tohoto uživatele na tomto stroji. Runtimy jiného uživatele se nevypisují a runtimy jiného stroje ukazuje mesh, přes vlastní registr a stav ([`docs/MESH.md`](@/docs/mesh.md)). Runtime vypsaný jako `stale` je nahlášený, ne uklizený: odstranit, co mrtvý server zanechal, je samostatný, záměrný čin. A `server.runtimes` je snímek chvíle, kdy se někdo zeptal; mezi dvěma otázkami stroj nic nehlídá.
{% endraw %}
