// The paired job's budget: a cap on transport attempts and an optional cap in dollars, both
// frozen in the plan before the first call. The price of one call to a model is the highest
// cost one call to it is recorded to have cost in the committed runs of the methodology: an
// upper bound derived from evidence, never typed. A price nobody recorded is `unknown`, never 0.

import fs from 'node:fs';
import path from 'node:path';
import { sha256, stable, stableKey } from './paired-job.mjs';

export const UNKNOWN = 'unknown';

// { prices: { model: usd | 'unknown' }, basis } from the committed runs under runsDir.
// A model recorded only at 0 counts as unknown: the CLI writes 0 when it reports no cost.
export function pricesFromRuns(runsDir, version, models) {
  const highest = Object.fromEntries(models.map((m) => [m, 0]));
  let runs = 0;
  const suites = fs.existsSync(runsDir) ? fs.readdirSync(runsDir).sort() : [];
  for (const suite of suites) {
    const dir = path.join(runsDir, suite);
    if (!fs.statSync(dir).isDirectory()) continue;
    for (const file of fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort()) {
      const run = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
      if (run.methodology_version !== version || run.fake) continue;
      runs += 1;
      const usages = [
        ...run.reads.flatMap((r) => [r.synthesis?.usage, r.judge?.usage]),
        ...(run.writes || []).map((w) => w.usage),
      ];
      for (const usage of usages) {
        if (!usage || typeof usage.cost_usd !== 'number' || !Number.isFinite(usage.cost_usd)) continue;
        for (const model of usage.models || []) {
          if (model in highest) highest[model] = Math.max(highest[model], usage.cost_usd);
        }
      }
    }
  }
  const prices = Object.fromEntries(models.map((m) => [m, highest[m] > 0 ? highest[m] : UNKNOWN]));
  return { prices, basis: `highest per-call cost recorded in ${runs} committed run(s) of methodology v${version}` };
}

// The budget section of the plan. `calls` is the planned call count per model.
export function planBudget({ maxCalls, maxUsd, prices, basis, calls }) {
  const table = stable(prices);
  let estimate = 0;
  for (const [model, n] of Object.entries(calls)) {
    const price = table[model] ?? UNKNOWN;
    estimate = price === UNKNOWN || estimate === UNKNOWN ? UNKNOWN : estimate + n * price;
  }
  return {
    max_transport_calls: maxCalls,
    max_usd: maxUsd,
    price_usd_per_call: table,
    price_basis: basis,
    prices_sha256: sha256(stableKey(table)),
    estimated_upper_usd: estimate,
    retries: 'every attempt, retries included, counts against both caps',
  };
}

// A refusal by the budget: thrown before an attempt starts, never retried.
export class BudgetRefusal extends Error {}
const refuse = (message) => {
  throw new BudgetRefusal(message);
};

// MEMORY_BENCH_MAX_CALLS caps transport attempts (1..100000, default 128); MEMORY_BENCH_MAX_USD
// caps dollars (a positive amount up to 10000; unset or empty means no dollar cap).
export function budgetFromEnv(env) {
  const maxCalls = Number(env.MEMORY_BENCH_MAX_CALLS || 128);
  if (!Number.isSafeInteger(maxCalls) || maxCalls < 1 || maxCalls > 100000) {
    refuse('invalid MEMORY_BENCH_MAX_CALLS: a whole number of attempts from 1 to 100000');
  }
  let maxUsd = null;
  if (env.MEMORY_BENCH_MAX_USD !== undefined && env.MEMORY_BENCH_MAX_USD !== '') {
    maxUsd = Number(env.MEMORY_BENCH_MAX_USD);
    if (!Number.isFinite(maxUsd) || maxUsd <= 0 || maxUsd > 10000) {
      refuse('invalid MEMORY_BENCH_MAX_USD: a positive amount of dollars up to 10000');
    }
  }
  return { maxCalls, maxUsd };
}

// Refuses a plan before anything runs when it needs more calls than the cap, or when a dollar
// cap is set and a planned model has no price; otherwise returns the plan's budget section.
export function authorize({ calls, maxCalls, maxUsd, prices, basis = 'given' }) {
  const planned = Object.values(calls).reduce((a, b) => a + b, 0);
  if (planned > maxCalls) {
    refuse(`plan needs ${planned} synthesis/judge calls; limit ${maxCalls}; `
      + 'reduce scope or explicitly adjust MEMORY_BENCH_MAX_CALLS');
  }
  if (maxUsd !== null) {
    for (const model of Object.keys(calls)) {
      if ((prices[model] ?? UNKNOWN) === UNKNOWN) {
        refuse(`unknown price for ${model}: no committed run records what one call costs, `
          + 'and a dollar cap refuses a call it cannot price');
      }
    }
  }
  return planBudget({ maxCalls, maxUsd, prices, basis, calls });
}

// The live budget of one job: `before` runs ahead of every transport attempt, retries
// included, and refuses the attempt that would pass either cap; `after` charges the attempt
// its reported cost, or its table price when it reported none (a failed or unparseable
// attempt may still have been billed). The ledger goes into the receipt.
export function callBudget({ maxCalls, maxUsd, prices }) {
  let attempts = 0;
  let reported = 0;
  let charged = 0;
  let chargedUnknown = false;
  let unknownCost = 0;
  let refused = 0;
  const no = (message) => {
    refused += 1;
    refuse(message);
  };
  return {
    before(model) {
      if (attempts >= maxCalls) no(`call cap: ${maxCalls} attempts used, retries included`);
      const price = prices[model] ?? UNKNOWN;
      if (maxUsd !== null) {
        if (price === UNKNOWN) no(`unknown price for ${model}: a dollar cap refuses a call it cannot price`);
        if (charged + price > maxUsd) {
          no(`dollar cap: $${charged} charged and $${price} for the next attempt would pass $${maxUsd}`);
        }
      }
      attempts += 1;
      return price;
    },
    after(model, cost) {
      if (typeof cost === 'number' && Number.isFinite(cost) && cost >= 0) {
        reported += cost;
        charged += cost;
        return;
      }
      unknownCost += 1;
      const price = prices[model] ?? UNKNOWN;
      if (price === UNKNOWN) chargedUnknown = true;
      else charged += price;
    },
    ledger() {
      return {
        attempts,
        max_transport_calls: maxCalls,
        max_usd: maxUsd,
        reported_usd: reported,
        charged_usd: chargedUnknown ? UNKNOWN : charged,
        unknown_cost_attempts: unknownCost,
        refused,
      };
    },
  };
}
