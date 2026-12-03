#!/usr/bin/env node
// memory-bench — measure Majordomus on the public xmemory memory datasets and report it
// beside the results xmemory published (docs/MEMORY-BENCHMARK.md).
//
//   scripts/memory-bench.mjs fetch  [--dir DIR]
//   scripts/memory-bench.mjs run    --suite end_to_end|splitwise --adapter NAME [--runs N]
//                                   [--dataset DIR] [--llm claude|fake] [--concurrency N]
//                                   [--only SCENARIO[,..]] [--majordomus BIN] [--out DIR]
//   scripts/memory-bench.mjs report [--runs-dir DIR] [--check]   (report beside DIR)
//   scripts/memory-bench.mjs page   --out FILE [--runs-dir DIR]
//   scripts/memory-bench.mjs page   --site DIR [--runs-dir DIR]   (as majordomus.dev serves it)
//
// fetch clones the dataset at the commit methodology.json pins and verifies it; run
// replays a suite through one adapter and writes one raw record per run under
// .ai/repo/benchmarks/memory/runs/<suite>/; report derives report.json and report.md from
// every record there, and --check refuses a committed report that differs from them; page
// writes the same report as one self-contained HTML page (the benchmark's artifact).
//
// Exit: 0 done, 2 bad arguments, 3 the dataset does not verify, 4 the report is stale.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { loadSuite, SUITES, suiteCounts } from './lib/memory-bench/dataset.mjs';
import { COST_RULES, adapters as makeAdapters } from './lib/memory-bench/adapters.mjs';
import { claudeTransport, fakeTransport } from './lib/memory-bench/llm.mjs';
import { loadPrompts } from './lib/memory-bench/prompts.mjs';
import { executableIdentity, portablePath } from './lib/memory-bench/identity.mjs';
import { renderPage } from './lib/memory-bench/page.mjs';
import { compileCss, inlineCss } from './lib/memory-bench/css.mjs';
import { copyLibraries, selfHosted, siteGroups } from './lib/memory-bench/site.mjs';
import { buildReport, renderMarkdown } from './lib/memory-bench/report.mjs';
import { runSuite } from './lib/memory-bench/run.mjs';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const HOME = path.join(ROOT, '.ai', 'repo', 'benchmarks', 'memory');
const METHODOLOGY = path.join(HOME, 'methodology.json');

function usage(message) {
  process.stderr.write(`memory-bench: ${message}\n`);
  process.exit(2);
}

function parse(argv) {
  const [command, ...rest] = argv;
  const opts = { command, runs: 1, llm: 'claude', concurrency: 6 };
  for (let i = 0; i < rest.length; i += 1) {
    const a = rest[i];
    const next = () => {
      if (i + 1 >= rest.length) usage(`${a} needs a value`);
      i += 1;
      return rest[i];
    };
    if (a === '--suite') opts.suite = next();
    else if (a === '--adapter') opts.adapter = next();
    else if (a === '--runs') opts.runs = Number(next());
    else if (a === '--dataset' || a === '--dir') opts.dataset = path.resolve(next());
    else if (a === '--llm') opts.llm = next();
    else if (a === '--concurrency') opts.concurrency = Number(next());
    else if (a === '--only') opts.only = next().split(',');
    else if (a === '--majordomus') opts.majordomus = next();
    else if (a === '--out' || a === '--runs-dir' || a === '--site') opts[a.slice(2)] = path.resolve(next());
    else if (a === '--check') opts.check = true;
    else usage(`unknown argument ${a}`);
  }
  return opts;
}

export function methodology() {
  return JSON.parse(fs.readFileSync(METHODOLOGY, 'utf8'));
}

function defaultDatasetDir(commit) {
  const cache = process.env.XDG_CACHE_HOME || path.join(os.homedir(), '.cache');
  return path.join(cache, 'majordomus', 'memory-bench', `xmemory-datasets-${commit.slice(0, 12)}`);
}

function git(args, cwd) {
  return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
}

