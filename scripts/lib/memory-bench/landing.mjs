// The landing of the memory benchmark page: what a reader meets before the first chart. The
// headline and its finding, a sticky navigation, the key figures, what the benchmark measures in
// three short cards, who competes, the questions the page answers (each a link to the section
// that answers it), a guided tour, and the links out. Every figure is derived from the report;
// the words are the landing's own, in each language the page is published in.

import { atVersion, bestMajordomus, esc, labelOf, measuredWorse, versionOf } from './page.mjs';

export const REPOSITORY = 'https://github.com/korczis/prismatic-majordomus';
const SITE = { en: 'https://majordomus.dev/', cs: 'https://majordomus.dev/cs/' };
const NUM = { en: 'en-US', cs: 'cs-CZ' };

// Czech counts: 1 běh, 2-4 běhy, 5 and more (and 0) běhů; English: one or many.
export const plural = (lang, n, [one, few, many]) => {
  if (lang !== 'cs') return n === 1 ? one : few;
  return n === 1 ? one : n >= 2 && n <= 4 ? few : many;
};
const num = (lang, x, digits) => x.toLocaleString(NUM[lang],
  { minimumFractionDigits: digits, maximumFractionDigits: digits });

// The kinds of adapter, in the colours the charts draw them in.
const KINDS = [['majordomus', 1], ['majordomus-assisted', 4], ['baseline', 3]];
// written out whole, so that the compiled stylesheet finds each class in the page source
const SWATCH = { 1: 'bg-[var(--mj-series-1)]', 3: 'bg-[var(--mj-series-3)]', 4: 'bg-[var(--mj-series-4)]' };

