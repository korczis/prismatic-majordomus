// The saver's screen (docs/SAVER.md): asks the server for the next frame, cross-fades it in,
// and turns to the next scene on its own. Nothing is drawn here that the server did not draw:
// every frame is `saver.frame`'s answer, as coloured runs.
//
// Keys: n / p (or the arrows) change the scene, space pauses.

const EVERY_MS = 2500; // a new frame
const SCENE_MS = 25000; // a new scene
const FADE_MS = 900; // matches the frame's CSS transition

function frameElement(answer, style) {
  const pre = document.createElement('pre');
  pre.dataset.saverFrame = '';
  pre.setAttribute('aria-hidden', 'true');
  pre.setAttribute('style', style);
  for (const row of answer.rows || []) {
    for (const run of row) {
      const span = document.createElement('span');
      if (run.colour) span.style.color = run.colour;
      span.textContent = run.text;
      pre.appendChild(span);
    }
    pre.appendChild(document.createTextNode('\n'));
  }
  return pre;
}

export function mount(holder) {
  let input = {};
  try {
    input = JSON.parse(holder.dataset.saverInput || '{}');
  } catch (e) {
    input = {};
  }
  // none when the server could not name them: the scene first drawn then stays
  const scenes = (holder.dataset.saverScenes || '').split(',').filter(Boolean);
  let scene = Math.max(0, scenes.indexOf(input.scene || scenes[0]));
  let seed = Number(input.seed || 1);
  // a reader who asked for less motion gets stills, and turns them with the keys
  const still = window.matchMedia('(prefers-reduced-motion: reduce)');
  let paused = false;
  let sceneSince = Date.now();
  const caption = holder.querySelector('[data-saver-caption]');

  async function next(asked) {
    if (((paused || still.matches) && !asked) || document.visibilityState !== 'visible') return;
    if (!asked && Date.now() - sceneSince > SCENE_MS) turn(1);
    seed += 1;
    const query = new URLSearchParams({ ...input, seed: String(seed) });
    if (scenes.length) query.set('scene', scenes[scene]);
    let answer;
    try {
      const response = await fetch(`/api/v1/saver/frame?${query}`, {
        headers: { Accept: 'application/json' },
      });
      if (!response.ok) return;
      answer = await response.json();
    } catch (e) {
      return; // the frame shown stays; the next round tries again
    }
    const current = holder.querySelector('pre[data-saver-frame]');
    if (!current) return;
    const style = current.getAttribute('style') || '';
    // laid over the frame it replaces inside the frames' own stage, never over the caption
    // below it (the stage is `position:relative` and holds the frames alone)
    const incoming = frameElement(answer, `${style};position:absolute;inset:0;opacity:0`);
    current.parentNode.appendChild(incoming);
    requestAnimationFrame(() => {
      incoming.style.opacity = '1';
      current.style.opacity = '0';
    });
    setTimeout(() => {
      current.remove();
      incoming.style.position = '';
      incoming.style.inset = '';
    }, FADE_MS);
    if (caption) caption.textContent = answer.caption || '';
  }

  function turn(by) {
    if (!scenes.length) return;
    scene = (scene + by + scenes.length) % scenes.length;
    sceneSince = Date.now();
  }

  document.addEventListener('keydown', (event) => {
    if (event.target && /input|textarea|select/i.test(event.target.tagName)) return;
    if (event.key === 'n' || event.key === 'ArrowRight') turn(1), next(true);
    else if (event.key === 'p' || event.key === 'ArrowLeft') turn(-1), next(true);
    else if (event.key === ' ') {
      paused = !paused;
      event.preventDefault();
    }
  });
  setInterval(() => next(false), EVERY_MS);
  return { turn, next };
}