export function verifyDataset(dir, commit) {
  if (!fs.existsSync(path.join(dir, '.git'))) return `${dir} is not a clone`;
  const head = git(['rev-parse', 'HEAD'], dir);
  if (head !== commit) return `${dir} is at ${head}, methodology pins ${commit}`;
  const dirty = git(['status', '--porcelain'], dir);
  if (dirty) return `${dir} has local changes:\n${dirty}`;
  return null;
}

function fetchDataset(opts) {
  const m = methodology();
  const dir = opts.dataset || defaultDatasetDir(m.dataset.commit);
  if (!fs.existsSync(dir)) {
    fs.mkdirSync(path.dirname(dir), { recursive: true });
    execFileSync('git', ['clone', '-q', m.dataset.url, dir], { stdio: 'inherit' });
  }
  git(['-c', 'advice.detachedHead=false', 'checkout', '-q', m.dataset.commit], dir);
  const problem = verifyDataset(dir, m.dataset.commit);
  if (problem) {
    process.stderr.write(`memory-bench: ${problem}\n`);
    process.exit(3);
  }
  for (const suite of SUITES) {
    const c = suiteCounts(loadSuite(dir, suite));
    process.stdout.write(`${suite}: ${c.scenarios} scenario(s), ${c.writes} write(s), ${c.reads} read(s)\n`);
  }
  process.stdout.write(`${dir} at ${m.dataset.commit}\n`);
}

function sourceIdentity(majordomus) {
  let version = null;
  try {
    version = execFileSync(majordomus, ['--version'], { encoding: 'utf8' }).trim();
  } catch {
    version = null;
  }
  let commit = null;
  try {
    commit = git(['rev-parse', 'HEAD'], ROOT);
  } catch {
    commit = null;
  }
  const resolved = majordomus.includes('/') ? majordomus : (process.env.PATH || '').split(':')
    .map((d) => path.join(d, majordomus)).find((f) => fs.existsSync(f)) || majordomus;
  return { commit, majordomus_bin: portablePath(resolved, ROOT), majordomus_version: version,
    ...executableIdentity(resolved) };
}

async function runCommand(opts) {
  if (!SUITES.includes(opts.suite)) usage(`--suite must be one of ${SUITES.join(', ')}`);
  const majordomus = opts.majordomus || 'majordomus';
  if (!['claude', 'fake'].includes(opts.llm)) usage('--llm must be claude or fake');
  const m = methodology();
  const transport = opts.llm === 'fake' ? fakeTransport() : claudeTransport();
  const workRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'memory-bench-'));
  // the cost rule is the methodology's: a budgeted baseline is charged what recall charges
  if (!COST_RULES.includes(m.cost_rule)) usage(`methodology.json declares no known cost_rule (${COST_RULES.join(', ')})`);
  const all = makeAdapters({ majordomus, workRoot, transport, structuredModel: m.models.structured_store,
    costRule: m.cost_rule });
  const adapter = all[opts.adapter];
  if (!adapter) usage(`--adapter must be one of ${Object.keys(all).join(', ')}`);
  // an adapter the methodology does not declare would be a number nobody decided to measure
  if (!m.adapters[opts.adapter]) usage(`--adapter ${opts.adapter} is not declared in methodology.json`);
  if (!(opts.runs >= 1)) usage('--runs must be at least 1');
  const dataset = opts.dataset || defaultDatasetDir(m.dataset.commit);
  const problem = verifyDataset(dataset, m.dataset.commit);
  if (problem) {
    process.stderr.write(`memory-bench: ${problem}; run: scripts/memory-bench.mjs fetch\n`);
    process.exit(3);
  }
  const prompts = loadPrompts(fs.readFileSync(path.join(dataset, 'end_to_end', 'README.md'), 'utf8'));
  const outDir = path.join(opts.out || opts['runs-dir'] || path.join(HOME, 'runs'), opts.suite);
  fs.mkdirSync(outDir, { recursive: true });
  const log = (line) => process.stderr.write(`${line}\n`);
  for (let i = 1; i <= opts.runs; i += 1) {
    log(`run ${i}/${opts.runs}`);
    const record = await runSuite({
      root: dataset, suite: opts.suite, adapter, transport, models: m.models, prompts,
      concurrency: opts.concurrency, only: opts.only, log,
    });
    record.methodology_version = m.version;
    record.dataset = { repository: m.dataset.repository, commit: m.dataset.commit };
    record.source = sourceIdentity(majordomus);
    const file = path.join(outDir, `${record.run_id}.json`);
    fs.writeFileSync(file, `${JSON.stringify(record, null, 1)}\n`);
    log(`wrote ${path.relative(process.cwd(), file)}`);
  }
  fs.rmSync(workRoot, { recursive: true, force: true });
}