export const WORDS = {
  en: {
    notMeasured: 'not measured',
    pct: (x, d = 2) => `${num('en', x * 100, d)} %`,
    runs: (n) => `${n} run(s)`,
    crumbs: ['Majordomus', 'Benchmarks', 'Memory'],
    eyebrow: (repo, commit, v) => `Memory benchmark on ${repo} at ${commit}, methodology ${v}`,
    // the headline says where Majordomus stands, never a bare score: against the full history and
    // against the baseline that retrieves under the same budget, each as the paired test measured it
    title: (budget, ceil, base) => `${budget ? `Within ${budget} tokens, Majordomus is` : 'Majordomus is'} ${ceil}${base}`,
    pp: (x) => `${x >= 0 ? '+' : '\u2212'}${num('en', Math.abs(x * 100), 2)} pp`,
    ppAbs: (x) => `${num('en', Math.abs(x * 100), 2)} pp`,
    ms: (x) => (x < 1 ? 'under 1 ms' : `${Math.round(x).toLocaleString('en-US')} ms`),
    ceilWords: {
      none: (d) => `within the noise of the full history (${d})`,
      loss: (d) => `measurably below the full history (${d})`,
      gain: (d) => `measurably above the full history (${d})`,
      unpaired: (d) => `${d} from the full history, with no paired test`,
      absent: 'measured with no full-history ceiling to compare',
    },
    baseWords: {
      gain: (d, b) => ` and ${d} above ${b} at the same budget`,
      loss: (d, b) => ` and ${d} below ${b} at the same budget`,
      none: (d, b) => ` and level with ${b} at the same budget, within the noise (${d})`,
    },
    noTitle: 'Majordomus has no recorded run on the xmemory end-to-end benchmark',
    noFinding: 'Run the suite to measure it.',
    older: (v, cur) => ` (measured under version ${v}; version ${cur} has no Majordomus result eligible for the headline yet)`,
    sample: (adapter, runs, older, scenarios, reads, ceilRuns) => `${adapter}, ${runs}${older}${scenarios ? `, on ${scenarios} scenarios and ${reads} reads per run` : ''}${ceilRuns ? `; the full history ${ceilRuns}` : ''}.`,
    interval: (conf, lo, hi, covers) => ` Against the full history the paired ${conf} interval is [${lo}, ${hi}]${covers ? ', which covers zero: no measured difference.' : ', which excludes zero.'}`,
    fits: (share, b) => ` On ${share} of the questions the whole history fits ${b} tokens, so nothing had to be selected there.`,
    tokens: (a, b, share, small, more) => ` Synthesis reads ${a} tokens per read against ${b} for the full history, ${share} ${more ? 'more' : 'fewer'}${small ? ': no meaningful saving at this history size.' : '.'}`,
    retrieval: (a, p95, b) => ` Retrieval takes ${a} at p50 (p95 ${p95}); the full history takes ${b}.`,
    unselected: (list) => ` ${list} held every history whole and selected nothing: their scores are the full history's, not selection's.`,
    rests: 'What the headline figure rests on',
    badgeRuns: (n) => `${n} run(s) of the headline adapter`,
    badgeCeil: (n) => `full history: ${n} run(s)`,
    badgeFit: (share, b) => `${share} of questions fit ${b} tokens whole`,
    tour: 'Take the tour', method: 'Read the method', data: 'Download the data',
    tiles: {
      e2e: 'End-to-end F1',
      spread: (sd) => (sd == null ? 'spread not measured' : `± ${sd} pt`),
      over: (spread, runs) => `${spread} over ${runs}`,
      fit: (share, b) => `; ${share} of the questions fit ${b} tokens whole`,
      xmemory: (x) => `; xmemory reported ${x}, not reproduced here`,
      sw: (heldOut, weak) => (heldOut ? `Splitwise accuracy, ${weak ? 'weakly ' : ''}held-out half` : 'Splitwise accuracy'),
      errored: (e, n) => `, ${e} of ${n} reads errored and count as wrong`,
      halves: (n, weak, design, all) => `; ${n} scenarios the design did not study${weak ? ' (their earlier failures were seen, so only weakly held out)' : ''}; design half ${design}, all ${all}`,
      cost: 'Cost per correct answer', costNote: 'synthesis and model-assisted writes; the judge excluded',
      p95: 'Read latency p95', p95Note: (p50) => `p50 ${p50}, retrieval plus synthesis`,
      ms: (x) => `${Math.round(x).toLocaleString('en-US')} ms`,
      gap: 'Against the full history (F1)',
      gapNote: (lo, hi, covers) => `paired interval [${lo}, ${hi}]${covers ? ': covers zero, no measured difference' : ': excludes zero'}`,
      unpaired: 'no paired test against the full history', noCeiling: 'no full-history run to compare',
      tokens: 'Synthesis input per read (tokens)',
      tokensNote: (ceil, share, small, more) => `full history ${ceil}, ${share} ${more ? 'more' : 'fewer'}${small ? ': no meaningful saving at this history size' : ''}`,
      retrieval: 'Retrieval p50', retrievalNote: (ceil) => `full history ${ceil}: nothing to search`,
    },
    intro: 'In thirty seconds',
    what: 'What is measured',
    whatText: (scen, sw) => `How well an agent's memory answers from what it was told. Each scenario of the xmemory datasets writes a history into the memory, then asks questions about it: ${scen} end-to-end reads per run${sw ? `, ${sw} on the Splitwise ledger` : ''}.`,
    how: 'How',
    howText: (synth, judge, budget) => `Every memory hands its pick to one synthesis model (${synth}), ${budget ? `at most ${budget} tokens, ` : ''}and one judge (${judge}) scores the answer against a label the memory never saw. Only what is handed over differs.`,
    counts: 'What counts',
    countsText: (worse) => `Micro F1 end-to-end, accuracy on Splitwise, an errored read counted wrong. A difference counts only where its paired interval excludes zero, and every loss is published: ${worse} comparison(s) find Majordomus measurably below a baseline.`,
    who: 'Who competes',
    whoText: (adapters, runs, v) => `${adapters} adapters, ${runs} runs under methodology ${v}. Hatched grey bars on the charts are figures xmemory published, never measured here.`,
    kinds: { majordomus: 'Majordomus', 'majordomus-assisted': 'Majordomus, model-assisted writes', baseline: 'Baselines measured here' },
    questions: 'Questions this page answers',
    ask: {
      'sec-summary': 'What did the benchmark find, in plain words?',
      'sec-scores': 'How well does each memory answer?',
      'sec-differences': 'Is a difference real, or noise?',
      'sec-budget': 'What does a bigger budget buy?',
      'sec-breakdown': 'Which kinds of question are hard?',
      'sec-cost': 'What does a correct answer cost, and how fast is it?',
      'sec-failures': 'Which reads fail, and can I replay them?',
      'sec-data': 'Where is every number?',
      'sec-method': 'How was it measured, and can I rerun it?',
      'sec-glossary': 'What does a term mean?',
    },
    links: 'Sources',
    link: { dataset: 'Dataset at the measured commit', paper: 'The xmemory paper', doc: 'Method in full',
      report: 'report.json, every figure', runner: 'The runner', site: 'Majordomus' },
    of: 'of', prev: 'Back', next: 'Next', done: 'Done', close: 'Close the tour',
    nav: 'Sections and suite', suite: 'Suite', suites: { end_to_end: 'End-to-end', splitwise: 'Splitwise' },
    crumb: 'Breadcrumb',
  },
  cs: {
    notMeasured: 'neměřeno',
    pct: (x, d = 2) => `${num('cs', x * 100, d)} %`,
    runs: (n) => `${n} ${plural('cs', n, ['běh', 'běhy', 'běhů'])}`,
    crumbs: ['Majordomus', 'Benchmarky', 'Paměť'],
    eyebrow: (repo, commit, v) => `Benchmark paměti nad ${repo} v commitu ${commit}, metodika ${v}`,
    title: (budget, ceil, base) => `${budget ? `V rozpočtu ${budget} tokenů je Majordomus` : 'Majordomus je'} ${ceil}${base}`,
    pp: (x) => `${x >= 0 ? '+' : '\u2212'}${num('cs', Math.abs(x * 100), 2)} p. b.`,
    ppAbs: (x) => `${num('cs', Math.abs(x * 100), 2)} p. b.`,
    ms: (x) => (x < 1 ? 'méně než 1 ms' : `${Math.round(x).toLocaleString('cs-CZ')} ms`),
    ceilWords: {
      none: (d) => `srovnatelný s celou historií (${d}, v rámci šumu)`,
      loss: (d) => `změřeně pod celou historií (${d})`,
      gain: (d) => `změřeně nad celou historií (${d})`,
      unpaired: (d) => `${d} od celé historie, bez párového testu`,
      absent: 'změřen bez stropu celé historie ke srovnání',
    },
    baseWords: {
      gain: (d, b) => ` a o ${d} nad ${b} při stejném rozpočtu`,
      loss: (d, b) => ` a o ${d} pod ${b} při stejném rozpočtu`,
      none: (d, b) => ` a vyrovnaný s ${b} při stejném rozpočtu, v šumu (${d})`,
    },
    noTitle: 'Majordomus zatím nemá zaznamenaný běh v end-to-end benchmarku xmemory',
    noFinding: 'Spusťte sadu a změřte ji.',
    older: (v, cur) => ` (změřeno ve verzi ${v}; verze ${cur} zatím nemá výsledek Majordomu způsobilý pro titulek)`,
    sample: (adapter, runs, older, scenarios, reads, ceilRuns) => `${adapter}, ${runs}${older}${scenarios ? `, na ${scenarios} scénářích a ${reads} čteních za běh` : ''}${ceilRuns ? `; celá historie ${ceilRuns}` : ''}.`,
    interval: (conf, lo, hi, covers) => ` Proti celé historii je párový ${conf} interval [${lo}, ${hi}]${covers ? ', pokrývá nulu: žádný změřený rozdíl.' : ', vylučuje nulu.'}`,
    fits: (share, b) => ` U ${share} otázek se celá historie vejde do ${b} tokenů, takže se tam nemuselo nic vybírat.`,
    tokens: (a, b, share, small, more) => ` Syntéza čte ${a} tokenů na čtení proti ${b} u celé historie, o ${share} ${more ? 'víc' : 'méně'}${small ? ': při této velikosti historie žádná podstatná úspora.' : '.'}`,
    retrieval: (a, p95, b) => ` Vyhledání trvá ${a} v mediánu (p95 ${p95}); celá historie ${b}.`,
    unselected: (list) => ` ${list} pojaly každou historii celou a nic nevybraly: jejich skóre patří celé historii, ne výběru.`,
    rests: 'Na čem titulní číslo stojí',
    badgeRuns: (n) => `${n} ${plural('cs', n, ['běh', 'běhy', 'běhů'])} titulního adaptéru`,
    badgeCeil: (n) => `celá historie: ${n} ${plural('cs', n, ['běh', 'běhy', 'běhů'])}`,
    badgeFit: (share, b) => `${share} otázek se celých vešlo do ${b} tokenů`,
    tour: 'Projít stránku', method: 'Přečíst metodiku', data: 'Stáhnout data',
    tiles: {
      e2e: 'End-to-end F1',
      spread: (sd) => (sd == null ? 'rozptyl neměřen' : `± ${sd} b.`),
      over: (spread, runs) => `${spread} přes ${runs}`,
      fit: (share, b) => `; ${share} otázek se celých vešlo do ${b} tokenů`,
      xmemory: (x) => `; xmemory uvádí ${x}, zde nereprodukováno`,
      sw: (heldOut, weak) => (heldOut ? `Přesnost na Splitwise, ${weak ? 'slabě ' : ''}odložená polovina` : 'Přesnost na Splitwise'),
      errored: (e, n) => `, ${e} z ${n} čtení skončilo chybou a počítá se jako špatně`,
      halves: (n, weak, design, all) => `; ${n} scénářů, které návrh nestudoval${weak ? ' (jejich dřívější chyby byly viděny, proto jen slabě odložené)' : ''}; návrhová polovina ${design}, vše ${all}`,
      cost: 'Cena za správnou odpověď', costNote: 'syntéza a zápisy s pomocí modelu; bez soudce',
      p95: 'Latence čtení p95', p95Note: (p50) => `p50 ${p50}, vyhledání plus syntéza`,
      ms: (x) => `${Math.round(x).toLocaleString('cs-CZ')} ms`,
      gap: 'Proti celé historii (F1)',
      gapNote: (lo, hi, covers) => `párový interval [${lo}, ${hi}]${covers ? ': pokrývá nulu, žádný změřený rozdíl' : ': vylučuje nulu'}`,
      unpaired: 'bez párového testu proti celé historii', noCeiling: 'žádný běh celé historie ke srovnání',
      tokens: 'Vstup syntézy na čtení (tokeny)',
      tokensNote: (ceil, share, small, more) => `celá historie ${ceil}, o ${share} ${more ? 'víc' : 'méně'}${small ? ': při této velikosti historie žádná podstatná úspora' : ''}`,
      retrieval: 'Vyhledání, medián', retrievalNote: (ceil) => `celá historie ${ceil}: nic se nehledá`,
    },
    intro: 'Za třicet vteřin',
    what: 'Co se měří',
    whatText: (scen, sw) => `Jak dobře paměť agenta odpovídá z toho, co se dozvěděla. Každý scénář datových sad xmemory zapíše do paměti historii a pak se na ni ptá: ${scen} end-to-end čtení na běh${sw ? `, ${sw} na účetní knize Splitwise` : ''}.`,
    how: 'Jak',
    howText: (synth, judge, budget) => `Každá paměť předá svůj výběr jednomu syntetizujícímu modelu (${synth}), ${budget ? `nejvýše ${budget} tokenů, ` : ''}a jeden soudce (${judge}) odpověď hodnotí proti štítku, který paměť nikdy neviděla. Liší se jen to, co se předá.`,
    counts: 'Co se počítá',
    countsText: (worse) => `Micro F1 end-to-end, přesnost na Splitwise, čtení s chybou se počítá jako špatně. Rozdíl platí jen tam, kde jeho párový interval vylučuje nulu, a každá ztráta se zveřejňuje: ${worse} ${plural('cs', worse, ['srovnání nachází', 'srovnání nacházejí', 'srovnání nachází'])} Majordomus změřeně pod základní linií.`,
    who: 'Kdo soutěží',
    whoText: (adapters, runs, v) => `${adapters} ${plural('cs', adapters, ['adaptér', 'adaptéry', 'adaptérů'])}, ${runs} ${plural('cs', runs, ['běh', 'běhy', 'běhů'])} v metodice ${v}. Šrafované šedé sloupce v grafech jsou čísla, která zveřejnila xmemory, zde neměřená.`,
    kinds: { majordomus: 'Majordomus', 'majordomus-assisted': 'Majordomus, zápisy s pomocí modelu', baseline: 'Základní linie měřené zde' },
    questions: 'Otázky, na které stránka odpovídá',
    ask: {
      'sec-summary': 'Co benchmark zjistil, srozumitelně?',
      'sec-scores': 'Jak dobře která paměť odpovídá?',
      'sec-differences': 'Je rozdíl skutečný, nebo šum?',
      'sec-budget': 'Co přinese větší rozpočet?',
      'sec-breakdown': 'Které druhy otázek jsou těžké?',
      'sec-cost': 'Kolik stojí správná odpověď a jak je rychlá?',
      'sec-failures': 'Která čtení selhávají a dají se přehrát?',
      'sec-data': 'Kde je každé číslo?',
      'sec-method': 'Jak se měřilo a dá se to zopakovat?',
      'sec-glossary': 'Co znamená který pojem?',
    },
    links: 'Zdroje',
    link: { dataset: 'Datová sada v měřeném commitu', paper: 'Článek xmemory', doc: 'Metodika v plném znění',
      report: 'report.json, každé číslo', runner: 'Spouštěč', site: 'Majordomus' },
    of: 'z', prev: 'Zpět', next: 'Další', done: 'Hotovo', close: 'Zavřít prohlídku',
    nav: 'Oddíly a sada', suite: 'Sada', suites: { end_to_end: 'End-to-end', splitwise: 'Splitwise' },
    crumb: 'Drobečková navigace',
  },
};

