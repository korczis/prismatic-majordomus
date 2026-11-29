// readme-live — what the README reads live from the published site (I4861): one shields.io
// endpoint badge per figure of the glance, and the charts the README embeds as images.
//
//   node scripts/lib/readme-live.mjs <public dir> <repository root> [echarts module path]
//
// Nothing here counts anything. The badges are docs/generated/glance.json, which the
// executable's `glance` generator wrote out of the layer (apps/majordomus-cli/src/
// document_regions.rs), turned into the shape shields.io reads: { schemaVersion, label,
// message, color }. The charts are drawn by Apache ECharts' server-side SVG renderer from the
// same data the site's interactive charts read (site/data/generated/plan.json, the economics
// history in docs/generated/economics.json, and site/data/trends.json when the deployment
// fetched it), so an image in the README is the interactive chart it links to, at rest. A
// README on GitHub cannot run a script, so these images are the one static form a chart
// takes; each one links to its page, where the chart is the simulator the owner's rule asks
// for. Without an ECharts build the badges are still written and the charts are not, and the
// run says so; scripts/site-check holds what was written to its sources.
//
// Exit 0 written · 10 a source does not hold · 12 a source is missing.
import { mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

// The validated categorical palette of the site's chart layer (site/charts.js) and its
// light ink: a README image is shown on GitHub's light and dark pages alike, so it carries
// its own background.
export const PALETTE = ['#2a78d6', '#eb6834', '#1baf7a', '#eda100', '#e87ba4', '#008300', '#6250d6', '#e34948'];
const INK = '#1f2937';
const MUTED = '#6b7280';
const GRID = '#e5e7eb';
const SURFACE = '#ffffff';

/** One shields.io endpoint document per glance fact. */
export function badges(glance) {
  if (!glance || !Array.isArray(glance.facts) || glance.facts.length === 0) {
    throw new Error('the glance holds no facts');
  }
  return glance.facts.map((f) => {
    for (const k of ['id', 'label', 'value', 'color']) {
      if (typeof f[k] !== 'string' || f[k] === '') throw new Error(`a glance fact has no ${k}`);
    }
    return {
      id: f.id,
      body: { schemaVersion: 1, label: f.label, message: f.value, color: f.color, cacheSeconds: 300 },
    };
  });
}

function base(title, subtitle) {
  return {
    animation: false,
    backgroundColor: SURFACE,
    color: PALETTE,
    textStyle: { color: INK, fontFamily: 'Inter, -apple-system, Segoe UI, Helvetica, Arial, sans-serif' },
    title: { text: title, subtext: subtitle, left: 16, top: 12, textStyle: { color: INK, fontSize: 16 }, subtextStyle: { color: MUTED } },
    legend: { top: 64, left: 16, textStyle: { color: INK } },
    grid: { left: 16, right: 24, top: 104, bottom: 24, containLabel: true },
  };
}

// The issue states in the order the site's plan chart stacks them.
const STATES = ['DONE', 'VERIFY', 'ACTIVE', 'READY', 'BLOCKED'];

/** The milestones with the most required issues, their issues stacked by derived state. */
export function planOption(plan, limit = 12) {
  const ms = (plan && Array.isArray(plan.milestones) ? plan.milestones : [])
    .filter((m) => m.counts && m.counts.required > 0)
    .sort((a, b) => b.counts.required - a.counts.required || (a.id < b.id ? -1 : 1))
    .slice(0, limit)
    .reverse();
  if (ms.length === 0) throw new Error('the plan holds no milestone with a required issue');
  const done = ms.reduce((n, m) => n + (m.counts.by_status.DONE || 0), 0);
  const required = ms.reduce((n, m) => n + m.counts.required, 0);
  return {
    ...base('Issues of the largest milestones, by derived state',
      `${done} of ${required} required issues done across these ${ms.length}; every milestone is on majordomus.dev/plan`),
    xAxis: { type: 'value', axisLabel: { color: MUTED }, splitLine: { lineStyle: { color: GRID } } },
    yAxis: { type: 'category', data: ms.map((m) => m.id), axisLabel: { color: INK, width: 300, overflow: 'truncate', ellipsis: '…' } },
    series: STATES.map((st) => ({
      name: st, type: 'bar', stack: 'issues', barMaxWidth: 18,
      data: ms.map((m) => m.counts.by_status[st] || 0),
    })),
  };
}

/** The context reduction ratio at each recorded run, oldest first. */
export function contextOption(economics) {
  const runs = (economics && Array.isArray(economics.history) ? economics.history : [])
    .filter((h) => h.metric === 'context_reduction_ratio' && typeof h.value === 'number')
    .sort((a, b) => (a.at < b.at ? -1 : 1));
  if (runs.length === 0) throw new Error('the economics history holds no context reduction run');
  return {
    ...base('Context reduction at each recorded run', `${runs.length} runs, oldest first; how they were measured is on majordomus.dev/economics`),
    xAxis: { type: 'time', axisLabel: { color: MUTED }, splitLine: { show: false } },
    yAxis: { type: 'value', scale: true, axisLabel: { color: MUTED, formatter: '{value} %' }, splitLine: { lineStyle: { color: GRID } } },
    series: [{ name: 'context reduction', type: 'line', symbolSize: 7, data: runs.map((r) => [r.at, Math.round(r.value * 10000) / 100]) }],
  };
}

/** The crate's coverage at each run of master that kept it, oldest first. */
export function coverageOption(trends) {
  const runs = (trends && Array.isArray(trends.runs) ? trends.runs : []).filter((r) => r.coverage);
  if (runs.length === 0) throw new Error('the trends hold no run with coverage');
  const pc = (r, what) => {
    const d = r.coverage[what];
    return d && d.total > 0 ? Math.round((d.covered / d.total) * 10000) / 100 : null;
  };
  return {
    ...base('Coverage of master at each run', `${runs.length} runs that kept their coverage, oldest first, test code excluded`),
    xAxis: { type: 'time', axisLabel: { color: MUTED }, splitLine: { show: false } },
    yAxis: { type: 'value', scale: true, axisLabel: { color: MUTED, formatter: '{value} %' }, splitLine: { lineStyle: { color: GRID } } },
    series: ['lines', 'functions', 'regions'].map((what) => ({
      name: what, type: 'line', symbolSize: 5, connectNulls: true,
      data: runs.map((r) => [r.started_at, pc(r, what)]),
    })),
  };
}

/** One option as an SVG document, through ECharts' server-side renderer. */
export function render(echarts, option, width = 860, height = 420) {
  const chart = echarts.init(null, null, { renderer: 'svg', ssr: true, width, height });
  chart.setOption(option);
  const svg = chart.renderToSVGString();
  chart.dispose();
  return svg;
}

/** The charts this run can draw: each with the file it is written to and the option. */
export function charts(root) {
  const read = (p) => JSON.parse(readFileSync(join(root, p), 'utf8'));
  const out = [
    { file: 'plan-milestones.svg', option: planOption(read('site/data/generated/plan.json')) },
    { file: 'context-history.svg', option: contextOption(read('docs/generated/economics.json')) },
  ];
  // a deployment's own reading of the forge, absent from a build that did not fetch it
  if (existsSync(join(root, 'site/data/trends.json'))) {
    out.push({ file: 'trends-coverage.svg', option: coverageOption(read('site/data/trends.json')) });
  }
  return out;
}

export async function main(argv) {
  const [pub, root, echartsPath] = argv;
  if (!pub || !root) {
    console.error('usage: readme-live.mjs <public dir> <repository root> [echarts module]');
    return 2;
  }
  const glancePath = join(root, 'docs/generated/glance.json');
  if (!existsSync(glancePath)) {
    console.error('readme-live: docs/generated/glance.json is absent (run: majordomus generate regions)');
    return 12;
  }
  let written;
  try {
    written = badges(JSON.parse(readFileSync(glancePath, 'utf8')));
  } catch (e) {
    console.error(`readme-live: ${e.message}`);
    return 10;
  }
  mkdirSync(join(pub, 'badges'), { recursive: true });
  for (const b of written) writeFileSync(join(pub, 'badges', `${b.id}.json`), `${JSON.stringify(b.body)}\n`);
  console.log(`  ${written.length} badge(s) under /badges/`);
  if (!echartsPath || !existsSync(echartsPath)) {
    console.log('  no ECharts build here: the charts are not drawn');
    return 0;
  }
  const echarts = await import(pathToFileURL(echartsPath).href);
  let drawn;
  try {
    drawn = charts(root);
  } catch (e) {
    console.error(`readme-live: ${e.message}`);
    return 10;
  }
  mkdirSync(join(pub, 'charts'), { recursive: true });
  for (const c of drawn) writeFileSync(join(pub, 'charts', c.file), render(echarts.default || echarts, c.option));
  console.log(`  ${drawn.length} chart(s) under /charts/: ${drawn.map((c) => c.file).join(', ')}`);
  return 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] || '').href) {
  process.exitCode = await main(process.argv.slice(2));
}
