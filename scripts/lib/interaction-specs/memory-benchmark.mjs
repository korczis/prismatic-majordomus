// The memory benchmark's controls (/benchmarks/memory/, its term pages and their /cs/ copies). Every control the
// page generator writes carries data-bench="<kind>" (scripts/lib/memory-bench/), and this spec drives each kind
// the way a reader uses it, then judges what the reader would see change:
//   maximize       the chart's frame fills the viewport, the rest of the page is inert; Escape restores and
//                  gives focus back to the button
//   suite          the store's suite becomes the button's data-suite and the button reads as pressed
//   metric, versions, forest, sbudget, slice
//                  a select bound to the page's Alpine store: each other option reaches the store
//   filter-select, term-pair
//                  another option changes what its section shows
//   filter-search  a query nothing matches empties its table; clearing it restores every row
//   copy           the button says it copied, or says the copy failed
//   drawer-close   a failure row opens the drawer, the button closes it
//   accordion      the header flips aria-expanded and shows, then hides, the panel it targets
//   nav-link       the section it names scrolls into view
//   tour-start, tour, tour-close, tour-prev, tour-next
//                  the tour opens as a dialog with its step in the address, Next and Back move it, Close and
//                  Escape end it and give focus back
//   depth          html[data-depth] and ?depth= become the button's data-depth-set
//   theme          the page's theme follows the button's data-theme-set
//   sort           the column's aria-sort turns, and turns back on the second press
//   csv            the download is a CSV with a header and at least one row
//   result-row     the result's failed reads are listed: its adapter becomes the failures filter
//   show-more      the table shows more rows, and fewer again on the second press
//   term-suite     its section shows another set of rows, and the button reads as pressed
//   term-slider    moving the range changes what its section reports
// A kind this spec does not know is a finding: a control nobody decided how to test is not tested.
const SETTLE_MS = 2000;

const until = async (page, fn, arg, ms = SETTLE_MS) => {
  try {
    await page.waitForFunction(fn, arg, { timeout: ms, polling: 50 });
    return true;
  } catch (e) {
    return false;
  }
};

// What a reader of the control's section sees: its text, which every filter, selector and slider changes.
const sectionText = (loc) => loc.evaluate((el) => {
  const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
  return s.innerText;
});