const words = (lang) => WORDS[lang] ?? WORDS.en;

// The headline's title and finding in a language, from the facts headline() derived.
// Below this share of synthesis input saved against the full history, the page says there is no
// meaningful saving rather than quoting a percentage that reads as one.
export const SAVING_THRESHOLD = 0.10;

// The heading and the sentence under it, from the headline's facts alone. The heading is never
// the adapter's score by itself: it says where Majordomus stands against the full history and the
// baseline at the same budget, as the paired test measured each, so it can say Majordomus is worse.
export function headlineText(h, lang = 'en') {
  const w = words(lang);
  const f = h.facts;
  if (!f) return { title: w.noTitle, finding: w.noFinding };
  const v = f.versus;
  const ceil = f.ceiling == null ? w.ceilWords.absent
    : v ? w.ceilWords[f.verdict ?? 'none'](w.pp(v.difference))
      : w.ceilWords.unpaired(w.pp(-f.gap / 100));
  const b = f.base;
  const base = b?.verdict ? w.baseWords[b.verdict](b.verdict === 'none' ? w.pp(b.difference) : w.ppAbs(b.difference), b.label) : '';
  const title = w.title(f.budget, ceil, base);
  const older = f.older_version == null ? '' : w.older(f.older_version, f.current_version);
  let finding = w.sample(h.adapter, w.runs(f.runs), older, f.scenarios, f.reads, f.ceiling == null ? null : w.runs(f.ceiling_runs));
  if (v?.ci) {
    const conf = f.confidence == null ? '' : w.pct(f.confidence, 0);
    finding += w.interval(conf, w.pp(v.ci[0]), w.pp(v.ci[1]), v.ci[0] <= 0 && v.ci[1] >= 0);
  }
  if (f.fits != null && f.budget && f.fits > 0) finding += w.fits(w.pct(f.fits, 0), f.budget);
  if (f.saving != null) {
    finding += w.tokens(num(lang, f.tokens, 0), num(lang, f.ceiling_tokens, 0), w.pct(Math.abs(f.saving), 1),
      f.saving < SAVING_THRESHOLD, f.saving < 0);
  }
  if (f.retrieval != null && f.ceiling_retrieval != null) {
    finding += w.retrieval(w.ms(f.retrieval), w.ms(f.retrieval_p95 ?? f.retrieval), w.ms(f.ceiling_retrieval));
  }
  // an adapter's build is the same for every one of them and stands in the table: the name is enough here
  if (f.unselected?.length) finding += w.unselected(f.unselected.map((l) => l.replace(/@[0-9a-f]{12}$/, '')).join(', '));
  return { title, finding };
}

