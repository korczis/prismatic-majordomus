// The recorded handover panel on the use case's page (#handover, I5085), in every language the site is
// built in. Its step switches are the controls that carry data-handover-step (else the tabs of #handover);
// each switch's content is the element its aria-controls names (else the switch itself). Each step groups
// runs of the scenario, as site/data/generated/handover-panel.json declares them. What a reader is
// promised, asked of the rendered production page and never of a component:
//   - the panel holds exactly the panel's steps, each with an accessible name, reached by Tab (or the
//     arrow keys of a roving tab strip) with a visible focus, and selected by Enter and by Space, its
//     content then showing the exit code of every run it groups: the code handover-panel.json and
//     catalogue.json's recorded evidence both give for that run (no number is typed here);
//   - without JavaScript every step, its exit codes and a full-output link per run are on the page;
//   - at 390 px and at 1280 px nothing overflows the page sideways;
//   - from the homepage of the same language one press of the primary call to action lands on #handover.
// Console errors and foreign requests are scripts/interaction-probe's own findings for every page.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const USE_CASE = 'carry-a-blocker-across-a-handover';
const PRIMARY = { en: 'See the handover', cs: 'Ukázat předání práce' };

const readJson = (rel) => {
  try { return JSON.parse(readFileSync(join(process.env.MJ_PROBE_ROOT || '.', rel), 'utf8')); } catch { return null; }
};

// what the data says: per step, the runs it groups, each with the exit the panel declares and the one
// the recorded evidence holds for the same id
export function expectedSteps() {
  const panel = readJson('site/data/generated/handover-panel.json');
  const cat = readJson('site/data/generated/catalogue.json');
  const uc = (cat?.use_cases || []).find((u) => u.id === USE_CASE);
  const evidence = new Map((uc?.evidence?.steps || []).map((s) => [s.id, s.exit]));
  const steps = (panel?.steps || []).map((s) => (s.runs || []).map((r) => ({
    id: r.id, exit: r.exit, recorded: evidence.get(r.id), anchor: r.anchor || `step-${r.id}`,
  })));
  return { panel: !!panel, steps };
}

// read inside the page: the panel's switches, their names and selection, and what each one's content shows
function readPanel() {
  const root = document.getElementById('handover');
  if (!root) return null;
  const visible = (el) => !!el && getComputedStyle(el).display !== 'none' && getComputedStyle(el).visibility !== 'hidden' && el.getClientRects().length > 0;
  const name = (el) => {
    const by = el.getAttribute('aria-labelledby');
    if (by) return by.split(/\s+/).map((i) => document.getElementById(i)?.textContent || '').join(' ').replace(/\s+/g, ' ').trim();
    return (el.getAttribute('aria-label') || el.textContent || '').replace(/\s+/g, ' ').trim();
  };
  let switches = [...root.querySelectorAll('[data-handover-step]')];
  if (!switches.length) switches = [...root.querySelectorAll('[role="tab"]')];
  const contents = switches.length
    ? switches.map((el) => (el.getAttribute('aria-controls') && document.getElementById(el.getAttribute('aria-controls'))) || el)
    : [...root.querySelectorAll('[role="tabpanel"]')];
  return contents.map((content, i) => {
    const el = switches[i] || null;
    const marked = [...content.querySelectorAll('[data-exit]')];
    const exits = marked.length
      ? marked.map((e) => { const m = (e.textContent || '').match(/(\d+)/); return m ? Number(m[1]) : null; })
      : [...(content.textContent || '').matchAll(/\bexit\s+(\d+)\b/g)].map((m) => Number(m[1]));
    return {
      name: el ? name(el) : '',
      selected: !!el && (['aria-selected', 'aria-pressed', 'aria-expanded'].some((a) => el.getAttribute(a) === 'true') || el.hasAttribute('aria-current')),
      roving: !!el && el.getAttribute('tabindex') === '-1',
      shown: visible(content),
      exitsShown: marked.length ? marked.every(visible) : visible(content),
      exits,
      outputs: [...content.querySelectorAll('a[href*="#"]')].map((a) => ({ hash: a.getAttribute('href').split('#')[1], shown: visible(a) })),
    };
  });
}

const overflow = (page) => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

