// The terminal replay (/terminal/, site/templates/terminal.html, wired by site/terminal.mjs): a
// tab selects its screen alone, a size preset draws that many rows, a colour depth is checked
// alone, play and pause flip their state, the slider moves the minute, the full-window button
// fills the viewport and Escape leaves it, and the focused screen answers a zoom key. The whole
// behaviour, at two widths and with coverage, is scripts/lib/terminal/page.e2e.mjs; this spec
// is what the site-wide probe holds every instance of these controls to.
const MARKS = ['data-term-view', 'data-term-size', 'data-term-depth', 'data-term-play', 'data-term-full', 'data-term-step', 'data-term-screen'];

export default {
  id: 'terminal-replay',
  title: 'the terminal replay: tabs, sizes, depths, play, the slider, the full window and the keys',
  width: 1280,
  claims: (el) => MARKS.some((m) => m in el.attrs),
  async exercise({ controls, page, fail }) {
    await page.waitForFunction(() => document.querySelector('[data-term-screen]')?.textContent.length > 0, null, { timeout: 30000 })
      .catch(() => fail('the replay drew no frame'));
    const state = () => page.evaluate(() => ({
      rows: document.querySelector('[data-term-screen]').textContent.split('\n').length,
      step: document.querySelector('[data-term-step]').value,
      playing: document.querySelector('[data-term-play]').getAttribute('aria-pressed'),
      full: document.querySelector('[data-term-root]').hasAttribute('data-term-maximized'),
    }));
    let n = 0;
    for (const c of controls) {
      const el = page.locator(`[data-mj-control="${c.n}"]`);
      const a = c.attrs;
      if ('data-term-view' in a || 'data-term-depth' in a || 'data-term-size' in a) {
        const [attr, aria] = 'data-term-view' in a ? ['data-term-view', 'aria-selected'] : ['data-term-depth' in a ? 'data-term-depth' : 'data-term-size', 'aria-checked'];
        await el.click();
        const on = await el.getAttribute(aria);
        const others = await page.locator(`[${attr}][${aria}="true"]`).count();
        if (on !== 'true' || others !== 1) fail(`pressing ${attr}="${a[attr]}" does not select it alone`);
        if ('data-term-size' in a) {
          const rows = Number(a['data-term-size'].split('x')[1]);
          if ((await state()).rows !== rows) fail(`size ${a['data-term-size']} does not draw ${rows} rows`);
        }
      } else if ('data-term-play' in a) {
        await el.click();
        const on = (await state()).playing;
        await el.click();
        if (on !== 'true' || (await state()).playing !== 'false') fail('play and pause do not flip');
      } else if ('data-term-step' in a) {
        await el.fill('1');
        if ((await state()).step !== '1') fail('the slider does not move the minute');
      } else if ('data-term-full' in a) {
        await el.click();
        const on = (await state()).full;
        await page.keyboard.press('Escape');
        if (!on || (await state()).full) fail('the full window does not open, or Escape does not leave it');
      } else if ('data-term-screen' in a) {
        await el.focus();
        await page.keyboard.press('1');
        const view = await page.locator('[data-term-view][aria-selected="true"]').getAttribute('data-term-view');
        await page.keyboard.press('Escape');
        if (view !== '1') fail('the focused screen does not answer zoom key 1');
      }
      n++;
    }
    return n;
  },
};
