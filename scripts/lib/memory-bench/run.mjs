// One run: replay every scenario of a suite through one adapter in the published order of
// operations, then synthesise each read's answer from what the adapter returned at that
// point of the sequence, then have the judge score it. The record keeps what was asked,
// what came back, what the judge said and what each step cost; it derives nothing.

import { createHash } from 'node:crypto';
import { loadSuite } from './dataset.mjs';
import { judgeMessage, synthesisMessage } from './prompts.mjs';
import { pool } from './llm.mjs';
import { portableText } from './identity.mjs';
import { readCounts, strictMatch } from './metrics.mjs';

export const RUN_SCHEMA = 'memory-bench-run/v1';

// A run's id: when it started, which adapter, and a digest of both with the suite and the
// number of reads, so a verifier can derive it again from the record it names.
export function runIdOf(suite, adapterName, startedAt, readCount) {
  const digest = createHash('sha256')
    .update(`${suite}|${adapterName}|${startedAt}|${readCount}`).digest('hex').slice(0, 8);
  return `${startedAt.slice(0, 19).replace(/[-:T]/g, '')}-${adapterName}-${digest}`;
}

async function replay(scenario, adapter, log) {
  const session = await adapter.open(scenario);
  const writes = [];
  const reads = [];
  try {
    let seq = 0;
    if (scenario.setup) {
      const w = await session.write(seq, scenario.setup);
      writes.push({ seq, latency_ms: w.latency_ms, setup: true, usage: w.usage,
        error: portableText(w.error) });
    }
    const texts = new Map(scenario.setup ? [[0, scenario.setup]] : []);
    let readIndex = 0;
    for (const action of scenario.actions) {
      if (action.op === 'write') {
        seq += 1;
        texts.set(seq, action.query);
        const w = await session.write(seq, action.query);
        writes.push({ seq, latency_ms: w.latency_ms, usage: w.usage,
          error: portableText(w.error) });
      } else {
        readIndex += 1;
        let got;
        let error = null;
        try {
          got = await session.read(action.query);
        } catch (e) {
          error = `retrieval: ${portableText(e.message)}`;
          got = { memories: [], latency_ms: null, trace: null };
        }
        reads.push({
          scenario: scenario.id,
          domain: scenario.domain,
          index: readIndex,
          after_write: seq,
          query: action.query,
          categories: action.categories,
          label: action.label,
          memories: got.memories.map((m) => m.seq),
          memory_texts: got.memories.map((m) => m.text),
          retrieval_latency_ms: got.latency_ms,
          trace: got.trace,
          error,
        });
      }
    }
    log(`  ${scenario.id}: ${writes.length} writes, ${reads.length} reads replayed`);
  } finally {
    await session.close();
  }
  return { writes, reads };
}

// `scenarios` replays scenarios already loaded (the frozen holdout, holdout.mjs) instead of
// reading the suite from the dataset clone at `root`.
export async function runSuite({
  root, suite, adapter, transport, models, prompts, concurrency = 6,
  scenarioConcurrency = 2, only = null, log = () => {}, scenarios: given = null,
}) {
  let scenarios = given ?? loadSuite(root, suite);
  if (only) scenarios = scenarios.filter((s) => only.includes(s.id));
  const startedAt = new Date().toISOString();
  log(`replaying ${scenarios.length} scenario(s) of ${suite} through ${adapter.name}`);
  const replays = await pool(scenarios, scenarioConcurrency, (s) => replay(s, adapter, log));
  const reads = replays.flatMap((r) => r.reads);
  const writes = replays.flatMap((r, i) => r.writes.map((w) => ({ scenario: scenarios[i].id, ...w })));

  log(`synthesising ${reads.length} answer(s) with ${models.synthesis}`);
  await pool(reads, concurrency, async (r) => {
    if (r.error) return;
    try {
      const reply = await transport.call({
        model: models.synthesis,
        system: prompts.synthesisSystem,
        message: synthesisMessage(r.memory_texts, r.query),
      });
      r.prediction = reply.text.trim();
      r.synthesis = { usage: reply.usage, latency_ms: reply.latency_ms, attempts: reply.attempts };
    } catch (e) {
      r.error = `synthesis: ${portableText(e.message)}`;
    }
  });

  log(`judging ${reads.length} answer(s) with ${models.judge}`);
  await pool(reads, concurrency, async (r) => {
    if (r.error) return;
    try {
      const reply = await transport.call({
        model: models.judge,
        schema: prompts.judgeSchema,
        message: judgeMessage(prompts.judge, { query: r.query, label: r.label, prediction: r.prediction }),
      });
      const verdict = reply.structured || JSON.parse(reply.text);
      r.judge = { verdict, usage: reply.usage, latency_ms: reply.latency_ms, attempts: reply.attempts };
      r.counts = readCounts(verdict);
      r.strict = strictMatch(r.label, r.prediction);
    } catch (e) {
      r.error = `judge: ${portableText(e.message)}`;
    }
  });

  for (const r of reads) delete r.memory_texts;
  const finishedAt = new Date().toISOString();
  return {
    schema: RUN_SCHEMA,
    run_id: runIdOf(suite, adapter.name, startedAt, reads.length),
    started_at: startedAt,
    finished_at: finishedAt,
    suite,
    scenarios: scenarios.map((s) => ({ id: s.id, file: s.file, sha256: s.sha256 })),
    adapter: { name: adapter.name, kind: adapter.kind, description: adapter.description },
    llm: { transport: transport.name, synthesis_model: models.synthesis, judge_model: models.judge },
    prompts: prompts.sha256,
    fake: transport.name === 'fake',
    writes,
    reads,
  };
}
