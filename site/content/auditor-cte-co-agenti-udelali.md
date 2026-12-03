+++
title = "Auditor čte, co agenti udělali"
description = "Průběžné řízení AI ve vývoji softwaru: co repozitář, na který dohlíží Majordomus, ukáže recenzentovi nebo auditorovi o práci AI agentů, kde tyto důkazy leží, kterým povinnostem EU AI Actu a ISO/IEC 42001 v oblasti dokumentace a kvality zčásti slouží, a co Majordomus nedělá."
template = "page.html"
[extra]
lang = "cs"
translated_from = "an-auditor-reads-what-the-agents-did/"
source_digest = "10826dc963987f7ae00742a61bc44e73466da76c07d3a4d98b12c734db8bd60d"
related = ["dokumentace-kterou-lze-odmitnout/", "mlceni-neni-verdikt/"]
[extra.translations]
en = "an-auditor-reads-what-the-agents-did/"
+++
{% raw %}

Tým, který vyvíjí software s AI agenty, dostane dřív nebo později otázku, jak je řídí: od zákazníka, od vlastního vedení a někdy od auditora. Obvyklá odpověď je dokument se zásadami a dotazník vyplněný zpětně. Majordomus dává jiný druh odpovědi. Vede záznam o tom, co každý agent směl měnit, podle jakých pravidel pracoval, kdy a proč bylo odmítnuto jeho tvrzení, že je hotovo, a co ověřilo práci, která byla přijata. Každý zápis přidá nástroj ve chvíli, kdy práce projde některým z jeho příkazů, a čas, commit i verdikt v něm jsou spočítané, ne napsané; důvody a poznámky v něm jsou ale pořád slova agenta.

To je průběžné řízení vývoje softwaru s AI, a nic víc. Majordomus organizaci nezajistí soulad s žádným zákonem a tato stránka níže říká, kam jeho důkazy patří, kam ne a kde jsou uložené.

## Co záznam obsahuje

Každá položka odkazuje na garanci, která ji uvádí; stránka každé garance jmenuje test, který ji má dokázat, a běh, který to naposledy udělal.

- **Rozsah, deklarovaný při startu tasku (úkolu).** Task jmenuje cesty, které smí měnit ([task s rozsahem](@/guarantees/scoped-task.md)). Změna mimo ně je při `check` i při `finish` pojmenované selhání, ne varování ([vynucení rozsahu](@/guarantees/scope-enforcement.md)).
- **Pravidla, která platí.** Politika a profily jsou v repozitáři jednou, ve vrstvě `.ai/`, a promítají se do instrukčních souborů každého poskytovatele, kterého politika uvádí, například Claude Code, Codex nebo Gemini CLI ([generování projekcí](@/guarantees/projection-generation.md)). `majordomus check --explain` vypíše platnou politiku a profil, pod kterými jeden task běží.
- **Tvrzení „hotovo“ se vyhodnocuje, nebere se na víru.** `finish` posoudí [kontrakt dokončení](@/guarantees/finish-contract.md): rozsah, stav, otevřené blokující problémy, poznámku k dokončení a ověřovací příkaz, který sám spustí a zaznamená jeho návratový kód a strom, nad kterým běžel. Každé odmítnuté dokončení se zaznamená s tvrzeným výsledkem a pravidly, která ho odmítla ([odmítnutí se zaznamená](@/guarantees/finish-refusal-is-recorded.md)).
- **Rozhodnutí i s důvody.** Rozhodnutí se zaznamená s taskem, s commitem, u kterého padlo, a s důvodem, a místo úpravy ho nahradí pozdější záznam ([záznam rozhodnutí](@/guarantees/decision-record.md)). Záznam bez tasku, commitu nebo důvodu se ohlásí, ale neblokuje ([úplnost rozhodnutí](@/guarantees/decision-attribution.md)). Handover (předávací záznam) nese to, co potřebuje další session ([předávací záznam](@/guarantees/handover-record.md)).
- **Ledger, do kterého se jen přidává.** Start tasku, odmítnuté i přijaté dokončení, rozhodnutí a handover jsou každý řádkem ledgeru (deníku událostí); poškozený řádek je selhání, ne přeskočený záznam ([integrita ledgeru](@/guarantees/ledger-integrity.md)). Řádek jmenuje session, která ho zapsala, tak, jak byla zadána, bez ověření ([přiřazení záznamu](@/guarantees/record-attribution.md)), a `majordomus history` ledger vypíše i s taskem a commitem ([čtení ledgeru](@/guarantees/history-ledger-read.md)).
- **Co člověk zadal, zůstává soukromé.** Prompty, které člověk napsal, lze kvůli kontinuitě zachytit, dnes z Claude Code. Archiv je omezený, čitelný jen pro svého vlastníka, známé tvary přihlašovacích údajů se v něm před zápisem začerní a do gitu se nedostane ([kontinuita promptů](@/guarantees/prompt-continuity.md)). Prompt může obsahovat osobní údaje, proto je to záměr.

