// Step 10 (I4888): the reader finds the fixture issue on /ui/issues by its milestone, opens it
// with a click, and reads what the plan records of it: its title, status, milestone, objective,
// what it unblocks and the criterion it serves. It leaves the tab on the issue's page, where
// I4880's Implement action is added.
export const says = 'I0001 opened from /ui/issues and read: title, status, milestone, objective, '
  + 'what it unblocks and what it serves';

export async function walk(w) {
  const { page, base, fail } = w;
  await page.goto(`${base}/ui/issues?milestone=implement`, { waitUntil: 'networkidle' });
  const row = page.locator('a.mj-ui-row-link[href="/ui/prs?issue=I0001#issue"]');
  if (await row.count() !== 1) fail('/ui/issues does not list I0001 once under its milestone');
  await row.click();
  await page.waitForURL(/\/ui\/prs\?issue=I0001#issue$/);
  const issue = page.locator('section#issue[aria-label="Issue I0001"]');
  await issue.waitFor();
  const read = async (selector) => (await issue.locator(selector).first().innerText()).trim();
  const title = await read('.mj-ui-detail-title');
  if (title !== 'The answer is written') fail(`the issue's title reads "${title}"`);
  const status = (await read('.mj-ui-badges')).toLowerCase();
  if (!status.startsWith('ready')) fail(`the issue's status reads "${status}", not ready`);
  if (!(await issue.locator('.mj-ui-detail-head a[href*="milestone=implement"]').count())) {
    fail('the issue does not lead to its milestone');
  }
  const objective = await read('.mj-ui-lead');
  if (!objective.includes('src/I0001/answer.txt')) fail(`the objective reads "${objective}"`);
  const fact = async (label) => {
    const dd = issue.locator('.mj-ui-fact').filter({ has: page.locator(`dt:text-is("${label}")`) })
      .locator('dd');
    if (await dd.count() !== 1) fail(`the issue has no "${label}" fact`);
    return dd;
  };
  if (!(await (await fact('Unblocks')).locator('a[href^="/ui/prs?issue=I0002"]').count())) {
    fail('the issue does not say it unblocks I0002');
  }
  const serves = (await (await fact('Serves')).innerText()).trim();
  if (serves !== 'the-answer-is-known#the-answer-holds') fail(`the issue serves "${serves}"`);
  w.state.issue = { id: 'I0001', url: page.url(), title };
  await page.screenshot({ path: `${w.shots}/10-the-issue.png`, fullPage: true });
}
