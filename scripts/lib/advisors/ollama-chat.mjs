// Adapter: an Ollama runtime on this machine. The model is OLLAMA_MODEL, else the first
// model the runtime has pulled.
//
// A reasoning model thinks before it answers, and its thinking is drawn from the same token
// budget as its answer. With no think level declared it can spend the whole budget thinking
// and return an empty answer, so a member of a quorum looks present and says nothing. Two
// variables declare what this machine's member is asked for, and neither is sent unless it is
// set, because a model with no thinking refuses a think level:
//
//   OLLAMA_THINK        low | medium | high, or true | false for a model with only a switch;
//                       a model with levels (gpt-oss) takes a level and ignores a switch
//   OLLAMA_NUM_PREDICT  the token budget of one answer, thinking included (a positive integer)
//
// An answer that is empty while the model thought is the `empty` failure with that cause and
// the remedy named, never a silent nothing.

import { AdvisorFailure } from './contract.mjs';
import { requestJson } from './http.mjs';

const THINK_LEVELS = ['low', 'medium', 'high'];

/** The think level and the answer budget the environment declares, as the chat body's fields. */
export function declaredBudget(env) {
  const out = {};
  const think = env.OLLAMA_THINK?.trim();
  if (think) {
    if (THINK_LEVELS.includes(think)) out.think = think;
    else if (think === 'true' || think === 'false') out.think = think === 'true';
    else {
      throw new AdvisorFailure('error',
        `OLLAMA_THINK is ${JSON.stringify(think)}; it is one of ${THINK_LEVELS.join(', ')}, true or false`);
    }
  }
  const budget = env.OLLAMA_NUM_PREDICT?.trim();
  if (budget) {
    if (!/^[1-9][0-9]*$/.test(budget)) {
      throw new AdvisorFailure('error',
        `OLLAMA_NUM_PREDICT is ${JSON.stringify(budget)}; it is a positive number of tokens`);
    }
    out.options = { num_predict: Number(budget) };
  }
  return out;
}

export async function exchange(advisor, prompt, io = {}) {
  const env = io.env ?? process.env;
  const declared = declaredBudget(env);
  const host = (env.OLLAMA_HOST || 'http://127.0.0.1:11434').replace(/\/$/, '');
  const base = host.startsWith('http') ? host : `http://${host}`;
  let model = env.OLLAMA_MODEL;
  if (!model) {
    const tags = await requestJson(`${base}/api/tags`, { io });
    model = tags?.models?.[0]?.name;
    if (!model) throw new AdvisorFailure('unavailable', 'the runtime has no model pulled');
  }
  let j;
  try {
    j = await requestJson(`${base}/api/chat`, {
      method: 'POST',
      body: {
        model, stream: false, format: 'json', messages: [{ role: 'user', content: prompt }],
        ...declared,
      },
      io,
    });
  } catch (e) {
    // a model without thinking answers a think level with HTTP 400, which reads as nothing
    // until the declaration is named
    if (declared.think !== undefined && /HTTP 400/.test(e?.diagnostic ?? '')) {
      throw new AdvisorFailure('error',
        `${model} refused OLLAMA_THINK=${env.OLLAMA_THINK.trim()} (HTTP 400): a model without thinking takes no think level; unset it for this model`);
    }
    throw e;
  }
  const text = j?.message?.content;
  if (typeof text !== 'string') throw new AdvisorFailure('malformed', 'the response carries no message');
  const thinking = j?.message?.thinking;
  if (!text.trim() && typeof thinking === 'string' && thinking.trim()) {
    throw new AdvisorFailure('empty',
      `the model spent its answer budget thinking (done_reason ${j.done_reason ?? 'unknown'}, `
      + `${j.eval_count ?? 'unknown'} tokens); declare OLLAMA_THINK=low or raise OLLAMA_NUM_PREDICT`);
  }
  return { text, usage: { input_tokens: j.prompt_eval_count ?? 0, output_tokens: j.eval_count ?? 0 } };
}
