// Step 30 (I4880): Implement on the milestone and the intent, and on an issue that cannot start.
// The milestone previews I0001 admitted and I0002 left, waiting for I0001, and Cancel puts the
// panel back as it was. I0002's own page previews nothing it could start, says why, and offers
// only Close. The intent, confirmed, is answered the execution step 20 started, deduplicated.
// A start sent from another origin is refused by the server, by name.
import { ask, executions } from './20-implement-is-confirmed-by-the-server-and-started-once.mjs';

export const says = 'the milestone admitted I0001 and left I0002, I0002 alone admitted nothing, '
  + 'the intent answered the same execution, and another origin was refused';

export async function walk(w) {
  const { page, base, fail } = w;
  const texts = (selector) => page.locator(`#implement ${selector} li`).allInnerTexts();

  await page.goto(`${base}/ui/roadmap?milestone=implement`, { waitUntil: 'networkidle' });
  await ask(page);
  const admitted = await texts('[data-mj-implement-admitted]');
  const left = await texts('[data-mj-implement-left]');
  if (admitted.length !== 1 || !admitted[0].startsWith('I0001')) fail(`the milestone admits ${JSON.stringify(admitted)}`);
  if (!left.some((l) => l.startsWith('I0002') && l.includes('waits for I0001'))) {
    fail(`the milestone leaves ${JSON.stringify(left)}`);
  }
  await page.click('#implement [data-mj-implement-cancel]');
  await page.waitForSelector('#implement [data-mj-implement-ask]:not([disabled])');
  if ((await page.locator('#implement [data-mj-implement-preview]').innerText()).trim() !== '') {
    fail('Cancel left the preview');
  }
  if (await page.locator('#implement').getAttribute('aria-busy') !== 'false') fail('Cancel left the panel busy');

  await page.goto(`${base}/ui/prs?issue=I0002`, { waitUntil: 'networkidle' });
  await ask(page);
  const nothing = await page.locator('#implement [data-mj-implement-preview] .mj-ui-detail-title').innerText();
  if (!nothing.startsWith('Nothing of issue I0002 can start now')) fail(`I0002's preview reads "${nothing}"`);
  if (await page.locator('#implement [data-mj-implement-confirm]').count() !== 0) {
    fail('a preview that admits nothing offers a confirmation');
  }
  const why = await texts('[data-mj-implement-left]');
  if (!why.some((l) => l.startsWith('I0002: not_ready'))) fail(`I0002 is left as ${JSON.stringify(why)}`);
  await page.click('#implement [data-mj-implement-cancel]');

  await page.goto(`${base}/ui/roadmap?intent=the-answer-is-known`, { waitUntil: 'networkidle' });
  await ask(page);
  await page.click('#implement [data-mj-implement-confirm]');
  const id = await executions(page);
  if (id !== w.state.execution) fail(`the intent started ${id}, not ${w.state.execution}`);
  const standing = await page.locator('#implement [data-mj-implement-executions] li').first().innerText();
  if (!standing.includes('deduplicated')) fail(`the intent's start reads "${standing}"`);

  const refused = await fetch(`${base}/api/v1/devtask/start`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: 'https://evil.example' },
    body: JSON.stringify({ kind: 'issue', id: 'I0001' }),
  });
  const refusal = await refused.json();
  if (refused.status !== 403 || !refusal.error.message.includes("origin 'https://evil.example' is refused")) {
    fail(`another origin was answered ${refused.status}: ${JSON.stringify(refusal)}`);
  }
  await page.screenshot({ path: `${w.shots}/30-milestone-and-intent.png`, fullPage: true });
}
