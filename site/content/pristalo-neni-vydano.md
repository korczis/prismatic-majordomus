+++
title = "Přistálo není vydáno"
description = "Práce na masteru nikomu nepomůže, dokud není ve vydání, a vydání nikomu nepomůže, dokud ho nenabízí každý povrch. Jak Majordomus měří verzi z veřejného kontraktu, dává zapisovači spouštěč a tagu vlastníka, měří, jak dlouho přistálá práce čeká, a drží web u vydání, které bylo publikováno."
template = "page.html"
[extra]
lang = "cs"
translated_from = "landed-is-not-released/"
source_digest = "97cd11f7e755ad690ad00e7c7358ab0a329fce3a212a4f59cab15b0d5327a43b"
related = ["napsano-jednou-odvozeno-vsude/", "automatizace-je-schopnost/"]
[extra.translations]
en = "landed-is-not-released/"
+++
{% raw %}

Změna, která se dostala do masteru, je pro session, která ji udělala, hotová. Pro všechny ostatní ještě neexistuje: instalátor si vybírá vydání, ne commit, a web, archivy i changelog mluví o vydáních. Mezi přistáním a vydáním leží čtyři otázky a na tomhle repozitáři na každou z nich jednou padla špatná odpověď, zatímco všechny checky zůstaly zelené. Jakou verzi vydání dostane? Kdo ho vydá? Jak dlouho práce čekala? A nabízí každý povrch to, co bylo publikováno?

## Verze se měří, netvrdí

`feat:` znamená minor a `fix:` znamená patch, podle konvence. Ta konvence popisuje, čemu autor věřil, ne co může volající pořád volat. Mezi `v0.3.1` a `0.4.0` zmizel z příkazové řádky příkaz `majordomus scope classify` a všechny gaty zůstaly zelené, protože se na povrch žádný gate nedíval.

[ADR 0051](@/adrs/adr-0051.md) (navržené) přesunulo rozhodnutí na povrch samotný. Registr schopností je jediná deklarace, jejímiž projekcemi jsou MCP, HTTP, OpenAPI i příkazová řádka, a jeho vygenerovaný soubor je commitnutý v každém commitu i v každém tagu, takže dvě vydání jde porovnat, aniž by se kterékoli z nich stavělo. Porovnává se to, čeho se volající může držet: identita schopnosti, její nástroj, její cesta, její příkaz a obě její schémata. Schémata se porovnávají jako kontrakty, v obou směrech. Vstup, který přijme víc, je kompatibilní, a vstup, který víc vyžaduje, je rozbíjející; výstup, který slibuje méně, je rozbíjející. Omezení, pro které porovnávač nemá pravidlo, se počítá jako rozbíjející, místo aby se hádalo, protože falešný major je spor, který jde vyhrát, a falešný patch je volající, který to zjistí tím, že se rozbije.

[`majordomus release analyze`](@/docs/cli/release/analyze.md) dá verdikt a `--explain` řekne, proč se každý pohyb počítá. Gate `version-surface` odmítne změnu, jejíž deklarovaná verze je nižší, než vyžaduje její povrch, dřív, než přistane. Pravidlo je [project.the-version-is-measured](@/rules/project-the-version-is-measured-2.md) a changelog není soubor, který by kdokoli psal: je to jedna typovaná hodnota, kterou tentýž modul vykreslí na příkazové řádce, přes HTTP i přes MCP.

## Zapisovač potřebuje spouštěč a tag vlastníka

Měření fungovalo, gate fungoval a zapisovač, [`majordomus release bump`](@/docs/cli/release/bump.md), fungoval také. Do 15. září 2026 ale hledání v repozitáři našlo `release bump` jen uvnitř chybových hlášek, které radily člověku. Úplný, otestovaný mechanismus, který nemá kdo spustit, je v CI k nerozeznání od zapojeného.

Spouštěčem je workflow, který se ptá při každém pushi, který může pohnout povrchem, a podle hodin, spustí analýzu, a když je deklarovaná verze příliš nízká, zvedne ji, provede derive a otevře pull request. Netaguje. Tag spouští release pipeline a jeho vytvoření je rozhodnutí; case 353 odmítne variantu workflow s připojeným `git tag`. Od 16. října 2026 má to rozhodnutí vlastníka: release seat z článku [Křesla, ne jména](@/kresla-ne-jmena.md) vydává, kdykoli master drží přistálou práci za posledním tagem, ne jednou za milník. Tag pořád čeká, až `ci` samotného tagovaného commitu skončí úspěchem.

## Jak dlouho práce čekala

Pravidlo „vydávej, kdykoli je co vydat“ je rytmus, ne měření. Master mohl držet den přistálé práce za posledním tagem, zatímco všechny checky, brief, doctor i obrazovka dodávky zůstávaly zelené. `release.currency` (I3070) je to měření a každý povrch, který ho ukazuje, čte jednu odpověď: `majordomus run release.currency`, `GET /api/v1/release/currency`, MCP nástroj `majordomus_release_currency`, brief, doctor a obrazovku dodávky v UI.

Skládá se ze tří čtení gitu, provedených ve chvíli dotazu:

<div class="overflow-x-auto" tabindex="0">

