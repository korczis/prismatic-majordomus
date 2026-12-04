// What each section of the memory benchmark page is for, how to read it and what lies under
// it, in English and Czech, and the parts of the page that serve a reader arriving from a
// search or a link: the head's description, alternates and structured data, the theme and
// language switches, permalinks, the footer, and the click-through from every chart mark to
// the reads behind it. Nothing here states a figure: the figures come from the report, and
// these words say how to read them.

import fs from 'node:fs';
import { LANGS } from './i18n.mjs';

// The site's own declarations, read where they live: each language's Open Graph locale
// (site/i18n/languages.json) and the social card every page of the site shares, its type and
// size read from the PNG's header, so a preview names what it will receive.
const SITE_DIR = new URL('../../../site/', import.meta.url);
export const LOCALES = JSON.parse(fs.readFileSync(new URL('i18n/languages.json', SITE_DIR), 'utf8')).locales;
export const CARD = (() => {
  const png = fs.readFileSync(new URL('static/images/social-card.png', SITE_DIR));
  if (png.toString('latin1', 12, 16) !== 'IHDR') throw new Error('site/static/images/social-card.png is not a PNG');
  return { path: '/images/social-card.png', type: 'image/png', width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
})();

export { LANGS };
export const SITE = 'https://majordomus.dev';
export const REPO = 'https://github.com/korczis/prismatic-majordomus';
const DOC = `${REPO}/blob/master/docs/MEMORY-BENCHMARK.md`;
const RUNS = `${REPO}/tree/master/.ai/repo/benchmarks/memory`;

// The address of the page in a language; English is the site's default and has no prefix.
export const pathOf = (lang) => (lang === 'en' ? '/benchmarks/memory/' : `/${lang}/benchmarks/memory/`);
export const canonicalOf = (lang, path = '') => `${SITE}${pathOf(lang)}${path.replace(/(^|\/)index\.html$/, '$1')}`;

export function esc(value) {
  return String(value ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

const pick = (lang, both) => {
  if (!LANGS.includes(lang)) throw new Error(`no language ${lang}; one of ${LANGS.join(', ')}`);
  return both[lang];
};

// The anchor of a glossary term, from its English name, the same on both pages.
export function termId(term) {
  return `g-${String(term).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`;
}

// Every term the page uses, keyed by its English name: [name, definition] per language.
export const TERMS = {
  Adapter: {
    en: ['Adapter', 'One way of storing the writes and answering a read: a Majordomus configuration, a baseline such as BM25, or the full history. Every adapter hands its result to the same synthesis model and is scored by the same judge, so adapters differ only in what memory they hand over.'],
    cs: ['Adaptér', 'Jeden způsob, jak uložit zápisy a odpovědět na dotaz: konfigurace Majordomu, srovnávací baseline jako BM25, nebo celá historie. Každý adaptér předá výsledek stejnému syntéznímu modelu a hodnotí ho stejný soudce, takže se adaptéry liší jen tím, jakou paměť předají.'],
  },
  'Scenario and read': {
    en: ['Scenario and read', 'A scenario is one sequence of writes and questions (a company, a school, a ledger). A read is one question in it, answered at its place in the sequence from what was written before it.'],
    cs: ['Scénář a dotaz', 'Scénář je jedna posloupnost zápisů a otázek (firma, škola, účetní kniha). Dotaz je jedna otázka v ní, zodpovězená na svém místě v posloupnosti z toho, co bylo zapsáno před ní.'],
  },
  Budget: {
    en: ['Budget', 'The most tokens of memory an adapter may hand the model for one question. Majordomus recall and the budgeted BM25 baseline are held to the same budget and charged the same way: the bytes of what is handed over, divided by four.'],
    cs: ['Rozpočet', 'Nejvýše kolik tokenů paměti smí adaptér předat modelu k jedné otázce. Majordomus recall i BM25 s rozpočtem mají stejný rozpočet a počítají se stejně: bajty předaného textu děleno čtyřmi.'],
  },
  'fits-budget': {
    en: ['fits-budget', 'A question whose whole history fits the budget. Recall then hands over everything, which scores like the full history: such a question measures the synthesis model, not retrieval, and a result where all questions fit never headlines this page.'],
    cs: ['fits-budget', 'Otázka, jejíž celá historie se vejde do rozpočtu. Recall pak předá všechno a skóruje jako celá historie: taková otázka měří syntézní model, ne vyhledávání, a výsledek, kde se vejdou všechny otázky, nikdy není titulním číslem stránky.'],
  },
  Rungs: {
    en: ['Rungs', 'Why recall picked a record: fits-budget (everything fit), bm25 (it scored for the question\u2019s words, most score per token first), expansion (it shares rare words with those) and fill (budget was left, newest first).'],
    cs: ['Příčky', 'Proč recall vybral záznam: fits-budget (vešlo se vše), bm25 (skóroval na slova otázky, nejvíc skóre na token napřed), expansion (sdílí s nimi vzácná slova) a fill (zbyl rozpočet, nejnovější napřed).'],
  },
  'Full history': {
    en: ['Full history', 'Every write handed to the model, no retrieval: the ceiling any retrieval can reach under the same synthesis and judge.'],
    cs: ['Celá historie', 'Modelu se předají všechny zápisy, bez vyhledávání: strop, kterého může jakékoli vyhledávání dosáhnout při stejné syntéze a stejném soudci.'],
  },
  'Micro F1 and accuracy': {
    en: ['Micro F1 and accuracy', 'End-to-end answers are lists of facts, scored by precision and recall pooled over the reads (micro F1). A Splitwise answer is one value, right or wrong (accuracy). An errored read counts as wrong.'],
    cs: ['Micro F1 a přesnost', 'Odpovědi end-to-end jsou seznamy faktů, hodnocené přesností (precision) a úplností (recall) sečtenými přes všechny dotazy (micro F1). Odpověď Splitwise je jedna hodnota, správná nebo špatná (accuracy). Dotaz, který skončil chybou, se počítá jako špatný.'],
  },
  'Strict accuracy': {
    en: ['Strict accuracy', 'Normalised literal equality between the answer and the label, list order ignored, with no semantic latitude and no credit for a superset. Stated beside the compatible score and never folded into it.'],
    cs: ['Striktní přesnost', 'Doslovná shoda odpovědi se správnou odpovědí po normalizaci, bez ohledu na pořadí v seznamu, bez významové tolerance a bez bodů za nadmnožinu. Uvádí se vedle kompatibilního skóre a nikdy se do něj nezapočítává.'],
  },
  'Hallucination rate': {
    en: ['Hallucination rate', 'The share of reads in which the judge found at least one stated fact that the label does not hold.'],
    cs: ['Míra halucinací', 'Podíl dotazů, v jejichž odpovědi soudce našel aspoň jeden uvedený fakt, který správná odpověď neobsahuje.'],
  },
  'Paired difference': {
    en: ['Paired difference', 'A minus B on the reads both answered, each read averaged over its runs, with a percentile bootstrap over scenarios. An interval that covers zero is no measured difference.'],
    cs: ['Párový rozdíl', 'A minus B na dotazech, na které odpověděly oba, každý dotaz zprůměrovaný přes své běhy, s percentilovým bootstrapem přes scénáře. Interval, který zahrnuje nulu, znamená, že rozdíl naměřen nebyl.'],
  },
  'Held-out half': {
    en: ['Held-out half', 'Scenarios the change was not designed on. \u201cWeakly held out\u201d means their earlier failures had been seen, though not studied.'],
    cs: ['Odložená polovina', 'Scénáře, na kterých změna nebyla navrhována. \u201eSlabě odložená\u201c znamená, že jejich dřívější chyby byly viděny, i když ne studovány.'],
  },
  Published: {
    en: ['Published', 'A figure xmemory reported for a system, quoted from its paper and drawn hatched: not reproduced here.'],
    cs: ['Publikováno', 'Číslo, které xmemory uvedlo pro nějaký systém, citované z jeho publikace a kreslené šrafovaně: zde nebylo zopakováno.'],
  },
  'Synthesis model and judge': {
    en: ['Synthesis model and judge', 'The synthesis model writes the answer from what the adapter handed over, through the prompt xmemory published for third-party backends. The judge compares the answer with the label through xmemory\u2019s published judge prompt. The judge is evaluation, not the system: its cost and time are left out of the system\u2019s.'],
    cs: ['Syntézní model a soudce', 'Syntézní model napíše odpověď z toho, co adaptér předal, přes prompt, který xmemory zveřejnilo pro cizí backendy. Soudce porovná odpověď se správnou odpovědí přes zveřejněný prompt soudce. Soudce je hodnocení, ne systém: jeho cena a čas se systému nezapočítávají.'],
  },
  'Cost per correct answer': {
    en: ['Cost per correct answer', 'What the system under test spent (synthesis, and model calls made while writing where an adapter makes them) divided by the reads it answered correctly. The judge\u2019s cost is reported apart.'],
    cs: ['Cena za správnou odpověď', 'Co měřený systém utratil (syntéza a volání modelu při zápisu, pokud je adaptér dělá) děleno počtem správně zodpovězených dotazů. Cena soudce se uvádí zvlášť.'],
  },
  'Latency p50 and p95': {
    en: ['Latency p50 and p95', 'Time of a read end to end, retrieval plus synthesis: the median (p50) and the time 95 % of reads stay under (p95). A long tail shows in p95 long before it moves the median.'],
    cs: ['Latence p50 a p95', 'Doba dotazu od začátku do konce, vyhledání plus syntéza: medián (p50) a čas, pod kterým zůstane 95 % dotazů (p95). Dlouhý chvost se v p95 ukáže dávno předtím, než pohne mediánem.'],
  },
  'Failure class': {
    en: ['Failure class', 'Why a read failed, decided from evidence: a read the full history answers but the adapter does not is a retrieval failure (empty or incomplete); a read the full history also fails is classed by its kind of question (negative, aggregation, state update, relation traversal, answer synthesis); a literal match the judge refused is a judge artifact.'],
    cs: ['Třída selhání', 'Proč dotaz selhal, rozhodnuto z důkazů: dotaz, který celá historie zodpoví a adaptér ne, je selhání vyhledávání (prázdné nebo neúplné); dotaz, který selže i s celou historií, se třídí podle druhu otázky (negace, agregace, změna stavu, průchod vztahy, syntéza odpovědi); doslovnou shodu, kterou soudce odmítl, značí judge artifact.'],
  },
  'Methodology version': {
    en: ['Methodology version', 'The declared rules a run was recorded under: datasets, adapters, budgets, how cost is charged. Runs of different versions are never pooled or paired; earlier versions are reported apart and labelled (vN).'],
    cs: ['Verze metodiky', 'Předem vyhlášená pravidla, pod kterými byl běh zaznamenán: datasety, adaptéry, rozpočty, jak se počítá cena. Běhy různých verzí se nikdy nesčítají ani nepárují; starší verze se uvádějí zvlášť a jsou označené (vN).'],
  },
};

export function termName(key, lang) {
  const t = TERMS[key];
  if (!t) throw new Error(`no term ${key}`);
  return pick(lang, t)[0];
}

const DOC_ANCHORS = {
  measured: { anchor: 'what-is-measured', en: 'What is measured', cs: 'Co se měří' },
  adapters: { anchor: 'the-adapters', en: 'The adapters', cs: 'Adaptéry' },
  scored: { anchor: 'how-a-read-is-scored', en: 'How a read is scored', cs: 'Jak se dotaz hodnotí' },
  not: { anchor: 'what-this-is-not', en: 'What this is not', cs: 'Co to není' },
  failures: { anchor: 'what-the-failures-point-at', en: 'What the failures point at', cs: 'Na co ukazují selhání' },
  reproduce: { anchor: 'reproduce-it', en: 'Reproduce it', cs: 'Jak to zopakovat' },
};

// Per section or chart: the question it answers, how to read its marks and what lies under
// them, in each language; the terms it uses (glossary links) and the part of the method that
// defines it.
export const EXPLAIN = {
  summary: {
    terms: ['Adapter', 'Paired difference', 'Methodology version'], doc: 'measured',
    en: ['What did the measurement find, in sentences rather than charts?',
      'Each card is one finding, written from the recorded runs. The figures in it are the ones the charts below draw; a figure no run measured reads \u201cnot measured\u201d instead of a guess.',
      'The sentences are generated from report.json at build time, so a new run changes the words with the numbers. A difference is called a gain or a loss only when its paired interval excludes zero.'],
    cs: ['Co měření zjistilo, řečeno větami místo grafů?',
      'Každá karta je jedno zjištění, napsané ze zaznamenaných běhů. Čísla v ní jsou ta, která kreslí grafy níže; číslo, které žádný běh nenaměřil, zní \u201enenaměřeno\u201c, nikdy odhad.',
      'Věty se generují z report.json při sestavení stránky, takže nový běh změní slova spolu s čísly. Rozdíl se nazve ziskem nebo ztrátou, jen když jeho párový interval vylučuje nulu.'],
  },
  score: {
    terms: ['Micro F1 and accuracy', 'Strict accuracy', 'Hallucination rate', 'Published'], doc: 'scored',
    en: ['How does each adapter score on the selected suite, and where do the systems xmemory published stand beside them?',
      'One bar per adapter, best first. Blue is Majordomus, violet the structured store, green a baseline measured here, grey and hatched a figure xmemory published. The metric switch changes every bar. Click a measured bar to list its failed reads.',
      'End-to-end answers are lists of facts, scored by micro F1 pooled over every read; Splitwise answers are one value, scored by accuracy with errored reads counted wrong. Only the compatible F1 can be set beside xmemory\u2019s published figures, and only as a quotation.'],
    cs: ['Jak skóruje každý adaptér na zvolené sadě a kde vedle nich stojí systémy, které publikovalo xmemory?',
      'Jeden sloupec na adaptér, nejlepší první. Modrá je Majordomus, fialová strukturované úložiště, zelená baseline naměřená zde, šedá šrafovaná číslo, které publikovalo xmemory. Přepínač metriky změní všechny sloupce. Kliknutím na naměřený sloupec zobrazíte jeho neúspěšné dotazy.',
      'Odpovědi end-to-end jsou seznamy faktů hodnocené micro F1 přes všechny dotazy; odpověď Splitwise je jedna hodnota hodnocená přesností, kde chybový dotaz je špatně. Jen kompatibilní F1 lze postavit vedle čísel xmemory, a to jen jako citaci.'],
  },
  budget: {
    terms: ['Budget', 'fits-budget', 'Full history'], doc: 'adapters',
    en: ['How much does the score depend on how many tokens of memory the model may read?',
      'Each line is one adapter across budgets of 256, 512 and 1024 tokens. An open marker is a budget at which every question fit whole, so that point measures the synthesis model, not retrieval. The dashed line is the full history, the dotted one the figure xmemory published.',
      'The budgets were declared before any run, and every one is drawn, so none was picked after the fact. Recall and the budgeted BM25 baseline are charged alike: bytes handed over divided by four.'],
    cs: ['Jak moc závisí skóre na tom, kolik tokenů paměti smí model přečíst?',
      'Každá čára je jeden adaptér přes rozpočty 256, 512 a 1024 tokenů. Prázdná značka je rozpočet, do kterého se vešla celá každá otázka, takže ten bod měří syntézní model, ne vyhledávání. Čárkovaná čára je celá historie, tečkovaná číslo publikované xmemory.',
      'Rozpočty byly vyhlášeny před prvním během a kreslí se všechny, takže žádný nebyl vybrán dodatečně. Recall i BM25 s rozpočtem se počítají stejně: předané bajty děleno čtyřmi.'],
  },
  rungs: {
    terms: ['Rungs', 'fits-budget', 'Budget'], doc: 'adapters',
    en: ['Why did recall hand over the records it handed over?',
      'Each bar is one budgeted Majordomus adapter, split by the rung that picked each record. A bar that is mostly \u201cfits-budget\u201d means retrieval hardly ran; \u201cbm25\u201d and \u201cexpansion\u201d are records chosen for the question; \u201cfill\u201d is spare budget spent on the newest records.',
      'Recall tries the rungs in order: everything if it fits, then the records BM25 scores highest per token, then records sharing rare words with them, then the newest records while budget is left. The records go to the model in write order.'],
    cs: ['Proč recall předal právě ty záznamy, které předal?',
      'Každý sloupec je jeden Majordomus adaptér s rozpočtem, rozdělený podle příčky, která záznam vybrala. Sloupec převážně \u201efits-budget\u201c znamená, že vyhledávání skoro neběželo; \u201ebm25\u201c a \u201eexpansion\u201c jsou záznamy vybrané pro otázku; \u201efill\u201c je zbylý rozpočet utracený za nejnovější záznamy.',
      'Recall zkouší příčky popořadě: všechno, pokud se vejde; pak záznamy s nejvyšším skóre BM25 na token; pak záznamy, které s nimi sdílejí vzácná slova; pak nejnovější záznamy, dokud zbývá rozpočet. Model je dostane v pořadí zápisu.'],
  },
  halves: {
    terms: ['Held-out half', 'Methodology version'], doc: 'adapters',
    en: ['Did the design of recall fit the scenarios it was designed on better than the others?',
      'Where the methodology declares halves, each adapter is drawn twice: on the scenarios its design studied and on those held out from it. A large gap in favour of the studied ones is a sign of fitting to them. Where no halves are declared, every read is one bar.',
      'This report declares no halves: no version of the methodology set scenarios aside from its design.'],
    cs: ['Sedí návrh recallu na scénáře, na kterých vznikal, lépe než na ostatní?',
      'Každý adaptér je nakreslen na návrhové a na odložené polovině. Velký rozdíl ve prospěch návrhové poloviny je známka přeučení na studované scénáře. Kde žádné poloviny vyhlášeny nejsou, je všech dotazů jeden sloupec.',
      'Tento report žádné poloviny nevyhlašuje: žádná verze metodiky neodložila scénáře stranou od svého návrhu.'],
  },
  forms: {
    terms: ['Scenario and read', 'Adapter'], doc: 'scored',
    en: ['Which kinds of question does each adapter get right?',
      'The same reads split by the form of the question: a lookup of one fact, a count, an aggregate such as a balance, a yes-or-no question. Compare one adapter\u2019s bars across forms to see where it loses.',
      'The form is read from the question text by fixed patterns after the runs. It describes the reads; it is not a category of the dataset, and nothing was chosen by it.'],
    cs: ['Na jaké druhy otázek každý adaptér odpovídá správně?',
      'Tytéž dotazy rozdělené podle formy otázky: vyhledání jednoho faktu, počet, souhrn jako zůstatek, otázka ano/ne. Porovnejte sloupce jednoho adaptéru napříč formami a uvidíte, kde ztrácí.',
      'Forma se čte z textu otázky pevnými vzory až po bězích. Popisuje dotazy; není to kategorie datasetu a nic se podle ní nevybíralo.'],
  },
  structured: {
    terms: ['Adapter', 'Cost per correct answer', 'Budget'], doc: 'adapters',
    en: ['Does folding the writes into typed records help, compared with reading them as written?',
      'Each pair of bars is one question form: the structured store against recall of the same build at the same budget. They differ only in what was stored, so a gap between them is the store\u2019s effect. Every form is drawn, losses included.',
      'The structured store asks a model to fold each write into a JSON state of typed objects and relations; those writes cost model calls, and that cost counts in its cost per correct answer. A write the model could not fold is recorded as lost.'],
    cs: ['Pomáhá skládat zápisy do typovaných záznamů oproti čtení zápisů tak, jak přišly?',
      'Každá dvojice sloupců je jedna forma otázky: strukturované úložiště proti recallu stejného buildu se stejným rozpočtem. Liší se jen tím, co bylo uloženo, takže rozdíl mezi nimi je účinek úložiště. Kreslí se každá forma, i ty, kde úložiště prohrává.',
      'Strukturované úložiště nechá model složit každý zápis do JSON stavu typovaných objektů a vztahů; tyto zápisy stojí volání modelu a ta cena se počítá do ceny za správnou odpověď. Zápis, který model složit nedokázal, se zaznamená jako ztracený.'],
  },
  tokens: {
    terms: ['Budget', 'Synthesis model and judge'], doc: 'scored',
    en: ['How much did the model have to read to answer?',
      'One bar per adapter: input tokens per question (what the adapter handed over, plus the question and the prompt), with the score beside it. A shorter bar at the same score is cheaper memory. Click a bar to list its failed reads.',
      'Tokens are counted by the provider on each synthesis call and averaged over the reads; the judge\u2019s tokens are not included.'],
    cs: ['Kolik musel model přečíst, aby odpověděl?',
      'Jeden sloupec na adaptér: vstupní tokeny na otázku (co adaptér předal plus otázka a prompt), vedle nich skóre. Kratší sloupec při stejném skóre je levnější paměť. Kliknutím na sloupec zobrazíte neúspěšné dotazy.',
      'Tokeny počítá poskytovatel u každého volání syntézy a průměrují se přes dotazy; tokeny soudce se nepočítají.'],
  },
  slice: {
    terms: ['Adapter', 'Micro F1 and accuracy'], doc: 'measured',
    en: ['In which categories or domains of question does each adapter score, and where does it lose?',
      'A grid: one row per adapter, one column per category (or per domain, with the switch); each cell is the score in percent, and the darker, the higher. A column where every adapter is pale is hard for the synthesis model; one where only some are pale points at retrieval. Click a cell to list that adapter\u2019s failed reads.',
      'Categories and domains are the dataset\u2019s own labels. The metric is the one selected for the scores.'],
    cs: ['Ve kterých kategoriích nebo doménách otázek každý adaptér boduje a kde ztrácí?',
      'Mřížka: jeden řádek na adaptér, jeden sloupec na kategorii (nebo na doménu, podle přepínače); každá buňka je skóre v procentech, čím tmavší, tím vyšší. Sloupec, kde jsou světlé všechny adaptéry, je těžký pro syntézní model; kde jen některé, tam vázne vyhledávání. Kliknutím na buňku zobrazíte neúspěšné dotazy toho adaptéru.',
      'Kategorie a domény jsou vlastní štítky datasetu. Metrika je ta, kterou jste zvolili u skóre.'],
  },
  taxonomy: {
    terms: ['Failure class', 'Full history'], doc: 'failures',
    en: ['Why do the failed reads fail?',
      'One bar per adapter, split by failure class. Retrieval classes are memory\u2019s fault; the full history fails the others too, so they belong to the synthesis model or the question. Click a segment to list exactly those reads.',
      'A read counts as failed when it failed in at least half its runs. The class is decided against the full-history ceiling, never by hand.'],
    cs: ['Proč neúspěšné dotazy selhávají?',
      'Jeden sloupec na adaptér, rozdělený podle třídy selhání. Třídy vyhledávání jsou vina paměti; v ostatních selhává i celá historie, takže patří syntéznímu modelu nebo otázce. Kliknutím na úsek zobrazíte právě ty dotazy.',
      'Dotaz se počítá jako neúspěšný, když selhal aspoň v polovině svých běhů. Třída se určuje proti stropu celé historie, nikdy ručně.'],
  },
  tradeoff: {
    terms: ['Cost per correct answer', 'Latency p50 and p95'], doc: 'scored',
    en: ['What does a correct answer cost, and how long does a read take?',
      'Each dot is one adapter: p95 read latency across (log scale), cost per correct answer up, dot size by score. Down and to the left is cheaper and faster; a big dot there is the best trade. Click a dot to list its failed reads.',
      'Cost is what the system under test spent over the reads it got right; latency is retrieval plus synthesis. The judge is excluded from both.'],
    cs: ['Kolik stojí správná odpověď a jak dlouho trvá dotaz?',
      'Každá tečka je jeden adaptér: vodorovně latence dotazu p95 (logaritmická osa), svisle cena za správnou odpověď, velikost tečky podle skóre. Dole vlevo je levnější a rychlejší; velká tečka tam je nejlepší kompromis. Kliknutím na tečku zobrazíte její neúspěšné dotazy.',
      'Cena je to, co měřený systém utratil, dělené správně zodpovězenými dotazy; latence je vyhledání plus syntéza. Soudce je z obojího vyloučen.'],
  },
  failures: {
    terms: ['Failure class', 'Scenario and read'], doc: 'reproduce',
    en: ['Which reads exactly did an adapter get wrong, and can I run one again?',
      'Pick an adapter and a class, or search the question, the label or the answer. Each row is one read that failed in at least half its runs; open it for the writes that were handed over and the command that replays it alone.',
      'Every failure in report.json names its scenario and read, the writes handed over, the answer and the label. The replay command runs that one read with the same adapter, into a scratch directory.'],
    cs: ['Které dotazy přesně adaptér zodpověděl špatně a můžu si jeden spustit znovu?',
      'Vyberte adaptér a třídu, nebo hledejte v otázce, správné odpovědi či odpovědi. Každý řádek je jeden dotaz, který selhal aspoň v polovině běhů; otevřete ho a uvidíte předané zápisy a příkaz, který ho přehraje samotný.',
      'Každé selhání v report.json uvádí svůj scénář a dotaz, předané zápisy, odpověď a správnou odpověď. Příkaz pro přehrání spustí ten jeden dotaz se stejným adaptérem do dočasného adresáře.'],
  },
  forest: {
    terms: ['Paired difference', 'Methodology version', 'Budget'], doc: 'scored',
    en: ['Which differences between adapters are measured, and which are noise?',
      'Each row is A minus B with its interval. Blue: A measured higher; red: A measured lower; grey: the interval crosses zero, so no difference is measured. Against a baseline, A is the Majordomus side. Click a row to find it in the table below.',
      'Each read is averaged over its runs first, then a seeded percentile bootstrap resamples whole scenarios, because the reads of one scenario share its state. A read that either side never answered is left out of both.'],
    cs: ['Které rozdíly mezi adaptéry jsou naměřené a které jsou šum?',
      'Každý řádek je A minus B se svým intervalem. Modrá: A naměřeně výš; červená: A naměřeně níž; šedá: interval protíná nulu, rozdíl naměřen nebyl. Proti baseline je A vždy strana Majordomu. Kliknutím na řádek ho najdete v tabulce níže.',
      'Každý dotaz se nejdřív zprůměruje přes své běhy, pak seedovaný percentilový bootstrap převzorkuje celé scénáře, protože dotazy jednoho scénáře sdílejí jeho stav. Dotaz, na který jedna strana nikdy neodpověděla, se vynechá z obou.'],
  },
  paired: {
    terms: ['Paired difference', 'Budget'], doc: 'scored',
    en: ['What is every comparison\u2019s difference, interval and reading?',
      'One row per pair, with the scenarios and reads it rests on, the difference in micro F1 and in accuracy, and the reading on the suite\u2019s primary metric. A comparison of adapters held to different budgets says so.',
      'The table is report.json\u2019s paired section, unchanged; the page computes none of it.'],
    cs: ['Jaký je u každého srovnání rozdíl, interval a výklad?',
      'Jeden řádek na dvojici, se scénáři a dotazy, na kterých stojí, rozdílem v micro F1 a v přesnosti a výkladem podle hlavní metriky sady. Srovnání adaptérů s různými rozpočty to uvádí.',
      'Tabulka je beze změny sekce paired z report.json; stránka z ní nic nepočítá.'],
  },
  data: {
    terms: ['Adapter', 'Methodology version', 'Cost per correct answer'], doc: 'scored',
    en: ['What are all the numbers, for every adapter, in one place?',
      'One row per recorded result, one column per measure. Sort by any column, filter by suite or text, and download what you see as CSV or the whole report as JSON. Click a row to list its failed reads.',
      'The table is the report\u2019s results, read as they are: no figure on this page is computed anywhere else. Accuracy counts errored reads as wrong; the spread is the standard deviation over runs.'],
    cs: ['Jaká jsou všechna čísla, pro každý adaptér, na jednom místě?',
      'Jeden řádek na zaznamenaný výsledek, jeden sloupec na míru. Řaďte podle libovolného sloupce, filtrujte podle sady nebo textu a stáhněte, co vidíte, jako CSV, nebo celý report jako JSON. Kliknutím na řádek zobrazíte jeho neúspěšné dotazy.',
      'Tabulka jsou výsledky z reportu tak, jak jsou: žádné číslo na stránce se nepočítá jinde. Přesnost počítá chybové dotazy jako špatné; rozptyl je směrodatná odchylka přes běhy.'],
  },
  published: {
    terms: ['Published', 'Synthesis model and judge'], doc: 'not',
    en: ['What did xmemory report for its own and other systems?',
      'These are figures quoted from xmemory\u2019s publication, with their source. They were not run here and are never drawn as measured.',
      'xmemory\u2019s pipeline is not public, and the judge model behind its bundles is not named, so only the compatible F1 is set beside them, and only as a quotation.'],
    cs: ['Co xmemory uvedlo pro svůj a další systémy?',
      'Jsou to čísla citovaná z publikace xmemory se zdrojem. Zde nebyla spuštěna a nikdy se nekreslí jako naměřená.',
      'Pipeline xmemory není veřejná a model soudce za jeho balíčky není jmenován, takže se vedle nich staví jen kompatibilní F1, a to jen jako citace.'],
  },
  diagram: {
    terms: ['Adapter', 'Budget', 'Synthesis model and judge', 'Paired difference'], doc: 'measured',
    en: ['How does one figure of this page come to be?',
      'Left to right: the dataset at its pinned commit, the writes replayed into each adapter, retrieval within the adapter\u2019s budget, the synthesis model answering from what was retrieved, the judge scoring the answer, the metric over every read and the paired bootstrap that says which differences are measured. Each box leads to the section or the source that shows it.',
      'The chart is drawn from report.json when the page is built: the commit, the suites, the number of results by kind, the budgets, both models and the bootstrap\u2019s resamples, seed and confidence are the report\u2019s own values.'],
    cs: ['Jak vznikne jedno číslo na této stránce?',
      'Zleva doprava: dataset na připnutém commitu, zápisy přehrané do každého adaptéru, vyhledání v rozpočtu adaptéru, syntézní model, který odpovídá z vyhledaného, soudce, který odpověď hodnotí, metrika přes všechny dotazy a párový bootstrap, který říká, které rozdíly jsou naměřené. Každý blok vede na sekci nebo zdroj, který ho ukazuje.',
      'Diagram se kreslí z report.json při sestavení stránky: commit, sady, počty výsledků podle druhu, rozpočty, oba modely a počet převzorkování, seed a spolehlivost bootstrapu jsou hodnoty samotného reportu.'],
  },
  doc: {
    terms: ['Scenario and read', 'Micro F1 and accuracy', 'Failure class', 'Published'], doc: 'measured',
    en: ['What exactly does the method say?',
      'The method document itself, section by section: what is measured, the adapters, how a read is scored, what this is not, what the failures point at and how to reproduce it. Open a section to read it; its heading links to the same text on GitHub.',
      'Rendered at build time from docs/MEMORY-BENCHMARK.md, the one source of the method, so the page and the document cannot disagree; code is highlighted when the page is built, and no Markdown is left unrendered (the test refuses it).'],
    cs: ['Co přesně říká metodika?',
      'Samotný dokument metodiky po oddílech: co se měří, adaptéry, jak se dotaz hodnotí, co to není, na co ukazují selhání a jak to zopakovat. Oddíl otevřete kliknutím; jeho nadpis vede na stejný text na GitHubu. Dokument je psán anglicky.',
      'Vykresleno při sestavení z docs/MEMORY-BENCHMARK.md, jediného zdroje metodiky, takže stránka a dokument se nemohou rozcházet; kód je zvýrazněn při sestavení a žádný Markdown nezůstane nevykreslený (test to odmítne).'],
  },
  matrix: {
    terms: ['Paired difference', 'Budget', 'Methodology version'], doc: 'scored',
    en: ['Which Majordomus adapter beats which baseline, and by how much?',
      'Rows are Majordomus adapters, columns the baselines measured here; a cell is the row minus the column in percentage points. Blue: Majordomus measured higher; red: measured lower; pale: the interval crosses zero. The number is the difference, the bracket under it the 95 % interval.',
      'Only the stated methodology version is drawn, so no cell mixes versions; each cell is one paired comparison of report.json, resampled over scenarios (the bootstrap of the method). A pair whose budgets differ is marked, because more context, not better retrieval, may explain it.'],
    cs: ['Který adaptér Majordomu poráží kterou baseline a o kolik?',
      'Řádky jsou adaptéry Majordomu, sloupce baseline naměřené zde; buňka je řádek minus sloupec v procentních bodech. Modrá: Majordomus naměřeně výš; červená: naměřeně níž; bledá: interval protíná nulu. Číslo je rozdíl, závorka pod ním 95% interval.',
      'Kreslí se jen uvedená verze metodiky, takže žádná buňka nemíchá verze; každá buňka je jedno párové srovnání z report.json, převzorkované přes scénáře (bootstrap metodiky). Dvojice s různými rozpočty je označena, protože rozdíl může vysvětlit víc kontextu, ne lepší vyhledání.'],
  },
  method: {
    terms: ['Methodology version', 'Synthesis model and judge'], doc: 'reproduce',
    en: ['Under what exactly was this measured, and how do I repeat it?',
      'The dataset and its commit, the models, the Majordomus builds and the runner commits behind every figure, then the commands that recreate exactly the runs counted here.',
      'Every run records its executable\u2019s path, version, sha256 and commit; two builds are two results and are never pooled. The prompts are read verbatim from the pinned dataset at run time, and their hashes are in every run record.'],
    cs: ['Za jakých přesně podmínek se to měřilo a jak to zopakuju?',
      'Dataset a jeho commit, modely, buildy Majordomu a commity spouštěče za každým číslem, pak příkazy, které znovu vytvoří přesně ty běhy, které se zde počítají.',
      'Každý běh zaznamená cestu, verzi, sha256 a commit spustitelného souboru; dva buildy jsou dva výsledky a nikdy se nesčítají. Prompty se čtou doslova z připnutého datasetu při běhu a jejich hashe jsou v každém záznamu běhu.'],
  },
};

import { FORMAL } from './formal.mjs';
export { FORMAL };

const UI = {
  en: { how: 'How to read this', question: 'The question', read: 'How to read it', under: 'Under the hood',
    terms: 'Terms', method: 'Method', theme: 'Colour theme', system: 'System', light: 'Light', dark: 'Dark',
    language: 'Language', other: 'Česky', about: 'About this benchmark', doc: 'The method in full',
    runs: 'Every raw run and report.json', dataset: 'Dataset', top: 'Back to the top',
    foot: (v) => `Methodology version ${v}. Figures xmemory published are quoted, not reproduced. Every figure on this page is derived from the recorded runs.`,
    link: 'Link to', copied: 'copied', siteName: 'Majordomus memory benchmark',
    termPage: 'Its own page: data, formula, where it is used', formal: 'Formally', depth: 'Explanations', plain: 'Plain', technical: 'Technical', scientific: 'Scientific' },
  cs: { how: 'Jak to číst', question: 'Otázka', read: 'Jak to číst', under: 'Pod kapotou',
    terms: 'Pojmy', method: 'Metodika', theme: 'Barevný motiv', system: 'Systém', light: 'Světlý', dark: 'Tmavý',
    language: 'Jazyk', other: 'English', about: 'O tomto benchmarku', doc: 'Celá metodika',
    runs: 'Všechny surové běhy a report.json', dataset: 'Dataset', top: 'Zpět nahoru',
    foot: (v) => `Verze metodiky ${v}. Čísla publikovaná xmemory jsou citovaná, ne zopakovaná. Každé číslo na stránce je odvozené ze zaznamenaných běhů.`,
    link: 'Odkaz na', copied: 'zkopírováno', siteName: 'Paměťový benchmark Majordomu',
    termPage: 'Vlastní stránka: data, vzorec, kde se používá', formal: 'Formálně', depth: 'Vysvětlení', plain: 'Populárně', technical: 'Technicky', scientific: 'Vědecky' },
};
export const ui = (lang) => pick(lang, UI);

const termLink = (key, lang) => `<a class="term underline decoration-dotted underline-offset-2 hover:text-[var(--mj-accent)]" href="#${termId(key)}">${esc(termName(key, lang))}</a>`;
const docLink = (key, lang) => {
  const d = DOC_ANCHORS[key];
  return `<a class="underline underline-offset-2 hover:text-[var(--mj-accent)]" href="${DOC}#${d.anchor}" rel="noopener">${esc(pick(lang, d))}</a>`;
};

// The explainer of one section or chart: closed by default, readable without scripts, indexed.
// `derived` replaces the third part when the report itself says what is under the hood.
// The halves as the report declares them: suite, version, the scenarios of each half and how
// strongly the held-out half is held out. Null when no result carries halves.
export function halvesUnder(report, lang = 'en') {
  const r = report.results.find((x) => (x.partitions || []).length);
  if (!r) return null;
  const part = (n) => r.partitions.find((p) => p.name === n);
  const d = part('design'), h = part('held_out');
  if (!d || !h) return null;
  const n = (id) => (/(\d+)$/.exec(id) || [null, id])[1];
  const suite = r.suite === 'splitwise' ? 'Splitwise' : r.suite.replace(/_/g, '-');
  const weak = h.strength === 'weak';
  if (lang === 'cs') {
    return `U ${suite} návrh verze ${r.methodology_version} studoval scénáře ${n(d.first)} až ${n(d.last)} (${d.scenarios}); ${n(h.first)} až ${n(h.last)} (${h.scenarios}) jsou odložené${weak ? ', jen slabě: jejich dřívější chyby byly viděny, i když ne rozebírány' : ''}. Číslo ${suite} v souhrnu je z odložené poloviny.`;
  }
  return `On ${suite}, the version ${r.methodology_version} design studied scenarios ${n(d.first)} to ${n(d.last)} (${d.scenarios}); ${n(h.first)} to ${n(h.last)} (${h.scenarios}) are held out${weak ? ', only weakly: their earlier failures had been seen, though not analysed' : ''}. The summary\u2019s ${suite} figure is the held-out half\u2019s.`;
}

export function explainer(key, lang = 'en', derived = null) {
  const e = EXPLAIN[key];
  if (!e) throw new Error(`no explainer for ${key}`);
  const [question, read, fixed] = pick(lang, e);
  const under = derived ?? fixed;
  const formal = FORMAL[key] ? pick(lang, FORMAL[key]) : null;
  const u = ui(lang);
  const part = (label, text, level = 'plain') => `<div data-level="${level}"><dt class="text-xs font-semibold uppercase tracking-wide text-[var(--mj-muted)]">${esc(label)}</dt><dd class="mt-1 text-[var(--mj-body)]">${esc(text)}</dd></div>`;
  return `<details class="explain mt-1 mb-3 rounded-lg border border-[var(--mj-line)] bg-[var(--mj-sunken)] px-3 py-2 text-sm" data-explain="${esc(key)}">
<summary class="cursor-pointer select-none font-medium text-[var(--mj-accent)]">${esc(u.how)}</summary>
<dl class="mt-3 grid gap-3 md:grid-cols-[repeat(auto-fit,minmax(15rem,1fr))]">
${part(u.question, question)}
${part(u.read, read)}
${part(u.under, under, 'technical')}
${formal ? part(u.formal, formal, 'scientific') : ''}
</dl>
<p class="mt-3 border-t border-[var(--mj-line)] pt-2 text-[var(--mj-muted)]">${esc(u.terms)}: ${e.terms.map((t) => termLink(t, lang)).join(', ')}. ${esc(u.method)}: ${docLink(e.doc, lang)}.</p>
</details>`;
}

// The glossary: every term, each under the anchor the explainers link to.
export function glossary(lang = 'en') {
  return `<div id="glossary-accordion" data-accordion="collapse">${Object.keys(TERMS).map((key, i) => {
    const [name, text] = pick(lang, TERMS[key]);
    return `<h3 id="${termId(key)}" class="rounded-lg"><button type="button" data-bench="accordion" class="flex w-full items-center justify-between gap-3 border-b border-[var(--mj-line)] py-3 text-left font-medium" data-accordion-target="#g-b-${i}" aria-expanded="false" aria-controls="g-b-${i}"><span>${esc(name)}</span><span aria-hidden="true">+</span></button></h3>
<div id="g-b-${i}" class="hidden" aria-labelledby="${termId(key)}"><p class="py-3 text-sm text-[var(--mj-body)]">${esc(text)}</p><p class="pb-3 text-sm"><a class="term-page font-medium text-[var(--mj-accent)] underline underline-offset-2" href="terms/${termId(key).replace(/^g-/, '')}.html">${esc(pick(lang, UI).termPage)} \u2192</a></p></div>`;
  }).join('\n')}</div>`;
}

function clip(text, n) {
  const t = String(text).replace(/\s+/g, ' ').trim();
  return t.length <= n ? t : `${t.slice(0, t.lastIndexOf(' ', n - 1))}\u2026`;
}

// The head a reader from a search or a shared link sees first: description, canonical address
// and its language alternates, previews and a schema.org Dataset, plus the remembered theme
// applied before the first paint.
export function headMeta(report, { title, description, lang = 'en', themeKey = 'color-theme', path = '' }) {
  const said = clip(description, 200);
  const canonical = canonicalOf(lang, path);
  const ld = {
    '@context': 'https://schema.org',
    '@type': 'Dataset',
    name: ui(lang).siteName,
    description: said,
    url: canonical,
    inLanguage: lang,
    version: String(report.methodology_version),
    creator: { '@type': 'Organization', name: 'Majordomus', url: SITE },
    isBasedOn: report.dataset.url,
    measurementTechnique: 'xmemory end-to-end and Splitwise suites, published synthesis and judge '
      + 'prompts, micro-averaged F1 and accuracy, paired percentile bootstrap over scenarios',
    variableMeasured: ['Compatible micro F1', 'Accuracy', 'Strict accuracy', 'Hallucination rate',
      'Cost per correct answer', 'Read latency p50 and p95'],
    distribution: [{ '@type': 'DataDownload', encodingFormat: 'application/json',
      contentUrl: `${RUNS.replace('/tree/', '/blob/')}/report.json?raw=1` }],
  };
  const meta = (k, v, attr = 'name') => `<meta ${attr}="${k}" content="${esc(v)}">`;
  return [
    meta('description', said),
    meta('robots', 'index, follow'),
    `<link rel="canonical" href="${canonical}">`,
    ...LANGS.map((l) => `<link rel="alternate" hreflang="${l}" href="${canonicalOf(l, path)}">`),
    `<link rel="alternate" hreflang="x-default" href="${canonicalOf('en', path)}">`,
    meta('og:type', 'article', 'property'),
    meta('og:site_name', 'Majordomus', 'property'),
    meta('og:locale', LOCALES[lang], 'property'),
    ...LANGS.filter((l) => l !== lang).map((l) => meta('og:locale:alternate', LOCALES[l], 'property')),
    meta('og:title', title, 'property'),
    meta('og:description', said, 'property'),
    meta('og:url', canonical, 'property'),
    meta('og:image', `${SITE}${CARD.path}`, 'property'),
    meta('og:image:type', CARD.type, 'property'),
    meta('og:image:width', String(CARD.width), 'property'),
    meta('og:image:height', String(CARD.height), 'property'),
    meta('og:image:alt', title, 'property'),
    meta('twitter:card', 'summary_large_image'),
    meta('twitter:title', title),
    meta('twitter:description', said),
    meta('twitter:image', `${SITE}${CARD.path}`),
    meta('twitter:image:alt', title),
    '<meta name="color-scheme" content="light dark">',
    '<meta name="theme-color" media="(prefers-color-scheme: light)" content="#ffffff">',
    '<meta name="theme-color" media="(prefers-color-scheme: dark)" content="#111827">',
    `<script type="application/ld+json">${JSON.stringify(ld).replace(/</g, '\\u003c')}</script>`,
    `<script>try{const t=localStorage.getItem(${JSON.stringify(themeKey)});if(t==='light'||t==='dark')document.documentElement.dataset.theme=t}catch(e){}</script>`,
  ].join('\n');
}

// System, light or dark; the choice is remembered where the browser allows it.
// How deep the explanations go: plain (the question and how to read it), technical (what is
// under the hood) or scientific (the definitions); remembered, and in the address.
export function depthSwitch(lang = 'en') {
  const u = ui(lang);
  return `<div class="inline-flex rounded-lg border border-[var(--mj-line)] text-sm" role="group" aria-label="${esc(u.depth)}">${['plain', 'technical', 'scientific'].map((d) => `<button type="button" data-bench="depth" data-depth-set="${d}" class="px-2.5 py-1.5 first:rounded-s-lg last:rounded-e-lg hover:bg-[var(--mj-sunken)] aria-pressed:bg-[var(--mj-accent-soft)] aria-pressed:font-semibold" aria-pressed="false">${esc(u[d])}</button>`).join('')}</div>`;
}

export function themeToggle(lang = 'en') {
  const u = ui(lang);
  const b = (mode, label, edge) => `<button type="button" data-bench="theme" data-theme-set="${mode}" class="theme-set border border-[var(--mj-line)] px-3 py-1.5 text-sm font-medium hover:bg-[var(--mj-sunken)]${edge}" aria-pressed="false">${esc(label)}</button>`;
  return `<div class="inline-flex shadow-xs" role="group" aria-label="${esc(u.theme)}">${b('system', u.system, ' rounded-s-lg')}${b('light', u.light, '')}${b('dark', u.dark, ' rounded-e-lg')}</div>`;
}

// The link to the same page in the other language, relative so that it works wherever the
// pair is served: on the site, and in an artifact that holds both files.
export function languageSwitch(lang = 'en', file = 'index.html') {
  const other = lang === 'en' ? 'cs' : 'en';
  const href = lang === 'en' ? `cs/${file}` : `../${file}`;
  return `<a class="lang-switch rounded-lg border border-[var(--mj-line)] px-3 py-1.5 text-sm font-medium hover:bg-[var(--mj-sunken)]" href="${href}" hreflang="${other}" lang="${other}" data-site-href="${pathOf(other)}">${esc(ui(lang).other)}</a>`;
}

export function pageFooter(report, lang = 'en', file = 'index.html') {
  const u = ui(lang);
  const link = (href, words) => `<li><a class="underline underline-offset-2 hover:text-[var(--mj-accent)]" href="${href}" rel="noopener">${esc(words)}</a></li>`;
  return `<footer class="mt-12 border-t border-[var(--mj-line)] pt-6 pb-10 text-sm text-[var(--mj-muted)]">
<div class="flex flex-wrap items-start justify-between gap-6">
<nav aria-label="${esc(u.about)}"><ul class="space-y-1">
${link(DOC, u.doc)}
${link(RUNS, u.runs)}
${link(`${report.dataset.url}/tree/${report.dataset.commit}`, `${u.dataset}: ${report.dataset.repository} @ ${String(report.dataset.commit).slice(0, 12)}`)}
${link(SITE, 'Majordomus')}
</ul></nav>
<div class="flex flex-col items-end gap-3">${themeToggle(lang)}${languageSwitch(lang, file)}<a class="underline underline-offset-2" href="#top">${esc(u.top)}</a></div>
</div>
<p class="mt-6">${esc(u.foot(report.methodology_version))}</p>
</footer>`;
}

// The client half: theme buttons, permalinks, glossary links that open their term, a site
// address for the language switch when served from the site, and a click on any chart mark
// that names an adapter lists that adapter's failed reads.
export const EXPLAIN_CLIENT = String.raw`
{
const root = document.documentElement;
const key = root.dataset.themeKey;
const U = JSON.parse(document.getElementById('explain-ui').textContent);
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const go = (el) => el && el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
function markTheme() {
  const mode = root.dataset.theme || 'system';
  document.querySelectorAll('[data-theme-set]').forEach((b) => {
    const on = b.dataset.themeSet === mode;
    b.setAttribute('aria-pressed', String(on));
    b.classList.toggle('bg-[var(--mj-accent-fill)]', on);
    b.classList.toggle('text-[var(--mj-on-accent)]', on);
  });
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-theme-set]');
  if (!b) return;
  const mode = b.dataset.themeSet;
  if (mode === 'system') delete root.dataset.theme; else root.dataset.theme = mode;
  try { if (mode === 'system') localStorage.removeItem(key); else localStorage.setItem(key, mode); } catch (err) { /* storage refused: the choice lasts this visit */ }
  markTheme();
});
markTheme();

// on the site the other language lives at its own address; in a file pair, beside this one
if (location.hostname === 'majordomus.dev') document.querySelectorAll('a[data-site-href]').forEach((a) => { a.href = a.dataset.siteHref + location.hash; });
else document.querySelectorAll('a[data-site-href]').forEach((a) => a.addEventListener('click', () => { a.href = a.getAttribute('href').split('#')[0] + location.hash; }));

// a heading's permalink: the address of its section, copied where the browser allows it
document.querySelectorAll('main h2, main h3').forEach((h) => {
  const host = h.id ? h : h.closest('[id]');
  if (!host || h.closest('#drawer') || h.closest('#glossary-accordion')) return;
  const a = document.createElement('a');
  a.href = '#' + host.id;
  a.className = 'permalink ml-2 align-middle text-base font-normal text-[var(--mj-muted)] opacity-60 hover:opacity-100 hover:text-[var(--mj-accent)]';
  a.setAttribute('aria-label', U.link + ' ' + h.textContent.trim());
  a.textContent = '#';
  a.addEventListener('click', (e) => {
    e.preventDefault();
    history.replaceState(null, '', '#' + host.id);
    go(host);
    try { navigator.clipboard.writeText(location.href).then(() => { a.textContent = U.copied; setTimeout(() => { a.textContent = '#'; }, 1400); }, () => {}); } catch (err) { /* the address bar holds it */ }
  });
  h.appendChild(a);
});

// a link to a term opens it in the glossary
function openTerm(id) {
  const head = document.getElementById(id);
  if (!head) return false;
  const btn = head.querySelector('button[aria-controls]');
  const body = btn && document.getElementById(btn.getAttribute('aria-controls'));
  if (body && body.classList.contains('hidden')) { body.classList.remove('hidden'); btn.setAttribute('aria-expanded', 'true'); }
  go(head);
  head.classList.add('ring-2', 'ring-[var(--mj-accent)]');
  setTimeout(() => head.classList.remove('ring-2', 'ring-[var(--mj-accent)]'), 1600);
  return true;
}
document.addEventListener('click', (e) => {
  const a = e.target.closest('a.term');
  if (a && openTerm(a.getAttribute('href').slice(1))) { e.preventDefault(); history.replaceState(null, '', a.getAttribute('href')); }
});
if (location.hash.startsWith('#g-')) setTimeout(() => openTerm(location.hash.slice(1)), 400);

// every mark that names an adapter lists its failed reads; a paired row finds its table row
const strip = (n) => String(n || '').replace(/ \(v[\d?]+\)$/, '');
function toFailures(names) {
  const sel = document.getElementById('f-adapter');
  if (!sel) return false;
  // the version named wins; only a name no option carries exactly falls back to another version's
  const opts = [...sel.options];
  const opt = opts.find((o) => names.includes(o.value)) || opts.find((o) => names.some((n) => n && strip(n) === strip(o.value)));
  if (!opt) return false;
  sel.value = opt.value;
  sel.dispatchEvent(new Event('change'));
  go(document.getElementById('sec-failures'));
  return true;
}
window.benchToFailures = toFailures;
function toPair(chart, p) {
  const labels = (chart.getOption().yAxis || [{}])[0].data || [];
  const label = p.data && p.data.pair ? p.data.pair.join(' \u2212 ') : labels[Array.isArray(p.value) ? p.value[1] : p.dataIndex];
  if (!label) return;
  const [a, b] = String(label).split(' \u2212 ').map(strip);
  const row = [...document.querySelectorAll('#paired-table tbody tr')].find((tr) => {
    const codes = [...tr.querySelectorAll('code')].map((c) => strip(c.textContent));
    return codes.length === 2 && ((codes[0] === a && codes[1] === b) || (codes[0] === b && codes[1] === a));
  });
  if (!row) return;
  // a row past the first fifteen is shown before it is scrolled to
  if (row.hidden) { const more = document.getElementById('p-more'); if (more && !more.hidden) more.click(); }
  go(row);
  document.querySelectorAll('#paired-table tr[data-picked]').forEach((r) => r.removeAttribute('data-picked'));
  row.dataset.picked = label;
  row.classList.add('bg-[var(--mj-accent-soft)]');
  setTimeout(() => row.classList.remove('bg-[var(--mj-accent-soft)]'), 2400);
}
{
  const DEPTHS = ['plain', 'technical', 'scientific'];
  const q = new URLSearchParams(location.search).get('depth');
  let stored = null; try { stored = localStorage.getItem('bench-depth'); } catch (e) {}
  const set = (d, save) => {
    document.documentElement.dataset.depth = d;
    document.querySelectorAll('[data-depth-set]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.depthSet === d)));
    if (save) { try { localStorage.setItem('bench-depth', d); } catch (e) {}
      const u = new URL(location.href); u.searchParams.set('depth', d); history.replaceState(null, '', u); }
    // a deeper reading opens the explainers, so the reader sees what they asked for
    if (save && d !== 'plain') document.querySelectorAll('details.explain').forEach((x) => { x.open = d === 'scientific' || x.open; });
  };
  set(DEPTHS.includes(q) ? q : DEPTHS.includes(stored) ? stored : 'technical', false);
  document.querySelectorAll('[data-depth-set]').forEach((b) => b.addEventListener('click', () => set(b.dataset.depthSet, true)));
}
const OWN = new Set(['chart-score', 'chart-taxonomy']);
document.addEventListener('bench:chart', (e) => {
  const { id, chart } = e.detail;
  if (OWN.has(id)) return;
  chart.on('click', (p) => {
    if (id === 'chart-forest' || id === 'chart-matrix') return toPair(chart, p);
    const ys = (chart.getOption().yAxis || [{}])[0].data || [];
    const y = Array.isArray(p.value) ? ys[p.value[1]] : null;
    toFailures([p.seriesName, p.name, p.data && p.data.name, p.data && p.data.p && p.data.p.label, y]);
  });
});
}
`;

// The words the client half needs, in the page's language.
export function explainUi(lang = 'en') {
  const u = ui(lang);
  return JSON.stringify({ link: u.link, copied: u.copied }).replace(/</g, '\\u003c');
}
