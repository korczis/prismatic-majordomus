/* The whole bar in one command: build, the prose of record's currency, then the walk, the geometry check and the typography
   check against the built page. Exit 0 only when all four pass. The rule
   project.a-paper-meets-the-reading-bar runs this. */
import { spawnSync } from 'node:child_process';
const D = new URL('.', import.meta.url).pathname;
const steps = [...(process.env.PAPER_SKIP_BUILD ? [] : ['build.mjs']), ['prose.mjs', '--check'], 'walk.mjs', 'geom.mjs', 'typo-check.mjs'];
let failed = [];
for (const s of steps) {
  const [f, ...a] = [].concat(s);
  const r = spawnSync(process.execPath, [D + f, ...a], { stdio: 'inherit', env: process.env });
  if (r.status !== 0) { failed.push(f); if (f === 'build.mjs') break; }
}
console.log(failed.length ? `FAIL paper: ${failed.join(', ')}` : 'PASS paper: build, prose, walk, geometry, typography');
process.exit(failed.length ? 1 : 0);
