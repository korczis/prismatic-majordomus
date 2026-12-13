/* The translation memory's upkeep. `node tm.mjs <fragment.json>...` merges Czech fragments
   (English key -> Czech) into site/i18n/cs/papers/mj-tr-0257.json; `--prune` drops entries no
   string of the paper uses any more; `--missing` prints the English strings without Czech.
   The memory is written sorted by the order the strings occur in the paper, so a diff reads in
   the paper's order. */
import { readFileSync, writeFileSync } from 'node:fs';
import { loadPaper, csPath } from './load.mjs';
const args = process.argv.slice(2);
const P = loadPaper();
const tm = JSON.parse(readFileSync(csPath(), 'utf8'));
let added = 0, changed = 0;
for (const f of args.filter((a) => !a.startsWith('--'))) {
  for (const [k, v] of Object.entries(JSON.parse(readFileSync(f, 'utf8')))) {
    if (!(k in tm)) added++; else if (tm[k] !== v) changed++;
    tm[k] = v;
  }
}
const order = [...P.strings];
const out = {};
for (const k of order) if (k in tm) out[k] = tm[k];
const unused = Object.keys(tm).filter((k) => !P.strings.has(k));
if (!args.includes('--prune')) for (const k of unused) out[k] = tm[k];
writeFileSync(csPath(), JSON.stringify(out, null, 1) + '\n');
const missing = order.filter((k) => !(k in out));
console.log(`added ${added}, changed ${changed}, ${args.includes('--prune') ? 'pruned' : 'kept unused'} ${unused.length}, missing ${missing.length}`);
if (args.includes('--missing')) console.log(JSON.stringify(missing, null, 1));
