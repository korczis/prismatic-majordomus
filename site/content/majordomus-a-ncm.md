+++
title = "Majordomus a NCM: co který uchovává a co jsme nesrovnávali"
description = "NCM od BioCortexAI je dlouhodobá paměť pro AI asistenty i kódovací agenty, nezávislá na modelu. Majordomus hlídá, aby otevřená otázka blokovala dokončení i poté, co rozdělanou práci v repozitáři převezme další agent. Souměrné srovnání obou, výsledky NCM 2 podle Lupa.cz i s tím, co neuvádějí, a proč nezveřejňujeme žádné pořadí ve vybavování."
template = "page.html"
[extra]
lang = "cs"
translated_from = "majordomus-vs-ncm/"
source_digest = "f59ad540390517fb1944391292fc43bac92de4339a9f20930c322292fba20a6c"
related = ["session-skonci-prace-ne/"]
[extra.translations]
en = "majordomus-vs-ncm/"
+++
{% raw %}

Dne 4. prosince 2026 Lupa.cz informovala o druhé generaci NCM, dlouhodobé paměti pro AI asistenty od firmy BioCortexAI. NCM i Majordomus se zabývají tím, co AI pracovník ví, když relace skončí, a otázka, jak spolu souvisejí, je tedy na místě. Stručná odpověď: řeší sousední problémy. Tato stránka srovnává, co který z nich deklaruje nebo dělá, údaje výrobce drží ve vlastním rámečku a otevřeně říká, co zatím nikdo nevyzkoušel.

## K čemu který slouží

Sloupec NCM shrnuje, co deklaruje výrobce, čteno 5. prosince 2026. Sloupec Majordomus popisuje chování, které si dnes můžete spustit z hlavní větve.

<div class="overflow-x-auto" tabindex="0">

| | BioCortexAI NCM 2 (jak ji popisuje výrobce) | Majordomus (chování na hlavní větvi) |
|---|---|---|
| **Problém uživatele** | Jazykový model si sám nic nepamatuje a kontext skládá při každém volání znovu. NCM uchovává zkušenost uživatele napříč sezeními, tématy i modely, takže si asistent pamatuje. | Rozdělanou práci v repozitáři převezme nová AI relace nebo jiný agent. Majordomus hlídá, aby se nedokončený stav předal a aby úkol s otevřenou otázkou nešel uzavřít jako hotový. |
| **Co se uchovává** | Vzpomínky v lokální asociativní paměti nezávislé na modelu, s krátkodobou a dlouhodobou vrstvou a s pravidelnou konsolidací. Vybavuje se podle asociací, ne vyhledáváním textu, a celý stav lze vyexportovat do souboru `.ncm`. | Čitelné záznamy ve vrstvě `.ai/` repozitáře. Předání obsahuje cíl, současný stav a další krok a větev, commit a změněné soubory se dopočítají z gitu, nikdo je nepíše ručně ([`docs/claims/handover-record.md`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/docs/claims/handover-record.md)). Otevřená otázka je očíslovaná položka, která si pamatuje, který úkol ji položil. |
| **Kdy se použije** | Průběžně: když uživatel píše v chatu nebo programuje, paměť vybaví související vzpomínky a předá je modelu, podle výrobce včetně dřívějších chyb a jejich řešení. | Na hranicích úkolu: `start` ukáže předchozí předání, `check` vypíše, co brání přijetí, a `finish --outcome completed` se odmítne, dokud je otázka otevřená. |
| **Deklarované integrace** | Rozšíření prohlížeče pro ChatGPT, Claude, Gemini, Perplexity a Grok, lokální modely v Ollamě a MCP server pro programovací nástroje a agenty: Claude Code a Desktop, Codex, Cursor, VS Code, Copilot, Antigravity, n8n a další (výčet výrobce). | Nástroj pro příkazovou řádku a nad stejným registrem schopností MCP server a HTTP API ([MCP](@/docs/mcp.md)). Běží vedle agenta, kterého už používáte, a sám nikdy model nevolá. |
| **Co se stane s otevřeným rozhodnutím** | Zdroje to neuvádějí. Výrobce píše, že NCM drží protichůdné údaje i s jejich časovým pořadím a ví, který z nich platí teď. O zdržení práce kvůli nezodpovězené otázce se nezmiňuje ani jeden zdroj a my jsme to nezkoušeli. | Blokuje dál. Po `handover --close` a novém `start` skončí `check` i `finish --outcome completed` kódem 10, dokud otázku někdo nezodpoví. Ukončit úkol jako `blocked` jde dál a další úkol smí zodpovědět i otázku, kterou sám nepoložil. |
| **Jaký důkaz si lze prohlédnout** | Výsledky NCM 1 a NCM 2, jak je uvedla Lupa.cz (níže), bez zveřejněné velikosti vzorku, korpusu, hodnotitele a nejistoty. Výrobce dále uvádí dva záznamy na Zenodu, které jsme neposuzovali, a nabízí zkušební verzi zdarma. | Záznam skutečného běhu scénáře se všemi příkazy, exit kódy a úplným výstupem, veřejná sada testů ve veřejném repozitáři a příkaz, kterým si běh zopakujete v jednorázovém repozitáři (další oddíl). |

