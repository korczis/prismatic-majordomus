+++
title = "Build se ptá, než začne"
description = "Na jednom sdíleném stroji je build, který se spustí sám od sebe, cesta k tomu, aby disk došel všem sessions najednou. Jak Majordomus brání běžným příkazům v buildu, odpovídá přes spustitelný soubor téže generace, když existuje, půjčí si takový, který už postavil jiný worktree, počítá buildy, které už běží, a posílá derive na jiný stroj."
template = "page.html"
[extra]
lang = "cs"
translated_from = "a-build-asks-before-it-starts/"
source_digest = "133df26bab10d760e71db27007e0ccb343279e7a485e5c360d1fc1b61d650032"
related = ["uspora-se-meri-netvrdi/", "pochybnost-rozhodne-experiment/"]
[extra.translations]
en = "a-build-asks-before-it-starts/"
+++
{% raw %}

Spustitelný soubor, který za tento repozitář odpovídá, se staví z jeho vlastního Rust crate. Jeho build zapíše asi 2,45 GB a na nevytíženém stroji trvá minuty. Tady sdílí jeden stroj několik AI sessions, každá ve vlastním worktree, a build, který si každá z nich spustí sama, je cesta k tomu, aby disk toho stroje došel všem najednou. 16. listopadu 2026 kleslo volné místo sdíleného Macu z 26 GiB na 6 GiB za zhruba dvě hodiny, zatímco vedle sebe běžely cargo buildy tří sessions a kontejner a žádný z nich nedržel build slot.

Otázka proto nezní, jak stavět rychleji. Zní, kdo smí build spustit, kdy a co příkaz udělá, když nemá žádný spustitelný soubor, který by spustil.

## Běžný příkaz nikdy nestaví

22. října 2026 seděl pre-push na vytíženém stroji čtyřicet minut v jednom gatu a pak po devadesáti vypršel, ve frontě za sdíleným build zámkem, přestože spustitelný soubor stromu už byl postavený: devět gatů spouštělo `cargo run` a ignorovalo spustitelný soubor, který dostaly. Kritika téhož dne napočítala nejméně osm vstupních cest, které mohly spustit build nebo bez něj potichu projít.

[ADR 0224](@/adrs/adr-0224.md) (přijaté) to ukončilo. Běžný příkaz nikdy build nespustí. Stavět je explicitní příkaz pro build a derive, nic jiného. Gate, hook, recept, testovací harness a MCP launcher volají spustitelný soubor stromu a nikdy `cargo run`. Když spustitelný soubor chybí nebo je starší než jeho zdroje, příkaz buď odmítne s exit 12 a jmenuje build, který by to napravil, nebo odpoví přes záložní řešení, a každá třída volajících deklaruje, co z toho dělá; žádná neprojde potichu. Case 3958 k tomu drží každou vstupní cestu a každý gate.

## Záloha je táž generace, ne táž verze

Záložním řešením je vydání postavené z téhož crate. Řetězec verze to nedokazuje: dva buildy mohou nést jednu verzi a jiný kód. Nainstalované vydání za strom odpovídá jen tehdy, když commit, který jmenuje jeho vlastní záznam, je v tomto repozitáři a nese každý vstup crate pracovního stromu beze změny. Cokoli jiného se odmítá, protože vydání jiného crate odpovídá za strom, ze kterého nebylo postavené, a session, které se řekne, že spustitelný soubor nemá, si pomoct může, kdežto té, které odpoví ten špatný, se lže.

## Vypůjčeno od sousedního worktree

15. listopadu 2026 nešlo commitnout změnu jednoho shellového souboru. Commit hook nenašel ve svém worktree žádný spustitelný soubor a nainstalované vydání bylo jiné generace, přestože jiné worktree téhož checkoutu držely aktuální spustitelné soubory téhož crate. Jediná cesta, kterou odmítnutí jmenovalo, byl build, a ten stál 18 minut a 3,4 GiB pod hranicí, kterou sessions drží. Peer session si takový spustitelný soubor den předtím půjčila ručně.

Od I4618 se resolver ptá těch worktree dřív, než odmítne: po vlastním spustitelném souboru stromu a po nainstalovaném vydání, a jen když ani jedno z nich odpovědět nemůže. Spustitelný soubor worktree se půjčí jen tehdy, když existuje tam, kam ho cargo dává, není starší než jeho vlastní zdroje, jeho crate nemá žádnou necommitnutou změnu (worker, který ho upravuje, ho na místě přestaví) a commit, který ten worktree má checkoutnutý, nese vstupy crate tohoto stromu bajt po bajtu. Resolver na stderr řekne, který worktree odpověděl, a nic nestaví ani nekopíruje. Když se žádný nehodí, odmítnutí jmenuje každý worktree, který posoudil, a proč ho nevzal. Dokazuje to case 4618.

## Nejvýš pět buildů najednou

Build, který je opravdu potřeba, se stroje stejně nejdřív zeptá. Klauzule 7 pravidla [project.the-cooperation-model-is-the-owners-word](@/rules/project-the-cooperation-model-is-the-owners-word-4.md) povoluje na jednom stroji nejvýš pět builderů a od I3825 je to počet, ne číslo, které si každá session musí pamatovat. Než build začne, strážce spočítá cargo procesy stroje, které kompilují, a cargo spuštěné započítaným cargem bere jako tentýž build. Při pěti odmítne, vypíše běžící buildy a jmenuje dvě cesty dál: počkat, až jeden skončí, nebo spustit derive jinde. `MAJORDOMUS_MAX_BUILDERS=0` počítání vypne a runner CI, který staví vždy jen build jednoho jobu, se nepočítá. Dokazuje to case 3825.

## Derive jde jinam

Derive přegeneruje každý commitnutý odvozený soubor a každá session ho potřebuje, než commitne; na sdíleném Macu pod zátěží trval až hodinu. [`majordomus offload derive`](@/docs/cli/offload/derive.md) ho spustí na jiném stroji, který repozitář deklaruje, až na něj na tom stroji přijde řada, a odvozené soubory vrátí připravené ke commitu, aniž by cokoli commitnul. Fronta je v pořadí příchodu podle pravidla [project.a-derive-offload-waits-its-turn](@/rules/project-a-derive-offload-waits-its-turn-1.md): předtím čekalo pět sessions na jednom hostiteli ve smyčce kolem `mkdir`, nejstarší 2 hodiny 12 minut, zatímco později příchozí zámek vyhrávaly. Manuálem je [`docs/OFFLOAD.md`](@/docs/offload.md).

## Co hotové není

I3825 žádalo dvě hranice a kódem je jen jedna. Počet builderů se vynucuje; hranice disku má ve strážci buildu pořád výchozí hodnotu 5 GiB, zatímco sessions na sdíleném Macu drží 35 GiB ručně, takže I3825 zůstává otevřené. Vypůjčený spustitelný soubor se posuzuje ve chvíli, kdy se o něj někdo přihlásí: přestavbu v jiném worktree mezi tou kontrolou a během příkaz, který už běží, neuvidí. Sdílený cílový adresář cargo jmenuje jeden spustitelný soubor pro všechny worktree, takže není co půjčit. A odmítnutí s exit 12 je pořád zastavení: člověk nebo agent, ke kterému dorazí, musí build, nebo derive jinde, spustit sám.
{% endraw %}
