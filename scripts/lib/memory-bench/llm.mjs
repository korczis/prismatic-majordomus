// The model transport: `claude -p` with nothing of the caller's configuration loaded (no
// hooks, no settings, no MCP servers, no tools), in an empty directory, one call per
// message. The CLI reports the model that answered, its token usage and its cost, and all
// three are recorded with the answer.
//
// `fake` answers without a model: synthesis returns the last memory, the judge returns a
// fixed verdict. It exists for the offline tests; a run made with it is marked `fake` and
// the report refuses to publish it.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const DEFAULT_MODELS = {
  synthesis: 'claude-sonnet-4-6',
  judge: 'claude-haiku-4-5',
};

function emptyDir() {
  const dir = path.join(os.tmpdir(), 'memory-bench-empty');
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

export function claudeArgs({ model, system, schema }) {
  const args = [
    '-p', '--model', model,
    '--setting-sources', '',
    '--settings', JSON.stringify({ disableAllHooks: true }),
    '--strict-mcp-config',
    '--tools', '',
    '--no-session-persistence',
    '--output-format', 'json',
  ];
  if (system !== undefined) args.push('--system-prompt', system);
  if (schema) args.push('--json-schema', JSON.stringify(schema));
  return args;
}

export function usageOf(reply) {
  const u = reply.usage || {};
  return {
    input_tokens: (u.input_tokens || 0) + (u.cache_creation_input_tokens || 0)
      + (u.cache_read_input_tokens || 0),
    output_tokens: u.output_tokens || 0,
    cost_usd: reply.total_cost_usd || 0,
    models: Object.keys(reply.modelUsage || {}),
  };
}

function once(bin, args, input, timeoutMs) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, args, { cwd: emptyDir(), stdio: ['pipe', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    const timer = setTimeout(() => {
      child.kill('SIGTERM');
      reject(new Error(`timed out after ${timeoutMs} ms`));
    }, timeoutMs);
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { err += d; });
    child.on('error', (e) => { clearTimeout(timer); reject(e); });
    child.on('close', (code) => {
      clearTimeout(timer);
      let reply;
      try {
        reply = JSON.parse(out);
      } catch {
        reject(new Error(`exit ${code}, unparseable output: ${(out || err).slice(0, 300)}`));
        return;
      }
      if (reply.is_error) {
        reject(new Error(`model error: ${reply.api_error || reply.result || 'unknown'}`));
        return;
      }
      resolve(reply);
    });
    child.stdin.end(input);
  });
}

// `budget` (budget.mjs callBudget), when given, is asked before every attempt, retries
// included, and its refusal ends the call unretried; each attempt is then charged its cost.
export function claudeTransport({
  bin = 'claude', retries = 3, timeoutMs = 180000, budget = null, retryDelayMs = 2000,
} = {}) {
  return {
    name: 'claude-cli',
    async call({ model, system, schema, message }) {
      let last;
      for (let attempt = 1; attempt <= retries; attempt += 1) {
        budget?.before(model);
        const t0 = Date.now();
        try {
          let reply;
          try {
            reply = await once(bin, claudeArgs({ model, system, schema }), message, timeoutMs);
          } catch (e) {
            budget?.after(model, undefined);
            throw e;
          }
          budget?.after(model, reply.total_cost_usd);
          return {
            text: typeof reply.result === 'string' ? reply.result : '',
            structured: reply.structured_output ?? null,
            usage: usageOf(reply),
            latency_ms: Date.now() - t0,
            attempts: attempt,
          };
        } catch (e) {
          last = e;
          await new Promise((r) => setTimeout(r, retryDelayMs * attempt));
        }
      }
      throw last;
    },
  };
}

export function fakeTransport() {
  return {
    name: 'fake',
    async call({ schema, message }) {
      const usage = { input_tokens: message.length, output_tokens: 1, cost_usd: 0, models: ['fake'] };
      if (schema) {
        return {
          text: '',
          structured: {
            reasoning: 'fake', label_facts_count: 1, prediction_facts_count: 1,
            precision: 1, recall: 1, false_positives: [], false_negatives: [],
          },
          usage, latency_ms: 0, attempts: 1,
        };
      }
      const bullets = message.split('\n').filter((l) => l.startsWith('- '));
      const text = bullets.length ? bullets[bullets.length - 1].slice(2) : '';
      return { text, structured: null, usage, latency_ms: 0, attempts: 1 };
    },
  };
}

// Run fn over items with at most `limit` in flight, results in input order.
export async function pool(items, limit, fn) {
  const out = new Array(items.length);
  let next = 0;
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (next < items.length) {
      const i = next;
      next += 1;
      out[i] = await fn(items[i], i);
    }
  });
  await Promise.all(workers);
  return out;
}
