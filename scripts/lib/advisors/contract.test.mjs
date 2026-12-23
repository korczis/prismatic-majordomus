// The advisor transport contract suite (ADR 0098): every adapter against fakes — no
// network, no model, no credential — so it runs in CI as it runs anywhere.
//
//   node --test scripts/lib/advisors/

import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { EventEmitter } from 'node:events';
import path from 'node:path';
import {
  ANSWER_SCHEMA, AdvisorFailure, buildPrompt, consultOne, httpFailure, normalise, scrub, STATUSES,
} from './contract.mjs';
import { consultSelected, loadAdapter } from './driver.mjs';

const HERE = path.dirname(new URL(import.meta.url).pathname);
const ROOT = path.resolve(HERE, '../../..');
const ANSWER = JSON.stringify({
  conclusion: 'keep the boundary at the service layer', stance: 'supports',
  assumptions: ['callers never retry'], risks: ['a retry storm'], actions: ['add a failure test'],
  falsifiers: ['a caller that retries'], confidence: 'high',
});

function response(status, body, headers = {}) {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: { get: (k) => headers[k.toLowerCase()] },
    json: async () => (typeof body === 'string' ? JSON.parse(body) : body),
  };
}

function fakeFetch(routes) {
  const calls = [];
  const f = async (url, init = {}) => {
    calls.push({ url, init });
    for (const [pattern, handler] of routes) {
      if (url.includes(pattern)) return handler(url, init);
    }
    throw new TypeError('fetch failed');
  };
  f.calls = calls;
  return f;
}

function fakeSpawn({ stdout = '', stderr = '', code = 0, error, delayMs = 0 }) {
  return (exe, args) => {
    const child = new EventEmitter();
    child.stdout = new EventEmitter();
    child.stderr = new EventEmitter();
    child.pid = 999999;
    child.kill = () => {};
    child.args = args;
    setTimeout(() => {
      if (error) { child.emit('error', Object.assign(new Error(error), { code: error })); return; }
      if (stdout) child.stdout.emit('data', stdout);
      if (stderr) child.stderr.emit('data', stderr);
      child.emit('close', code);
    }, delayMs);
    return child;
  };
}

// Codex as the adapter runs it: the final message goes to the file `-o` names, and stdout
// carries only progress.
function codexSpawn({ answer, stdout = 'progress…' }) {
  return (exe, args) => {
    writeFileSync(args[args.indexOf('-o') + 1], answer);
    return fakeSpawn({ stdout })(exe, args);
  };
}

const api = { id: 'remote', adapter: 'openai-chat', model: 'm-1', credential: 'TEST_KEY', capabilities: ['independent_reasoning'] };

// ---------------------------------------------------------------- the contract itself

test('every adapter the catalogue names exists and exports exchange()', async () => {
  const yaml = readFileSync(path.join(ROOT, 'share/advisors.yaml'), 'utf8');
  const names = [...yaml.matchAll(/^\s+adapter:\s*([a-z0-9-]+)/gm)].map((m) => m[1]);
  assert.ok(names.length >= 5, `the catalogue names adapters (${names})`);
  for (const n of names) {
    const mod = await loadAdapter(n);
    assert.equal(typeof mod.exchange, 'function', n);
  }
});

test('no adapter module is orphaned from the catalogue', () => {
  const yaml = readFileSync(path.join(ROOT, 'share/advisors.yaml'), 'utf8');
  const names = new Set([...yaml.matchAll(/^\s+adapter:\s*([a-z0-9-]+)/gm)].map((m) => m[1]));
  const infrastructure = new Set(['contract', 'driver', 'process', 'http']);
  for (const f of readdirSync(HERE).filter((f) => f.endsWith('.mjs') && !f.endsWith('.test.mjs'))) {
    const stem = f.replace(/\.mjs$/, '');
    if (!infrastructure.has(stem)) assert.ok(names.has(stem), `${f} is an adapter no advisor names`);
  }
});