function tile(label, value, note, key = false) {
  return `<div class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4${key ? ' key' : ''}">
<dt class="text-sm text-[var(--mj-muted)]">${esc(label)}</dt>
<dd class="mt-1 text-3xl font-bold tracking-tight num">${esc(value)}</dd>
<p class="mt-1 text-sm text-[var(--mj-muted)]">${esc(note)}</p></div>`;
}

export function tiles(h, lang = 'en') {
  const w = words(lang);
  const t = w.tiles;
  const p = (x, d) => (x == null ? w.notMeasured : w.pct(x, d));
  const ms = (x) => (x == null ? w.notMeasured : t.ms(x));
  const e = h.e2e;
  const sw = h.splitwise;
  const e2eNote = e ? t.over(t.spread(e.sd == null ? null : num(lang, e.sd * 100, 2)), w.runs(e.runs))
    + (e.budget && e.fits != null ? t.fit(p(e.fits, 0), e.budget) : '') + t.xmemory(p(h.xmemory.f1)) : '';
  const swNote = sw ? w.runs(sw.runs) + (sw.errors ? t.errored(sw.errors, sw.reads) : '')
    + (sw.held_out ? t.halves(sw.scenarios, sw.strength === 'weak', p(sw.design), p(sw.all)) : '')
    + t.xmemory(p(h.xmemory.accuracy, 1)) : '';
  const f = h.facts;
  const v = f?.versus;
  const gapNote = v?.ci ? t.gapNote(w.pp(v.ci[0]), w.pp(v.ci[1]), v.ci[0] <= 0 && v.ci[1] >= 0)
    : f?.ceiling != null ? t.unpaired : t.noCeiling;
  const tokNote = f?.saving != null
    ? t.tokensNote(num(lang, f.ceiling_tokens, 0), w.pct(Math.abs(f.saving), 1), f.saving < SAVING_THRESHOLD, f.saving < 0) : t.noCeiling;
  return [
    tile(t.gap, v ? w.pp(v.difference) : w.notMeasured, gapNote, true),
    tile(t.e2e, e ? `${num(lang, e.f1 * 100, 2)} %` : w.notMeasured, e2eNote),
    tile(t.tokens, f?.tokens != null ? num(lang, f.tokens, 0) : w.notMeasured, tokNote),
    tile(t.retrieval, f?.retrieval != null ? w.ms(f.retrieval) : w.notMeasured,
      f?.ceiling_retrieval != null ? t.retrievalNote(w.ms(f.ceiling_retrieval)) : t.noCeiling),
    tile(t.sw(Boolean(sw?.held_out), sw?.strength === 'weak'), sw ? p(sw.accuracy) : w.notMeasured, swNote),
    tile(t.cost, h.cost == null ? w.notMeasured : `$${h.cost.toFixed(4)}`, t.costNote),
    tile(t.p95, ms(h.p95), t.p95Note(ms(h.p50))),
  ].join('\n');
}

