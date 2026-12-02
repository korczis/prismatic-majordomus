// The published judge and synthesis prompts, read verbatim from the pinned dataset's
// end_to_end/README.md (Appendix A and B) rather than retyped, so a run uses exactly the
// text the commit it names publishes, and records the hash of what it used.

import { sha256 } from './dataset.mjs';

export const EMPTY_ANSWER = '[empty answer]';

function fencedAfter(markdown, heading) {
  const at = markdown.indexOf(heading);
  if (at < 0) throw new Error(`prompts: heading not found: ${heading}`);
  const open = markdown.indexOf('```', at);
  const bodyStart = markdown.indexOf('\n', open) + 1;
  const close = markdown.indexOf('\n```', bodyStart);
  if (open < 0 || close < 0) throw new Error(`prompts: no fenced block after ${heading}`);
  return markdown.slice(bodyStart, close);
}

export function loadPrompts(readme) {
  const judge = fencedAfter(readme, '## Appendix A');
  const schemaText = fencedAfter(readme, '### Response JSON schema');
  const synthesisSystem = fencedAfter(readme, '### System prompt');
  for (const slot of ['<query>', '<label>', '<prediction>']) {
    if (!judge.includes(slot)) throw new Error(`prompts: the judge prompt has no ${slot}`);
  }
  return {
    judge,
    judgeSchema: JSON.parse(schemaText),
    synthesisSystem,
    sha256: {
      judge: sha256(judge),
      judge_schema: sha256(schemaText),
      synthesis_system: sha256(synthesisSystem),
    },
  };
}

// Appendix B, "User message shape": one bullet per memory, then the verbatim query.
export function synthesisMessage(memories, query) {
  const bullets = memories.map((m) => `- ${m}`).join('\n');
  return `Memories:\n${bullets}\n\nQuestion: ${query}`;
}

// Appendix A with its three placeholders filled. A blank prediction is sent as the
// "[empty answer]" marker the prompt itself names.
export function judgeMessage(template, { query, label, prediction }) {
  const pred = prediction && prediction.trim() ? prediction : EMPTY_ANSWER;
  const lab = label && label.trim() ? label : EMPTY_ANSWER;
  return template
    .replace('<query>', () => query)
    .replace('<label>', () => lab)
    .replace('<prediction>', () => pred);
}
