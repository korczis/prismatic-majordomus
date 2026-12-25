// Step 80 (I4886): the Intent workspace carries the loop from its first step. Implement on the
// chosen intent answers the server's preview, and Cancel puts it back. A sentence proposed there
// is refused in the capability's words when it says nothing, kept while the screen is read
// again, and when accepted is a record on disk whose page the reader opens from the answer.
import { existsSync } from 'node:fs';
import { ask } from './20-implement-is-confirmed-by-the-server-and-started-once.mjs';

export const says = 'the workspace previewed the intent, refused an empty proposal and wrote the one it was given';

export async function walk(w) {
  const { page, base, fail } = w;
  await page.goto(`${base}/ui/idd?intent=the-answer-is-known`, { waitUntil: 'networkidle' });
  await ask(page);
  await page.click('#implement [data-mj-implement-cancel]');

  const form = page.locator('form[data-mj-propose]');
  const said = form.locator('[data-mj-propose-said]');
  const button = form.locator('button[type="submit"]:not([disabled])');
  await button.waitFor();
  await form.locator('[name="statement"]').evaluate((e) => e.removeAttribute('required'));
  await button.click();
  await form.locator('[data-mj-propose-said][role="alert"]').waitFor();
  if (!(await said.innerText()).includes('statement')) fail(`an empty proposal reads "${await said.innerText()}"`);

  await form.locator('[name="statement"]').fill('A proposal made on the page is a record');
  await form.locator('[name="title"]').fill('Proposed from the page');
  await button.click();
  const link = said.locator('a');
  await link.waitFor();
  const words = await said.innerText();
  if (!words.includes('.ai/repo/project/intents/proposed-from-the-page.yaml')) fail(`the answer reads "${words}"`);
  if (await form.locator('[name="statement"]').inputValue() !== '') fail('an accepted sentence is still in the form');
  if (w.repo && !existsSync(`${w.repo}/.ai/repo/project/intents/proposed-from-the-page.yaml`)) fail('no record was written');
  await page.screenshot({ path: `${w.shots}/80-proposed.png`, fullPage: true });
  await link.click();
  await page.waitForURL(/intent=proposed-from-the-page/);
  // the server's reading of the plan follows the file: read again until it holds the record
  for (let i = 0; ; i += 1) {
    if (await page.locator('h1', { hasText: 'Proposed from the page' }).count()) break;
    if (i === 40) fail('the proposed intent has no page');
    await page.waitForTimeout(500);
    await page.reload({ waitUntil: 'load' });
  }
}