// What the landing states, derived once from the report at the headline's version.
export function landingFacts(full) {
  const lead = bestMajordomus(full, 'end_to_end');
  const report = lead ? atVersion(full, versionOf(lead)) : full;
  const perRun = (r) => (r ? Math.round(r.pooled.reads / r.run_count) : null);
  const swLead = lead && report.results.find((r) => r.suite === 'splitwise' && r.adapter.name === lead.adapter.name);
  const kinds = KINDS.map(([kind, slot]) => ({ kind, slot,
    adapters: [...new Set(report.results.filter((r) => r.adapter.kind === kind).map((r) => r.adapter.name))].sort() }))
    .filter((k) => k.adapters.length);
  const arxiv = full.published.map((p) => /arXiv (\d{4}\.\d{4,5})/.exec(p.source)?.[1]).find(Boolean) ?? null;
  return {
    version: versionOf(lead ?? {}) ?? full.methodology_version,
    reads: perRun(lead), swReads: perRun(swLead),
    synth: lead?.llm?.synthesis_model ?? null, judge: lead?.llm?.judge_model ?? null,
    budget: lead?.budget?.tokens ?? null,
    worse: measuredWorse(report).length,
    adapters: kinds.reduce((n, k) => n + k.adapters.length, 0),
    runs: report.results.reduce((n, r) => n + r.run_count, 0),
    kinds,
    lead: lead ? labelOf(lead) : null,
    dataset: { repository: full.dataset.repository, url: full.dataset.url, commit: full.dataset.commit },
    arxiv,
  };
}

