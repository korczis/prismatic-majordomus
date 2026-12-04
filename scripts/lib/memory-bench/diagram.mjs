// How a figure of this report comes to be, as one Mermaid flowchart derived from the report:
// the dataset at its commit, the adapters and budgets it holds, the two models it names, the
// metric and the paired bootstrap with its iterations and seed. Every node leads to the section
// or the source that shows it; nothing in the chart is typed.
import { REPO } from './explain.mjs';

// a Mermaid label: quotes and angle brackets as entities, so a value can never end the label
const label = (s) => String(s).replace(/"/g, '#quot;').replace(/</g, '#lt;').replace(/>/g, '#gt;');

const WORDS = {
  en: {
    dataset: 'Dataset', suites: (n) => `${n} suite${n === 1 ? '' : 's'}`, writes: 'Writes replayed in order into each adapter',
    adapters: (n, kinds) => `${n} results: ${kinds}`, budget: 'Retrieval within a token budget', none: 'no budget',
    synthesis: 'Synthesis', judge: 'Judge', metric: 'Micro F1 and accuracy, an errored read counted wrong',
    paired: (b, seed, c) => `Paired bootstrap: ${b} resamples, seed ${seed}, ${c} % interval`, report: 'report.json',
  },
  cs: {
    dataset: 'Dataset', suites: (n) => `${n} ${n === 1 ? 'sada' : n < 5 ? 'sady' : 'sad'}`, writes: 'Zápisy přehrané popořadě do každého adaptéru',
    adapters: (n, kinds) => `${n} výsledků: ${kinds}`, budget: 'Vyhledání v tokenovém rozpočtu', none: 'bez rozpočtu',
    synthesis: 'Syntéza', judge: 'Soudce', metric: 'Micro F1 a přesnost, chybný dotaz počítán jako špatný',
    paired: (b, seed, c) => `Párový bootstrap: ${b} převzorkování, seed ${seed}, ${c}% interval`, report: 'report.json',
  },
};

// [source, links]: the flowchart, and where each node leads
export function methodDiagram(report, lang = 'en') {
  const w = WORDS[lang] || WORDS.en;
  const rs = report.results;
  const suites = [...new Set(rs.map((r) => r.suite))];
  const kinds = Object.entries(rs.reduce((a, r) => ({ ...a, [r.adapter.kind]: (a[r.adapter.kind] || 0) + 1 }), {}))
    .map(([k, n]) => `${n} ${k}`).join(', ');
  const budgets = [...new Set(rs.map((r) => r.budget?.tokens ?? null))].sort((a, b) => (a ?? Infinity) - (b ?? Infinity))
    .map((b) => (b == null ? w.none : String(b))).join(' / ');
  const models = (k) => [...new Set(rs.map((r) => r.llm?.[k]).filter(Boolean))].join(', ') || '—';
  const p = report.paired || {};
  const ds = report.dataset;
  const nodes = [
    ['D', `${w.dataset}<br/>${ds.repository} @ ${ds.commit.slice(0, 7)}<br/>${w.suites(suites.length)}: ${suites.join(', ')}`, `${ds.url}/tree/${ds.commit}`],
    ['W', w.writes, '#doc-what-is-measured'],
    ['A', w.adapters(rs.length, kinds), '#sec-data'],
    ['R', `${w.budget}<br/>${budgets}`, '#sec-budget'],
    ['S', `${w.synthesis}<br/>${models('synthesis_model')}`, '#doc-how-a-read-is-scored'],
    ['J', `${w.judge}<br/>${models('judge_model')}`, '#doc-how-a-read-is-scored'],
    ['M', w.metric, '#sec-scores'],
    ['P', w.paired(p.iterations ?? '—', p.seed ?? '—', p.confidence != null ? Math.round(p.confidence * 100) : '—'), '#sec-differences'],
    ['O', w.report, `${REPO}/blob/master/.ai/repo/benchmarks/memory/report.json`],
  ];
  const src = ['flowchart LR']
    .concat(nodes.map(([id, text]) => `  ${id}["${label(text).replace(/#lt;br\/#gt;/g, '<br/>')}"]`))
    .concat(nodes.slice(1).map(([id], i) => `  ${nodes[i][0]} --> ${id}`))
    .join('\n');
  return { src, links: Object.fromEntries(nodes.map(([id, , href]) => [id, href])) };
}

export const MERMAID_CLIENT = String.raw`
// the method's flowchart: drawn by Mermaid in the page's theme, redrawn when the theme changes,
// and every node a link to the section or the source that shows it
{
const box = document.getElementById('method-diagram');
if (box && window.mermaid) {
  const links = JSON.parse(document.getElementById('method-links').textContent);
  const src = box.textContent;
  const dark = () => document.documentElement.classList.contains(document.documentElement.dataset.themeClass);
  const draw = async () => {
    window.mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: dark() ? 'dark' : 'neutral',
      flowchart: { htmlLabels: true, useMaxWidth: true }, fontFamily: 'Manrope, ui-sans-serif, system-ui, sans-serif' });
    box.removeAttribute('data-processed');
    box.textContent = src;
    await window.mermaid.run({ nodes: [box] });
    box.querySelectorAll('g.node').forEach((g) => {
      const m = /flowchart-(\w+)-\d+$/.exec(g.id);
      const href = m && links[m[1]];
      if (!href) return;
      // a real SVG link, as site/diagrams.js makes them: focusable and announced as a link by itself,
      // and Enter on it fires the click
      const a = document.createElementNS('http://www.w3.org/2000/svg', 'a');
      a.setAttribute('href', href);
      const label = g.textContent.trim();
      if (label) a.setAttribute('aria-label', label);
      if (href.startsWith('#')) {
        // the target may sit in a closed <details>: open it, then scroll to the target
        a.addEventListener('click', (e) => {
          e.preventDefault();
          const t = document.getElementById(href.slice(1));
          if (t) { const d = t.closest('details'); if (d) d.open = true; t.scrollIntoView({ behavior: 'smooth' }); }
        });
      } else {
        a.setAttribute('target', '_blank');
        a.setAttribute('rel', 'noopener');
      }
      g.parentNode.insertBefore(a, g);
      a.appendChild(g);
    });
    box.dataset.drawn = 'true';
  };
  draw().catch((e) => { box.dataset.drawn = 'error'; console.error('method diagram:', e); });
  let was = dark();
  new MutationObserver(() => { if (dark() !== was) { was = dark(); draw().catch(() => {}); } })
    .observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
}
}
`;
