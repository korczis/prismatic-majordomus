+++
title = "Jeden stack, žádný Python"
description = "Příkaz vlastníka z 25. prosince 2026: Rust, Rhai a WASM všude, kde je to možné, s pokrytím a benchem vynucenými, vždy. Proč Python heredoc uvnitř shellového skriptu neměří žádné pokrytí a žádný bench, zatímco schopnost měří obojí, jak stack.check odmítá nový Python proti baseline, která se jen zmenšuje, a co hotové není."
template = "page.html"
[extra]
lang = "cs"
translated_from = "one-stack-no-python/"
source_digest = "57c4d7ba5454ed9f33f682d69a65f19b479d29eb312d154b5ba30b54032acfce"
related = ["automatizace-je-schopnost/", "napsano-jednou-odvozeno-vsude/", "dokumentace-kterou-lze-odmitnout/", "uspora-se-meri-netvrdi/"]
[extra.translations]
en = "one-stack-no-python/"
+++
{% raw %}

25. prosince 2026 dal vlastník repozitáře příkaz, zaznamenaný doslova, jak to pravidlo o příkazech vlastníka vyžaduje: „nenavidim python, chci vsude kde to je mozne rhai/rust/wasm + full test bench lean coverage, enforced, always“. Nenávidím Python; všude, kde je to možné, chci Rhai, Rust nebo WASM, s plným testovacím benchem a štíhlým pokrytím, vynuceným, vždy.

Strom byl toho dne Rust, s Rhai pro skriptované schopnosti a s WASM tam, kde sandbox musí spouštět cizí kód, a pořád nesl Python na každém místě, kde ho nic neodmítlo: builder handbooku napsaný v Pythonu, CI checky pod `scripts/ci` napsané jako Python heredocy uvnitř shellových skriptů, `lib/doctor.sh` parsující JSON přes `python3`, samotný skript pokrytí, sondy, které čtou živý web a Cockpit v prohlížeči, a behaviorální testovací případy s Python heredocem všude, kde fixture nebo aserce chtěla dokument JSON. Nic z toho nebylo rozhodnutí, které by někdo učinil. Každý byl nejkratší řádek, který se toho dne dal napsat, a ničeho si nevšimlo, že se to hromadí. `majordomus stack check` měří, co zbývá, a baseline popsaná níže to zaznamenává.

## Čím se měří heredoc

Repozitář drží řádek kódu u toho, co ho měří. Crate měří `scripts/rust-coverage`, jeden export `cargo llvm-cov` s testovacím kódem mimo jmenovatele, a pravidlo [project.new-code-is-covered](@/rules/project-new-code-is-covered-1.md), které odmítne změněný spustitelný řádek, který žádný test neprovede. Shell měří `scripts/shell-coverage`, který trasuje řádky, jež běh sady provede. Python heredoc uvnitř shellového skriptu padá mezi obojí. Pro pokrytí crate to není Rust. Pro pokrytí shellu je to řetězec: `bash -x` hlásí řádek, který řetězec předá `python3 -c`, a nic nehlásí, které řádky řetězce běžely, kterou větví šla aserce, ani zda parse, na němž závisí verdikt checku, vůbec proběhl. Neměří ho ani žádný bench, protože projekce benchů odvozuje své cíle z registru schopností a heredoc v žádném registru není.

Schopnost je opačný případ. Deklaruje se jednou, v bloku `capability!`, a z té deklarace se odvozuje příkazová řádka, HTTP cesta, MCP nástroj, operace OpenAPI, formulář runneru v Cockpitu i generovaná reference ([`docs/CAPABILITIES.md`](@/docs/capabilities.md)). Dluží to, co jí deklarace uloží: jednotkové testy vedle modulu, příklad na příkazové řádce v generované referenci, behaviorální případ, který řídí spustitelný soubor, a criterion bench, jehož pokrytí `majordomus bench coverage --check` drží u registru. Diferenciální gate pak drží každý řádek, kterého se změna dotkla. Tatáž práce, přesunutá z heredocu do schopnosti, přejde od měřené ničím k měřené vším.