export function readRuns(dir) {
  if (!fs.existsSync(dir)) return [];
  const runs = [];
  for (const suite of fs.readdirSync(dir).sort()) {
    const sub = path.join(dir, suite);
    if (!fs.statSync(sub).isDirectory()) continue;
    for (const f of fs.readdirSync(sub).filter((x) => x.endsWith('.json')).sort()) {
      runs.push(JSON.parse(fs.readFileSync(path.join(sub, f), 'utf8')));
    }
  }
  return runs;
}

function reportCommand(opts) {
  const dir = opts['runs-dir'] || opts.out || path.join(HOME, 'runs');
  const report = buildReport(readRuns(dir), methodology());
  const json = `${JSON.stringify(report, null, 1)}\n`;
  const md = renderMarkdown(report);
  // the report sits beside the runs directory it was derived from
  const jsonPath = path.join(path.dirname(dir), 'report.json');
  const mdPath = path.join(path.dirname(dir), 'report.md');
  if (opts.check) {
    const stale = [[jsonPath, json], [mdPath, md]].filter(([p, body]) =>
      !fs.existsSync(p) || fs.readFileSync(p, 'utf8') !== body).map(([p]) => path.relative(ROOT, p));
    if (stale.length) {
      process.stderr.write(`memory-bench: stale ${stale.join(', ')}; run: scripts/memory-bench.mjs report\n`);
      process.exit(4);
    }
    process.stdout.write('memory-bench: the report matches the recorded runs\n');
    return;
  }
  fs.writeFileSync(jsonPath, json);
  fs.writeFileSync(mdPath, md);
  process.stdout.write(md);
}

function pageCommand(opts) {
  // --site DIR writes the page as majordomus.dev serves it, under DIR/benchmarks/memory/, with
  // its libraries copied beside it and nothing loaded from another origin
  if (opts.site) opts.out = path.join(opts.site, 'benchmarks', 'memory', 'index.html');
  if (!opts.out) usage('page needs --out FILE or --site DIR');
  const report = buildReport(readRuns(opts['runs-dir'] || path.join(HOME, 'runs')), methodology());
  fs.mkdirSync(path.dirname(opts.out), { recursive: true });
  let html = renderPage(report);
  // on the site: its libraries from its own origin and its bar above the page, before the
  // stylesheet is compiled, so that the bar's classes are compiled with the page's
  if (opts.site) {
    try {
      html = selfHosted(html, siteGroups(fs.readFileSync(path.join(ROOT, 'site', 'data', 'nav.toml'), 'utf8')));
    } catch (e) {
      process.stderr.write(`memory-bench: ${e.message}\n`);
      process.exit(5);
    }
  }
  // compiled Tailwind, inlined; MEMORY_BENCH_NODE_MODULES names another installed node_modules
  const modules = process.env.MEMORY_BENCH_NODE_MODULES || path.join(ROOT, 'node_modules');
  let css;
  try {
    css = compileCss(html, { modules });
  } catch (e) {
    process.stderr.write(`memory-bench: ${e.message}\n`);
    process.exit(5);
  }
  const page = inlineCss(html, css);
  if (opts.site) {
    try {
      copyLibraries(modules, opts.site);
    } catch (e) {
      process.stderr.write(`memory-bench: ${e.message}\n`);
      process.exit(5);
    }
  }
  fs.writeFileSync(opts.out, page);
  process.stdout.write(`memory-bench: wrote ${opts.out}\n`);
}

const opts = parse(process.argv.slice(2));
if (opts.command === 'fetch') fetchDataset(opts);
else if (opts.command === 'run') await runCommand(opts);
else if (opts.command === 'report') reportCommand(opts);
else if (opts.command === 'page') pageCommand(opts);
else usage('a command: fetch, run, report or page');