export async function exerciseStory({ controls, page, route, origin, fail }) {
  const lang = route.startsWith('/cs/') ? 'cs' : 'en';
  const want = expectedSteps();
  if (!want.panel) fail('site/data/generated/handover-panel.json is missing: the panel shows data nobody generated');
  if (want.steps.length !== 3) fail(`handover-panel.json declares ${want.steps.length} step(s), not the three the panel shows`);
  for (const runs of want.steps) for (const r of runs) {
    if (r.exit !== r.recorded) fail(`handover-panel.json says run ${r.id} exited ${r.exit}, the recorded evidence says ${r.recorded}`);
  }
  let state = await page.evaluate(readPanel);
  if (!state) fail(`${route} has no #handover`);
  else {
    if (state.length !== want.steps.length) fail(`#handover shows ${state.length} step(s), handover-panel.json declares ${want.steps.length}`);
    for (const [i, s] of state.entries()) if (!s.name) fail(`step ${i + 1} has no accessible name`);

    // the keyboard: the first switch reached by Tab, every next one by Tab or (a roving tab strip) an
    // arrow key, each selected by Enter or Space, its focus visible and its content showing the exits
    const switches = page.locator('#handover [data-handover-step]');
    const tabs = (await switches.count()) ? switches : page.locator('#handover [role="tab"]');
    const count = await tabs.count();
    if (count) {
      await tabs.first().focus();
      await page.keyboard.press('Shift+Tab');
      await page.keyboard.press('Tab');
    }
    for (let i = 0; i < count; i++) {
      const runs = want.steps[i] || [];
      if (i > 0) await page.keyboard.press(state[i - 1]?.roving || state[i]?.roving ? 'ArrowRight' : 'Tab');
      const focus = await page.evaluate((i) => {
        let all = document.querySelectorAll('#handover [data-handover-step]');
        if (!all.length) all = document.querySelectorAll('#handover [role="tab"]');
        const el = all[i];
        const cs = getComputedStyle(el);
        const ring = (cs.outlineStyle !== 'none' && parseFloat(cs.outlineWidth) > 0) || (cs.boxShadow && cs.boxShadow !== 'none');
        return { on: document.activeElement === el, visible: el.matches(':focus-visible') && !!ring };
      }, i);
      if (!focus.on) { fail(`the keyboard does not reach step ${i + 1}`); continue; }
      if (!focus.visible) fail(`step ${i + 1} takes the focus without showing it`);
      const key = i % 2 ? 'Space' : 'Enter';
      await page.keyboard.press(key);
      let now = await page.evaluate(readPanel);
      for (let t = 0; t < 40 && !(now[i]?.selected && now[i]?.shown); t++) { await page.waitForTimeout(50); now = await page.evaluate(readPanel); }
      if (!now[i]?.selected) fail(`${key} on step ${i + 1} does not select it`);
      if (!now[i]?.shown || !now[i]?.exitsShown) fail(`${key} on step ${i + 1} does not show its content and exit codes`);
      const exits = runs.map((r) => r.exit), recorded = runs.map((r) => r.recorded);
      if (!same(now[i]?.exits, exits) || !same(now[i]?.exits, recorded)) fail(`step ${i + 1} shows exit code(s) [${now[i]?.exits}]; handover-panel.json says [${exits}], the recorded evidence [${recorded}]`);
      state = now;
    }
  }

  // no sideways scroll at the phone width this spec runs at, nor on a desktop
  const width = page.viewportSize().width;
  const narrow = await overflow(page);
  if (narrow > 1) fail(`at ${width} px the page overflows sideways by ${narrow} px`);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.waitForTimeout(100);
  const wide = await overflow(page);
  if (wide > 1) fail(`at 1280 px the page overflows sideways by ${wide} px`);
  await page.setViewportSize({ width, height: 900 });

  // without JavaScript: every step, its exit codes and a full-output link per run are on the page
  const browser = page.context().browser();
  if (browser) {
    const { serveSite } = await import(join(process.env.MJ_PROBE_LIB || join(process.cwd(), 'scripts/lib'), 'browser.mjs'));
    const plain = await browser.newContext({ javaScriptEnabled: false, viewport: { width, height: 900 } });
    try {
      if (process.env.MJ_PROBE_LIVE !== '1') await serveSite(plain, join(process.env.MJ_PROBE_ROOT || '.', 'site/public'), origin, () => {});
      const p2 = await plain.newPage();
      await p2.goto(origin + route, { waitUntil: 'load', timeout: 30000 });
      const raw = await p2.evaluate(readPanel);
      if (!raw) fail('without JavaScript the page has no #handover');
      else {
        if (raw.length !== want.steps.length) fail(`without JavaScript #handover shows ${raw.length} step(s), not ${want.steps.length}`);
        for (const [k, r] of raw.entries()) {
          const runs = want.steps[k] || [];
          if (!r.shown || !r.exitsShown) fail(`without JavaScript step ${k + 1} and its exit codes are not shown`);
          if (!same(r.exits, runs.map((x) => x.exit))) fail(`without JavaScript step ${k + 1} shows exit code(s) [${r.exits}], handover-panel.json says [${runs.map((x) => x.exit)}]`);
          for (const x of runs) {
            const link = r.outputs.find((o) => o.hash === x.anchor);
            if (!link || !link.shown) fail(`without JavaScript step ${k + 1} shows no full-output link for run ${x.id} (#${x.anchor})`);
          }
        }
      }
    } finally { await plain.close().catch(() => {}); }
  }

  // one action from the homepage of the same language: its primary call to action lands on #handover
  const home = lang === 'cs' ? '/cs/' : '/';
  await page.goto(origin + home, { waitUntil: 'load', timeout: 30000 });
  const cta = page.locator('#hero').getByRole('link', { name: PRIMARY[lang], exact: true }).first();
  if (!(await cta.count())) fail(`${home} has no link named ${JSON.stringify(PRIMARY[lang])} in its hero`);
  else {
    await Promise.all([page.waitForURL(/#handover$/, { timeout: 10000 }).catch(() => {}), cta.click()]);
    const at = new URL(page.url());
    const target = `${lang === 'cs' ? '/cs' : ''}/use-cases/${USE_CASE}/`;
    if (at.pathname !== target || at.hash !== '#handover') fail(`the primary call to action on ${home} lands on ${at.pathname}${at.hash}, not ${target}#handover`);
    else {
      const inView = await page.evaluate(() => { const r = document.getElementById('handover')?.getBoundingClientRect(); return !!r && r.top < window.innerHeight && r.bottom > 0; });
      if (!inView) fail(`the primary call to action on ${home} lands on the page with #handover out of view`);
    }
  }
  return controls.length;
}

export default {
  id: 'handover-panel',
  title: 'the recorded handover: three steps by keyboard and without JavaScript, each showing its recorded exit codes, one press from the homepage',
  width: 390,
  order: 10,                 // it leaves the page for the homepage, so it runs after every other spec
  claims: (el) => 'data-handover-step' in el.attrs,
  exercise: exerciseStory,
};
