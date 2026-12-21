+++
title = "Přistání se posuzuje tam, kam přistává"
description = "Zelený check posuzuje head pull requestu, a přistává ten head mergnutý do masteru, který se od té doby pohnul. Jak Majordomus rozhoduje vztah k masteru gitem místo forge, přistává přes compare-and-swap, platí jeden běh za celý vlak navrstvených headů, posoudí kombinovaný top dřív, než ho pushne, a odmítne merge, který by dokazoval víc než jeho head."
template = "page.html"
[extra]
lang = "cs"
translated_from = "a-landing-is-judged-where-it-lands/"
source_digest = "8f284f6f75cbaa25c70f78b4c21ad60fe00545afd3176faf12745f1a4af36fcd"
related = ["kresla-ne-jmena/", "mlceni-neni-verdikt/"]
[extra.translations]
en = "a-landing-is-judged-where-it-lands/"
+++
{% raw %}

Zelený check je verdikt o jednom commitu: o headu pull requestu mergnutém do masteru z chvíle, kdy běh začal. Přistává ale něco jiného. Ten head mergnutý do masteru z chvíle, kdy přistává, a na repozitáři, kam několik sessions přistává práci každou hodinu, je to málokdy tentýž strom.

[ADR 0101](@/adrs/adr-0101.md) (navržené) říká jednou větou, co s tím Majordomus dělá, a [`docs/INTEGRATION.md`](@/docs/integration.md) jí začíná: nemerguje seznam pull requestů. Integruje do aktuálního masteru další prokazatelně bezpečnou změnu, ověří, že přistála, zahodí, co předpokládal, a rozhoduje znovu z toho, co tam je teď. Pravidlo, které to nese, je [project.integration-follows-the-current-master](@/rules/project-integration-follows-the-current-master-3.md). Zbytek článku je o tom, co každá z těch vět stojí a co přináší.

## Slovo forge se nečte

Forge má názor na každý pull request: příznak `mergeable`. Majordomus ho nikdy nečte. Tenhle repozitář řeší odvozené soubory vlastním merge driverem (`merge=derived`), deklarovaným pro každý klon zvlášť, který forge spustit neumí, takže forge označí za konfliktní skoro každý pull request.

Vztah k masteru proto rozhoduje git: `git merge-tree --write-tree` s drivery a `git check-attr merge` pro to, které cesty jsou odvozené, podle `.gitattributes` samotného masteru. Rozhoduje se přesně na headu, který forge nahlásil. Head, který se během obnovy pohnul, je `unknown` až do další obnovy, a stejně tak vztah, u kterého git neuměl říct, které cesty jsou odvozené; nikdy ne „nic není odvozené“. Vztah se ukládá do cache jen pod dvojicí plných id commitů a `unknown` se do cache neukládá nikdy.

Odpovědi mají jména, která říkají, co git našel. Head, jehož každý commit už na masteru je jako stejný patch, je `patch_ids_upstream`: přistál jinou cestou. Head, který master neobsahuje, ale jeho merge zapíše jeho vlastní strom, zatímco všechno, co master má a on ne, jsou merge commity, je `carries_master`. Jediná změna na masteru, kterou head neviděl, a je `behind`.

## Rozhodnuto dvakrát, pak compare-and-swap

`majordomus prs drain` mezi kroky nic nedrží. Pozoruje forge a sestaví frontu, vezme první pull request ve stavu `ready`, pozoruje znovu a jedná jen tehdy, když druhé rozhodnutí jmenuje tentýž master, tentýž head a pořád říká `ready`. Cokoli jiného se zapíše jako `stale_decision` a další krok začíná z nového pozorování.

Samotný čin je fast-forward masteru na head, bez vynucení. Zvolil ho vlastník 22. října 2026 (I3910) a důvod je v ochraně větve: ta nevyžaduje, aby byla větev aktuální, takže merge commit připnutý jen k headu by mohl přistát na master, který se po rozhodnutí pohnul, a dva executory by mohly každý přistát jeden, ten druhý se stromem, který nikdo neposoudil. Aktualizace refu bez vynucení je compare-and-swap, který vynucuje forge. Pokud master už není předkem headu, je odmítnuta s `Update is not a fast forward`, a master proto vždy drží přesně ten strom, který checky posoudily. To odmítnutí není nepovedené přistání: zapíše se jako `merge_failed` třídy `stale` a drain pokračuje dalším rozhodnutím.