test('a structured answer is normalised and nothing raw is kept', () => {
  const n = normalise(`Sure! Here it is:\n${ANSWER}\nHope that helps.`);
  assert.equal(n.conclusion, 'keep the boundary at the service layer');
  assert.equal(n.stance, 'supports');
  assert.deepEqual(n.falsifiers, ['a caller that retries']);
  assert.equal(n.confidence, 'high');
  assert.equal(Object.keys(n).includes('raw'), false);
});

test('an empty answer and a malformed one are contained, typed', () => {
  assert.throws(() => normalise('  '), (e) => e.status === 'empty');
  assert.throws(() => normalise('I think so.'), (e) => e.status === 'malformed');
  assert.throws(() => normalise('{not json}'), (e) => e.status === 'malformed');
  assert.throws(() => normalise('{"stance":"supports"}'), (e) => e.status === 'malformed');
  // an unknown stance is not trusted
  assert.equal(normalise('{"conclusion":"x","stance":"vote A"}').stance, 'inconclusive');
});

test('HTTP failures are classified, and authentication is not retried as transient', () => {
  assert.equal(httpFailure(401).status, 'auth_failed');
  assert.equal(httpFailure(403).status, 'auth_failed');
  const limited = httpFailure(429, { get: () => '17' });
  assert.equal(limited.status, 'rate_limited');
  assert.equal(limited.retryAfterSeconds, 17);
  assert.equal(httpFailure(503).status, 'unavailable');
  assert.equal(httpFailure(418).status, 'error');
  // a 429 whose body says the quota or credit is spent does not pass with its retry-after
  const spent = httpFailure(429, { get: () => '17' }, { error: { type: 'insufficient_quota' } });
  assert.equal(spent.status, 'auth_failed');
  assert.equal(spent.retryAfterSeconds, undefined);
  assert.equal(httpFailure(429, undefined, { error: { code: 'credit_balance_exhausted' } }).status, 'auth_failed');
  assert.equal(httpFailure(429, undefined, { error: { type: 'requests', code: 'rate_limit_exceeded' } }).status,
    'rate_limited');
  assert.equal(httpFailure(429, undefined, 'not an object').status, 'rate_limited');
  assert.throws(() => new AdvisorFailure('completed', 'x'));
  assert.ok(STATUSES.includes('cancelled'));
});

test('secrets are scrubbed from questions and diagnostics', () => {
  const key = `sk-proj-${'a'.repeat(30)}`;
  const gh = `ghp_${'b'.repeat(30)}`;
  const out = scrub(`use ${key} and ${gh} with Bearer ${'c'.repeat(40)}`);
  assert.ok(!out.includes(key) && !out.includes(gh) && !out.includes('c'.repeat(40)), out);
  assert.equal(new AdvisorFailure('error', `failed with ${key}`).diagnostic.includes(key), false);
  const prompt = buildPrompt({ subject: `token ${gh} leaks`, facts: [key] });
  assert.ok(!prompt.includes(gh) && !prompt.includes(key));
});

test('the prompt marks the hypothesis and prior opinions as opinions, and asks for dissent', () => {
  const p = buildPrompt({
    subject: 's', hypothesis: 'A', facts: ['f1'],
    evidence: [{ kind: 'file', reference: 'src/x.rs:1' }], priorOpinions: ['another reviewer said B'],
  });
  assert.match(p, /hypothesis \(an opinion, not a fact\): A/);
  assert.match(p, /Prior external opinions .*opinions, not facts/);
  assert.match(p, /strongest argument against/);
  assert.match(p, /\[file\] src\/x\.rs:1/);
});

// ---------------------------------------------------------------- deadlines and cancellation

test('a timeout is a result, not an exception, and not a hang', async () => {
  const slow = { exchange: () => new Promise(() => {}) };
  const r = await consultOne(slow, api, 'p', { timeoutMs: 30 });
  assert.equal(r.status, 'timeout');
  assert.equal(r.conclusion, undefined, 'no answer, no conclusion');
});

