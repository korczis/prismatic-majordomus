// The form of a question, read from its text by fixed patterns, first match wins. A
// descriptive reading for the report, derived after the runs and never upstream data: no
// adapter, run or figure is chosen by it.
export const QUESTION_FORMS = [
  ['count', /^\W*how many\b|\bnumber of\b/i],
  ['aggregate', /\b(how much|totals?|sum|balances?|owes?|owed|net|standing|average|spent)\b/i],
  ['yes-no', /^\W*(is|are|was|were|do|does|did|has|have|had|can|could|will|would|should)\b/i],
  ['lookup', /^\W*(what|which|who|whom|whose|where|when)\b/i],
];

export function questionForm(query) {
  const q = String(query ?? '');
  for (const [form, re] of QUESTION_FORMS) if (re.test(q)) return form;
  return 'other';
}
