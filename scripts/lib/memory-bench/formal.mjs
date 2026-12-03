// The scientific reading of each section: the definition behind the marks, in the notation of
// the code that computes them (scripts/lib/memory-bench/metrics.mjs and report.mjs). Shown when
// the reader asks for the scientific depth; the plain and technical readings stay above it.
const MICRO = {
  en: 'For reads i with label facts lᵢ, prediction facts pᵢ, false positives fpᵢ and false negatives fnᵢ (from the judge): P = Σ(pᵢ − fpᵢ) / Σpᵢ, R = Σ(lᵢ − fnᵢ) / Σlᵢ, micro F1 = 2PR / (P + R), pooled over every scored read of every run. A read is exact when pᵢ > 0 and fpᵢ = fnᵢ = 0; accuracy = exact / all reads, an errored read counted wrong.',
  cs: 'Pro dotazy i s fakty štítku lᵢ, fakty predikce pᵢ, falešně pozitivními fpᵢ a falešně negativními fnᵢ (od soudce): P = Σ(pᵢ − fpᵢ) / Σpᵢ, R = Σ(lᵢ − fnᵢ) / Σlᵢ, micro F1 = 2PR / (P + R), sečteno přes všechny hodnocené dotazy všech běhů. Dotaz je přesný, když pᵢ > 0 a fpᵢ = fnᵢ = 0; přesnost = přesné / všechny dotazy, chybný dotaz se počítá jako špatný.',
};
const BOOT = {
  en: 'Δ = M(A) − M(B) over the reads both answered, each read first averaged over its runs. Scenarios s₁…sₙ are resampled with replacement B = 10 000 times (mulberry32, seed 20261202); each resample pools the counts of its scenarios and recomputes Δ*. The 95 % interval is [Δ*₍₀.₀₂₅₎, Δ*₍₀.₉₇₅₎] of the sorted Δ*; a difference is measured when the interval excludes 0. Scenarios, not reads, are resampled, because the reads of one scenario share its memory state.',
  cs: 'Δ = M(A) − M(B) přes dotazy, na které odpověděly oba, každý dotaz nejdřív zprůměrovaný přes své běhy. Scénáře s₁…sₙ se převzorkují s vracením B = 10 000krát (mulberry32, seed 20261202); každé převzorkování sečte počty svých scénářů a znovu spočte Δ*. 95% interval je [Δ*₍₀.₀₂₅₎, Δ*₍₀.₉₇₅₎] seřazených Δ*; rozdíl je naměřený, když interval vylučuje 0. Převzorkovávají se scénáře, ne dotazy, protože dotazy jednoho scénáře sdílejí jeho stav paměti.',
};