test('cancellation is explicit and leaves no phantom completion', async () => {
  const controller = new AbortController();
  const slow = { exchange: () => new Promise(() => {}) };
  const pending = consultOne(slow, api, 'p', { timeoutMs: 5000, signal: controller.signal });
  controller.abort();
  const r = await pending;
  assert.equal(r.status, 'cancelled');
});

test('usage is reported when the transport reports it, and never invented', async () => {
  const withUsage = { exchange: async () => ({ text: ANSWER, usage: { input_tokens: 10, output_tokens: 5 } }) };
  const without = { exchange: async () => ({ text: ANSWER }) };
  assert.deepEqual((await consultOne(withUsage, api, 'p')).usage, { input_tokens: 10, output_tokens: 5 });
  assert.equal((await consultOne(without, api, 'p')).usage, undefined);
});

test('results come back in the plan order, whatever order they finish in', async () => {
  const dir = path.join(HERE, '..', '..', '..', 'test', 'fixtures', 'advisors');
  const plan = { selected: [{ advisor: 'slow' }, { advisor: 'fast' }] };
  const advisors = [
    { id: 'slow', adapter: 'fixture-slow' },
    { id: 'fast', adapter: 'fixture-fast' },
  ];
  const results = await consultSelected({ plan, advisors, prompt: 'p', adapterDir: dir, io: { timeoutMs: 2000 } });
  assert.deepEqual(results.map((r) => r.advisor), ['slow', 'fast']);
  assert.ok(results.every((r) => r.status === 'completed'));
});

test('an empty plan consults nobody, and an undeclared adapter is a typed failure', async () => {
  assert.deepEqual(await consultSelected({ plan: { selected: [] }, advisors: [], prompt: 'p' }), []);
  const r = await consultSelected({
    plan: { selected: [{ advisor: 'x' }] }, advisors: [{ id: 'x', adapter: 'no-such-adapter' }], prompt: 'p',
  });
  assert.equal(r[0].status, 'unavailable');
});

// ---------------------------------------------------------------- the adapters

test('api adapter: request normalisation, credential, usage', async () => {
  const { exchange } = await loadAdapter('openai-chat');
  const fetch = fakeFetch([['/chat/completions', () => response(200, {
    choices: [{ message: { content: ANSWER } }], usage: { prompt_tokens: 12, completion_tokens: 7 },
  })]]);
  const r = await consultOne({ exchange }, api, 'question', { fetch, env: { TEST_KEY: 'k' } });
  assert.equal(r.status, 'completed');
  assert.deepEqual(r.usage, { input_tokens: 12, output_tokens: 7 });
  const sent = JSON.parse(fetch.calls[0].init.body);
  assert.equal(sent.model, 'm-1', 'the model comes from the catalogue');
  assert.equal(fetch.calls[0].init.headers.authorization, 'Bearer k');
  assert.equal(JSON.stringify(r).includes('Bearer'), false, 'the credential reaches no result');
});

test('api adapter: absent credential, 401, 429 and an unreachable host are typed', async () => {
  const { exchange } = await loadAdapter('openai-chat');
  const cases = [
    [{}, fakeFetch([]), 'unavailable'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(401, {})]]), 'auth_failed'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(429, {}, { 'retry-after': '30' })]]), 'rate_limited'],
    // a spent quota answers 429 too, and is not retried as a rate limit
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(429, {
      error: { message: 'You exceeded your current quota', type: 'insufficient_quota', code: 'insufficient_quota' },
    })]]), 'auth_failed'],
    // an error body that is not JSON keeps its status
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(429, 'not json')]]), 'rate_limited'],
    [{ TEST_KEY: 'k' }, fakeFetch([]), 'unavailable'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(200, { choices: [] })]]), 'malformed'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/chat', () => response(200, { choices: [{ message: { content: '' } }] })]]), 'empty'],
  ];
  for (const [env, fetch, want] of cases) {
    const r = await consultOne({ exchange }, api, 'q', { fetch, env });
    assert.equal(r.status, want, JSON.stringify(r));
  }
  const limited = await consultOne({ exchange }, api, 'q', {
    fetch: fakeFetch([['/chat', () => response(429, {}, { 'retry-after': '30' })]]), env: { TEST_KEY: 'k' },
  });
  assert.equal(limited.retry_after_seconds, 30);
});