const reach = (loc) => loc.evaluate((el) => {
  for (let d = el.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true;
  el.scrollIntoView({ block: 'center' });
});

const STORE_KEYS = { metric: 'metric', versions: 'versions', forest: 'forest', sbudget: 'sbudget', slice: 'slice' };

const drive = {
  async maximize({ page, c, fail }) {
    await reach(c.locator);
    await c.locator.click();
    const opened = await until(page, (n) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      const f = b && b.closest('.frame');
      return f && f.classList.contains('max') && b.getAttribute('aria-pressed') === 'true';
    }, c.n);
    if (!opened) return fail('Maximize did not maximize its chart frame');
    const inert = await page.evaluate((n) => {
      const f = document.querySelector(`[data-mj-control="${n}"]`).closest('.frame');
      return [...document.querySelectorAll('main > *')].filter((el) => !el.contains(f)).every((el) => el.inert);
    }, c.n);
    if (!inert) fail('a maximized chart leaves the rest of the page operable');
    await page.keyboard.press('Escape');
    const restored = await until(page, (n) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      return !b.closest('.frame').classList.contains('max') && document.activeElement === b;
    }, c.n);
    if (!restored) fail('Escape did not restore the chart, or did not give focus back to its Maximize button');
  },

  async suite({ page, c, fail }) {
    const want = c.attrs['data-suite'];
    if (!want) return fail('a suite button carries no data-suite');
    await reach(c.locator);
    await c.locator.click();
    const ok = await until(page, ({ n, want }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      return window.Alpine && window.Alpine.store('bench').suite === want && b.getAttribute('aria-pressed') === 'true';
    }, { n: c.n, want });
    if (!ok) fail(`the suite button did not select ${want}`);
  },

  async store({ page, c, fail, kind }) {
    const key = STORE_KEYS[kind];
    await reach(c.locator);
    const options = await c.locator.evaluate((s) => [...s.options].map((o) => o.value));
    const before = await c.locator.inputValue();
    for (const v of options.filter((o) => o !== before)) {
      await c.locator.selectOption(v);
      const ok = await until(page, ({ key, v }) => window.Alpine && String(window.Alpine.store('bench')[key]) === v, { key, v });
      if (!ok) { fail(`choosing ${v} did not reach the page's ${key}`); break; }
    }
    if (options.length > 1) await c.locator.selectOption(before);
  },

  async choose({ page, c, fail }) {
    await reach(c.locator);
    const options = await c.locator.evaluate((s) => [...s.options].map((o) => o.value));
    if (options.length < 2) return;     // one option leaves nothing to choose; the probe still sees it load clean
    const before = await c.locator.inputValue();
    const seen = await sectionText(c.locator);
    const other = options.find((o) => o !== before);
    await c.locator.selectOption(other);
    const changed = await until(page, ({ n, seen }) => {
      const el = document.querySelector(`[data-mj-control="${n}"]`);
      const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
      return s.innerText !== seen;
    }, { n: c.n, seen });
    if (!changed) fail(`choosing "${other}" changed nothing its section shows`);
    await c.locator.selectOption(before);
  },

  async search({ page, c, fail }) {
    await reach(c.locator);
    const rows = () => c.locator.evaluate((el) => {
      const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null && !r.hasAttribute('data-empty')).length;
    });
    const all = await rows();
    if (!all) return fail('the search box has no rows to filter');
    await c.locator.fill('zz-no-row-matches-this-zz');
    const emptied = await until(page, (n) => {
      const el = document.querySelector(`[data-mj-control="${n}"]`);
      const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null && !r.hasAttribute('data-empty')
        && !/no |nothing|žádn/i.test(r.innerText)).length === 0;
    }, c.n);
    if (!emptied) fail('a query nothing matches left rows in the table');
    await c.locator.fill('');
    const back = await until(page, ({ n, all }) => {
      const el = document.querySelector(`[data-mj-control="${n}"]`);
      const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null && !r.hasAttribute('data-empty')).length === all;
    }, { n: c.n, all });
    if (!back) fail(`clearing the search did not restore the ${all} row(s)`);
  },

  // a row of an older version is hidden until the reader asks for every version, as the reader would
  async 'result-row'({ page, c, fail }) {
    const versions = page.locator('#versions');
    const scope = await versions.inputValue();
    if (!await c.locator.isVisible()) await versions.selectOption('all');
    if (!await until(page, (n) => document.querySelector(`[data-mj-control="${n}"]`).offsetParent !== null, c.n)) {
      return fail('a result row is hidden and choosing every version does not show it');
    }
    const want = await c.locator.evaluate((b) => b.closest('tr').dataset.adapter);
    await reach(c.locator);
    await c.locator.focus();
    await page.keyboard.press('Enter');
    if (!await until(page, (a) => document.getElementById('f-adapter').value === a, want, 5000)) {
      fail(`the row of ${want} did not list its failed reads`);
    }
    await versions.selectOption(scope);
  },

  async copy({ page, c, fail }) {
    await reach(c.locator);
    const label = (await c.locator.innerText()).trim();
    await c.locator.click();
    const said = await until(page, ({ n, label }) => document.querySelector(`[data-mj-control="${n}"]`).innerText.trim() !== label,
      { n: c.n, label });
    if (!said) fail('pressing Copy said neither that it copied nor that it failed');
  },

  async 'drawer-close'({ page, c, fail }) {
    const shown = () => c.locator.evaluate((b) => {
      const d = b.closest('#drawer, [role="dialog"], aside');
      if (!d) return null;
      const r = d.getBoundingClientRect();
      return !d.hidden && !d.classList.contains('translate-x-full') && r.right > 0 && r.left < innerWidth && r.width > 0;
    });
    if (await shown() === null) return fail('a drawer close button is not inside a drawer');
    if (!await shown()) {
      const row = page.locator('#f-rows tr').first();
      if (!await row.count()) return fail('there is no failure row to open the drawer with');
      await row.scrollIntoViewIfNeeded();
      await row.click();
      if (!await until(page, (n) => {
        const d = document.querySelector(`[data-mj-control="${n}"]`).closest('#drawer, [role="dialog"], aside');
        return !d.classList.contains('translate-x-full') && !d.hidden;
      }, c.n)) return fail('a failure row did not open the drawer');
    }
    await c.locator.click();
    if (!await until(page, (n) => {
      const d = document.querySelector(`[data-mj-control="${n}"]`).closest('#drawer, [role="dialog"], aside');
      const r = d.getBoundingClientRect();
      return d.hidden || d.classList.contains('translate-x-full') || r.left >= innerWidth || r.width === 0;
    }, c.n)) fail('the drawer stayed open after Close');
  },

  async accordion({ page, c, fail }) {
    const target = c.attrs['data-accordion-target'];
    if (!target) return fail('an accordion header names no data-accordion-target');
    await reach(c.locator);
    const state = () => c.locator.evaluate((b, t) => {
      const p = document.querySelector(t);
      return { expanded: b.getAttribute('aria-expanded') === 'true', visible: !!p && !p.classList.contains('hidden') && !p.hidden };
    }, target);
    const before = await state();
    for (const want of [!before.expanded, before.expanded]) {
      await c.locator.click();
      const ok = await until(page, ({ n, t, want }) => {
        const b = document.querySelector(`[data-mj-control="${n}"]`);
        const p = document.querySelector(t);
        const visible = !!p && !p.classList.contains('hidden') && !p.hidden;
        return (b.getAttribute('aria-expanded') === 'true') === want && visible === want;
      }, { n: c.n, t: target, want });
      if (!ok) return fail(`the accordion header did not ${want ? 'open' : 'close'} ${target}`);
    }
  },

  async 'nav-link'({ page, c, fail }) {
    const id = (c.attrs.href || '').replace(/^#/, '');
    if (!id) return fail('a section link names no section');
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    await c.locator.click();
    const inView = await until(page, (id) => {
      const t = document.getElementById(id);
      if (!t) return false;
      const r = t.getBoundingClientRect();
      return r.top < innerHeight && r.bottom > 0;
    }, id, 4000);
    if (!inView) fail(`the link did not bring #${id} into view`);
  },

  async depth({ page, c, fail }) {
    const want = c.attrs['data-depth-set'];
    if (!want) return fail('a depth button names no data-depth-set');
    await reach(c.locator);
    await c.locator.click();
    const ok = await until(page, (want) => document.documentElement.getAttribute('data-depth') === want
      && new URLSearchParams(location.search).get('depth') === want, want);
    if (!ok) fail(`choosing ${want} did not set html[data-depth] and ?depth=`);
  },

  async theme({ page, c, fail }) {
    const want = c.attrs['data-theme-set'];
    if (!want) return fail('a theme button names no data-theme-set');
    await reach(c.locator);
    await c.locator.click();
    const ok = await until(page, ({ n, want }) => {
      const h = document.documentElement;
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      return h.getAttribute('data-theme') === want || b.getAttribute('aria-pressed') === 'true';
    }, { n: c.n, want });
    if (!ok) fail(`choosing the ${want} theme changed nothing`);
  },

  async sort({ page, c, fail }) {
    await reach(c.locator);
    const read = () => c.locator.evaluate((b) => (b.closest('th') || b).getAttribute('aria-sort') || 'none');
    const before = await read();
    await c.locator.click();
    const first = await until(page, ({ n, before }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      return ((b.closest('th') || b).getAttribute('aria-sort') || 'none') !== before;
    }, { n: c.n, before });
    if (!first) return fail('sorting by the column did not change its aria-sort');
    const once = await read();
    await c.locator.click();
    const second = await until(page, ({ n, once }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      return ((b.closest('th') || b).getAttribute('aria-sort') || 'none') !== once;
    }, { n: c.n, once });
    if (!second) fail(`a second press left the column ${once}`);
  },

  async csv({ page, c, fail }) {
    await reach(c.locator);
    // the download is built in the page: catch the blob it hands the browser and read it, instead of
    // depending on the browser context accepting downloads
    await page.evaluate(() => {
      window.__mjBlobs = [];
      if (!window.__mjBlobHooked) {
        const make = URL.createObjectURL.bind(URL);
        URL.createObjectURL = (b) => { window.__mjBlobs.push(b); return make(b); };
        window.__mjBlobHooked = true;
      }
    });
    const href = c.attrs.href || '';
    let text = null;
    if (href && !href.startsWith('#') && !href.startsWith('blob:') && !href.startsWith('javascript:')) {
      text = await page.evaluate(async (h) => { const r = await fetch(h); return r.ok ? r.text() : null; }, href);
    } else {
      await c.locator.click();
      await until(page, () => window.__mjBlobs.length > 0);
      text = await page.evaluate(async () => (window.__mjBlobs.length ? window.__mjBlobs[window.__mjBlobs.length - 1].text() : null));
    }
    if (text === null) return fail('the CSV download produced nothing');
    const lines = text.trim().split(/\r?\n/);
    if (lines.length < 2 || !lines[0].includes(',')) fail(`the CSV download is not a table with a header and a row (${lines.length} line(s))`);
  },

  async 'show-more'({ page, c, fail }) {
    await reach(c.locator);
    const count = () => c.locator.evaluate((b) => {
      const s = b.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null).length;
    });
    const before = await count();
    await c.locator.click();
    const more = await until(page, ({ n, before }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      const s = b.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null).length !== before;
    }, { n: c.n, before });
    if (!more) return fail(`Show more left the table at ${before} row(s)`);
    await c.locator.click();
    const back = await until(page, ({ n, before }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      const s = b.closest('section, .frame, [data-bench-scope]') || document.body;
      return [...s.querySelectorAll('tbody tr')].filter((r) => r.offsetParent !== null).length === before;
    }, { n: c.n, before });
    if (!back) fail(`a second press did not return the table to ${before} row(s)`);
  },

  async 'term-suite'({ page, c, fail }) {
    await reach(c.locator);
    if (await c.locator.getAttribute('aria-pressed') === 'true') {
      // already the chosen suite: choose another first, so this press has something to change
      const other = page.locator('[data-bench="term-suite"]:not([aria-pressed="true"])').first();
      if (await other.count()) await other.click();
    }
    const seen = await sectionText(c.locator);
    await c.locator.click();
    const ok = await until(page, ({ n, seen }) => {
      const b = document.querySelector(`[data-mj-control="${n}"]`);
      const s = b.closest('section, .frame, [data-bench-scope]') || document.body;
      return b.getAttribute('aria-pressed') === 'true' && s.innerText !== seen;
    }, { n: c.n, seen });
    if (!ok) fail('choosing the suite did not mark it and change the rows its section shows');
  },

  async 'term-slider'({ page, c, fail }) {
    await reach(c.locator);
    const [min, max, value] = await c.locator.evaluate((r) => [r.min || '0', r.max || '100', r.value]);
    const seen = await sectionText(c.locator);
    const to = value === max ? min : max;
    await c.locator.fill(to);
    const ok = await until(page, ({ n, seen }) => {
      const el = document.querySelector(`[data-mj-control="${n}"]`);
      const s = el.closest('section, .frame, [data-bench-scope]') || document.body;
      return s.innerText !== seen;
    }, { n: c.n, seen });
    if (!ok) fail(`moving the range to ${to} changed nothing its section reports`);
    await c.locator.fill(value);
  },
};
drive['filter-select'] = drive.choose;
drive['term-pair'] = drive.choose;
drive['filter-search'] = drive.search;
for (const k of Object.keys(STORE_KEYS)) drive[k] = (ctx) => drive.store({ ...ctx, kind: k });