## Kde záznam leží

To by měl auditor vědět dřív, než se na cokoli z toho spolehne. Ledger, rozhodnutí, handovery i zachycené prompty jsou lokální stav checkoutu: leží v `.ai/local/` v pracovní kopii, kde práce probíhala, git je ignoruje a čerstvý klon je nemá ([lokální stav](@/guarantees/local-state-ignored.md)). Celou stopu tedy lze přečíst v tom checkoutu nebo z kopie jeho stavu, kterou si organizace rozhodne uchovat.

Ke všem ostatním se s repozitářem dostane méně. Historie gitu nese každou změnu a pull requesty, které ji posoudily. Zaznamenané běhy CI nesou verdikty testů. Když se epizoda uzavře, zapíše se z gitu a ledgeru do sledovaného stromu neměnný záznam session, který se commitne spolu s prací a jmenuje její commity, tasky a handovery ([záznamy session](@/guarantees/session-records.md)); samotná odmítnutí a ověřovací běhy zůstávají v ledgeru checkoutu. Uchovat tento stav tak dlouho, jak se na něj může audit ptát, je rozhodnutí organizace, ne něco, co Majordomus udělá sám.

## Podívejte se, jak to probíhá

Případ užití [Show an auditor what the agents did](@/use-cases/show-an-auditor-what-the-agents-did.md) projde tyto kroky se skutečným nástrojem v jednorázovém repozitáři pokaždé, když se odvozují data webu. Task si nárokuje `lib`. Agent upraví i soubor v `docs` a `check` ho jmenovitě odmítne. Agent tvrdí, že je hotovo, aniž by jmenoval cokoli, co to ověří, a `finish` odmítne a jmenuje pravidlo. S ověřením, které projde, `finish` přijme. Pak `history` vypíše task, rozhodnutí, handover, odmítnutí i přijetí a `decision list` vypíše, co se rozhodlo a proč. Kdyby cokoli z toho přestalo pro nástroj platit, data webu by se neodvodila a tato stránka by se znovu nesestavila.

[Výzva](@/challenge.md) přehrává delší zaznamenaný běh stejného druhu a [kontrakt](@/contract.md) říká, co `finish` posuzuje.

## Kam tyto důkazy patří v EU AI Actu

Nařízení (EU) 2024/1689, akt o umělé inteligenci, ukládá povinnosti hlavně poskytovatelům a zavádějícím subjektům AI systémů a dále dovozcům, distributorům a poskytovatelům obecných modelů AI. Nejtěžší dopadají na vysoce rizikové systémy, zatímco zákazy, povinnost gramotnosti v oblasti AI a povinnosti transparentnosti platí šířeji. Tým, který v práci používá AI agenty pro vývoj kódu, je jejich zavádějícím subjektem, takže se na něj vztahuje povinnost gramotnosti v oblasti AI podle článku 4; agenti pro vývoj kódu sami o sobě vysoce rizikovými systémy nejsou. Vývoj softwaru s nimi z tohoto softwaru sám o sobě AI systém nedělá, ani z týmu jeho poskytovatele.

