// The README's live badges and charts (scripts/lib/readme-live.mjs), without a site build:
//
//   node --test scripts/lib/readme-live.test.mjs
//
// The chart options are checked as data here; that each renders to an SVG with its labels is
// checked where an ECharts build is installed (test/cases/4833, and the site build itself).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { badges, planOption, contextOption, coverageOption, charts, render, main, PALETTE } from './readme-live.mjs';

const GLANCE = { facts: [
  { id: 'release', label: 'release', value: 'v1.4.0', color: 'blue', href: 'https://e.org/changelog/' },
  { id: 'rules', label: 'rules', value: '3', color: 'informational', href: 'https://e.org/rules/' },
] };
const PLAN = { milestones: [
  { id: 'small', counts: { required: 1, by_status: { DONE: 1 } } },
  { id: 'empty', counts: { required: 0, by_status: {} } },
  { id: 'big', counts: { required: 5, by_status: { DONE: 2, ACTIVE: 1, BLOCKED: 2 } } },
  { id: 'also-big', counts: { required: 5, by_status: { READY: 5 } } },
] };
const ECONOMICS = { history: [
  { metric: 'context_reduction_ratio', at: '2026-10-02T00:00:00Z', value: 0.9 },
  { metric: 'context_reduction_ratio', at: '2026-10-01T00:00:00Z', value: 0.95555 },
  { metric: 'something_else', at: '2026-10-01T00:00:00Z', value: 1 },
] };
const TRENDS = { runs: [
  { started_at: '2026-10-01T00:00:00Z', coverage: { lines: { covered: 1, total: 2 }, functions: { covered: 0, total: 0 }, regions: { covered: 3, total: 4 } } },
  { started_at: '2026-10-02T00:00:00Z', coverage: null },
] };

test('every glance fact becomes one shields.io endpoint document, and nothing else', () => {
  const out = badges(GLANCE);
  assert.deepEqual(out.map((b) => b.id), ['release', 'rules']);
  assert.deepEqual(out[0].body, { schemaVersion: 1, label: 'release', message: 'v1.4.0', color: 'blue', cacheSeconds: 300 });
  assert.throws(() => badges({ facts: [] }), /no facts/);
  assert.throws(() => badges(null), /no facts/);
  assert.throws(() => badges({ facts: [{ id: 'x', label: 'x', value: '', color: 'c' }] }), /no value/);
});

test('the plan chart stacks the largest milestones by state, largest at the top', () => {
  const o = planOption(PLAN, 2);
  assert.deepEqual(o.yAxis.data, ['big', 'also-big'], 'reversed: the category axis draws bottom up');
  assert.deepEqual(o.series.map((s) => s.name), ['DONE', 'VERIFY', 'ACTIVE', 'READY', 'BLOCKED']);
  assert.deepEqual(o.series[0].data, [2, 0]);
  assert.match(o.title.subtext, /^2 of 10 required issues done across these 2;/);
  assert.equal(o.animation, false);
  assert.deepEqual(o.color, PALETTE);
  assert.throws(() => planOption({ milestones: [PLAN.milestones[1]] }), /no milestone/);
  assert.throws(() => planOption(null), /no milestone/);
});

test('the context chart is the reduction ratio, oldest first, in percent', () => {
  const o = contextOption(ECONOMICS);
  assert.deepEqual(o.series[0].data, [['2026-10-01T00:00:00Z', 95.56], ['2026-10-02T00:00:00Z', 90]]);
  assert.throws(() => contextOption({ history: [] }), /no context reduction/);
  assert.throws(() => contextOption(undefined), /no context reduction/);
});

test('the coverage chart keeps only runs that kept their coverage', () => {
  const o = coverageOption(TRENDS);
  assert.deepEqual(o.series.map((s) => s.data), [[['2026-10-01T00:00:00Z', 50]], [['2026-10-01T00:00:00Z', null]], [['2026-10-01T00:00:00Z', 75]]]);
  assert.throws(() => coverageOption({ runs: [TRENDS.runs[1]] }), /no run with coverage/);
  assert.throws(() => coverageOption({}), /no run with coverage/);
});

function repo({ trends = false, glance = GLANCE } = {}) {
  const root = mkdtempSync(join(tmpdir(), 'readme-live-'));
  mkdirSync(join(root, 'site/data/generated'), { recursive: true });
  mkdirSync(join(root, 'docs/generated'), { recursive: true });
  writeFileSync(join(root, 'site/data/generated/plan.json'), JSON.stringify(PLAN));
  writeFileSync(join(root, 'docs/generated/economics.json'), JSON.stringify(ECONOMICS));
  if (glance) writeFileSync(join(root, 'docs/generated/glance.json'), JSON.stringify(glance));
  if (trends) writeFileSync(join(root, 'site/data/trends.json'), JSON.stringify(TRENDS));
  return root;
}

test('the charts drawn are the ones whose data this build has', () => {
  assert.deepEqual(charts(repo()).map((c) => c.file), ['plan-milestones.svg', 'context-history.svg']);
  assert.deepEqual(charts(repo({ trends: true })).map((c) => c.file), ['plan-milestones.svg', 'context-history.svg', 'trends-coverage.svg']);
});

test('render hands the option to an SVG renderer and disposes of the chart', () => {
  const calls = [];
  const fake = { init: (dom, theme, opts) => { calls.push(['init', dom, opts]); return {
    setOption: (o) => calls.push(['setOption', o.animation]),
    renderToSVGString: () => '<svg/>',
    dispose: () => calls.push(['dispose']),
  }; } };
  assert.equal(render(fake, { animation: false }, 10, 20), '<svg/>');
  assert.deepEqual(calls, [['init', null, { renderer: 'svg', ssr: true, width: 10, height: 20 }], ['setOption', false], ['dispose']]);
});

test('main writes the badges, and the charts only where an ECharts build is named', async () => {
  const pub = mkdtempSync(join(tmpdir(), 'readme-live-pub-'));
  const root = repo();
  assert.equal(await main([pub, root, join(root, 'no-echarts.js')]), 0);
  assert.deepEqual(JSON.parse(readFileSync(join(pub, 'badges/rules.json'), 'utf8')).message, '3');
  assert.equal(existsSync(join(pub, 'charts')), false);

  // a stand-in ECharts module: what main does with it, not what ECharts draws
  const mod = join(root, 'echarts-stub.mjs');
  writeFileSync(mod, "export function init() { return { setOption() {}, renderToSVGString() { return '<svg><text>x</text></svg>'; }, dispose() {} }; }\n");
  assert.equal(await main([pub, root, mod]), 0);
  assert.equal(readFileSync(join(pub, 'charts/plan-milestones.svg'), 'utf8'), '<svg><text>x</text></svg>');

  assert.equal(await main([]), 2);
  assert.equal(await main([pub, repo({ glance: null })]), 12);
  assert.equal(await main([pub, repo({ glance: { facts: [] } })]), 10);
  const broken = repo();
  writeFileSync(join(broken, 'docs/generated/economics.json'), '{"history": []}');
  assert.equal(await main([pub, broken, mod]), 10);
});
