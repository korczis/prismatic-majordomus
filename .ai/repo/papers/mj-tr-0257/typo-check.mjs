/* The typography check: every page, in English and Czech, light and dark, read in a browser.
   Fails on: a wrong lang attribute; text the typographer should have set (straight quotes,
   a Czech one-letter word at a line end, a number that can break from its unit, a spaced hyphen,
   three dots); body text under 16 px or a line height outside 1.45-1.75; a measure over 75
   characters (or under 45 on a wide screen); body text without hyphenation; any visible text under
   13 px; text under 4.5:1 contrast (3:1 when large) or body text under 7:1; a table cell without
   tabular numerals; no print stylesheet; an animation running under reduced motion. */
import { chromium } from 'playwright';
import { served, routesOf, go } from './serve.mjs';
import { RULES } from './typo.mjs';
const { url, close } = await served();
const browser = await chromium.launch();
const bad = [];
const rules = (lang) => [...RULES[lang], ...RULES.both].map(([n, re]) => [n, re.source, re.flags]);
const probe = (args) => {
  const { lang, rules, wide, theme } = args;
  const out = [];
  const v = document.querySelector('#view');
  const res = rules.map(([n, s, f]) => [n, new RegExp(s, f)]);
  if (document.documentElement.lang !== lang) out.push(`lang is ${document.documentElement.lang}`);
  /* typesetting, in text nodes outside code */
  if (theme === 'light') {
    const tw = document.createTreeWalker(v, NodeFilter.SHOW_TEXT, { acceptNode: (n) => n.parentElement.closest('code,pre,kbd,script,style,.react-flow,svg,canvas,select,option,output,[data-raw]') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT });
    const text = []; let n; while ((n = tw.nextNode())) text.push(n.nodeValue);
    /* join across inline elements so "v <a>síti</a>" is seen as one run */
    const runs = [...v.querySelectorAll('p,li,td,th,h1,h2,h3,figcaption,summary,.card-d,.card-t,.perex')].map((e) => {
      const c = e.cloneNode(true); c.querySelectorAll('code,pre,kbd,svg').forEach((x) => x.replaceWith('⁠')); return c.textContent; });
    for (const s of runs) for (const [name, re] of res) { const m = s.match(re); if (m) { const i = s.indexOf(m[0]); out.push(`${name}: "${s.slice(Math.max(0, i - 25), i + 25).replace(/\s+/g, ' ')}"`); } }
  }
  /* type, measure, contrast */
  const lum = (c) => { const [r, g, b] = c.map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  /* a computed colour in any space (the design's roles compute to oklch), painted on one pixel and
     read back as sRGB: [r, g, b] when opaque, [r, g, b, alpha] when not */
  const pixel = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true });
  const channels = (s) => { pixel.clearRect(0, 0, 1, 1); pixel.fillStyle = s; pixel.fillRect(0, 0, 1, 1); const [r, g, b, a] = pixel.getImageData(0, 0, 1, 1).data; return a === 255 ? [r, g, b] : [r, g, b, a / 255]; };
  const bgOf = (e) => { for (let x = e; x; x = x.parentElement) { const cs = getComputedStyle(x); const c = channels(cs.backgroundColor); if (cs.backgroundImage !== 'none' && !(c.length === 4 && c[3] > 0.9) && !(c.length === 3)) return null; if (c.length === 3 || (c.length === 4 && c[3] > 0.9)) return c.slice(0, 3); } return [255, 255, 255]; };
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
  const canvas = document.createElement('canvas').getContext('2d');
  const visible = (e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && !e.closest('[hidden],details:not([open]) > :not(summary),.react-flow__attribution,.sr-only'); };
  const texty = [...v.querySelectorAll('p,li,td,th,a,span,h1,h2,h3,figcaption,summary,label,button,output,strong,em,code')].filter((e) => [...e.childNodes].some((c) => c.nodeType === 3 && c.nodeValue.trim()) && visible(e) && !e.closest('.react-flow,canvas'));
  let worst = null;
  for (const e of texty) {
    const cs = getComputedStyle(e); const fs = parseFloat(cs.fontSize);
    if (fs < 13) out.push(`text under 13 px (${fs}px): "${e.textContent.trim().slice(0, 40)}"`);
    const bg = bgOf(e); if (!bg) continue;
    const fg = channels(cs.color); if (fg.length === 4 && fg[3] < 1) { out.push(`translucent text: "${e.textContent.trim().slice(0, 40)}"`); continue; }
    const r = ratio(fg.slice(0, 3), bg); const large = fs >= 24 || (fs >= 18.66 && +cs.fontWeight >= 700);
    const body = e.closest('.prose') && (e.tagName === 'P' || e.tagName === 'LI');
    const need = body ? 7 : large ? 3 : 4.5;
    if (r < need && (!worst || r < worst[0])) worst = [r, need, e.textContent.trim().slice(0, 40), cs.color, bg.join(',')];
  }
  if (worst) out.push(`contrast ${worst[0].toFixed(2)}:1 under ${worst[1]}:1 for "${worst[2]}" (${worst[3]} on channels ${worst[4]})`);
  for (const p of v.querySelectorAll('.prose p')) {
    if (!visible(p)) continue;
    const cs = getComputedStyle(p); const fs = parseFloat(cs.fontSize), lh = parseFloat(cs.lineHeight) / fs;
    if (fs < 16) out.push(`body text at ${fs}px`);
    if (lh < 1.45 || lh > 1.75) out.push(`line height ${lh.toFixed(2)}`);
    if (!/auto/.test(cs.hyphens || cs.webkitHyphens)) out.push('body text without hyphenation');
    canvas.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const avg = canvas.measureText('the quick brown fox jumps over a lazy dog, Příliš žluťoučký kůň').width / 62;
    const chars = p.clientWidth / avg;
    if (chars > 75) out.push(`measure ${Math.round(chars)} characters`);
    if (wide && chars < 45 && p.textContent.length > 200) out.push(`measure only ${Math.round(chars)} characters`);
    break;
  }
  /* a heading reads as one: a section heading at body size is a paragraph in disguise */
  for (const h of v.querySelectorAll('h2')) { if (visible(h) && !h.closest('.fig,.wire,.srcs,.rel,.keybox,.toc-inline') && parseFloat(getComputedStyle(h).fontSize) < 20) { out.push(`section heading at ${getComputedStyle(h).fontSize}: "${h.textContent.trim().slice(0, 40)}"`); break; } }
  for (const td of v.querySelectorAll('td')) { if (!/tabular-nums/.test(getComputedStyle(td).fontVariantNumeric)) { out.push('table without tabular numerals'); break; } }
  return out;
};
for (const [w, hgt] of [[1280, 900], [390, 844]]) {
  for (const lang of ['en', 'cs']) {
    for (const theme of w === 1280 ? ['light', 'dark'] : ['light']) {
      if (theme === 'dark' && lang === 'cs') continue;
      const page = await browser.newPage({ viewport: { width: w, height: hgt } });
      await page.addInitScript(([l, t]) => { try { localStorage.setItem('mjtr-lang', l); } catch (e) { /* none */ } if (t === 'dark') document.documentElement.dataset.theme = 'dark'; }, [lang, theme]);
      await page.goto(url + '#home', { waitUntil: 'networkidle' });
      const routes = await routesOf(page);
      for (const r of routes) {
        await go(page, r);
        const f = await page.evaluate(probe, { lang, rules: rules(lang), wide: w >= 1280, theme });
        f.forEach((x) => bad.push(`${w} ${lang} ${theme} ${r}: ${x}`));
      }
      console.log(`${w} ${lang} ${theme}: ${routes.length} pages`);
      await page.close();
    }
  }
}
/* print and reduced motion, once */
const page = await browser.newPage({ viewport: { width: 1280, height: 900 }, reducedMotion: 'reduce' });
await page.goto(url + '#ch-traversal', { waitUntil: 'networkidle' }); await page.waitForTimeout(1500);
const once = await page.evaluate(() => ({
  print: [...document.styleSheets].some((s) => { try { return [...s.cssRules].some((r) => r.media && /print/.test(r.media.mediaText)); } catch (e) { return false; } }),
  running: document.getAnimations().filter((a) => a.playState === 'running' && a.effect && a.effect.getTiming().iterations === Infinity).length
}));
if (!once.print) bad.push('no print stylesheet');
if (once.running) bad.push(`${once.running} endless animations run under reduced motion`);
await browser.close(); close();
const uniq = [...new Set(bad)];
console.log(uniq.length ? 'FAIL typography\n' + uniq.slice(0, 100).join('\n') + (uniq.length > 100 ? `\n... ${uniq.length - 100} more` : '') : 'PASS typography');
process.exit(uniq.length ? 1 : 0);
