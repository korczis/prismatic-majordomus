// The paper's request-path animation (site/p5-path.js, ADR 0257): Play and Pause flip whether the
// packet is moving, the mode button switches between the direct overlay path and the longer DERP
// relay path, and Expand maximises the figure to the whole viewport and Escape restores it. The
// sketch's live state and driving API are read through the figure's own mjP5 handle. The canvas
// itself is not a control the markup declares, so no spec claims it.
const KEYS = ['data-p5-play', 'data-p5-mode', 'data-p5-expand'];

export default {
  id: 'p5-path',
  title: 'Play and Pause flip the animation, the mode button switches direct and relayed, Expand maximises and Escape restores',
  width: 1280,
  claims: (el) => KEYS.some((k) => k in el.attrs),
  async exercise({ controls, page, fail }) {
    const figures = await page.evaluate(() => [...document.querySelectorAll('figure[data-p5-figure]')].map((f, i) => {
      for (let d = f.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true;
      f.setAttribute('data-mj-p5-figure', String(i)); return i;
    }));
    for (const f of figures) {
      await page.locator(`[data-mj-p5-figure="${f}"]`).scrollIntoViewIfNeeded();
      try { await page.waitForFunction((i) => !!document.querySelector(`[data-mj-p5-figure="${i}"]`).mjP5, f, { timeout: 15000 }); }
      catch { fail(`p5 figure ${f + 1} never came up (no sketch handle on its figure after 15s)`); }
    }
    const stateOf = (i) => page.evaluate((j) => { const s = document.querySelector(`[data-mj-p5-figure="${j}"]`).mjP5.state; return { playing: s.playing, relay: s.relay }; }, i);
    let n = 0;
    for (const c of controls) {
      const fig = await c.locator.evaluate((el) => el.closest('figure[data-p5-figure]').getAttribute('data-mj-p5-figure'));
      const ready = await page.evaluate((i) => !!document.querySelector(`[data-mj-p5-figure="${i}"]`).mjP5, fig);
      if (!ready) { n++; continue; }
      if ('data-p5-play' in c.attrs) {
        const before = (await stateOf(fig)).playing;
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        if ((await stateOf(fig)).playing === before) fail('Play/Pause did not flip whether the animation is running');
        await c.locator.click();
        if ((await stateOf(fig)).playing !== before) fail('clicking Play/Pause twice did not return to the starting state');
      } else if ('data-p5-mode' in c.attrs) {
        const before = (await stateOf(fig)).relay;
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        const after = await stateOf(fig);
        if (after.relay === before) fail('the mode button did not switch between the direct and relayed path');
        const pressed = await c.locator.getAttribute('aria-pressed');
        if (pressed !== String(after.relay)) fail(`the mode button's aria-pressed (${pressed}) does not match the path it shows (relay=${after.relay})`);
        await c.locator.click();
        if ((await stateOf(fig)).relay !== before) fail('switching the mode twice did not return to the starting path');
      } else {
        const maxed = () => c.locator.evaluate((el) => { const f = el.closest('figure[data-p5-figure]'); return { pressed: el.getAttribute('aria-pressed'), fixed: f.classList.contains('fixed') }; });
        const before = await maxed();
        if (before.fixed) fail('the figure is maximised before Expand is clicked');
        await c.locator.scrollIntoViewIfNeeded(); await c.locator.click();
        const on = await maxed();
        if (on.pressed !== 'true' || !on.fixed) fail(`Expand did not maximise the figure (aria-pressed=${on.pressed}, fixed=${on.fixed})`);
        await page.keyboard.press('Escape');
        const off = await maxed();
        if (off.pressed !== 'false' || off.fixed) fail(`Escape did not restore the figure (aria-pressed=${off.pressed}, fixed=${off.fixed})`);
      }
      n++;
    }
    return n;
  },
};