// The tour is one walk: its start button opens it, its listener (the component that hears the start) is
// what opened, and its Back, Next and Close buttons exist only while it is open, inside an x-if template.
async function tour({ page, starts, listeners, fail }) {
  const dialog = '[role="dialog"][aria-labelledby="tour-title"]';
  const step = () => page.evaluate(() => new URLSearchParams(location.search).get('tour'));
  let inner = 0;
  for (const s of starts) {
    await reach(s.locator);
    await s.locator.click();
    if (!await until(page, (d) => !!document.querySelector(d), dialog)) { fail('Take the tour did not open the tour'); continue; }
    if (await step() !== '1') fail(`the tour opened at step ${await step()} in the address, not 1`);
    const next = page.locator(`${dialog} [data-bench="tour-next"]`);
    const prev = page.locator(`${dialog} [data-bench="tour-prev"]`);
    const close = page.locator(`${dialog} [data-bench="tour-close"]`);
    if (!await next.count() || !await prev.count() || !await close.count()) fail('the open tour lacks its Back, Next or Close button');
    else {
      await next.click();
      if (!await until(page, () => new URLSearchParams(location.search).get('tour') === '2')) fail('Next did not move the tour to step 2');
      await prev.click();
      if (!await until(page, () => new URLSearchParams(location.search).get('tour') === '1')) fail('Back did not return the tour to step 1');
      await close.click();
      if (!await until(page, (d) => !document.querySelector(d) && new URLSearchParams(location.search).get('tour') === null, dialog)) {
        fail('Close did not end the tour and take its step out of the address');
      }
      inner += 3;
    }
    if (!await until(page, (n) => document.activeElement === document.querySelector(`[data-mj-control="${n}"]`), s.n)) {
      fail('the closed tour did not give focus back to its button');
    }
    // and Escape ends it too
    await s.locator.click();
    await until(page, (d) => !!document.querySelector(d), dialog);
    await page.keyboard.press('Escape');
    if (!await until(page, (d) => !document.querySelector(d), dialog)) fail('Escape did not close the tour');
  }
  return starts.length + Math.min(listeners.length, starts.length) + inner;
}