export const FORMAL = {
  summary: {
    en: 'Each paragraph is a function of report.json alone: a figure is stated only where a run measured it, a difference is called a loss or gain only where the paired interval of § differences excludes zero, and every sentence names its methodology version; nothing is interpolated or estimated.',
    cs: 'Každý odstavec je funkcí samotného report.json: číslo se uvádí jen tam, kde ho běh naměřil, rozdíl se nazve ztrátou či ziskem jen tam, kde párový interval z oddílu rozdílů vylučuje nulu, a každá věta jmenuje svou verzi metodiky; nic se neinterpoluje ani neodhaduje.',
  },
  score: {
    en: `${MICRO.en} The bar is the mean over runs r of M(run r); the whisker ± is the sample standard deviation over runs (n − 1), not a confidence interval.`,
    cs: `${MICRO.cs} Sloupec je průměr přes běhy r hodnot M(běh r); ± je výběrová směrodatná odchylka přes běhy (n − 1), ne interval spolehlivosti.`,
  },
  budget: {
    en: 'For a budget b in tokens, the adapter returns records whose token count Σ tokens(record) ≤ b; fits-budget share = |{reads whose whole history ≤ b}| / |reads|. The curve plots M(adapter at b) against b; the ceiling is M(full history), which is unbudgeted.',
    cs: 'Pro rozpočet b v tokenech adaptér vrátí záznamy s Σ tokeny(záznam) ≤ b; podíl vejde-se = |{dotazy, jejichž celá historie ≤ b}| / |dotazy|. Křivka vynáší M(adaptér při b) proti b; strop je M(celá historie), která rozpočet nemá.',
  },
  rungs: {
    en: 'Each handed-over record is attributed to the first rung that selected it, in order: fits-budget, BM25 score per token, rare-term expansion, recency fill. The bar is the share of records per rung, Σ over reads; shares sum to 1 per adapter.',
    cs: 'Každý předaný záznam se přiřadí první příčce, která ho vybrala, v pořadí: vejde se, skóre BM25 na token, rozšíření o vzácná slova, doplnění nejnovějším. Sloupec je podíl záznamů na příčku, Σ přes dotazy; podíly dávají pro adaptér součet 1.',
  },
  halves: {
    en: 'With D the design scenarios and H the held-out ones, the chart shows accuracy_all(D) and accuracy_all(H) per adapter. Fitting to the design shows as accuracy(D) − accuracy(H) larger for the designed adapter than for the baselines; a weak hold-out (failures seen) bounds what this can rule out.',
    cs: 'Pro návrhové scénáře D a odložené H graf ukazuje přesnost_všech(D) a přesnost_všech(H) pro každý adaptér. Přeučení na návrh se projeví jako přesnost(D) − přesnost(H) větší u navrhovaného adaptéru než u baseline; slabé odložení (chyby byly viděny) omezuje, co to může vyloučit.',
  },
  forms: {
    en: 'A read\'s form is assigned after the runs by fixed regular expressions over the question text (lookup, count, aggregate, yes-no, other), choosing nothing at run time; per form, M is recomputed over that subset only, so forms with few reads carry wide uncertainty that the bars do not show.',
    cs: 'Forma dotazu se přiřadí po bězích pevnými regulárními výrazy nad textem otázky (vyhledání, počet, agregace, ano-ne, jiné), za běhu se nic nevybírá; pro každou formu se M přepočítá jen nad danou podmnožinou, takže formy s málo dotazy nesou širokou nejistotu, kterou sloupce neukazují.',
  },
  structured: {
    en: `Same build, same budget, same reads: Δ = M(structured) − M(recall) per form, with the paired interval of the method where one was recorded. ${BOOT.en}`,
    cs: `Stejný build, stejný rozpočet, stejné dotazy: Δ = M(strukturované) − M(recall) pro každou formu, s párovým intervalem metodiky, kde byl zaznamenán. ${BOOT.cs}`,
  },
  tokens: {
    en: 'Synthesis input per read = tokens(prompt + question + retrieved context) as the model provider reported them, mean over reads and runs; it bounds what the synthesis model could use, independently of retrieval quality.',
    cs: 'Vstup syntézy na dotaz = tokeny(prompt + otázka + vyhledaný kontext), jak je nahlásil poskytovatel modelu, průměr přes dotazy a běhy; omezuje, co syntézní model mohl použít, nezávisle na kvalitě vyhledání.',
  },
  slice: {
    en: 'For each category or domain c, M(c) is recomputed from the counts of the reads in c only (micro, as above). Cells of different size are not comparable in precision; the heatmap shows no interval.',
    cs: 'Pro každou kategorii či doménu c se M(c) přepočítá jen z počtů dotazů v c (micro, jako výše). Buňky různé velikosti nejsou srovnatelně přesné; heatmapa interval neukazuje.',
  },
  taxonomy: {
    en: 'Each failed read (not exact, or errored) is assigned exactly one class by a deterministic rule (report.mjs, classify) over its runs\' verdicts, the full-history baseline\'s result on the same read and the question\'s categories: unsupported_or_error, judge_artifact, retrieval_empty, retrieval_incomplete, ingestion_or_schema_mapping, negative_query, aggregation and the rest; the bars count classes, so they sum to the failed reads.',
    cs: 'Každý neúspěšný dotaz (nepřesný nebo chybný) dostane právě jednu třídu deterministickým pravidlem (report.mjs, classify) nad verdikty jeho běhů, výsledkem baseline s celou historií na stejném dotazu a kategoriemi otázky: unsupported_or_error, judge_artifact, retrieval_empty, retrieval_incomplete, ingestion_or_schema_mapping, negative_query, aggregation a další; sloupce počítají třídy, takže dávají součet neúspěšných dotazů.',
  },
  tradeoff: {
    en: 'x = p95 of end-to-end read latency (retrieval + synthesis), log scale; y = cost per correct answer = Σ(synthesis + model-assisted write cost in USD) / Σ exact reads, the judge excluded. Lower-left dominates.',
    cs: 'x = p95 latence dotazu end-to-end (vyhledání + syntéza), logaritmicky; y = cena za správnou odpověď = Σ(cena syntézy + zápisů s modelem v USD) / Σ přesných dotazů, bez soudce. Vlevo dole dominuje.',
  },
  failures: {
    en: 'The list is the set {reads : not exact ∨ errored} of the chosen adapter, with the judge\'s verdict (label facts, prediction facts, false positives and negatives) and the command that replays exactly that read, one run, outside the counted runs.',
    cs: 'Seznam je množina {dotazy : nepřesný ∨ chybný} zvoleného adaptéru, s verdiktem soudce (fakty štítku, predikce, falešně pozitivní a negativní) a příkazem, který přehraje právě ten dotaz, jeden běh, mimo počítané běhy.',
  },
  forest: { en: BOOT.en, cs: BOOT.cs },
  matrix: { en: `Cell (m, b) = Δ for Majordomus adapter m against baseline b. ${BOOT.en}`, cs: `Buňka (m, b) = Δ pro adaptér Majordomu m proti baseline b. ${BOOT.cs}` },
  paired: { en: BOOT.en, cs: BOOT.cs },
  data: {
    en: 'One row per result r = (suite, adapter, build, methodology version); columns are the report\'s fields verbatim: runs, reads, errors, mean micro F1, accuracy over all reads, strict accuracy, hallucination rate, budget, fits-budget share, synthesis tokens per read, latency p50 and p95, cost per correct answer. The CSV carries the raw values.',
    cs: 'Jeden řádek na výsledek r = (sada, adaptér, build, verze metodiky); sloupce jsou doslova pole reportu: běhy, dotazy, chyby, průměrné micro F1, přesnost přes všechny dotazy, přísná přesnost, míra halucinací, rozpočet, podíl vejde-se, tokeny syntézy na dotaz, latence p50 a p95, cena za správnou odpověď. CSV nese surové hodnoty.',
  },
  published: {
    en: 'Values as xmemory published them (paper and README at the pinned commit), copied with their source; they are not reproduced here and enter no statistic of this page. A published bar beside a measured one compares numbers produced under different runs, so no difference between them is tested.',
    cs: 'Hodnoty tak, jak je xmemory zveřejnilo (článek a README na připnutém commitu), převzaté se zdrojem; zde nejsou reprodukované a nevstupují do žádné statistiky stránky. Zveřejněný sloupec vedle naměřeného porovnává čísla z různých běhů, proto se žádný rozdíl mezi nimi netestuje.',
  },
  method: {
    en: 'A result is a function of (dataset commit, suite, adapter, build sha256, synthesis model, judge model, methodology version, runner commit); results differing in any coordinate are never pooled, and the reproduce commands regenerate the counted runs exactly, up to model nondeterminism.',
    cs: 'Výsledek je funkcí (commit datasetu, sada, adaptér, sha256 buildu, syntézní model, soudce, verze metodiky, commit spouštěče); výsledky lišící se v kterékoli souřadnici se nikdy nesčítají a příkazy reprodukce znovu vytvoří počítané běhy přesně, až na nedeterminismus modelů.',
  },
  diagram: {
    en: 'The pipeline is a composition read ↦ judge(synthesis(retrieve_b(adapter(writes≤t), question))), evaluated at each read\'s position t in the sequence; the statistics then act on the per-read counts only.',
    cs: 'Řetězec je složení dotaz ↦ soudce(syntéza(vyhledej_b(adaptér(zápisy≤t), otázka))), vyhodnocené v pozici t každého dotazu v posloupnosti; statistika pak pracuje jen s počty na dotaz.',
  },
  doc: {
    en: 'The document is the normative statement of the method; the page renders it at build time, and a test refuses unrendered Markdown, so a change to the method is a change to this text.',
    cs: 'Dokument je závazné znění metodiky; stránka ho vykresluje při sestavení a test odmítne nevykreslený Markdown, takže změna metodiky je změnou tohoto textu.',
  },
};