Po činu přichází kontrola činu. Forge musí ukázat pull request jako mergnutý a stažený master musí být to, co bylo rozhodnuto. Přistání se zapíše s masterem před a po, se svou metodou a s commitem, kterým se master stal. Každý přepínač příkazu i příklad, který jde spustit, je na jeho vlastní stránce: [`majordomus prs drain`](@/docs/cli/prs/drain.md).

Poctivá cena je zapsaná také. Každé přistání odsune všechny ostatní pull requesty za master a každý z nich potřebuje master mergnout a checky pustit znovu: jeden pull request na jeden běh povinného checku.

## Vlak zaplatí běh jednou

[ADR 0129](@/adrs/adr-0129.md) (navržené) platí ten běh jednou za několik headů. Články vlaku jsou pull requesty navrstvené na sebe: druhý se aktualizuje na head prvního, ne na master, a říká to řádkem `Stacked on #N`. Checky všech článků běží zároveň, každý na headu, který už drží všechno pod sebou. Když se fast-forwarduje na nejnižší článek, master je ten článek, a další článek nad ním master obsahuje a fast-forwarduje se na něj také, na verdikt, který jeho head už má.

Druhé přistání nedělá bezpečným navrstvení. Dělá ho vztah, který git rozhodne znovu, když na článek přijde řada: jeho merge do masteru, který už drží článek pod ním, musí zapsat vlastní strom článku. Článek nad tím, který přistál až poté, co se jeho head pohnul, je `needs_refresh`, a článek nad tím, který byl zavřen bez merge, je `blocked`, dokud nerozhodne člověk. Červený článek stojí články nad ním jednu obyčejnou obnovu, což je to, co každý z nich stojí bez vlaku, a nikdy ne merge stromu, který nikdo neposoudil.

[ADR 0138](@/adrs/adr-0138.md) (navržené) udělalo z vlaku něco, na co se dá podívat. [`majordomus prs trains`](@/docs/cli/prs/trains.md) vypíše každý vlak s jeho kořeny, vrcholy, dalším článkem na řadě a u každého článku jeho pozici, hloubku a to, na čem stojí. Stejná odpověď je `GET /api/v1/pull-requests/trains` a MCP nástroj `majordomus_pull_request_trains` a Cockpit ji kreslí jako graf na `/cockpit/trains`. Všechno se jen čte; nic se nestahuje, nepushuje ani nepřesouvá.

## Top se posoudí dřív, než se pushne

Landing seat z článku [Křesla, ne jména](@/kresla-ne-jmena.md) přistává kombinované topy: jeden validační běh pro mnoho členů. 31. října 2026 se ukázalo, že ten běh byl první chvílí, kdy se na ně vůbec někdo podíval. Train 13, top o 29 členech, byl pushnut v 9:12 UTC, přestože lokální plán pre-push na něm hlásil čtyři selhané strukturní gaty; jeho validační běh selhal v těch čtyřech i dalších a pull request topu byl zavřen 1,6 hodiny po pushi. Train 13b se vrátil červený v pokrytí s 609 nepokrytými změněnými položkami. Train 13c nabral 16 členů, každého bez jediné, a od otevření pull requestu po merge mu to trvalo 3 hodiny 17 minut. Té noci dal vlastník měřítko česky: „pokud je min nez 1 merged PR/MR per 30 mins, tak je to fail produktu“.

Postup, který z toho vzešel, je v [`docs/INTEGRATION.md`](@/docs/integration.md) a jeho kroky jsou krátké:

<div class="overflow-x-auto" tabindex="0">

| krok | co vyžaduje |
|---|---|
| člen nastupuje | posouzený na vlastním headu mergnutém s aktuálním masterem; zrušený běh není verdikt |
| skladatel pushuje | jen top, který na mergnutém a odvozeném stromu prošel fmt, clippy, testy crate a naplánovanými gaty |
| hook pre-push | odmítne push větve `integration/train-*`, jejíž gaty před pushem selžou |
| člen blokuje | hned odchází do dalšího vlaku, ledaže je jeho oprava malá a hotová; pak oprava jede v topu jako vlastní commit, který člena jmenuje |
| top zčervená | každý nález se přes blame přičte členovi, který ho zavedl, a tito členové odcházejí |
| session pokračuje | než bude jednat podle dřívějšího rozhodnutí, přečte znovu master, heady a board |