To je argument [ADR 0069](@/adrs/adr-0069.md), dovedený o jeden jazyk dál. ADR udělalo z nové automatizace repozitáře typovanou nebo skriptovanou schopnost místo shellu a jmenovitě odmítlo Perl, Python i Node jako runtimy, které by uživatel musel instalovat vedle toho jediného, kterým nástroj už je. [Automatizace je schopnost](@/automatizace-je-schopnost.md) vypráví, jak `majordomus shell check` odmítá shellovou jednotku, kterou inventář nevyjímá, a jak se inventář jen zmenšuje. Příkaz z 25. prosince žádá tutéž rohatku nad interpretem, který se do stromu dostal skrze shell.

## Check

`stack.check` je schopnost jediného registru, takže `majordomus stack check`, MCP nástroj `majordomus_stack_check` a `GET /api/v1/stack/check` jsou projekce jednoho úsudku, a manuálem je [`docs/STACK.md`](@/docs/stack.md). Čte strom tak, jak by ho commitnul git, sledované soubory a nesledované soubory, které žádné ignorovací pravidlo nevylučuje, takže jednotka je odmítnuta dřív, než je přidána, a ne až potom.

Jednotkou je buď soubor `.py` kdekoli mimo fixture, nebo soubor pod jednou ze spravovaných cest, jehož text volá Python mimo řádek komentáře, tak jak by ho spustil shell, krok workflow nebo recept. Spravované cesty jsou ty, které [`docs/SHELL.md`](@/docs/shell.md) už spravuje pro shell, s přidanými workflow, testovací sadou, `justfile` a handbookem. Zmínka v komentáři, delší slovo jako `pythonic` a zmínka pod `docs/` jednotkami nejsou; tento článek jí není.

Fixture, `test/fixtures/economics/`, je jediná deklarovaná výjimka. Je to cizí projekt v Pythonu, předmět, který akceptační testy ekonomiky cvičí, a článek [Úspora se měří, netvrdí](@/uspora-se-meri-netvrdi.md) vysvětluje, proč měření potřebuje repozitář, který není tímto. Jeho soubory se v reportu počítají a nikdy neodmítají, a řádek baseline, který některý z nich jmenuje, je sám nálezem.

Každá jednotka musí mít svůj řádek v `.ai/repo/python-baseline.txt` a každý řádek tam musí pořád jmenovat jednotku. Nálezy checku jsou celý jeho slovník:

<div class="overflow-x-auto" tabindex="0">

| kód | o čem |
|---|---|
| `python.new` | jednotka, kterou baseline nezaznamenává: odmítnutí, které brání Pythonu růst |
| `python.stale` | řádek, jehož soubor už Python nenese, odmítaný, dokud se řádek nesmaže, aby diff ukázal zmenšení |
| `python.fixture` | řádek pod fixture, která žádný nepotřebuje |
| `python.malformed` | řádek, který není cesta relativní k repozitáři, nebo cesta zaznamenaná dvakrát |

</div>


Exit `0` je čisto a exit `10` je nález. Exit `12` je strom, který check nemohl změřit, bez gitu nebo bez pracovního stromu, a není to průchod: ani tady mlčení není verdikt. V CI je check gatem `python-check`, v jobu structure, vybraným v každém plánu, v lane feedback, kterou běží každý pull request.

## Baseline, která se jen zmenšuje

Baseline zapsal `majordomus stack check --write-baseline`, jednou, z toho, co strom nesl v den, kdy byl gate deklarován, a potom už nikdy ručně. Soubor to říká ve své vlastní hlavičce. Je to odvozený soubor ve smyslu pravidla [project.derived-once](@/rules/project-derived-once-1.md): spočítaný ze stromu v jednom okamžiku a od té doby čtený každým checkem, nikdy nepřepočítaný, protože přepočítání je přesně to, co by změnu skrylo.