function card(title, text, extra = '') {
  return `<article class="rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-5">
<h3 class="text-base font-semibold">${esc(title)}</h3>
<p class="mt-2 text-sm text-[var(--mj-body)]">${esc(text)}</p>${extra}</article>`;
}

function links(f, lang) {
  const w = words(lang);
  const blob = (p) => `${REPOSITORY}/blob/master/${p}`;
  const out = [
    [w.link.dataset, `${f.dataset.url}/tree/${f.dataset.commit}`],
    ...(f.arxiv ? [[w.link.paper, `https://arxiv.org/abs/${f.arxiv}`]] : []),
    [w.link.doc, blob('docs/MEMORY-BENCHMARK.md')],
    [w.link.report, blob('.ai/repo/benchmarks/memory/report.json')],
    [w.link.runner, blob('scripts/memory-bench.mjs')],
    [w.link.site, SITE[lang] ?? SITE.en],
  ];
  return out.map(([name, href]) => `<li><a class="font-medium text-[var(--mj-accent)] underline-offset-2 hover:underline" href="${esc(href)}">${esc(name)}</a></li>`).join('');
}

// The tour's client: an Alpine component, its step in the address (?tour=N, never the hash,
// which holds the suite), Escape closes it and focus returns to what opened it.
const TOUR = `document.addEventListener('alpine:init',()=>{Alpine.data('benchTour',(steps)=>({steps,open:false,i:0,from:null,
init(){const n=Number(new URLSearchParams(location.search).get('tour'));if(n>=1&&n<=this.steps.length)this.$nextTick(()=>this.go(n-1));},
start(from){this.from=from||null;this.go(0);},
go(i){this.mark(false);this.i=Math.max(0,Math.min(i,this.steps.length-1));this.open=true;this.mark(true);
const u=new URL(location.href);u.searchParams.set('tour',String(this.i+1));history.replaceState(null,'',u);
const el=document.getElementById(this.steps[this.i].id);if(el)el.scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'auto':'smooth',block:'start'});
this.$nextTick(()=>{const b=this.$refs.next;if(b)b.focus();});},
mark(on){const s=this.steps[this.i];const el=s&&document.getElementById(s.id);if(el)el.classList.toggle('toured',on);},
close(){this.mark(false);this.open=false;const u=new URL(location.href);u.searchParams.delete('tour');history.replaceState(null,'',u);if(this.from)this.from.focus();}}));});`;

