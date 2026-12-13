/* The paper's typographer: run at build time over every string a reader sees, in both languages.
   The sources keep plain ASCII; this sets what a compositor would. It touches text only, never a
   tag, an attribute or anything inside code, pre, kbd, script or style.

   Both languages: "..." to an ellipsis; a spaced hyphen to a spaced en dash held to the word
   before it; a digit range (8742-9740) to an en dash, but never an ISO date; a non-breaking space
   between a number and its unit and between ADR, RFC, I, PR, port or section and its number.
   English: curly double and single quotes, the apostrophe. Czech: low-high quotes and a
   non-breaking space after the one-letter prepositions and conjunctions (k s v z o u a i). */
const NBSP = ' ';
const UNITS = 'ms|µs|ns|s|min|h|ms\\b|MB|GB|GiB|MiB|KiB|TB|TiB|KB|kB|B|bytes|Mbit/s|Gbit/s|%|px|Hz|kHz|MHz|GHz|V|W|°C|km|m';
const unitRe = new RegExp(`(\\d) (?=(?:${UNITS})(?![\\p{L}\\d]))`, 'gu');
const labelRe = /\b(ADR|RFC|I|PR|issue|case|port|ports|porty|port|§|Fig\.|Obr\.|Chapter|Kapitola|kapitola|chapter|step|krok|version|verze|v\.)\s(?=\d)/g;
const SKIP = new Set(['code', 'pre', 'kbd', 'script', 'style', 'samp', 'var']);

function setText(s, lang, ctx) {
  s = s.replace(/\.\.\./g, '…');
  /* a spaced hyphen or double hyphen between words is a dash; it never starts a line */
  s = s.replace(/ (?:--|-|–|—) /g, NBSP + '– ');
  /* digit ranges, but not ISO dates (2026-12-13) nor parts of longer hyphenated identifiers */
  s = s.replace(/(?<![\d\-\p{L}])(\d{1,6})-(\d{1,6})(?![\d\-\p{L}])/gu, '$1–$2');
  s = s.replace(unitRe, '$1' + NBSP);
  s = s.replace(labelRe, '$1' + NBSP);
  if (lang === 'cs') {
    /* one-letter prepositions and conjunctions do not end a line; repeat for "a v", "i k" */
    for (let i = 0; i < 2; i++) s = s.replace(/(^|[\s („–\/])([kKsSvVzZoOuUaAiI]) (?=\S|$)/g, '$1$2' + NBSP);
    s = quotes(s, '„', '“', '‚', '‘', ctx);
  } else {
    s = quotes(s, '“', '”', '‘', '’', ctx);
  }
  return s;
}

/* a quote is opening after a start, a space, an opening bracket or a dash; otherwise closing.
   An apostrophe between letters (it's, don't, owner's) is always the right single quote. */
function quotes(s, dq1, dq2, sq1, sq2, ctx) {
  let out = '';
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    const prev = i ? s[i - 1] : ctx.prev;
    const opening = prev === '' || /[\s (\[{–—\/]/.test(prev);
    if (c === '"') out += opening ? dq1 : dq2;
    else if (c === "'") {
      const next = s[i + 1] || '';
      if (/[\p{L}\d]/u.test(prev) && /[\p{L}]/u.test(next)) out += '’';
      else if (/[\p{L}\d.,!?)]/u.test(prev)) out += sq2 === '‘' ? '‘' : '’';
      else out += opening ? sq1 : sq2;
    } else out += c;
  }
  ctx.prev = s.length ? s[s.length - 1] : ctx.prev;
  return out;
}

export function typeset(html, lang) {
  if (typeof html !== 'string' || !html) return html;
  const parts = html.split(/(<[^>]*>)/);
  const ctx = { prev: '' };
  const stack = [];
  return parts.map((p) => {
    if (p.startsWith('<')) {
      const m = p.match(/^<\s*(\/)?\s*([a-zA-Z0-9]+)/);
      if (m && SKIP.has(m[2].toLowerCase()) && !/\/>$/.test(p)) {
        if (m[1]) stack.pop(); else stack.push(m[2]);
      }
      /* a block boundary starts a new run of text: a quote right after it opens */
      if (m && /^(p|li|td|th|h[1-6]|br|div|ul|ol|dt|dd|figcaption|blockquote|summary)$/i.test(m[2])) ctx.prev = '';
      return p;
    }
    if (stack.length) { if (p) ctx.prev = p[p.length - 1]; return p; }
    return setText(p, lang, ctx);
  }).join('');
}

/* what typo-check.mjs refuses in a page's text; exported so the build and the browser check agree */
export const RULES = {
  cs: [
    ['one-letter word at a line end', /(?:^|[\s(„])[kKsSvVzZoOuUaAiI] (?=\S)/],
    ['straight double quote', /"/],
    /* Czech quotes open low (U+201E) and close with U+201C; an opening U+201C or any U+201D is English */
    ['English quotes in Czech', /(?:^|[\s(])\u201C(?=\S)|\u201D/]
  ],
  en: [
    ['straight double quote', /"/],
    ['straight apostrophe', /\p{L}'\p{L}/u]
  ],
  both: [
    ['number and unit may break', new RegExp(`\\d (?:${UNITS})(?![\\p{L}\\d])`, 'u')],
    ['three dots for an ellipsis', /\.\.\./],
    ['spaced hyphen for a dash', / - /]
  ]
};