</div>


Třetí řádek je blokující pravidlo [project.a-push-runs-what-ci-would-find-first](@/rules/project-a-push-runs-what-ci-would-find-first-3.md): na vlastní větvi člena hook jen hlásí, protože tam červený běh CI stojí jeden běh; na topu odmítá, protože na něj čekají všichni členové.

## Merge nesmí dokazovat víc než jeho head

Publikovaný web počítá, co které přistání dodalo, odvozeně z historie trunku v commitu, ze kterého byl postaven, a kontrola homepage odmítne pohled na produkt, jehož počty se od toho liší. Merge commit je součástí té historie a v době, kdy se pull request posuzuje, ještě neexistuje.

17. listopadu 2026 jmenoval titulek topu #3077 issues, které jeho head nedokazoval. Jeho merge napočítal o dvě issues víc než jeho head, validace masteru selhala v jobech site, site-probe a interactions a ve dvou casech suity a opravil ji #3084. Mezi 1. a 17. listopadem přistálo na master devatenáct commitů typu „derive delivery observed at the merge of“, které dorovnávaly podobné merge.

Od I4634 se merge čte dřív, než existuje. [`majordomus plan delivery`](@/docs/cli/plan/delivery.md) s `--at`, `--merge-title`, `--merge-branch` a `--merge-number` čte commit jako merge, který forge zapíše, a říká to zdrojem `anticipated_merge`. Gate `merge-delivery` se ho ptá na testovacím merge pull requestu a odmítne ho, s exit 10, když se počet mergnutých nebo vydaných liší od commitnuté projekce, a jmenuje každé issue, které by se pohnulo, jeho příčinu a nápravu. Vlastní merge landing seatu do topu teď jmenují svůj pull request a větev (`Merge #<n> (<branch>) into the combined top on <sha>`), takže head topu dokazuje své členy dřív, než top přistane. Jak se dodávka čte, popisuje [`docs/PLANNING.md`](@/docs/planning.md).

## To, co ukazuje GitHub, jde za přistáním

Přistání, které změní záznam plánu, nechá issues a milníky na GitHubu pozadu přesně o tuhle změnu. Do 12. října 2026 ji aplikoval člověk a master zčervenal v den, kdy byl ten člověk zaneprázdněný déle, než trvá okno. Teď každý push do masteru spustí workflow, který se zeptá, co GitHub ještě neukazuje, aplikuje to a výsledek prokáže gatem, který spouští i validace. Drží `issues: write` a nic širšího, běží vždy jen jeden, nikdy se neruší a bez spustitelného souboru v Rustu odmítne cokoli aplikovat. Pravidlo je [project.the-projection-is-applied-at-landing](@/rules/project-the-projection-is-applied-at-landing-2.md).

## Co hotové není

[ADR 0101](@/adrs/adr-0101.md), [ADR 0129](@/adrs/adr-0129.md) a [ADR 0138](@/adrs/adr-0138.md) jsou pořád `proposed`. Praxe přesto platí, protože pravidla, která ji nesou, jsou aktivní a blokující.

Executor rozhoduje o každém článku vlaku podle toho, co o něm říká git, a vlak sám nestaví: připraví ho ten, kdo heady aktualizuje. Kombinovaný top je čin landing seatu, ne executoru, a jeho záznamem je jeho pull request. `prs drain --continuous` zůstává odmítnutý, dokud auditní stopa nedrží pět ověřených merge od posledního, který ověřit nešlo.

Lokální posouzení topu je omezené strojem, na kterém běží. Hostitel s macOS není Linux, na kterém běží CI, takže case, který tam projde, může v CI selhat, a UI audit a sondu webu posuzuje jen CI. Pod 35 GiB volného disku spustitelný soubor topu nikdo nestaví a jedinými soudci crate jsou pak joby CI pro pokrytí a Rust; skladatel to v pull requestu topu řekne. A pull request s novým titulkem nespustí žádný validační běh, takže odmítnutí `merge-delivery`, které jmenuje jeho titulek, žádá, aby se běh zopakoval ručně.
{% endraw %}