const anthropic = { id: 'claude-api', adapter: 'anthropic-messages', model: 'm-2', credential: 'TEST_KEY', capabilities: ['independent_reasoning'] };

test('anthropic api adapter: request normalisation, credential, usage', async () => {
  const { exchange } = await loadAdapter('anthropic-messages');
  const fetch = fakeFetch([['/v1/messages', () => response(200, {
    stop_reason: 'end_turn',
    content: [{ type: 'thinking', thinking: '' }, { type: 'text', text: ANSWER }],
    usage: { input_tokens: 21, output_tokens: 9, cache_read_input_tokens: 0 },
  })]]);
  const r = await consultOne({ exchange }, anthropic, 'question', { fetch, env: { TEST_KEY: 'k' } });
  assert.equal(r.status, 'completed');
  assert.deepEqual(r.usage, { input_tokens: 21, output_tokens: 9 });
  const { init } = fetch.calls[0];
  const sent = JSON.parse(init.body);
  assert.equal(sent.model, 'm-2', 'the model comes from the catalogue');
  assert.deepEqual(sent.messages, [{ role: 'user', content: 'question' }]);
  assert.equal(init.headers['x-api-key'], 'k');
  assert.equal(init.headers['anthropic-version'], '2023-06-01');
  assert.equal(JSON.stringify(r).includes('"k"'), false, 'the credential reaches no result');
});

test('anthropic api adapter: absent credential, refusal, 401, 429 and an empty answer are typed', async () => {
  const { exchange } = await loadAdapter('anthropic-messages');
  const cases = [
    [{}, fakeFetch([]), 'unavailable'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(200, { stop_reason: 'refusal', stop_details: { category: 'cyber' }, content: [] })]]), 'error'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(401, {})]]), 'auth_failed'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(429, {}, { 'retry-after': '12' })]]), 'rate_limited'],
    // a spent credit balance is a 400 that says so only in its message
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(400, {
      type: 'error',
      error: { type: 'invalid_request_error', message: 'Your credit balance is too low to access the Anthropic API.' },
    })]]), 'auth_failed'],
    // any other 400 stays a plain error
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(400, {
      type: 'error', error: { type: 'invalid_request_error', message: 'max_tokens: field required' },
    })]]), 'error'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(200, { stop_reason: 'end_turn' })]]), 'malformed'],
    [{ TEST_KEY: 'k' }, fakeFetch([['/v1/messages', () => response(200, { stop_reason: 'end_turn', content: [{ type: 'thinking', thinking: '' }] })]]), 'empty'],
    [{ TEST_KEY: 'k' }, fakeFetch([]), 'unavailable'],
  ];
  for (const [env, fetch, want] of cases) {
    const r = await consultOne({ exchange }, anthropic, 'q', { fetch, env });
    assert.equal(r.status, want, JSON.stringify(r));
  }
});

test('local runtime adapters discover the served model and report usage', async () => {
  const ollama = await loadAdapter('ollama-chat');
  const f1 = fakeFetch([
    ['/api/tags', () => response(200, { models: [{ name: 'llama' }] })],
    ['/api/chat', () => response(200, { message: { content: ANSWER }, prompt_eval_count: 3, eval_count: 4 })],
  ]);
  const r1 = await consultOne(ollama, { id: 'o', adapter: 'ollama-chat' }, 'q', { fetch: f1, env: {} });
  assert.equal(r1.status, 'completed');
  assert.equal(JSON.parse(f1.calls[1].init.body).model, 'llama');
  const lms = await loadAdapter('lmstudio-chat');
  const f2 = fakeFetch([
    ['/models', () => response(200, { data: [{ id: 'qwen' }] })],
    ['/chat/completions', () => response(200, { choices: [{ message: { content: ANSWER } }] })],
  ]);
  assert.equal((await consultOne(lms, { id: 'l', adapter: 'lmstudio-chat' }, 'q', { fetch: f2, env: {} })).status, 'completed');
  // a runtime that is not running
  assert.equal((await consultOne(ollama, { id: 'o' }, 'q', { fetch: fakeFetch([]), env: {} })).status, 'unavailable');
  const empty = fakeFetch([['/api/tags', () => response(200, { models: [] })]]);
  assert.equal((await consultOne(ollama, { id: 'o' }, 'q', { fetch: empty, env: {} })).status, 'unavailable');
});

