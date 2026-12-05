// Diagnostic replay only. Never executes providers or uploads input files.
import fs from 'node:fs';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';
const policy = JSON.parse(fs.readFileSync(new URL('../.ai/repo/benchmarks/memory/paired-replay.json', import.meta.url)));
const stable = v => Array.isArray(v) ? v.map(stable) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v).sort().map(k => [k, stable(v[k])])) : v;
const key = v => JSON.stringify(stable(v));
function need(test, why) { if (!test) throw new Error(why); }
function fields(r, names) { return names.map(n => { need(r[n] !== undefined && r[n] !== null, `missing ${n}`); return r[n]; }); }
function validate(r) {
  need(r.schema === policy.input_schema && r.fake === false && r.llm?.transport !== 'fake', 'real raw run required');
  need(r.run_id && r.adapter?.name && r.dataset?.commit && r.llm?.judge_model && r.llm?.synthesis_model && Object.keys(r.prompts || {}).length, 'missing run identity');
  need(Array.isArray(r.scenarios) && r.scenarios.length && r.scenarios.every(s => s.id && s.sha256), 'missing scenario identity');
  const ids = new Set(r.scenarios.map(s => s.id));
  need(ids.size === r.scenarios.length && Array.isArray(r.reads) && r.reads.length, 'empty or duplicate scenario inventory');
  const reads = new Map();
  for (const q of r.reads) {
    need(ids.has(q.scenario) && Number.isInteger(q.index) && q.index > 0, 'invalid read identity');
    const id = key([q.scenario, q.index]); need(!reads.has(id), 'duplicate read');
    fields(q, policy.read_identity);
    need(q.error || (typeof q.counts?.exact === 'boolean' && typeof q.prediction === 'string'), 'unscored read without error');
    reads.set(id, q);
  }
  return reads;
}
export function pair(a, b) {
  const x = validate(a); const y = validate(b);
  need(a.run_id !== b.run_id, 'same run twice');
  for (const f of policy.match) need(key(fields(a,[f])) === key(fields(b,[f])), `incompatible ${f}`);
  const scenarios = r => r.scenarios.map(s => key([s.id,s.sha256])).sort();
  need(key(scenarios(a)) === key(scenarios(b)), 'different scenarios');
  need(x.size === y.size, 'different read counts');
  const side = q => ({answer:q.prediction ?? null, error:q.error || null, exact:!q.error && q.counts.exact, memories:q.memories ?? null});
  const rows = [...x.keys()].sort().map(id => { const l=x.get(id), r=y.get(id);
    need(r && key(fields(l,policy.read_identity)) === key(fields(r,policy.read_identity)), 'different read or reference');
    return {scenario:l.scenario, index:l.index, question:l.query, reference:l.label, sides:[side(l),side(r)]};
  }).sort((l,r) => l.scenario < r.scenario ? -1 : l.scenario > r.scenario ? 1 : l.index-r.index);
  return {schema:'memory-pair-view/v1',scope:policy.scope,rankable:policy.rankable, suite:a.suite, dataset:a.dataset, runs:[a,b].map(r=>({id:r.run_id,adapter:r.adapter.name})),total:rows.length,exact:[0,1].map(i=>rows.filter(r=>r.sides[i].exact).length),errors:[0,1].map(i=>rows.filter(r=>r.sides[i].error).length),rows};
}
const esc = s => String(s ?? '').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
export function html(v) {
  const rows=v.rows.map(r=>`<details><summary>${esc(r.scenario)} / ${r.index}: ${esc(r.question)}</summary><p><b>Reference:</b> ${esc(r.reference)}</p>${r.sides.map((s,i)=>`<p><b>${esc(v.runs[i].adapter)}</b> · ${s.error?'error':s.exact?'correct':'not exact'}<br>${esc(s.error||s.answer)}</p>`).join('')}</details>`).join('');
  return `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Paired memory replay</title><style>body{font:1rem/1.55 system-ui;max-width:60rem;margin:3rem auto;padding:0 1rem;color:#172d32}details{border-top:1px solid #b8c5c6;padding:.6rem 0}summary{cursor:pointer}p,summary,code{overflow-wrap:anywhere}progress{vertical-align:middle;accent-color:#157c75}</style><main><h1>Paired memory replay</h1><p>Diagnostic only. Matching questions and prompts do not establish equal budgets or a benchmark winner. Files stay local.</p><h2>Exactly correct reads, errors included in denominator</h2>${v.runs.map((r,i)=>`<p><b>${esc(r.adapter)}</b> <progress max="${v.total}" value="${v.exact[i]}" aria-label="${esc(r.adapter)} correct reads"></progress> ${v.exact[i]} / ${v.total}; errors: ${v.errors[i]}<br><small>${esc(r.id)}</small></p>`).join('')}<h2>Question-by-question evidence</h2>${rows}</main></html>`;
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { const [format,...files]=process.argv.slice(2); need(['json','html'].includes(format)&&files.length===2,'usage: node scripts/memory-pair.mjs json|html RUN_A.json RUN_B.json'); const bytes=files.map(f=>fs.readFileSync(f)); const v=pair(...bytes.map(x=>JSON.parse(x))); v.input_sha256=bytes.map(x=>createHash('sha256').update(x).digest('hex')); process.stdout.write(format==='html'?html(v):JSON.stringify(v,null,2)+'\n'); }
  catch(e){process.stderr.write(`memory-pair: ${e.message}\n`);process.exitCode=2;}
}
