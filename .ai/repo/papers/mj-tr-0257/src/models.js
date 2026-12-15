/* MJ-TR-0257: the interactive models. Each has html(id, T, U) for its markup and
   mount(root, T, U, ctx) that wires it and returns a disposer. Strings live in content/05-models.js. */
/* The design's colour roles, resolved for what draws on a figure. A figure carries the dark roles
   (build.mjs, DARK), so a probe inside a hidden .fig reads the role as the browser computes it, and
   a 1x1 canvas turns that into sRGB hex, which p5, ECharts and SVG all parse. */
var TOKEN = (() => {
  const seen = new Map();
  let probe, pen;
  return (name) => {
    if (seen.has(name)) return seen.get(name);
    if (!probe) {
      const fig = document.createElement('div');
      fig.className = 'fig'; fig.setAttribute('aria-hidden', 'true');
      fig.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;visibility:hidden;margin:0;border:0';
      probe = fig.appendChild(document.createElement('span'));
      document.body.appendChild(fig);
      pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
      pen.canvas.width = pen.canvas.height = 1;
    }
    probe.style.color = 'var(' + name + ')';
    pen.clearRect(0, 0, 1, 1); pen.fillStyle = getComputedStyle(probe).color; pen.fillRect(0, 0, 1, 1);
    const [r, g, b] = pen.getImageData(0, 0, 1, 1).data;
    const hex = '#' + [r, g, b].map((x) => x.toString(16).padStart(2, '0')).join('');
    seen.set(name, hex);
    return hex;
  };
})();
var MODELS = (() => {
  const $ = (s, r) => r.querySelector(s);
  const pct = (x) => Math.round(x * 100) + '%';
  const AX = { color: TOKEN('--fig-muted') }, GRID = { lineStyle: { color: TOKEN('--fig-line') } };
  const ui = (T, v) => String(T(v)).replace(/<[^>]+>/g, '');
  const ec = (el) => { const c = echarts.init(el, null, { renderer: 'canvas' }); const ro = new ResizeObserver(() => c.resize()); ro.observe(el); return [c, () => { ro.disconnect(); c.dispose(); }]; };

  /* ---------------- NAT traversal (p5) ---------------- */
  const NAT_TYPES = ['open', 'full', 'prc', 'sym'];
  function natOutcome(a, b, udp, probes, rnd) {
    if (!udp) return { path: 'relay', why: 'failUdp', p: 0 };
    if (a === 'open' || b === 'open') return { path: 'direct', why: 'okOpen', p: 1 };
    const hard = [a, b].filter((x) => x === 'sym').length;
    if (hard === 0) return { path: 'direct', why: 'okDirect', p: 1 };
    if (hard === 2) return { path: 'relay', why: 'failHard', p: 0 };
    const easy = a === 'sym' ? b : a;
    if (easy === 'full') return { path: 'direct', why: 'okDirect', p: 1 };
    /* port-restricted easy side against a hard side: the hard side opens 256 mappings, the easy
       side probes random ports; P(hit) = 1 - (1 - 256/65535)^probes (Tailscale, How NAT traversal works) */
    const p = probes ? 1 - Math.pow(1 - 256 / 65535, probes) : 0;
    return rnd < p ? { path: 'direct', why: 'okGuess', p } : { path: 'relay', why: probes ? 'failGuess' : 'failGuess', p };
  }
  const nat = {
    html: (id, T, U) => `
      <div id="${id}" class="canvas" style="height:340px" role="img" aria-label="${ui(T, U.alt)}"></div>
      <div class="ctrls">
        <label class="nat-pick">${T(U.edgeNat)} <select data-k="a">${NAT_TYPES.map((k) => `<option value="${k}"${k === 'prc' ? ' selected' : ''}>${ui(T, U.typesShort[k])}</option>`).join('')}</select><small class="nat-hint" data-h="a">${ui(T, U.types.prc)}</small></label>
        <label class="nat-pick">${T(U.homeNat)} <select data-k="b">${NAT_TYPES.map((k) => `<option value="${k}"${k === 'sym' ? ' selected' : ''}>${ui(T, U.typesShort[k])}</option>`).join('')}</select><small class="nat-hint" data-h="b">${ui(T, U.types.sym)} (${ui(T, U.measured)})</small></label>
        <span class="seg" role="group" aria-label="${ui(T, U.udp)}"><button type="button" data-udp="1" aria-pressed="true">UDP ${T(U.udpOn)}</button><button type="button" data-udp="0" aria-pressed="false">${T(U.udpOff)}</button></span>
        <label class="rng"><span>${T(U.probes)}</span><input type="range" data-k="probes" min="0" max="1024" step="32" value="256"><output data-o="probes">256</output></label>
        <button type="button" class="btn-lime" data-run>${T(U.run)}</button>
        <output class="readout" data-o="out" aria-live="polite">${T(U.idle)}</output>
      </div>
      <div class="log" aria-live="polite"><strong>${T(U.stepLog)}</strong><ol data-o="log"></ol></div>`,
    mount(root, T, U, ctx) {
      const box = root.closest('.fig-body');
      const st = { a: 'prc', b: 'sym', udp: true, probes: 256, t: -1, res: null };
      const log = $('[data-o=log]', box), out = $('[data-o=out]', box);
      const say = (k, cls) => { const li = document.createElement('li'); li.innerHTML = T(U[k]); if (cls) li.className = cls; log.appendChild(li); };
      const run = () => {
        log.innerHTML = '';
        st.res = natOutcome(st.a, st.b, st.udp, st.probes, Math.random());
        st.t = ctx.REDUCE ? 4 : 0;
        say('s1'); if (st.a === 'sym' || st.b === 'sym') say('s1hard', 'warn'); say('s2'); say('s3');
        const r = st.res;
        say(r.why, r.path === 'direct' ? 'ok' : 'bad'); if (r.path === 'relay') say('relay', 'warn');
        const chance = (r.why === 'okGuess' || r.why === 'failGuess') ? ' · ' + pct(r.p) + ' ' + ui(T, U.chance) : '';
        out.textContent = (r.path === 'direct' ? ui(T, U.direct) : ui(T, U.relayed)) + chance;
        out.className = 'readout ' + (r.path === 'direct' ? 'ok' : 'warn');
      };
      box.querySelectorAll('select').forEach((s) => s.addEventListener('change', () => { st[s.dataset.k] = s.value; $(`[data-h=${s.dataset.k}]`, box).innerHTML = ui(T, U.types[s.value]) + (s.dataset.k === 'b' && s.value === 'sym' ? ' (' + ui(T, U.measured) + ')' : ''); run(); }));
      box.querySelectorAll('[data-udp]').forEach((b) => b.addEventListener('click', () => { st.udp = b.dataset.udp === '1'; box.querySelectorAll('[data-udp]').forEach((x) => x.setAttribute('aria-pressed', String(x === b))); run(); }));
      const pr = $('[data-k=probes]', box); pr.addEventListener('input', () => { st.probes = +pr.value; $('[data-o=probes]', box).textContent = pr.value; });
      pr.addEventListener('change', run);
      $('[data-run]', box).addEventListener('click', run);
      const inst = new p5((p) => {
        let W = 600, H = 340;
        const size = () => { const r = root.getBoundingClientRect(); W = Math.max(280, r.width); H = Math.max(260, r.height); };
        p.setup = () => { size(); p.createCanvas(W, H).parent(root); p.frameRate(ctx.REDUCE ? 10 : 40); p.textFont('Inter'); };
        p.windowResized = () => { size(); p.resizeCanvas(W, H); };
        const fs = () => (W < 480 ? 10.5 : 12);
        const box_ = (x, y, w, h, t, s, col) => { p.stroke(col); p.strokeWeight(1.6); p.fill(TOKEN('--fig-panel')); p.rect(x - w / 2, y - h / 2, w, h, 9); p.noStroke(); p.fill(TOKEN('--fig-ink')); p.textAlign(p.CENTER, p.CENTER); p.textStyle(p.BOLD); p.textSize(fs() + 1); p.text(t, x, y - (s ? 7 : 0)); if (s) { p.textStyle(p.NORMAL); p.textSize(fs() - 0.5); p.fill(TOKEN('--fig-muted')); p.text(s, x, y + 9); } };
        const dot = (x, y, c) => { p.noStroke(); p.fill(c); p.drawingContext.shadowBlur = 10; p.drawingContext.shadowColor = c; p.circle(x, y, 9); p.drawingContext.shadowBlur = 0; };
        const along = (x1, y1, x2, y2, f) => [x1 + (x2 - x1) * f, y1 + (y2 - y1) * f];
        p.draw = () => {
          p.background(TOKEN('--fig-bg'));
          const bw = Math.min(110, W * 0.22), A = [W * 0.12, H * 0.52], B = [W * 0.88, H * 0.52];
          const nA = W * 0.3, nB = W * 0.7, S = [W * 0.36, H * 0.12], C = [W * 0.64, H * 0.12], R = [W * 0.5, H * 0.88];
          /* NAT walls */
          [[nA, st.a], [nB, st.b]].forEach(([x, k]) => { if (k === 'open') return; p.stroke(k === 'sym' ? TOKEN('--rose') : TOKEN('--teal')); p.strokeWeight(2); p.drawingContext.setLineDash([6, 6]); p.line(x, H * 0.28, x, H * 0.76); p.drawingContext.setLineDash([]); p.noStroke(); p.fill(k === 'sym' ? TOKEN('--rose') : TOKEN('--teal')); p.textSize(fs() - 0.5); p.textAlign(p.CENTER); p.text(k === 'sym' ? 'NAT (hard)' : 'NAT (easy)', x, H * 0.25); });
          const r = st.res, t = st.t;
          /* result path */
          if (r && t >= 3) {
            if (r.path === 'direct') { p.stroke(TOKEN('--lime')); p.strokeWeight(3); p.line(A[0] + bw / 2, A[1], B[0] - bw / 2, B[1]); }
            else { p.stroke(TOKEN('--amber')); p.strokeWeight(2.5); p.drawingContext.setLineDash([8, 6]); p.line(A[0], A[1] + 24, R[0] - 40, R[1]); p.line(R[0] + 40, R[1], B[0], B[1] + 24); p.drawingContext.setLineDash([]); }
          }
          box_(S[0], S[1], Math.min(96, W * 0.2), 40, 'STUN', W < 480 ? '' : 'who am I?', TOKEN('--violet'));
          box_(C[0], C[1], Math.min(110, W * 0.22), 40, W < 480 ? 'Coord.' : 'Coordination', W < 480 ? '' : 'candidates', TOKEN('--violet'));
          box_(R[0], R[1], Math.min(96, W * 0.2), 38, 'DERP', W < 480 ? '' : 'relay', TOKEN('--amber'));
          box_(A[0], A[1], bw, 52, 'Edge', W < 480 ? '' : 'PaaS slug', TOKEN('--lime'));
          box_(B[0], B[1], bw, 52, 'server', W < 480 ? '' : 'home origin', TOKEN('--teal'));
          if (!r) return;
          if (!ctx.REDUCE && t < 4) st.t += 0.012;
          const ph = Math.floor(t), f = t - ph;
          if (ph === 0) { const g = f < 0.5 ? f * 2 : 2 - f * 2; dot(...along(A[0], A[1] - 20, S[0], S[1] + 18, g), TOKEN('--violet')); dot(...along(B[0], B[1] - 20, S[0], S[1] + 18, g), TOKEN('--violet')); }
          if (ph === 1) { const g = f < 0.5 ? f * 2 : 2 - f * 2; dot(...along(A[0], A[1] - 20, C[0], C[1] + 18, g), TOKEN('--lavender')); dot(...along(B[0], B[1] - 20, C[0], C[1] + 18, g), TOKEN('--lavender')); }
          if (ph === 2) {
            const pass = r.path === 'direct';
            const xa = A[0] + bw / 2 + (B[0] - bw / 2 - A[0] - bw / 2) * f, xb = B[0] - bw / 2 - (B[0] - bw / 2 - A[0] - bw / 2) * f;
            const stopA = pass ? Infinity : nB, stopB = pass ? -Infinity : nA;
            if (xa < stopA) dot(xa, A[1] - 6, TOKEN('--lime')); else { p.stroke(TOKEN('--rose')); p.strokeWeight(2.5); p.line(nB - 6, A[1] - 12, nB + 6, A[1]); p.line(nB - 6, A[1], nB + 6, A[1] - 12); }
            if (xb > stopB) dot(xb, B[1] + 6, TOKEN('--teal')); else { p.stroke(TOKEN('--rose')); p.strokeWeight(2.5); p.line(nA - 6, B[1], nA + 6, B[1] + 12); p.line(nA - 6, B[1] + 12, nA + 6, B[1]); }
          }
          if (ph >= 3) {
            const k = (p.frameCount % 90) / 90;
            if (r.path === 'direct') { dot(A[0] + bw / 2 + (B[0] - A[0] - bw) * k, A[1] - 6, TOKEN('--lime')); dot(B[0] - bw / 2 - (B[0] - A[0] - bw) * k, B[1] + 6, TOKEN('--teal')); }
            else { const g = k < 0.5 ? along(A[0], A[1] + 24, R[0] - 40, R[1], k * 2) : along(R[0] + 40, R[1], B[0], B[1] + 24, k * 2 - 1); dot(g[0], g[1], TOKEN('--amber')); }
          }
        };
      });
      run();
      return () => inst.remove();
    }
  };

  /* ---------------- measured RTT (ECharts) ---------------- */
  const q = (a, f) => { const s = a.slice().sort((x, y) => x - y); return s.length ? s[Math.min(s.length - 1, Math.max(0, Math.ceil(f * s.length) - 1))] : null; };
  const rtt = {
    html: (id, T, U) => `
      <div class="ctrls" style="padding-top:.2rem"><span class="seg" role="group" aria-label="${ui(T, U.title)}"><button type="button" data-v="fleet" aria-pressed="true">${T(U.fleet)}</button><button type="button" data-v="regions" aria-pressed="false">${T(U.regions)}</button></span></div>
      <div id="${id}" class="echart" style="height:320px" role="img" aria-label="${ui(T, U.alt)}"></div>
      <div class="tbl-wrap" style="margin:.8rem .3rem .3rem;border-color:var(--fig-edge)"><table class="tbl" style="color:var(--fig-ink)"><thead><tr>${[U.host, U.path, U.min, U.median, U.p95, U.max].map((x, i) => `<th scope="col"${i > 1 ? ' class="num"' : ''} style="background:var(--fig-panel);color:var(--fig-ink);border-color:var(--fig-edge)">${T(x)}</th>`).join('')}</tr></thead><tbody data-o="rows"></tbody></table></div>`,
    mount(root, T, U, ctx) {
      const box = root.closest('.fig-body');
      const M = ctx.MEASURED;
      const [chart, dispose] = ec(root);
      $('[data-o=rows]', box).innerHTML = M.hosts.map((x) => {
        const a = x.rtt_ms; const cell = (v) => `<td class="num" style="color:var(--fig-ink);border-color:var(--fig-line)">${v == null ? '–' : v + ' ' + ui(T, U.ms)}</td>`;
        return `<tr><td style="color:var(--fig-ink);border-color:var(--fig-line)"><a href="#t-${({ 'jetson-tx2': 'jetson', server: 'mothership' })[x.host] || x.host}" style="color:var(--mj-accent)">${x.host}</a></td><td style="color:var(--fig-ink);border-color:var(--fig-line)">${a.length ? x.path : ui(T, U.none) + ' (0 ' + ui(T, U.of) + '\u00A0' + x.sent + ')'}</td>${cell(q(a, 0))}${cell(q(a, 0.5))}${cell(q(a, 0.95))}${cell(q(a, 1))}</tr>`;
      }).join('');
      const draw = (v) => {
        if (v === 'regions') {
          const ent = Object.entries(M.netcheck.derp_ms).sort((x, y) => x[1] - y[1]).slice(0, 14);
          chart.setOption({ backgroundColor: 'transparent', animation: !ctx.REDUCE, aria: { enabled: true }, textStyle: { fontFamily: 'Inter, sans-serif', color: TOKEN('--fig-ink') },
            grid: { left: 52, right: 56, top: 12, bottom: 50 }, tooltip: { trigger: 'item', valueFormatter: (x) => x + ' ms' },
            xAxis: { type: 'value', name: 'ms', nameLocation: 'middle', nameGap: 28, axisLabel: AX, splitLine: GRID }, yAxis: { type: 'category', inverse: true, data: ent.map((e) => e[0]), axisLabel: { color: TOKEN('--fig-ink') } },
            series: [{ type: 'bar', data: ent.map((e, i) => ({ value: e[1], itemStyle: { color: i ? TOKEN('--violet') : TOKEN('--amber'), borderRadius: [0, 4, 4, 0] } })), barWidth: '60%', label: { show: true, position: 'right', color: TOKEN('--fig-ink'), formatter: (p) => p.value + ' ms' } }] }, true);
          return;
        }
        const hosts = M.hosts.map((x) => x.host);
        const pts = []; M.hosts.forEach((x, i) => x.rtt_ms.forEach((r, j) => pts.push([r, i + ((j * 37) % 17 - 8) / 40])));
        chart.setOption({ backgroundColor: 'transparent', animation: !ctx.REDUCE, aria: { enabled: true }, textStyle: { fontFamily: 'Inter, sans-serif', color: TOKEN('--fig-ink') },
          grid: { left: 92, right: 24, top: 14, bottom: 52 }, tooltip: { trigger: 'item', formatter: (p) => p.seriesName === 'ping' ? hosts[Math.round(p.value[1])] + ': ' + p.value[0] + ' ms' : p.name },
          xAxis: { type: 'value', name: 'ms', nameLocation: 'middle', nameGap: 28, min: 0, axisLabel: AX, splitLine: GRID },
          yAxis: { type: 'value', min: -1, max: hosts.length, inverse: true, interval: 1, axisLabel: { color: TOKEN('--fig-ink'), formatter: (v) => hosts[v] || '' }, splitLine: { show: false } },
          series: [
            { name: 'ping', type: 'scatter', symbolSize: 7, data: pts, itemStyle: { color: TOKEN('--lime'), opacity: 0.8 } },
            { name: 'median', type: 'scatter', symbol: 'rect', symbolSize: [3, 22], data: M.hosts.map((x, i) => x.rtt_ms.length ? { value: [q(x.rtt_ms, 0.5), i], name: x.host + ' median ' + q(x.rtt_ms, 0.5) + ' ms' } : null).filter(Boolean), itemStyle: { color: TOKEN('--fig-ink') } },
            { name: 'none', type: 'scatter', symbolSize: 0, data: M.hosts.map((x, i) => x.rtt_ms.length ? null : { value: [2, i], name: x.host }).filter(Boolean), label: { show: true, position: 'right', color: TOKEN('--rose'), formatter: () => '0 ' + ui(T, U.of) + '\u00A040 ' + ui(T, U.answered) + ' (DERP fra)' } }
          ] }, true);
      };
      box.querySelectorAll('[data-v]').forEach((b) => b.addEventListener('click', () => { box.querySelectorAll('[data-v]').forEach((x) => x.setAttribute('aria-pressed', String(x === b))); draw(b.dataset.v); }));
      draw('fleet');
      return dispose;
    }
  };

  /* ---------------- latency model (ECharts) ---------------- */
  const lat = {
    html: (id, T, U) => `
      <div class="flex justify-end" style="padding:.2rem .3rem"><output class="readout" data-o="total" aria-live="polite">–</output></div>
      <div id="${id}" class="echart" style="height:280px" role="img" aria-label="${ui(T, U.alt)}"></div>
      <div class="ctrls">
        <label class="rng"><span>${T(U.rtt)}</span><input type="range" data-k="rtt" min="2" max="180" value="30"><output data-o="rtt">30</output></label>
        <label class="rng"><span>${T(U.svc)}</span><input type="range" data-k="svc" min="1" max="150" value="8"><output data-o="svc">8</output></label>
        <span class="seg" role="group" aria-label="${ui(T, U.path)}"><button type="button" data-p="direct" aria-pressed="true">${T(U.direct)}</button><button type="button" data-p="derp" aria-pressed="false">${T(U.derp)}</button></span>
        <span class="seg" role="group" aria-label="${ui(T, U.region)}"><button type="button" data-r="30" aria-pressed="true">${T(U.near)}</button><button type="button" data-r="120" aria-pressed="false">${T(U.far)}</button></span>
      </div>`,
    mount(root, T, U, ctx) {
      const box = root.closest('.fig-body');
      const [chart, dispose] = ec(root);
      const st = { rtt: 30, svc: 8, path: 'direct' };
      const fra = (ctx.MEASURED.netcheck.derp_ms || {}).fra || 27;
      const draw = () => {
        const eo = st.path === 'derp' ? st.rtt + 2 * fra : st.rtt;
        const legs = [18, 3, eo, st.svc, 18];
        const names = U.legs.map((x) => ui(T, x));
        $('[data-o=total]', box).textContent = ui(T, U.total) + ' ≈ ' + legs.reduce((x, y) => x + y, 0) + ' ms';
        const col = [TOKEN('--sky'), TOKEN('--lime'), st.path === 'derp' ? TOKEN('--amber') : TOKEN('--teal'), TOKEN('--violet'), TOKEN('--slate')];
        chart.setOption({ backgroundColor: 'transparent', animation: !ctx.REDUCE, animationDuration: 300, aria: { enabled: true }, textStyle: { fontFamily: 'Inter, sans-serif', color: TOKEN('--fig-ink') },
          grid: { left: 10, right: 56, top: 8, bottom: 28, containLabel: true }, tooltip: { trigger: 'item', valueFormatter: (v) => v + ' ms' },
          xAxis: { type: 'value', name: 'ms', axisLabel: AX, splitLine: GRID },
          yAxis: { type: 'category', inverse: true, data: names, axisLabel: { color: TOKEN('--fig-ink'), fontSize: 12 }, axisTick: { show: false } },
          series: [{ type: 'bar', barWidth: '60%', data: legs.map((v, i) => ({ value: v, itemStyle: { color: col[i], borderRadius: [0, 5, 5, 0] } })), label: { show: true, position: 'right', color: TOKEN('--fig-ink'), formatter: (p) => p.value + ' ms' } }] });
      };
      const sync = () => { ['rtt', 'svc'].forEach((k) => { $(`[data-o=${k}]`, box).textContent = st[k]; $(`[data-k=${k}]`, box).value = st[k]; });
        box.querySelectorAll('[data-p]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.p === st.path)));
        box.querySelectorAll('[data-r]').forEach((b) => b.setAttribute('aria-pressed', String(+b.dataset.r === st.rtt))); draw(); };
      box.querySelectorAll('[data-k]').forEach((i) => i.addEventListener('input', () => { st[i.dataset.k] = +i.value; sync(); }));
      box.querySelectorAll('[data-p]').forEach((b) => b.addEventListener('click', () => { st.path = b.dataset.p; sync(); }));
      box.querySelectorAll('[data-r]').forEach((b) => b.addEventListener('click', () => { st.rtt = +b.dataset.r; sync(); }));
      sync();
      return dispose;
    }
  };

  /* ---------------- the five functions: two ship, three deferred (tabs) ---------------- */
  const hats = {
    html: (id, T, U) => `<div id="${id}" class="grid gap-4 md:grid-cols-[minmax(0,12rem)_minmax(0,1fr)] items-start" style="padding:.4rem">
      <div class="grid grid-cols-2 sm:grid-cols-5 md:grid-cols-1 gap-2" role="tablist" aria-label="${ui(T, U.title)}">${Object.keys(HATS).map((k, i) => `<button type="button" role="tab" class="hat" id="${id}-t-${k}" data-hat="${k}" aria-selected="${i === 0}" aria-controls="${id}-p" tabindex="${i ? -1 : 0}">${T(HATS[k].t)}</button>`).join('')}</div>
      <div class="hat-panel" role="tabpanel" id="${id}-p" tabindex="0"><div class="hat-name" data-o="name"></div><div class="hat-when" data-o="when"></div><p data-o="desc"></p><a data-o="go" href="#">${T(U.open)}</a></div></div>`,
    mount(root, T, U) {
      const tabs = [...root.querySelectorAll('[role=tab]')];
      const show = (k, focus) => {
        const H = HATS[k];
        $('[data-o=name]', root).innerHTML = T(H.t); $('[data-o=when]', root).innerHTML = T(H.when); $('[data-o=desc]', root).innerHTML = T(H.d);
        const g = $('[data-o=go]', root); g.href = '#t-' + H.go; g.innerHTML = T(U.open) + ': ' + (TERMS[H.go] ? T(TERMS[H.go].t) : H.go);
        $('[role=tabpanel]', root).setAttribute('aria-labelledby', root.id + '-t-' + k);
        tabs.forEach((b) => { const on = b.dataset.hat === k; b.setAttribute('aria-selected', String(on)); b.tabIndex = on ? 0 : -1; if (on && focus) b.focus(); });
      };
      tabs.forEach((b, i) => {
        b.addEventListener('click', () => show(b.dataset.hat));
        b.addEventListener('keydown', (e) => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); show(tabs[(i + d + tabs.length) % tabs.length].dataset.hat, true); } });
      });
      show(tabs[0].dataset.hat);
    }
  };

  /* ---------------- DNS resilience (ECharts) ---------------- */
  function dnsCurve(kind, o) {
    const t0 = 60, det = 30, conv = 45, xs = []; for (let t = 0; t <= 600; t += 5) xs.push(t);
    const share = 1 / o.n;
    const rem = (t, ttl) => 1 - Math.min(1, Math.max(0, t / ttl));
    return xs.map((t) => {
      if (t < t0) return [t, 0];
      const d = t - t0;
      if (kind === 'rr') return [t, share];
      if (kind === 'anycast') return [t, d < conv ? share : 0];
      const ttl = kind === 'rotation' ? Math.min(o.ttl, 60) : o.ttl;
      if (d < det) return [t, share];
      const after = d - det;
      const v = share * ((1 - o.sticky) * rem(after, ttl) + o.sticky * rem(after, Math.max(300, ttl * 10)));
      return [t, +v.toFixed(4)];
    });
  }
  const dns = {
    html: (id, T, U) => `
      <div class="ctrls" style="padding-top:.2rem"><span class="seg" role="group" aria-label="${ui(T, U.title)}">${Object.keys(U.strat).map((k, i) => `<button type="button" data-s="${k}" aria-pressed="${k === 'failover'}">${T(U.strat[k])}</button>`).join('')}</span></div>
      <div id="${id}" class="echart" style="height:300px" role="img" aria-label="${ui(T, U.alt)}"></div>
      <div class="ctrls">
        <label class="rng"><span>${T(U.ttl)}</span><input type="range" data-k="ttl" min="10" max="900" step="10" value="300"><output data-o="ttl">300</output></label>
        <label class="rng"><span>${T(U.origins)}</span><input type="range" data-k="n" min="2" max="6" value="3"><output data-o="n">3</output></label>
        <label class="rng"><span>${T(U.sticky)}</span><input type="range" data-k="sticky" min="0" max="50" step="5" value="10"><output data-o="sticky">10%</output></label>
        <output class="readout" data-o="read" aria-live="polite">–</output>
      </div>`,
    mount(root, T, U, ctx) {
      const box = root.closest('.fig-body');
      const [chart, dispose] = ec(root);
      const st = { s: 'failover', ttl: 300, n: 3, sticky: 0.1 };
      const COL = { rr: TOKEN('--slate'), failover: TOKEN('--teal'), rotation: TOKEN('--lime'), anycast: TOKEN('--violet') };
      const draw = () => {
        const o = { ttl: st.ttl, n: st.n, sticky: st.sticky };
        const series = Object.keys(U.strat).map((k) => ({ name: ui(T, U.strat[k]), type: 'line', showSymbol: false, step: false, data: dnsCurve(k, o),
          lineStyle: { width: k === st.s ? 3.5 : 1.4, color: COL[k], opacity: k === st.s ? 1 : 0.55 }, itemStyle: { color: COL[k] }, z: k === st.s ? 5 : 1 }));
        const cur = dnsCurve(st.s, o); const area = cur.reduce((s, p) => s + p[1] * 5, 0);
        const ttlEff = st.s === 'rotation' ? Math.min(st.ttl, 60) : st.s === 'anycast' ? null : st.ttl;
        $('[data-o=read]', box).textContent = Math.round(area) + ' ' + ui(T, U.failed) + (ttlEff ? ' · ' + Math.round(3600 / ttlEff) + ' ' + ui(T, U.queries) : '');
        chart.setOption({ backgroundColor: 'transparent', animation: !ctx.REDUCE, aria: { enabled: true }, textStyle: { fontFamily: 'Inter, sans-serif', color: TOKEN('--fig-ink') },
          legend: { top: 0, textStyle: { color: TOKEN('--fig-ink') }, itemWidth: 18 }, grid: { left: 52, right: 18, top: 58, bottom: 44 },
          tooltip: { trigger: 'axis', valueFormatter: (v) => pct(v) },
          xAxis: { type: 'value', min: 0, max: 600, name: ui(T, U.x), nameLocation: 'middle', nameGap: 28, nameTextStyle: AX, axisLabel: AX, splitLine: GRID },
          yAxis: { type: 'value', min: 0, max: 0.5, axisLabel: Object.assign({ formatter: (v) => pct(v) }, AX), splitLine: GRID },
          series }, true);
      };
      const sync = () => { $('[data-o=ttl]', box).textContent = st.ttl; $('[data-o=n]', box).textContent = st.n; $('[data-o=sticky]', box).textContent = Math.round(st.sticky * 100) + '%';
        box.querySelectorAll('[data-s]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.s === st.s))); draw(); };
      box.querySelectorAll('[data-s]').forEach((b) => b.addEventListener('click', () => { st.s = b.dataset.s; sync(); }));
      box.querySelectorAll('[data-k]').forEach((i) => i.addEventListener('input', () => { st[i.dataset.k] = i.dataset.k === 'sticky' ? +i.value / 100 : +i.value; sync(); }));
      sync();
      return dispose;
    }
  };

  return { nat, rtt, lat, hats, dns };
})();