test('a local reasoning model is asked for its declared think level and budget, and a thought-only answer names why', async () => {
  const ollama = await loadAdapter('ollama-chat');
  const advisor = { id: 'o', adapter: 'ollama-chat' };
  const chat = (body) => fakeFetch([['/api/chat', () => response(200, body)]]);
  // nothing declared: nothing sent, so a model with no thinking is never refused a level
  const plain = chat({ message: { content: ANSWER } });
  assert.equal((await consultOne(ollama, advisor, 'q', { fetch: plain, env: { OLLAMA_MODEL: 'm' } })).status, 'completed');
  const sentPlain = JSON.parse(plain.calls[0].init.body);
  assert.equal('think' in sentPlain, false);
  assert.equal('options' in sentPlain, false);
  // a level and a budget declared: both reach the runtime as its chat fields
  const declared = chat({ message: { content: ANSWER, thinking: 'short' } });
  const env = { OLLAMA_MODEL: 'm', OLLAMA_THINK: 'low', OLLAMA_NUM_PREDICT: '2048' };
  assert.equal((await consultOne(ollama, advisor, 'q', { fetch: declared, env })).status, 'completed');
  const sent = JSON.parse(declared.calls[0].init.body);
  assert.equal(sent.think, 'low');
  assert.deepEqual(sent.options, { num_predict: 2048 });
  const toggled = chat({ message: { content: ANSWER } });
  await consultOne(ollama, advisor, 'q', { fetch: toggled, env: { OLLAMA_MODEL: 'm', OLLAMA_THINK: 'false' } });
  assert.equal(JSON.parse(toggled.calls[0].init.body).think, false);
  // the budget spent on thinking: empty, with the cause and the remedy, never a silent nothing
  const spent = chat({ message: { content: '', thinking: 'a long chain' }, done_reason: 'length', eval_count: 512 });
  const r = await consultOne(ollama, advisor, 'q', { fetch: spent, env: { OLLAMA_MODEL: 'm' } });
  assert.equal(r.status, 'empty');
  assert.match(r.diagnostic, /spent its answer budget thinking \(done_reason length, 512 tokens\)/);
  assert.match(r.diagnostic, /OLLAMA_THINK=low/);
  // an empty answer with no thinking stays the contract's plain empty
  const nothing = chat({ message: { content: '' } });
  const r2 = await consultOne(ollama, advisor, 'q', { fetch: nothing, env: { OLLAMA_MODEL: 'm' } });
  assert.equal(r2.status, 'empty');
  assert.doesNotMatch(r2.diagnostic, /thinking/);
  // a model without thinking refuses the level: the refusal names the declaration
  const refused = fakeFetch([['/api/chat', () => response(400, { error: 'does not support thinking' })]]);
  const r3 = await consultOne(ollama, advisor, 'q', { fetch: refused, env: { OLLAMA_MODEL: 'm', OLLAMA_THINK: 'low' } });
  assert.equal(r3.status, 'error');
  assert.match(r3.diagnostic, /m refused OLLAMA_THINK=low \(HTTP 400\)/);
  // with nothing declared, the same refusal stays the contract's plain classification
  const r4 = await consultOne(ollama, advisor, 'q', { fetch: refused, env: { OLLAMA_MODEL: 'm' } });
  assert.equal(r4.status, 'error');
  assert.doesNotMatch(r4.diagnostic, /OLLAMA_THINK/);
  // a declaration that is not one is refused before anything is sent
  for (const bad of [{ OLLAMA_THINK: 'max' }, { OLLAMA_NUM_PREDICT: '0' }, { OLLAMA_NUM_PREDICT: '1e3' }]) {
    const f = chat({ message: { content: ANSWER } });
    const rb = await consultOne(ollama, advisor, 'q', { fetch: f, env: { OLLAMA_MODEL: 'm', ...bad } });
    assert.equal(rb.status, 'error', JSON.stringify(bad));
    assert.equal(f.calls.length, 0);
  }
});