| čtení | co to je |
|---|---|
| poslední vydání | novější z nejnovějšího záznamu vydání a nejnovějšího tagu `v*`, který trunk obsahuje, protože tag se pushuje dřív, než přistane jeho záznam |
| přistálá práce | každý commit trunku za tím vydáním kromě merge a commitů vydání |
| čekání | stáří nejstaršího přistání, které přineslo cokoli jiného, od chvíle, kdy ho trunk poprvé držel |

</div>


Poslední čtení je to záludné. Kombinovaný top se skládá hodiny a přistává fast-forwardem, takže jeho commity jsou starší než jeho přistání. Čekání se čte z reflogu remote-tracking trunku klonu, který přistání neuvidí dřív, než přistane: dolní mez. Kde reflog jeho příchod neukazuje, třeba v čerstvém klonu, použije se čas commitu a odpověď říká „nanejvýš“: horní mez. Vlastní čas merge z forge se zvažoval a 21. října 2026 změřil; reflog viděl každé z posledních čtyř přistání 12 až 94 sekund po něm, proti prahu šesti hodin, a jeho čtení nestojí žádnou síť.

Postoj je `current`, když za vydáním nic nepřistálo, `owed`, když ano, `overdue` po šesti hodinách podle reflogu a `unknown` s důvodem. Samotná mez nic neudělá `overdue`, takže top, který právě přistál, nečte jako `overdue` kvůli hodinám, které trvalo ho složit.

## Nejdřív tag, pak záznam

Záznam vydání nese to, co je známé až po publikaci: jména archivů, jejich digesty a stránku vydání. Nejde ho proto napsat před tagem a navrhuje se až po publikaci na `release/record-<tag>`, kde jeho pull request potřebuje vlastní celý běh. Až do I2054 gate, který odmítá publikovaný tag bez záznamu, ho v tom okně odmítal na každém headu: 8. října 2026 kvůli tomu zčervenaly čtyři pull requesty o něčem úplně jiném. Teď je tag, jehož záznam navrhuje dost čerstvá větev nebo jehož release běh forge ukazuje, `pending` a projde, nejdéle jeden den. Po té lhůtě se tag bez záznamu odmítá na každém headu. Postup je v [`docs/DISTRIBUTION.md`](@/docs/distribution.md).

## Web nabízí, co bylo publikováno

12. října 2026 byl v 9:43 UTC otagován v0.21.0, jeho šest archivů bylo publikováno a v 10:23 byl na webu jeho `releases/latest.json`, podle kterého si vydání vybírá instalátor. Homepage vedle instalačního příkazu dál nabízela 0.20.0 tak dlouho, jak dlouho trvalo, než záznam doputoval do masteru, hodinu nebo dvě. Každý check četl jeden povrch a každý povrch měl pravdu o svém vlastním zdroji. 6. listopadu se totéž stalo na kanálu předběžných vydání: vyšla alpha.10 a tři deploye masteru toho večera postavily hero znovu jako alpha.9 a dokument alpha.10 z webu odstranily.

Pravidlo [project.the-site-offers-the-release-it-published](@/rules/project-the-site-offers-the-release-it-published-1.md) to končí jedním odvozením. Build webu vezme novější ze dvou čtení jednoho faktu, nejnovější záznam vydání a `releases/latest.json`, který už servíruje publikovaná větev, zapíše výsledek do `build.json` a každá stránka, která jmenuje vydání, čte to a nic jiného; předběžné vydání vedle něj se odvozuje stejně. Deploy ponechá každý dokument vydání, který publikovaný web servíruje a build nenese. Build, jehož stránky, `build.json` a servírovaná metadata se neshodnou, je odmítnut dřív, než se pushne. Po každém deployi se živá homepage, `/releases/latest.json` a nejnovější vydání na GitHubu přečtou společně: jedna verze projde, neshoda mladší než deklarované okno je publikace na cestě a starší selže. Od I4530 se stránka čte také tak, jak ji vidí člověk: `scripts/release-probe` po každém deployi i po každém vydání vykreslí publikovanou homepage ve skutečném prohlížeči, drží její pás důvěry, odznak v navigační liště, hero i patičku u toho, co bylo publikováno, a snímek obrazovky ponechá jako artefakt běhu.

## Co hotové není

[ADR 0051](@/adrs/adr-0051.md) a [ADR 0131](@/adrs/adr-0131.md) jsou pořád `proposed`; pravidla, která je nesou, jsou aktivní a blokující.

`release.currency` hlásí a neodmítá: doctor varuje při `owed` a `overdue` a nic nezastaví přistání proto, že vydání má zpoždění. Tag je pořád rozhodnutí, které dělá release seat, a záznam po každé publikaci pořád potřebuje vlastní pull request a běh; lander takový pull request znovu otevře, aby se jeho běh spustil, protože token workflow, který ho otevřel, žádný běh nespustí. Až jeden den gate věří větvi se záznamem, ne mergnutému záznamu. A čerstvý klon, třeba runner CI, nemá reflog svého trunku, takže tam je čekání vždy jen horní mez.

Manuálem je [`docs/RELEASE.md`](@/docs/release.md) pro verzi a changelog a [`docs/DISTRIBUTION.md`](@/docs/distribution.md) pro tag, pipeline a záznam.
{% endraw %}
