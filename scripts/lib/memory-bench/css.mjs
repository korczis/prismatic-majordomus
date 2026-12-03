// The page's stylesheet, compiled ahead of time by the Tailwind 4 CLI with the Flowbite plugin
// (ADR 0230) from the classes the rendered page actually holds, markup and script alike, and
// inlined: the page loads no Tailwind runtime and styles nothing in the reader's browser.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

// Where the page holds its stylesheet until it is compiled; a page without it was not
// rendered by renderPage, and inlineCss refuses it.
export const CSS_SLOT = '<style data-tailwind>/* compiled by css.mjs */</style>';

// The Tailwind entry point: the framework, the Flowbite plugin, and the page as the only
// source of class names, every path absolute so that nothing resolves from the scratch folder.
export function entryCss(modules, page) {
  return [
    `@import "${path.join(modules, 'tailwindcss', 'index.css')}" source(none);`,
    `@plugin "${path.join(modules, 'flowbite', 'plugin.js')}";`,
    `@source "${page}";`,
    '',
  ].join('\n');
}

// Compile the stylesheet for one rendered page with the CLI under `modules` (a node_modules
// folder holding tailwindcss, @tailwindcss/cli and flowbite at the versions package.json pins).
// Refuses, never falls back to a runtime, when the CLI is not installed.
export function compileCss(html, { modules, tmp = os.tmpdir(), run = execFileSync } = {}) {
  const bin = path.join(modules, '.bin', 'tailwindcss');
  if (!fs.existsSync(bin)) {
    throw new Error(`no Tailwind CLI at ${bin}; run: npm ci (the page is never styled by a runtime)`);
  }
  const dir = fs.mkdtempSync(path.join(tmp, 'memory-bench-css-'));
  try {
    const page = path.join(dir, 'page.html');
    const entry = path.join(dir, 'entry.css');
    const out = path.join(dir, 'page.css');
    fs.writeFileSync(page, html);
    fs.writeFileSync(entry, entryCss(modules, page));
    run(bin, ['-i', entry, '-o', out, '--minify'], { stdio: ['ignore', 'ignore', 'pipe'] });
    return fs.readFileSync(out, 'utf8');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

// The page with its compiled stylesheet in the slot renderPage left for it.
export function inlineCss(html, css) {
  if (!html.includes(CSS_SLOT)) throw new Error('the page has no stylesheet slot; render it with renderPage');
  if (!css.trim()) throw new Error('the compiled stylesheet is empty');
  // nothing in the stylesheet may close the element it sits in
  return html.replace(CSS_SLOT, () => `<style data-tailwind>${css.replace(/<\/style/gi, '<\\/style')}</style>`);
}