Pokud tým vysoce rizikový AI systém skutečně vyvíjí, týká se toho, jak se vyvíjí, několik požadavků, v článcích 9 až 15 a 17. Takový záznam je částečným důkazem pro dva z nich:

- **Článek 11 s přílohou IV, technická dokumentace.** Příloha IV žádá mimo jiné popis vývojového procesu a použitých postupů validace a testování. Ledger, kontrakty dokončení a ověřovací běhy dodají část tohoto popisu: datované záznamy o tom, jak byla každá změna vymezena, ověřena a přijata. Nepopisují návrh systému, data, metriky ani řízení rizik a nejsou podepsanými zprávami o testech, které příloha IV žádá také.
- **Článek 17, systém řízení kvality.** Poskytovatel vede písemné postupy pro návrh, vývoj, řízení kvality, přezkoumání, testování a validaci a vede záznamy. Politika v repozitáři může být součástí těchto písemných postupů a odmítnuté dokončení ukazuje jeden z nich vynucený. Uchovat záznamy po dobu, kterou akt vyžaduje, je na organizaci, jak vysvětluje oddíl výše.

Mimo akt žádá ISO/IEC 42001, norma systému řízení pro organizace, které AI vyvíjejí nebo používají, dokumentované informace a provozní řízení procesů souvisejících s AI. Tento záznam je důkazem takového řízení ve vývoji softwaru; audit podle normy pokrývá celý systém řízení.

Dva články se tu často citují a nesedí. Článek 12, uchovávání záznamů, žádá, aby vysoce rizikový AI systém dokázal automaticky zaznamenávat události vlastního provozu, a článek 14, lidský dohled, žádá, aby byl takový systém navržen tak, aby na něj lidé mohli za provozu dohlížet. Oba jsou požadavky na systém, který tým postaví a nasadí. Majordomus zaznamenává, jak byli agenti pro vývoj kódu použiti při vývoji softwaru; nezaznamenává provoz tohoto softwaru po nasazení ani na něj nedohlíží, a protože agenti nejsou vysoce rizikovými systémy, tyto dva články nejsou tím, na co jeho záznam odpovídá.

Tato stránka cituje články, ne termíny: harmonogram použitelnosti aktu se reviduje a termíny patří do právního posouzení, ne sem.

## Co nedělá

- **Není to právní posouzení.** Neklasifikuje riziko, neprohlašuje shodu a nenahrazuje auditora. Dává auditorovi důkazy, které může ověřit, a posuzuje je pořád on.
- **Vidí repozitář, ne organizaci.** Nevede soupis AI nástrojů, které firma používá jinde, a neodhaluje používání AI mimo repozitáře, na které dohlíží.
- **Posuzuje práci na svých branách, ne každý krok.** Nic nekontroluje ani neodmítá jednotlivé volání nástroje během práce agenta. Nástroj zaznamenává, co projde jeho příkazy, rozsah se posuzuje při `check` a `finish` a překryv rozsahů dvou pracovníků se hlásí, neblokuje. Zbytek uvádí stránka [Limitations](@/limitations.md).
- **Záznam za vás neuchová ani neochrání.** Celá stopa zůstává v checkoutu, kde práce probíhala, a ledger je obyčejný soubor bez podpisu. Uchovávání, zálohy, chráněné větve a CI jsou to, co musí přidat organizace, aby záznam vydržel a sdílená část se nedala přepsat.

Mění ale pořadí věcí. Důkazy o tom, jak AI agenti pracovali, se nesbírají pro audit zpětně; existují proto, že bez nich práci nešlo přijmout.
{% endraw %}