export default {
  id: 'memory-benchmark',
  title: 'every control of the memory benchmark does what a reader asks of it',
  width: 1280,
  order: 9,                  // it scrolls, maximizes, filters and walks the tour, so it runs after the others
  claims: (el) => 'data-bench' in el.attrs,
  async exercise({ controls, page, fail, conditional }) {
    let n = 0;
    const kind = (c) => c.attrs['data-bench'];
    const starts = controls.filter((c) => kind(c) === 'tour-start');
    const listeners = controls.filter((c) => kind(c) === 'tour');
    const walked = starts.length ? await tour({ page, starts, listeners, fail }) : 0;
    n += walked;
    const tourInner = Math.max(0, walked - starts.length - Math.min(listeners.length, starts.length));
    // the tour's inner buttons are the spec's conditional controls: counted when the walk drove them
    if (tourInner !== conditional && conditional) fail(`the tour drove ${tourInner} of its ${conditional} conditional control(s)`);
    if (listeners.length > starts.length) { fail('a tour component has no button that starts it'); n += listeners.length - starts.length; }
    for (const c of controls) {
      const k = kind(c);
      if (k === 'tour-start' || k === 'tour') continue;
      if (k === 'tour-next' || k === 'tour-prev' || k === 'tour-close') { fail(`a tour ${k.slice(5)} button is live while the tour is closed`); n++; continue; }
      const run = drive[k];
      if (!run) { fail(`no behaviour is decided for data-bench="${k}"`); n++; continue; }
      await run({ page, c, fail });
      n++;
    }
    return n;
  },
};
