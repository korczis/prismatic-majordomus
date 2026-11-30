// Step 20 (I4880): on the issue's page step 10 left open, the reader sees what its work has
// reached and clicks Implement. The server answers a preview naming I0001 under its key, and no
// browser dialog is ever opened (the walk refuses one). A confirmation whose request the network
// loses says so and starts nothing. Then a second tab previews the same issue, and a double click
// in the first tab and a click in the second, sent together, show the same one execution, which
// the server holds queued with the reason (no worker is attached; placing it is I4881's).
export const says = 'I0001 previewed by the server, a lost request started nothing, and a double '
  + 'click plus a second tab started one queued execution that says why';

const api = async (w, path) => (await fetch(w.base + path)).json();
const runs = async (w) => api(w, '/api/v1/executions?capability=devtask.run');

// ask the server for a preview and wait for it to be shown
export async function ask(page) {
  await page.waitForSelector('#implement [data-mj-implement-ask]:not([disabled])');
  await page.click('#implement [data-mj-implement-ask]');
  await page.waitForSelector('#implement [data-mj-implement-cancel]');
}

// the execution ids the panel shows once a confirmed start was answered
export async function executions(page) {
  await page.waitForSelector('#implement [data-mj-implement-executions]');
  return page.locator('#implement [data-mj-implement-executions]')
    .getAttribute('data-mj-implement-executions');
}

export async function walk(w) {
  const { page, fail } = w;
  // the question is the server's: a browser dialog on any tab is a failure, said at the end
  const dialogs = [];
  const noDialogs = (tab) => tab.on('dialog', (d) => { dialogs.push(d.message()); d.dismiss(); });
  noDialogs(page);
  if (!page.url().includes('/ui/prs?issue=I0001')) fail(`the walk is not on I0001's page: ${page.url()}`);
  if (await page.locator('section[aria-label="Delivery of I0001"]').count() !== 1) {
    fail('the issue does not show what its work has reached');
  }
  if (await page.locator('[data-mj-implement]').count() !== 1) fail('the issue offers no one Implement');

  await ask(page);
  const admitted = await page.locator('#implement [data-mj-implement-admitted] li').allInnerTexts();
  if (admitted.length !== 1 || !admitted[0].includes('I0001') || !admitted[0].includes('implement-I0001')) {
    fail(`the preview names ${JSON.stringify(admitted)}`);
  }
  if (await page.locator('#implement [data-mj-implement-confirm]').count() !== 1) {
    fail('the preview offers no confirmation');
  }
  if ((await runs(w)).count !== 0) fail('a preview started something');

  // the network loses the confirmed request once: the panel says so and nothing starts
  let lose = true;
  await page.route('**/api/v1/devtask/start', (route) => {
    if (lose && (route.request().postData() || '').includes('confirmation')) {
      lose = false;
      return route.abort();
    }
    return route.continue();
  });
  await page.click('#implement [data-mj-implement-confirm]');
  await page.waitForSelector('#implement [role="alert"]');
  const said = await page.locator('#implement [role="alert"]').innerText();
  if (!said.startsWith('unreachable')) fail(`a lost request reads "${said}"`);
  if ((await runs(w)).count !== 0) fail('a lost request started something');

  // two tabs and a double click: one execution
  const second = await w.open();
  noDialogs(second);
  await second.goto(page.url(), { waitUntil: 'networkidle' });
  await ask(page);
  await ask(second);
  await Promise.all([
    page.dblclick('#implement [data-mj-implement-confirm]'),
    second.click('#implement [data-mj-implement-confirm]'),
  ]);
  const [first, other] = [await executions(page), await executions(second)];
  if (!first || first !== other || first.includes(' ')) fail(`the tabs show ${first} and ${other}`);
  const held = await runs(w);
  if (held.count !== 1) fail(`the server holds ${held.count} executions of devtask.run`);
  if (held.executions[0].id !== first || held.executions[0].state !== 'queued') {
    fail(`the execution is ${held.executions[0].id} ${held.executions[0].state}`);
  }
  const events = await api(w, `/api/v1/executions/events?id=${first}`);
  const why = events.events.find((e) => e.type === 'execution.diagnostic');
  if (!why || why.data.code !== 'not_placed') fail('the queued execution does not say why');
  const link = await page.locator('#implement [data-mj-implement-executions] a').getAttribute('href');
  if (!link.includes(first)) fail(`the execution is not linked: ${link}`);
  if (dialogs.length) fail(`a browser dialog asked: ${dialogs.join(' | ')}`);
  w.state.execution = first;
  await page.screenshot({ path: `${w.shots}/20-implement.png`, fullPage: true });
}