test('cli adapters: output, absent executable, authentication and rate limits', async () => {
  const gemini = await loadAdapter('gemini-cli');
  const codex = await loadAdapter('codex-exec');
  const cli = { id: 'c', executable: 'tool' };
  assert.equal((await consultOne(gemini, cli, 'q', { spawn: fakeSpawn({ stdout: ANSWER }) })).status, 'completed');
  assert.equal((await consultOne(codex, cli, 'q', { spawn: codexSpawn({ answer: ANSWER }) })).status, 'completed');
  assert.equal((await consultOne(gemini, cli, 'q', { spawn: fakeSpawn({ error: 'ENOENT' }) })).status, 'unavailable');
  assert.equal((await consultOne(gemini, cli, 'q', { spawn: fakeSpawn({ code: 1, stderr: 'Error: 401 Unauthorized' }) })).status, 'auth_failed');
  assert.equal((await consultOne(codex, cli, 'q', { spawn: fakeSpawn({ code: 1, stderr: 'rate limit exceeded' }) })).status, 'rate_limited');
  assert.equal((await consultOne(codex, cli, 'q', { spawn: fakeSpawn({ code: 2, stderr: 'boom' }) })).status, 'error');
  // what no retry fixes is not transient: a tier that no longer admits the client, and a spent
  // quota, even when the client also prints the 429 it was answered with
  const ineligible = await consultOne(gemini, cli, 'q', { spawn: fakeSpawn({ code: 1,
    stderr: 'IneligibleTierError: This client is no longer supported for Gemini Code Assist for individuals' }) });
  assert.equal(ineligible.status, 'auth_failed', JSON.stringify(ineligible));
  const spent = await consultOne(codex, cli, 'q', { spawn: fakeSpawn({ code: 1,
    stderr: 'error: 429 Too Many Requests: {"error":{"type":"insufficient_quota"}}' }) });
  assert.equal(spent.status, 'auth_failed', JSON.stringify(spent));
  assert.equal((await consultOne(gemini, cli, 'q', { timeoutMs: 20, spawn: fakeSpawn({ stdout: ANSWER, delayMs: 500 }) })).status, 'timeout');
  // codex runs read-only
  let seen;
  const spy = (exe, args) => { seen = args; return codexSpawn({ answer: ANSWER })(exe, args); };
  await consultOne(codex, cli, 'q', { spawn: spy });
  assert.ok(seen.includes('read-only'));
});

