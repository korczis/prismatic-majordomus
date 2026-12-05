// coverage.mjs: which lines of a source no run executed, from V8's block coverage (I5046).
//
// V8 reports, per function, ranges of byte offsets with the number of times each ran; a range
// nested in another overrides it. Several runs (node's test runner under NODE_V8_COVERAGE and
// a Chromium page under Playwright's JS coverage) are merged: an offset ran if any run ran it.
// A line is unrun when a character of it that is not blank sits in a range that ran zero times
// in every run that saw the source. Lines no run saw at all are unrun too.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

// One run's count per offset of `source`: -1 where the run says nothing.
export function counts(source, functions) {
  const at = new Array(source.length).fill(-1);
  const ranges = functions.flatMap((f) => f.ranges)
    .sort((a, b) => (b.endOffset - b.startOffset) - (a.endOffset - a.startOffset));
  for (const r of ranges) {
    for (let i = r.startOffset; i < Math.min(r.endOffset, source.length); i++) at[i] = r.count;
  }
  return at;
}

// The 1-based numbers of the lines of `source` that no run executed.
export function unrunLines(source, runs) {
  const per = runs.map((fns) => counts(source, fns));
  const out = [];
  let line = 1;
  let unrun = false;
  for (let i = 0; i <= source.length; i++) {
    const ch = source[i];
    if (ch === '\n' || i === source.length) {
      if (unrun) out.push(line);
      line += 1;
      unrun = false;
      continue;
    }
    if (/\s/.test(ch)) continue;
    if (!per.some((c) => c[i] > 0)) unrun = true;
  }
  return out;
}

// The functions node recorded for the file at `path`, from every coverage file in `dir`.
export function nodeRuns(dir, path) {
  const url = `file://${path}`;
  const runs = [];
  for (const f of readdirSync(dir)) {
    if (!f.endsWith('.json')) continue;
    for (const s of JSON.parse(readFileSync(join(dir, f), 'utf8')).result || []) {
      if (s.url === url) runs.push(s.functions);
    }
  }
  return runs;
}
