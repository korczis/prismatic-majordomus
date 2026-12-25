// The mark a reader puts on an academy lesson: pressing it marks that lesson, the page counts it, the mark is
// still there after a reload, and pressing again takes it back. The academy and each lesson share one record, so
// a mark that did not survive the reload would be lost on the way from one to the other.
export default {
  id: 'lesson-done',
  title: 'marking a lesson done is counted, survives a reload and can be taken back',
  width: 1280,
  order: 9, // it reloads the page and leaves a record behind, so it runs after the specs that do not
  claims: (el) => 'data-lesson-done' in el.attrs,
  async exercise({ controls, page, fail }) {
    const read = (id) => page.evaluate((id) => {
      const b = [...document.querySelectorAll('[data-lesson-done]')].find((e) => e.dataset.lessonDone === id);
      const count = document.querySelector('[data-academy] [role="status"] span');
      return { pressed: b.getAttribute('aria-pressed'), text: b.innerText, count: count && count.innerText };
    }, id);
    const until = async (id, pressed) => {
      let s = await read(id);
      for (let t = 0; s.pressed !== pressed && t < 60; t++) { await page.waitForTimeout(50); s = await read(id); }
      return s;
    };
    const press = (id) => page.locator(`[data-lesson-done="${id}"]`).click();
    const ids = controls.map((c) => c.attrs['data-lesson-done']);
    await page.evaluate(() => localStorage.removeItem('mj-academy'));
    await page.reload({ waitUntil: 'load' });
    let marked = 0;
    for (const id of ids) {
      if ((await until(id, 'false')).pressed !== 'false') fail(`${id} is marked before anybody marked it`);
      await press(id);
      const s = await until(id, 'true');
      marked++;
      if (s.pressed !== 'true' || !/Done/.test(s.text)) fail(`marking ${id} leaves it reading ${JSON.stringify(s.text)}`);
      if (s.count !== null && s.count !== String(marked)) fail(`after ${marked} mark(s) the page counts ${s.count}`);
    }
    await page.reload({ waitUntil: 'load' });
    for (const id of ids) {
      if ((await until(id, 'true')).pressed !== 'true') fail(`the mark on ${id} did not survive a reload`);
      await press(id);
      if ((await until(id, 'false')).pressed !== 'false') fail(`the mark on ${id} cannot be taken back`);
    }
    return ids.length;
  },
};