test('codex adapter: the final message is held to the answer schema and read from its file alone', async () => {
  const codex = await loadAdapter('codex-exec');
  const cli = { id: 'c', executable: 'tool' };
  // the schema it is handed is the answer's, strict in the subset Codex enforces
  let schema;
  const spy = (exe, args) => {
    const at = args.indexOf('--output-schema');
    assert.ok(at > 0, `no --output-schema in ${args.join(' ')}`);
    schema = JSON.parse(readFileSync(args[at + 1], 'utf8'));
    return codexSpawn({ answer: ANSWER })(exe, args);
  };
  assert.equal((await consultOne(codex, cli, 'q', { spawn: spy })).status, 'completed');
  assert.deepEqual(schema, JSON.parse(JSON.stringify(ANSWER_SCHEMA)));
  assert.equal(schema.additionalProperties, false);
  assert.deepEqual([...schema.required].sort(), Object.keys(schema.properties).sort());
  // the stances and confidences the schema allows are the ones normalise accepts
  for (const stance of schema.properties.stance.enum) {
    assert.equal(normalise(JSON.stringify({ ...JSON.parse(ANSWER), stance })).stance, stance);
  }
  // an exit 0 that wrote no final message is empty, however answer-like stdout looks
  const silent = await consultOne(codex, cli, 'q', { spawn: fakeSpawn({ stdout: `progress… ${ANSWER}` }) });
  assert.equal(silent.status, 'empty');
  assert.match(silent.diagnostic ?? silent.reason ?? JSON.stringify(silent), /wrote no final message/);
  // a final message that is not the answer is still judged by normalise, not by the schema
  assert.equal((await consultOne(codex, cli, 'q', { spawn: codexSpawn({ answer: 'I cannot help with that.' }) })).status, 'malformed');
  // a client too old for --output-schema fails as an error that names it, never as an answer
  // (stderr as codex-cli 0.163.0 prints it for an argument it does not know, captured
  // 2026-10-22 with the flag renamed: the cause first, usage and "try '--help'" last)
  const old = fakeSpawn({ code: 2, stderr: [
    "error: unexpected argument '--output-schema' found", '',
    "  tip: to pass '--output-schema' as a value, use '-- --output-schema'", '',
    'Usage: codex exec [OPTIONS] [PROMPT]', '       codex exec [OPTIONS] <COMMAND> [ARGS]', '',
    "For more information, try '--help'.", ''].join('\n') });
  const r = await consultOne(codex, cli, 'q', { spawn: old });
  assert.equal(r.status, 'error');
  assert.match(r.diagnostic, /exited 2: error: unexpected argument '--output-schema' found/);
});

test('peer adapter: a review request answered through the mesh', async () => {
  const peer = await loadAdapter('mesh-review');
  let polls = 0;
  const fetch = fakeFetch([
    ['/api/v1/mesh/reviews', () => response(200, { key: 'n1/r-1', event: 'e', lamport: 1 })],
    ['/api/v1/mesh/state', () => {
      polls += 1;
      const answers = polls > 1 ? [{ verdict: 'changes_requested', note: 'exit instead' }] : [];
      return response(200, { state: { reviews: [{ key: 'n1/r-1', answers }] } });
    }],
  ]);
  const r = await consultOne(peer, { id: 'peer:n1-r1' }, 'Subject: x', {
    fetch, env: { MAJORDOMUS_SERVER_URL: 'http://127.0.0.1:1', MAJORDOMUS_MESH_POLL_MS: '1' },
  });
  assert.equal(r.status, 'completed');
  assert.equal(r.stance, 'opposes');
  assert.equal(JSON.parse(fetch.calls[0].init.body).reviewer, 'n1-r1');
  assert.ok(fetch.calls[1].url.endsWith('/api/v1/mesh/state?view=full'), 'the reviews are in the full view');
  assert.equal((await consultOne(peer, { id: 'peer:x' }, 'q', { env: {} })).status, 'unavailable');
});

test('peer adapter: a server older than the summary view is asked bare', async () => {
  const peer = await loadAdapter('mesh-review');
  const fetch = fakeFetch([
    ['/api/v1/mesh/reviews', () => response(200, { key: 'n1/r-1', event: 'e', lamport: 1 })],
    ['/api/v1/mesh/state?view=full', () => response(400, { error: { code: 'invalid_input' } })],
    ['/api/v1/mesh/state', () => response(200, {
      state: { reviews: [{ key: 'n1/r-1', answers: [{ verdict: 'approved' }] }] },
    })],
  ]);
  const r = await consultOne(peer, { id: 'peer:n1-r1' }, 'Subject: x', {
    fetch, env: { MAJORDOMUS_SERVER_URL: 'http://127.0.0.1:1', MAJORDOMUS_MESH_POLL_MS: '1' },
  });
  assert.equal(r.status, 'completed');
  assert.equal(r.stance, 'supports');
  assert.ok(fetch.calls.some((c) => c.url.endsWith('/api/v1/mesh/state')), 'asked again, bare');
});
