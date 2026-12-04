// The method as docs/MEMORY-BENCHMARK.md states it, rendered into the page at build time, so the
// page and the document are one source and cannot disagree. The renderer covers the Markdown the
// document uses (headings, paragraphs, lists, tables, fenced code, inline code, links, emphasis)
// and refuses what it does not know rather than printing it raw; code is highlighted here, with
// classes the page's stylesheet colours, so the reader's browser runs no highlighter.
import { esc } from './explain.mjs';

// GitHub's heading anchor: lower case, punctuation dropped, spaces to hyphens.
export const slug = (s) => s.toLowerCase().replace(/[^\p{L}\p{N}\s-]/gu, '').trim().replace(/\s+/g, '-');

// Inline Markdown: links first (their label may hold code), then code spans (their content is
// literal), then bold and italics.
export function inline(text, { base = '' } = {}) {
  const links = [];
  const held = text.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, href) => {
    const url = /^(https?:|#|mailto:)/.test(href) || !base ? href : new URL(href, base).href;
    const out = /^https?:/.test(url) ? ' rel="noopener"' : '';
    links.push(`<a class="underline" href="${esc(url)}"${out}>${inline(label, { base })}</a>`);
    return `\u0000${links.length - 1}\u0000`;
  });
  const parts = held.split(/(`[^`]+`)/);
  return parts.map((p, i) => {
    if (i % 2) return `<code>${esc(p.slice(1, -1))}</code>`;
    let s = esc(p);
    s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
    s = s.replace(/(^|[\s(])\*([^*\s][^*]*)\*(?=[\s).,;:]|$)/g, '$1<em>$2</em>');
    s = s.replace(/(^|[\s(])_([^_\s][^_]*)_(?=[\s).,;:]|$)/g, '$1<em>$2</em>');
    return s;
  }).join('').replace(/\u0000(\d+)\u0000/g, (_, k) => links[Number(k)]);
}

// Shell and JSON, token by token: comments, strings, flags, numbers, the command word.
export function highlight(code, lang = '') {
  const span = (cls, s) => `<span class="hl-${cls}">${esc(s)}</span>`;
  if (/^(json)$/.test(lang)) {
    return code.replace(/("(?:\\.|[^"\\])*")(\s*:)?|(-?\b\d+(?:\.\d+)?\b)|\b(true|false|null)\b|([^"\d\w]+|\w+)/g,
      (m, str, colon, num, lit, other) => (str ? span(colon ? 'key' : 'str', str) + (colon || '')
        : num ? span('num', num) : lit ? span('lit', lit) : esc(other)));
  }
  return code.split('\n').map((line) => {
    const hash = line.search(/(^|\s)#/);
    const body = hash >= 0 ? line.slice(0, hash) : line;
    const comment = hash >= 0 ? line.slice(hash) : '';
    let first = true;
    const out = body.replace(/("(?:\\.|[^"\\])*"|'[^']*')|(\s--?[\w-]+)|(\$\{?\w+\}?)|(\S+)|(\s+)/g, (m, str, flag, v, word, ws) => {
      if (ws) return ws;
      if (str) return span('str', str);
      if (flag) return flag[0] + span('flag', flag.slice(1));
      if (v) return span('var', v);
      if (first) { first = false; return span('cmd', word); }
      return esc(word);
    });
    return out + (comment ? span('com', comment) : '');
  }).join('\n');
}

// Block Markdown to HTML. Headings carry their GitHub anchor (prefixed, so they do not collide
// with the page's own ids) and a level shifted by `shift`.
export function markdown(src, { shift = 1, prefix = 'doc-', base = '' } = {}) {
  const lines = src.replace(/\r\n/g, '\n').split('\n');
  const out = [];
  let i = 0;
  const para = [];
  const flush = () => { if (para.length) { out.push(`<p>${inline(para.join(' '), { base })}</p>`); para.length = 0; } };
  while (i < lines.length) {
    const line = lines[i];
    let m;
    if ((m = /^```(\w*)\s*$/.exec(line))) {
      flush();
      const body = [];
      i++;
      while (i < lines.length && !/^```\s*$/.test(lines[i])) body.push(lines[i++]);
      if (i >= lines.length) throw new Error('markdown: a code fence is never closed');
      i++;
      const lang = m[1] || 'shell';
      if (lang === 'mermaid') { out.push(`<pre class="mermaid">${esc(body.join('\n'))}</pre>`); continue; }
      out.push(`<div class="overflow-x-auto" tabindex="0"><pre class="code" data-lang="${esc(lang)}" tabindex="0"><code>${highlight(body.join('\n'), lang)}</code></pre></div>`);
      continue;
    }
    if ((m = /^(#{1,6})\s+(.*)$/.exec(line))) {
      flush();
      const level = Math.min(6, m[1].length + shift);
      out.push(`<h${level} id="${prefix}${slug(m[2])}">${inline(m[2], { base })}</h${level}>`);
      i++;
      continue;
    }
    if (/^\|/.test(line)) {
      flush();
      const rows = [];
      while (i < lines.length && /^\|/.test(lines[i])) rows.push(lines[i++]);
      const cells = (r) => r.replace(/^\||\|\s*$/g, '').split('|').map((c) => c.trim());
      if (rows.length < 2 || !/^\|?[\s:|-]+$/.test(rows[1])) throw new Error('markdown: a table without its rule line');
      const head = cells(rows[0]);
      const align = cells(rows[1]).map((c) => (/^:-+:$/.test(c) ? 'center' : /-:$/.test(c) ? 'right' : 'left'));
      const td = (tag, c, k) => `<${tag} class="text-${align[k]}">${inline(c, { base })}</${tag}>`;
      out.push(`<div class="scroll"><table><thead><tr>${head.map((c, k) => td('th', c, k)).join('')}</tr></thead><tbody>${rows.slice(2).map((r) => `<tr>${cells(r).map((c, k) => td('td', c, k)).join('')}</tr>`).join('')}</tbody></table></div>`);
      continue;
    }
    if ((m = /^(\s*)([-*]|\d+\.)\s+/.exec(line))) {
      flush();
      const ordered = /\d/.test(m[2]);
      const items = [];
      while (i < lines.length && (m = /^(\s*)([-*]|\d+\.)\s+(.*)$/.exec(lines[i]))) {
        let text = m[3];
        i++;
        // a continuation line is indented and belongs to the item above it
        while (i < lines.length && /^\s{2,}\S/.test(lines[i]) && !/^\s*([-*]|\d+\.)\s/.test(lines[i])) text += ' ' + lines[i++].trim();
        items.push(`<li>${inline(text, { base })}</li>`);
      }
      out.push(ordered ? `<ol>${items.join('')}</ol>` : `<ul>${items.join('')}</ul>`);
      continue;
    }
    if (/^>\s?/.test(line)) {
      flush();
      const q = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) q.push(lines[i++].replace(/^>\s?/, ''));
      out.push(`<blockquote><p>${inline(q.join(' '), { base })}</p></blockquote>`);
      continue;
    }
    if (/^\s*$/.test(line)) { flush(); i++; continue; }
    if (/^<\w/.test(line)) throw new Error(`markdown: raw HTML is not rendered: ${line.slice(0, 40)}`);
    para.push(line.trim());
    i++;
  }
  flush();
  return out.join('\n');
}

// The document's sections, each as [anchor, title, html], from the level-2 headings down.
export function sections(src, opts = {}) {
  const parts = src.split(/^(?=## )/m).filter((p) => p.startsWith('## '));
  return parts.map((p) => {
    const title = /^## (.*)$/m.exec(p)[1];
    return [slug(title), title, markdown(p.replace(/^## .*\n/, ''), { ...opts, shift: 2 })];
  });
}
