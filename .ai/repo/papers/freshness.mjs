#!/usr/bin/env node
/* A paper stays current with its subject (project.a-paper-meets-the-reading-bar, I5176).
   Every paper's front-matter `related:` names what it describes (adr:, intent:, milestone:,
   doc:, review:, paper:, path:). A change that touches one of those paths and touches neither
   the paper's source (<id>.md) nor its build directory (<id>/) is refused, unless a commit of
   the change carries the trailer `Paper-unaffected: <id>: <why>`, which is listed, never silent.

   node .ai/repo/papers/freshness.mjs [--base <ref>]   (default: origin/$GITHUB_BASE_REF, else
   origin/master). Exit 0 current, 10 refused, 12 the base cannot be read (cannot tell). */
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, existsSync } from 'node:fs';
const git = (...a) => execFileSync('git', a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const top = git('rev-parse', '--show-toplevel');
process.chdir(top);
const i = process.argv.indexOf('--base');
const base = i > 0 ? process.argv[i + 1] : 'origin/' + (process.env.GITHUB_BASE_REF || 'master');
let mb;
try { mb = git('merge-base', base, 'HEAD'); } catch (e) {
  console.log(`paper freshness: cannot read the base ${base}, so cannot tell whether a paper fell behind`);
  process.exit(12);
}
const changed = new Set(git('diff', '--name-only', `${mb}...HEAD`).split('\n').filter(Boolean));
const messages = git('log', '--format=%B', `${mb}..HEAD`);
const DIR = '.ai/repo/papers/';
const target = (ref) => {
  const [kind, ...rest] = ref.split(':'); const v = rest.join(':');
  switch (kind) {
    case 'adr': return [`.ai/repo/adrs/${v}.md`];
    case 'intent': return [`.ai/repo/project/intents/${v}.yaml`];
    case 'milestone': return [`.ai/repo/project/milestones/${v}.yaml`];
    case 'review': case 'paper': return [];   /* papers watch their subject, not each other */
    case 'doc': case 'path': return [v];
    default: return [];
  }
};
if (!existsSync(DIR)) { console.log('paper freshness: no papers'); process.exit(0); }
const papers = readdirSync(DIR).filter((f) => f.endsWith('.md') && f !== 'README.md');
const refused = [], excused = [];
for (const f of papers) {
  const src = readFileSync(DIR + f, 'utf8');
  const fm = (src.match(/^---\n([\s\S]*?)\n---/) || [])[1] || '';
  const id = (fm.match(/^id:\s*(\S+)/m) || [])[1] || f.replace(/\.md$/, '');
  /* a received review is a record of what was said on its date; it is never brought up to date */
  if (/^status:\s*received\b/m.test(fm)) continue;
  const rel = [...(fm.match(/^related:\n((?:\s+-\s.*\n?)*)/m) || ['', ''])[1].matchAll(/-\s+(\S+)/g)].map((m) => m[1]);
  const watched = rel.flatMap(target);
  const hits = [...changed].filter((p) => watched.some((w) => p === w || (w.endsWith('/') && p.startsWith(w))));
  if (!hits.length) continue;
  const own = [...changed].some((p) => p === DIR + f || p.startsWith(DIR + id + '/') || p.startsWith(DIR + f.replace(/\.md$/, '') + '/'));
  if (own) continue;
  const why = messages.match(new RegExp(`^Paper-unaffected:\\s*${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}:\\s*(.+)$`, 'm'));
  if (why) excused.push(`${id}: ${hits.join(', ')} (Paper-unaffected: ${why[1].trim()})`);
  else refused.push(`${id}: this change touches ${hits.join(', ')}, which the paper describes, and not the paper (${DIR}${f} or ${DIR}${id}/)`);
}
excused.forEach((x) => console.log('excused  ' + x));
if (refused.length) {
  refused.forEach((x) => console.log('refused  ' + x));
  console.log('Update the paper in the same change (see .ai/repo/papers/README.md, "The maintenance loop"), or add the trailer "Paper-unaffected: <id>: <why>" to a commit when the change does not alter what the paper says.');
  process.exit(10);
}
console.log(`paper freshness: ${papers.length} paper(s), ${changed.size} changed path(s), none left behind`);
