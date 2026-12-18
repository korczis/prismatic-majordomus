// /ui/widgets of a real server in a real browser: node server.mjs <url> <share directory>.
// Every widget is drawn and live, one is added while the server runs, and an action that the
// server refuses is shown as refused.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { launch } from '../../scripts/lib/browser.mjs';

const [, , base, share] = process.argv;
let failed = 0;
const check = (name, ok, more = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${ok ? '' : more}`);
  if (!ok) failed += 1;
};
const settled = (p) => p.then(() => true, () => false);
const browser = await launch();
if (!browser) { console.log('NOBROWSER'); process.exit(0); }
const listed = async () => (await fetch(`${base}/api/v1/widgets`)).json();

const shipped = await listed();
check('no declaration is broken', shipped.problems.length === 0, shipped.problems.join('; '));
for (const [size, width] of [['desktop', 1280], ['phone', 390]]) {
  const page = await (await browser.newContext({ viewport: { width, height: 850 } })).newPage();
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto(`${base}/ui/widgets`);
  const live = page.locator('mj-widget[data-state="live"]');
  check(`${size}: every widget is live`, await settled(page.waitForFunction(
    (n) => document.querySelectorAll('mj-widget[data-state="live"]').length === n,
    shipped.widgets.length, { timeout: 60000 })), `${await live.count()} of ${shipped.widgets.length}`);
  check(`${size}: no sideways scroll`, await page.evaluate(
    () => document.documentElement.scrollWidth <= window.innerWidth + 1));
  check(`${size}: no error`, errors.length === 0, errors.slice(0, 3).join(' | '));
}

writeFileSync(join(share, 'widgets/case.added.yaml'), `schema: majordomus-widget/v1
id: case.added
title: Added while running
description: A widget of the case.
icon: list
subject: Thing
sources:
  - name: health
    capability: repository.info
actions:
  - id: observe
    title: Record it
    capability: mesh.record.write
    input:
      kind: observation
      task: "{subject}"
      scope: [".ai/{subject}.yaml"]
    fields:
      - name: title
        label: What?
        max_length: 50
    identity: session
`);
writeFileSync(join(share, 'widgets/case.added.rhai'),
  `fn project(data, subject) {
    let shown = if subject == "" { "one" } else { subject };
    #{ headline: "It is here <b>now</b>", state: "ok", subject: shown,
       facts: [#{ label: "Shown", value: \`thing \${shown}\` }],
       choices: [#{ id: "one", title: "One" }, #{ id: "two", title: "Two" }] }
}
`);
check('two files are a widget, with no rebuild and no restart',
  (await listed()).widgets.some((w) => w.id === 'case.added'));
const page = await (await browser.newContext()).newPage();
const answer = await page.goto(`${base}/ui/widgets/case.added`);
check('it has a page of its own', answer.status() === 200, answer.status());
check('its text is text', await page.locator('mj-widget b').count() === 0
  && await page.getByText('It is here <b>now</b>').count() === 1);
await page.locator('mj-widget[data-state="live"]').waitFor({ timeout: 60000 });
await page.locator('input[name="title"]').fill('kept');
await page.locator('form button').click();
check('a refused action says why and keeps the text',
  await settled(page.getByText(/^Not done: ./).waitFor({ timeout: 20000 }))
  && await page.locator('input[name="title"]').inputValue() === 'kept',
  await page.locator('[data-said]').textContent());
await page.locator('select[data-subjects]').selectOption('two');
check('what is chosen is shown', await settled(page.getByText('thing two').waitFor({ timeout: 20000 })));
check('and the address names it', new URL(page.url()).searchParams.get('subject') === 'two', page.url());
const fixed = JSON.parse(await page.locator('form[data-call]').getAttribute('data-call')).input;
check('an action is about what is shown', fixed.task === 'two' && fixed.scope[0] === '.ai/two.yaml',
  JSON.stringify(fixed));
await page.reload();
await page.locator('mj-widget[data-state="live"]').waitFor({ timeout: 60000 });
check('a reload shows it again', await page.getByText('thing two').count() === 1
  && await page.locator('select[data-subjects]').inputValue() === 'two');
const gallery = await (await browser.newContext()).newPage();
await gallery.goto(`${base}/ui/widgets`);
const card = gallery.locator('mj-widget[data-widget="case.added"]');
// the gallery shows a remembered list, which takes in a new widget within a minute or so
const shownThere = async () => {
  for (let i = 0; i < 50 && await card.count() === 0; i += 1) {
    await gallery.waitForTimeout(2000);
    await gallery.reload();
  }
  return card.count();
};
check('the gallery takes the new widget in', await shownThere() === 1);
await card.locator('select[data-subjects]').waitFor({ timeout: 60000 });
await gallery.locator('mj-widget[data-widget="case.added"][data-state="live"]').waitFor({ timeout: 60000 });
await card.locator('select[data-subjects]').selectOption('two');
await settled(card.getByText('thing two').waitFor({ timeout: 20000 }));
check('a choice in the gallery leaves its address alone', new URL(gallery.url()).search === '', gallery.url());
check('an unknown widget is 404', (await fetch(`${base}/ui/widgets/none`)).status === 404);
await browser.close();
console.log(failed ? `FAILED ${failed}` : 'ALL PASSED');
process.exit(failed ? 1 : 0);