// The landing: header, navigation, key figures, the explainer, the questions and the tour.
// sections are [[id, label]] of the sections the page renders, in its order.
export function landing(report, { lang = 'en', sections = [], h, controls = '' } = {}) {
  const w = words(lang);
  const f = landingFacts(report);
  const { title, finding } = headlineText(h, lang);
  const commit = String(f.dataset.commit).slice(0, 12);
  const hf = h.facts;
  const badges = hf ? [w.badgeRuns(hf.runs),
    ...(hf.ceiling_runs != null ? [w.badgeCeil(hf.ceiling_runs)] : []),
    ...(hf.fits != null && hf.budget ? [w.badgeFit(w.pct(hf.fits, 0), hf.budget)] : [])] : [];
  const asked = sections.filter(([id]) => w.ask[id]);
  const steps = sections.map(([id, label]) => ({ id, title: label, text: w.ask[id] ?? '' }));
  const navLink = ([id, name]) => `<li class="shrink-0"><a href="#${esc(id)}" data-bench="nav-link" @click.prevent="document.getElementById('${esc(id)}').scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })" class="block rounded-lg px-3 py-1.5 hover:bg-[var(--mj-sunken)]" :class="$store.bench.section === '${esc(id)}' ? 'bg-[var(--mj-sunken)] font-semibold' : ''" :aria-current="$store.bench.section === '${esc(id)}' ? 'true' : null">${esc(name)}</a></li>`;
  const suiteButton = (s, edge) => `<button type="button" data-bench="suite" data-suite="${s}" @click="$store.bench.setSuite('${s}')" :aria-pressed="$store.bench.suite === '${s}'" :class="$store.bench.suite === '${s}' ? 'bg-[var(--mj-accent-fill)] border-[var(--mj-accent-fill)] text-[var(--mj-on-accent)]' : 'border-[var(--mj-line)]'" class="suite ${edge} border px-4 py-2 text-sm font-medium">${esc(w.suites[s])}</button>`;
  const chip = (k) => `<li class="flex items-start gap-3 rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-3">
<span aria-hidden="true" class="mt-1 inline-block h-3 w-3 shrink-0 rounded-sm ${SWATCH[k.slot]}"></span>
<div><p class="text-sm font-semibold">${esc(w.kinds[k.kind])} <span class="font-normal text-[var(--mj-muted)]">(${k.adapters.length})</span></p>
<p class="mt-1 text-xs text-[var(--mj-muted)]">${k.adapters.map((a) => `<code>${esc(a)}</code>`).join(', ')}</p></div></li>`;
  return `<header id="sec-top" x-data class="space-y-4">
<nav class="flex" aria-label="${esc(w.crumb)}"><ol class="inline-flex flex-wrap items-center gap-1 text-sm text-[var(--mj-muted)]">
<li><a class="hover:underline" href="${esc(SITE[lang] ?? SITE.en)}">${esc(w.crumbs[0])}</a></li><li aria-hidden="true">/</li>
<li>${esc(w.crumbs[1])}</li><li aria-hidden="true">/</li><li aria-current="page" class="font-medium text-[var(--mj-fg)]">${esc(w.crumbs[2])}</li></ol></nav>
<p class="text-sm text-[var(--mj-muted)]">${esc(w.eyebrow(f.dataset.repository, commit, f.version))}</p>
<h1>${esc(title)}</h1>
<p class="max-w-3xl text-lg text-[var(--mj-body)]">${esc(finding)}</p>
${badges.length ? `<ul class="flex flex-wrap gap-2" aria-label="${esc(w.rests)}">${badges.map((b) => `<li class="rounded-md bg-[var(--mj-sunken)] px-2.5 py-1 text-xs font-medium">${esc(b)}</li>`).join('')}</ul>` : ''}
<div class="flex flex-wrap gap-3">
<button type="button" data-bench="tour-start" data-tour-start @click="$dispatch('bench-tour', { from: $el })" class="rounded-lg bg-[var(--mj-accent-fill)] px-5 py-2.5 text-sm font-medium text-[var(--mj-on-accent)] focus:outline-none focus:ring-4 focus:ring-[var(--mj-line)]">${esc(w.tour)}</button>
<a href="${esc(`${REPOSITORY}/blob/master/docs/MEMORY-BENCHMARK.md`)}" class="rounded-lg border border-[var(--mj-line)] px-5 py-2.5 text-sm font-medium hover:bg-[var(--mj-sunken)]">${esc(w.method)}</a>
<a href="${esc(`${REPOSITORY}/blob/master/.ai/repo/benchmarks/memory/report.json`)}" class="rounded-lg border border-[var(--mj-line)] px-5 py-2.5 text-sm font-medium hover:bg-[var(--mj-sunken)]">${esc(w.data)}</a>
</div>
</header>
<nav x-data class="sticky top-0 z-40 -mx-4 border-b border-[var(--mj-line)] bg-[var(--mj-bg)] px-4 py-2 sm:-mx-6 sm:px-6" aria-label="${esc(w.nav)}">
<div class="flex flex-wrap items-center gap-2">
<ul class="-mx-1 flex w-full gap-1 overflow-x-auto whitespace-nowrap text-sm sm:mr-auto sm:w-auto sm:flex-wrap" tabindex="0">${sections.map(navLink).join('')}</ul>
<div class="inline-flex rounded-lg shadow-xs" role="group" aria-label="${esc(w.suite)}">
${suiteButton('end_to_end', 'rounded-s-lg')}
${suiteButton('splitwise', 'rounded-e-lg')}
</div>
${controls}
</div>
</nav>
<dl class="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
${tiles(h, lang)}
</dl>
<section id="sec-intro" class="mt-8 space-y-4" aria-labelledby="sec-intro-h">
<h2 id="sec-intro-h" class="text-2xl font-semibold">${esc(w.intro)}</h2>
<div class="grid gap-4 md:grid-cols-3">
${card(w.what, w.whatText(f.reads ?? w.notMeasured, f.swReads))}
${card(w.how, w.howText(f.synth ?? w.notMeasured, f.judge ?? w.notMeasured, f.budget))}
${card(w.counts, w.countsText(f.worse), sections.some(([id]) => id === 'sec-differences') ? `<p class="mt-3 text-sm"><a class="font-medium text-[var(--mj-accent)] hover:underline" href="#sec-differences">${esc(w.ask['sec-differences'])}</a></p>` : '')}
</div>
<div class="grid gap-4 lg:grid-cols-[2fr_1fr]">
<div><h3 class="text-base font-semibold">${esc(w.who)}</h3>
<p class="mt-1 text-sm text-[var(--mj-muted)]">${esc(w.whoText(f.adapters, f.runs, f.version))}</p>
<ul class="mt-3 grid gap-3 sm:grid-cols-3">${f.kinds.map(chip).join('')}</ul></div>
<div><h3 class="text-base font-semibold">${esc(w.links)}</h3><ul class="mt-2 space-y-1 text-sm">${links(f, lang)}</ul></div>
</div>
${asked.length ? `<div><h3 class="text-base font-semibold">${esc(w.questions)}</h3>
<ol class="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">${asked.map(([id, label], i) => `<li><a href="#${esc(id)}" class="flex h-full items-start gap-3 rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-3 hover:bg-[var(--mj-sunken)]"><span class="num text-sm font-semibold text-[var(--mj-muted)]">${i + 1}</span><span><span class="block text-sm font-medium">${esc(w.ask[id])}</span><span class="block text-xs text-[var(--mj-muted)]">${esc(label)}</span></span></a></li>`).join('')}</ol></div>` : ''}
</section>
<div data-bench="tour" x-data="benchTour(${esc(JSON.stringify(steps))})" @bench-tour.window="start($event.detail.from)" @keydown.escape.window="open && close()">
<template x-if="open"><div role="dialog" aria-modal="false" aria-labelledby="tour-title" class="fixed bottom-4 right-4 z-50 w-[min(26rem,calc(100vw-2rem))] rounded-lg border border-[var(--mj-line)] bg-[var(--mj-raised)] p-4 shadow-lg">
<div class="flex items-start justify-between gap-3">
<p id="tour-title" class="font-semibold" x-text="steps[i] && steps[i].title"></p>
<button type="button" data-bench="tour-close" @click="close()" class="rounded-lg px-2 text-[var(--mj-muted)] hover:bg-[var(--mj-sunken)]" aria-label="${esc(w.close)}">×</button>
</div>
<p id="tour-text" class="mt-1 text-sm text-[var(--mj-body)]" x-text="steps[i] && steps[i].text"></p>
<div class="mt-3 flex items-center justify-between gap-2">
<span class="text-xs text-[var(--mj-muted)] num" x-text="(i + 1) + ' ${esc(w.of)} ' + steps.length"></span>
<div class="flex gap-2">
<button type="button" data-bench="tour-prev" @click="go(i - 1)" :disabled="i === 0" class="rounded-lg border border-[var(--mj-line)] px-3 py-1.5 text-sm disabled:opacity-50">${esc(w.prev)}</button>
<button type="button" data-bench="tour-next" x-ref="next" @click="i + 1 < steps.length ? go(i + 1) : close()" class="rounded-lg bg-[var(--mj-accent-fill)] px-3 py-1.5 text-sm font-medium text-[var(--mj-on-accent)]" x-text="i + 1 < steps.length ? '${esc(w.next)}' : '${esc(w.done)}'"></button>
</div></div></div></template></div>
<script>${TOUR}</script>
<style>.toured{outline:3px solid var(--mj-accent);outline-offset:6px;border-radius:.5rem}</style>`;
}
