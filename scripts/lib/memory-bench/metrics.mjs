// Scoring: the published per-read formulas (end_to_end/README.md, Appendix A), the
// micro-averaged aggregate the xmemory paper reports (true and false positives and false
// negatives pooled over every read), and the stricter metrics this benchmark adds beside
// the compatible score without ever folding them into it.

// One judge verdict -> the counts the published formulas use.
export function readCounts(verdict) {
  const labelFacts = Math.max(0, Number(verdict.label_facts_count) || 0);
  const predFacts = Math.max(0, Number(verdict.prediction_facts_count) || 0);
  const fp = Math.min(predFacts, (verdict.false_positives || []).length);
  const fn = Math.min(labelFacts, (verdict.false_negatives || []).length);
  // Precision = (prediction_facts_count - len(false_positives)) / prediction_facts_count;
  // a prediction asserting nothing has precision 0. Recall likewise; an empty label has
  // recall 1.
  const precision = predFacts === 0 ? 0 : (predFacts - fp) / predFacts;
  const recall = labelFacts === 0 ? 1 : (labelFacts - fn) / labelFacts;
  return {
    label_facts: labelFacts,
    prediction_facts: predFacts,
    false_positives: fp,
    false_negatives: fn,
    precision,
    recall,
    f1: f1(precision, recall),
    exact: predFacts > 0 && fp === 0 && fn === 0,
  };
}

export function f1(p, r) {
  return p + r === 0 ? 0 : (2 * p * r) / (p + r);
}

// Normalised literal equality, list order ignored: the strict factual check that grants no
// semantic latitude and no credit for a superset.
export function normalise(text) {
  return String(text || '')
    .toLowerCase()
    .replace(/[$"'`.]/g, '')
    .split(/\s*,\s*|\s+and\s+/)
    .map((s) => s.replace(/\s+/g, ' ').trim())
    .filter(Boolean)
    .sort()
    .join('|');
}

export function strictMatch(label, prediction) {
  return normalise(label) === normalise(prediction);
}

function quantile(sorted, q) {
  if (sorted.length === 0) return null;
  const idx = Math.min(sorted.length - 1, Math.ceil(q * sorted.length) - 1);
  return sorted[Math.max(0, idx)];
}

export function latencySummary(values) {
  const v = values.filter((x) => Number.isFinite(x)).sort((a, b) => a - b);
  return { n: v.length, p50_ms: quantile(v, 0.5), p95_ms: quantile(v, 0.95) };
}

// Aggregate scored reads (each { counts, strict, hallucinated, ... }) into one summary.
export function aggregate(reads) {
  let predFacts = 0;
  let predCorrect = 0;
  let labelFacts = 0;
  let labelCaptured = 0;
  let exact = 0;
  let strict = 0;
  let hallucinated = 0;
  let unanswered = 0;
  let f1Sum = 0;
  let errors = 0;
  for (const r of reads) {
    if (!r.counts) {
      errors += 1;
      continue;
    }
    const c = r.counts;
    predFacts += c.prediction_facts;
    predCorrect += c.prediction_facts - c.false_positives;
    labelFacts += c.label_facts;
    labelCaptured += c.label_facts - c.false_negatives;
    f1Sum += c.f1;
    if (c.exact) exact += 1;
    if (r.strict) strict += 1;
    if (c.false_positives > 0) hallucinated += 1;
    if (!r.prediction || !r.prediction.trim()) unanswered += 1;
  }
  const scored = reads.length - errors;
  const precision = predFacts === 0 ? 0 : predCorrect / predFacts;
  const recall = labelFacts === 0 ? 1 : labelCaptured / labelFacts;
  return {
    reads: reads.length,
    scored,
    errors,
    micro: { precision, recall, f1: f1(precision, recall) },
    macro_f1: scored === 0 ? 0 : f1Sum / scored,
    accuracy: scored === 0 ? 0 : exact / scored,
    // an errored read is a question the system did not answer: wrong, not absent
    accuracy_all_reads: reads.length === 0 ? 0 : exact / reads.length,
    strict_accuracy: scored === 0 ? 0 : strict / scored,
    hallucination_rate: scored === 0 ? 0 : hallucinated / scored,
    unanswered_rate: scored === 0 ? 0 : unanswered / scored,
    correct: exact,
  };
}

// Orders strings by UTF-16 code unit, never by the reader's locale (scripts/ci/order-check):
// the same report on every machine.
export function byCodeUnit(a, b) {
  if (a < b) return -1;
  return a > b ? 1 : 0;
}

// Group reads by a key function (one read may fall in several groups) and aggregate each.
export function aggregateBy(reads, keys) {
  const groups = new Map();
  for (const r of reads) {
    for (const k of keys(r)) {
      if (!groups.has(k)) groups.set(k, []);
      groups.get(k).push(r);
    }
  }
  return Object.fromEntries([...groups.entries()].sort(([a], [b]) => byCodeUnit(a, b))
    .map(([k, rs]) => [k, aggregate(rs)]));
}

export function mean(values) {
  return values.length === 0 ? null : values.reduce((a, b) => a + b, 0) / values.length;
}

export function stddev(values) {
  if (values.length < 2) return null;
  const m = mean(values);
  return Math.sqrt(values.reduce((a, b) => a + (b - m) ** 2, 0) / (values.length - 1));
}