</div>


Na co se výsledek Majordomusu vztahuje: úložiště otevřených otázek patří jednomu checkoutu a zaznamenaný scénář navazuje na předchozí předání ve stejném worktree a na stejné větvi. Přenos předání na jiný stroj je samostatný, výslovný krok ([`docs/CONTINUITY.md`](@/docs/continuity.md)). Nejde o automatickou kontinuitu v jakémkoli repozitáři na jakémkoli stroji.

## Ověřte si stranu Majordomusu sami

Případ užití [předat práci s otevřenou otázkou a nechat ji blokovat](@/use-cases/carry-a-blocker-across-a-handover.md#handover) ukazuje záznam skutečného běhu, ne živé spuštění ani simulaci. První pracovník položí otázku a uzavře svůj úkol do předání. Další pracovník začne navazující úkol a v `question list` vidí tutéž otázku. Jeho `check` skončí kódem 10 a jeho `finish --outcome completed --verify-command 'test -d .ai'` také. Ten `--verify-command` je jediná zástupná kontrola, která sama prošla, ne sada testů. Odmítnutí vypsalo dvě nesplněné podmínky, ne jednu: nezodpovězenou otázku a chybějící poznámku nebo předání k aktuálnímu úkolu.

Zopakujte si ho v jednorázovém repozitáři, nikdy ne ve vlastním checkoutu:

```sh
majordomus usecase run carry-a-blocker-across-a-handover
```

Chování drží [`test/cases/50_blocker_across_handover.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/test/cases/50_blocker_across_handover.sh), odkázaný na commit, ze kterého byla tato stránka sestavena. Test navíc zúží kontrolu zpátky na aktivní úkol a čeká, že se únik vrátí, takže by proti chování, které má odmítat, neprošel. Samotná kontrola je v [`lib/check.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/lib/check.sh) a [`test/cases/94_use_cases.sh`](https://github.com/korczis/prismatic-majordomus/blob/@source-ref@/test/cases/94_use_cases.sh) porovnává běh, který web ukazuje, s tím, který zaznamenal generátor.

## Převzaté údaje: NCM 1 a NCM 2

<div class="not-format my-6 flex gap-3 rounded-base border p-4 text-sm border-brand-subtle bg-brand-softer text-fg-brand-strong" role="note">
<span class="font-mono text-xs font-semibold uppercase tracking-wide">Important</span>
<div class="min-w-0 flex-1">

Jde o výsledky benchmarku NCM 2 od BioCortexu, jak je uvedla Lupa.cz (Jan Sedlák, 4. prosince 2026). Neměřili jsme je a 5. prosince 2026 je nezveřejňovala ani jedna stránka BioCortexAI. Srovnávají pouze NCM 2 s NCM 1. Nejde o srovnání s Majordomusem a nic na tomto webu se proti nim nevynáší.

</div></div>


<div class="overflow-x-auto" tabindex="0">

| Co se hodnotilo, slovy Lupy | NCM 1 | NCM 2 |
|---|---:|---:|
| Odpovědi přímo podpořené pamětí | 56 % | 78 % |
| Případy, kdy byla relevantní hned první vybraná vzpomínka | 34 % | 53 % |
| Kroky s alespoň jednou výrazně užitečnou vzpomínkou | 63 % | 82 % |
| Celková pomoc na krok, součet přes všechny vzpomínky | 127 % | 222 % |
| Velikost vzorku (n) | neuvedeno | neuvedeno |
| Korpus nebo sada úloh | neuvedeno | neuvedeno |
| Hodnotitel (lidé, nebo model) | neuvedeno | neuvedeno |
| Nejistota (interval, opakované běhy) | neuvedeno | neuvedeno |

</div>


Poslední údaj sčítá všechny vzpomínky, které kroku pomohly, protože jednomu kroku může pomáhat víc vzpomínek najednou. Může proto překročit 100 % a není to přesnost ani podíl. Lupa neuvádí, jak se pomoc boduje, a řádky počítají různé věci (odpovědi, případy, kroky), aniž by bylo řečeno, zda mají společný jmenovatel.

Týž článek cituje Michala Seidla, spoluzakladatele a hlavního výzkumníka BioCortexAI, podle něhož se kapacita paměti zvýšila až stonásobně. Jde o jeho výrok o NCM 2 vůči NCM 1. Ani jeden zdroj kapacitu nedefinuje: neříká, v jaké jednotce je, jak se měřila, ani jak se při takové velikosti drží kvalita vybavování. Jediné východisko, které výrobce uvádí, je, že první generace pojme zhruba dva roky konverzací při padesáti iteracích denně.

## Vlastní benchmark paměti Majordomusu

Benchmark paměti na veřejných datech xmemory máme rozpracovaný. Na hlavní větvi ale zatím není ani jeho měřicí nástroj, ani funkce vybavování, kterou měří, a proto žádné skóre vyhledávání nezveřejňujeme. Zveřejňujeme běh scénáře předání práce: to je kontrakt splněno/nesplněno při dokončení úkolu, ne měření kvality vybavování.

## Tři otázky, tři odpovědi

- **Přenos osobního kontextu mezi asistenty.** Na to je NCM stavěná: jedna paměť sdílená ChatGPT, Claude, Gemini i lokálními modely. Majordomus tohle nedělá. Osobní ani konverzační paměť neuchovává.
- **Předání rozpracovaného úkolu v repozitáři.** Na to je stavěný Majordomus a jeho hlavní větev spouští konkrétní chování popsané výše: předání je záznam a otevřená otázka brání dokončení i dalšímu agentovi. NCM deklaruje podporu programovacích agentů přes MCP a vybavuje související historii včetně dřívějších chyb. Jak se zachová při předání s otevřenou otázkou, jsme nezkoušeli, a to, že jsme to nezkoušeli, neznamená, že to neumí.
- **Kdo lépe vybavuje z paměti.** To nevíme. Přímé srovnání kvality vybavování jsme neprovedli. Výsledky NCM pocházejí od výrobce bez zveřejněné metodiky a Majordomus z hlavní větve žádné skóre vyhledávání nezveřejňuje. Rozhodnout to může jen společný experiment, ne počet zelených fajfek.

## Co by umožnilo společný experiment

Stejná data se správnými odpověďmi, která smějí obě strany legálně spustit i zveřejnit. Stejná úloha a stejné okamžiky, kdy padne otázka. Stejný model pro odpověď a stejný rozpočet kontextu. Stejná metrika se jmenovatelem a intervalem, kterou předem pevně určený hodnotitel posuzuje, aniž ví, který systém hodnotí. Stejné podmínky pro oba: každý produkt spuštěný tak, jak se dodává, nebo oba spuštěné nezávislou třetí stranou, se zveřejněným záznamem každé otázky. Do té doby žádné pořadí nezveřejníme.

Nástroj, který na stejných otázkách spouští Majordomus vedle lokální NCM, je v revizi jako pull request #3491. Na hlavní větvi není a tato stránka z něj neuvádí žádný výsledek.

## Jedním odstavcem pro kolegu

> NCM od BioCortexAI a Majordomus řeší sousední problémy. NCM je dlouhodobá paměť nezávislá na modelu, která běží lokálně: přes rozšíření prohlížeče a MCP server přenáší zkušenost uživatele mezi asistenty i sezeními, včetně programovacích agentů, a vybavuje ji podle asociací. Majordomus je dozorová vrstva pro práci v repozitáři: předání rozdělané práce zapíše jako záznam a nedovolí uzavřít úkol, dokud je otázka otevřená, a to ani poté, co práci převezme nový agent. Toto chování si lze zopakovat z jeho veřejné sady testů i ze zaznamenaného scénáře na majordomus.dev. Hranice důkazu: zlepšení NCM 2 oproti NCM 1 jsou výsledky BioCortexu, jak je 4. prosince 2026 uvedla Lupa.cz, bez zveřejněné velikosti vzorku, korpusu, hodnotitele a nejistoty. U Majordomusu jde o kontrakt splněno/nesplněno při dokončení úkolu, ne o skóre vybavování; z hlavní větve žádné skóre vyhledávání nezveřejňuje a vedle sebe oba zatím nikdo nespustil, takže u žádného není doloženo, že vybavuje lépe.

## Zdroje

Každý zdroj jsme četli 5. prosince 2026. Kromě krátkých citací kvůli uvedení původu odsud nepřebíráme žádný jejich obrázek, logo ani text a web je při sestavení nestahuje ani na ně neodkazuje: každou adresu uvádíme jako text, protože odkaz, který tento web nedokáže ověřit offline, se nepublikuje.

- Jan Sedlák, „Češi odstraňují další limity současné AI. Dlouhodobá paměť pro Claude nebo ChatGPT vychází v druhé verzi“, Lupa.cz, `https://www.lupa.cz/aktuality/cesi-odstranuji-dalsi-limity-soucasne-ai-dlouhodoba-pamet-pro-claude-nebo-chatgpt-vychazi-v-druhe-verzi/`, publikováno 2026-12-04T13:35:11+01:00. Zdroj údajů NCM 1 a NCM 2 i citace o kapacitě.
- BioCortexAI, produktová stránka NCM, `https://ncm.biocortexai.eu/`, datum publikace neuvedeno. Edice, deklarované integrace a lokální ukládání.
- BioCortexAI, stránka o technologii NCM, `https://www.biocortexai.eu/technologie.html?lang=en`, datum publikace neuvedeno. Asociativní vybavování a konsolidace, popsané pro první generaci.

## Kam dál

- [Podívejte se, jak odmítne nedokončenou práci](@/challenge.md): zaznamenané odmítnutí, kterým začíná domovská stránka.
- [Nainstalujte si ho](@/docs/install.md) a spusťte scénář výše v jednorázovém repozitáři.
- [Session skončí, práce ne](@/session-skonci-prace-ne.md): co Majordomus na každé hranici zapisuje místo toho, aby ukládal konverzaci.
- [Zpět na domovskou stránku](@/_index.md).
{% endraw %}