Od toho okamžiku se množina hýbe jedním směrem. Soubor, který Python získá, je `python.new` bez ohledu na to, zda ho kdy nesl, takže stará jednotka nemůže pod krytím svého řádku vyrůst o druhý heredoc. Soubor, který svůj Python ztratil, je `python.stale`, dokud se jeho řádek nesmaže, takže odstranění není nikdy tiché: řádek odchází v téže změně jako heredoc a recenzent vidí obojí v jednom diffu. Zapsat baseline znovu by zaznamenalo novou množinu, aniž by ukázalo, které soubory se pohnuly, takže druhé `--write-baseline` je pro repozitář, který žádnou nemá.

## Odstranění je milník

Gate vynucuje první polovinu příkazu, že nic nového nepřijde. Druhá polovina, že to, co tam je, odejde, je práce, a intent `one-stack-no-python-full-coverage` nese příkaz se svými kritérii, zatímco do milníku `one-stack-no-python` patří jeho issues, jedna na jednotku nebo na rodinu jednotek: builder handbooku, heredocy ve `scripts/ci`, parsování JSON v doctoru, skript pokrytí, sondy, heredocy testovacích případů. Každá issue má jmenovat řádky baseline, které maže, a její pull request soudí `python.stale` na řádcích, které zapomněla.

Manuál dává přepis pro každý tvar. Check ve `scripts/ci`, který byl Python heredocem, se stane typovanou schopností se svými testy a svým benchem. `python3 -c` nad dokumentem JSON se stane `jq`, nebo otázkou spustitelnému souboru, který už dokument drží typovaný. Builder se stane binárkou v Rustu nebo stupněm `majordomus generate`, aby to, co zapisuje, bylo odvozeno tak, jak popisuje [Napsáno jednou, odvozeno všude](@/napsano-jednou-odvozeno-vsude.md). Potom se řádek souboru z baseline smaže.

## Co hotové není

Samotné odstranění. Gate se do stromu dostal se svým modulem, jednotkovými testy, případem, který řídí spustitelný soubor proti repozitáři, jejž si postaví, a benchem; baseline zaznamenává každou jednotku, která tam byla, a `majordomus stack check` vypíše, kolik jich zbývá. Handbook se pořád staví v Pythonu, dokud nepřistane jeho issue, a stejně tak každá další výše jmenovaná rodina.

Druhá polovina příkazu, „enforced, always“, dnes platí, ale zatím nic nezaručuje, že to tak zůstane. [`docs/COVERAGE.md`](@/docs/coverage.md) popisuje gaty `rust-coverage` a `coverage-differential`. Oba jsou deklarované v lane `proof`, kterou tiery modelu CI nechávají integračním a release běhům, jenže podle tierů zatím žádný plán nevybírá, takže pull request, který mění crate, je spustí a je odmítnut za řádek, který žádný test neprovedl. V den, kdy tiery vybírat začnou, by pull request běžel samotnou lane feedback a tatáž změna by byla odmítnuta, až když se integruje, po svém posouzení. Udržet oba gaty na pull requestu, až ten den přijde, je práce téhož milníku.

Bench hlásí a zatím netvrdí: `benches/stack.rs` měří enumeraci a check při třech velikostech stromu a čísla se zaznamenávají, dokud CI nezměří baseline, u níž je držet. A ADR 0069 je pořád `proposed`, jako bylo v září, zatímco checky, které ho nesou, jsou aktivní a blokující.

Manuálem je [`docs/STACK.md`](@/docs/stack.md) pro check a baseline, [`docs/SHELL.md`](@/docs/shell.md) pro rohatku, podle níž je modelován, [`docs/COVERAGE.md`](@/docs/coverage.md) pro měření, které příkaz chce vynucené, a [`docs/CAPABILITIES.md`](@/docs/capabilities.md) pro to, co schopnost dluží. Jak je stránka jako tato držena u repozitáře, který popisuje, říká [Dokumentace, kterou lze odmítnout](@/dokumentace-kterou-lze-odmitnout.md).
{% endraw %}
