// The Observatory's renderer: `/ui/observatory` and its kiosk preset `/ui/kiosk` (apps/majordomus-cli/src/ui/observatory.rs).
//
// It draws the projection the page carries (`data-observatory`) and decides nothing about
// it. Which scenes exist, what each requires, whether it is available and why not, what a
// mark means and how long a scene is shown are the server's; this file turns each scene's
// model into marks on a canvas, rotates the scenes, and reads the page again for a newer
// projection. It asks the server for the page it is on, for the journal's events above its
// cursor, and for the live channel a scene names, whose frames only say when to read the page
// again: what a scene draws is always the page's projection, never a frame's own body.
//
// A mark is a fact or it is decoration. Every node, ring, bar and stroke below is drawn from
// a value in a scene's model. The drifting dust, the breathing and the orbital motion are
// decoration: they move whether or not anything happened, and the display says so.
//
// On a snapshot of the UI (ADR 0141) nothing is read again: the projection is the one reading
// taken at the published commit, and the status says SNAPSHOT.
(function () {
  'use strict';

  // The page is read again every POLL_MS for every scene; the journal's events are followed
  // between those readings from a cursor every STREAM_MS, through observatory.events.
  const POLL_MS = 60000;
  const STREAM_MS = 3000;
  // A scene that follows a live channel and came back catching up is read again after
  // CATCH_UP_MS, then twice as long each time, up to CATCH_UP_MAX_MS.
  const CATCH_UP_MS = 400;
  const CATCH_UP_MAX_MS = 6400;
  // The events the river holds at most, newest first: the server's bound on one scene.
  const HELD = 200;
  const POLL_MAX_MS = 120000;
  const LIVE_WITHIN_MS = 90000;
  const FADE_S = 1.2;
  const MANUAL_HOLD_S = 300;
  // New events of the journal interrupt the rotation for the river, but only after the scene
  // shown has had MIN_DWELL_S, and at most once per INTERRUPT_COOLDOWN_S, so a busy journal
  // cannot hold the display on one scene. A reader's choice is never interrupted.
  const MIN_DWELL_S = 12;
  const INTERRUPT_COOLDOWN_S = 120;
  const TRACE = 24;
  const SEEN = 4000;

  // ---------------------------------------------------------------- colour and number
  const probe = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const tokenCache = new Map();
  function token(name, fallback) {
    if (tokenCache.has(name)) return tokenCache.get(name);
    let out = fallback;
    const v = getComputedStyle(document.body).getPropertyValue(name).trim();
    if (v && probe) {
      probe.clearRect(0, 0, 1, 1);
      probe.fillStyle = '#000';
      probe.fillStyle = v;
      probe.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
      const hex = (n) => n.toString(16).padStart(2, '0');
      if (a !== 0) out = `#${hex(r)}${hex(g)}${hex(b)}`;
    }
    tokenCache.set(name, out);
    return out;
  }
  const tone = (t) => token(`--mj-tone-${t}-fill`, token('--mj-accent-fill', '#8aa'));
  // The tone a state word is drawn in. A word this does not know is drawn as unknown.
  const TONES = {
    ok: 'cyan', live: 'cyan', active: 'cyan', attached: 'cyan', DONE: 'cyan', answered: 'cyan',
    held: 'cyan',
    warn: 'orange', stale: 'orange', BLOCKED: 'orange', VERIFY: 'orange', suspect: 'orange',
    fail: 'rose', failed: 'rose', conflicted: 'rose',
    ACTIVE: 'violet', READY: 'blue', PLANNED: 'blue', open: 'violet',
  };
  function colour(word) {
    const t = TONES[word];
    return t ? tone(t) : token('--mj-muted', '#889');
  }
  // A token's colour at an opacity: the same colour with its alpha channel written after it.
  // A colour that did not resolve to six digits is left as it is.
  function withAlpha(colour_, a) {
    if (colour_.length !== 7) return colour_;
    return `${colour_}${Math.round(Math.max(0, Math.min(1, a)) * 255).toString(16).padStart(2, '0')}`;
  }
  // A stable number in [0, 1) from a string: where a mark sits is a function of its identity.
  function unit(text, salt) {
    let h = 2166136261 ^ (salt || 0);
    for (let i = 0; i < text.length; i += 1) {
      h ^= text.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return ((h >>> 0) % 100000) / 100000;
  }
  const TAU = Math.PI * 2;

  // ---------------------------------------------------------------- the scenes
  // Each takes the drawing context, the stage's box, the scene's model, the time in seconds
  // and whether decoration may move, and returns the one line of fact shown under the title.
  const draw = {
    mesh(c, box, m, t, moving) {
      const machines = m.machines || [];
      let live = 0;
      let runtimes = 0;
      machines.forEach((machine, i) => {
        const local = machine.local === true;
        const angle = unit(machine.id, 1) * TAU;
        const reach = local ? 0 : 0.2 + 0.16 * unit(machine.id, 2) + 0.05 * (i % 3);
        const x = box.cx + Math.cos(angle) * reach * box.w;
        const y = box.cy + Math.sin(angle) * reach * box.h * 0.9;
        const r = box.u * (1.1 + Math.min(machine.runtimes.length, 12) * 0.12);
        c.beginPath();
        c.arc(x, y, r, 0, TAU);
        c.fillStyle = withAlpha(tone('violet'), 0.22);
        c.fill();
        c.lineWidth = box.u * 0.08;
        c.strokeStyle = local ? token('--mj-fg', '#fff') : tone('violet');
        c.stroke();
        machine.runtimes.forEach((runtime, k) => {
          runtimes += 1;
          if (runtime.liveness === 'live') live += 1;
          const orbit = r + box.u * (1.1 + 0.8 * (k % 5));
          const speed = moving ? 0.05 + 0.03 * unit(runtime.id, 3) : 0;
          const a = unit(runtime.id, 4) * TAU + t * speed;
          const sx = x + Math.cos(a) * orbit;
          const sy = y + Math.sin(a) * orbit;
          c.beginPath();
          c.arc(sx, sy, box.u * (runtime.this ? 0.34 : 0.22) + box.u * 0.04 * Math.min(runtime.sessions, 6), 0, TAU);
          c.fillStyle = colour(runtime.liveness);
          c.globalAlpha = runtime.liveness === 'live' ? 1 : 0.45;
          c.fill();
          c.globalAlpha = 1;
        });
        label(c, box, `${machine.label}${local ? (m.replayed ? ' · where it was recorded' : ' · this machine') : ''}`, x, y + r + box.u * 2.6, 0.62);
      });
      const tense = m.replayed ? 'were live when recorded' : 'live';
      return `${m.known} machine(s) · ${live} of ${runtimes} runtime(s) ${tense} · ${m.refused} refused link(s)`;
    },

    activity(c, box, m, t, moving, born) {
      const events = m.events || [];
      if (!events.length) {
        label(c, box, 'the journal holds no event in this window', box.cx, box.cy, 0.9);
        return `0 event(s) · journal clock ${m.lamport === null ? 'unknown' : m.lamport}`;
      }
      const kinds = [...new Set(events.map((e) => e.kind))].sort();
      const stamps = events.map((e) => e.at).filter((n) => typeof n === 'number');
      const from = Math.min(...stamps);
      const to = Math.max(...stamps);
      const span = Math.max(to - from, 1);
      const top = box.y + box.h * 0.2;
      const band = (box.h * 0.6) / kinds.length;
      const left = box.x + box.w * 0.2;
      const width = box.w * 0.74;
      kinds.forEach((kind, i) => {
        const y = top + band * (i + 0.5);
        c.strokeStyle = withAlpha(token('--mj-line', '#445'), 0.6);
        c.lineWidth = 1;
        c.beginPath();
        c.moveTo(left, y);
        c.lineTo(left + width, y);
        c.stroke();
        label(c, box, kind.replace(/_/g, ' '), box.x + box.w * 0.1, y + box.u * 0.25, 0.6);
      });
      const now = performance.now();
      for (const e of events) {
        if (typeof e.at !== 'number') continue;
        const i = kinds.indexOf(e.kind);
        const x = left + ((e.at - from) / span) * width;
        const y = top + band * (i + 0.5) + (unit(e.id, 5) - 0.5) * band * 0.6;
        c.fillStyle = tone(['cyan', 'violet', 'blue', 'green', 'orange', 'rose'][i % 6]);
        c.globalAlpha = 0.85;
        c.fillRect(x - box.u * 0.06, y - box.u * 0.5, box.u * 0.12, box.u);
        c.globalAlpha = 1;
        // an event read after the display started arrives with one finite ring
        const age = born.has(e.id) ? (now - born.get(e.id)) / 1000 : 99;
        if (age < 3 && moving) {
          c.beginPath();
          c.arc(x, y, box.u * (0.4 + age * 1.4), 0, TAU);
          c.strokeStyle = withAlpha(token('--mj-fg', '#fff'), 1 - age / 3);
          c.lineWidth = box.u * 0.06;
          c.stroke();
        }
      }
      const latest = new Date(to * 1000).toISOString().replace('T', ' ').replace(/\.\d+Z$/, 'Z');
      return `the newest ${events.length} event(s) · ${kinds.length} kind(s) · latest ${latest} · journal clock ${m.lamport}`;
    },

    intents(c, box, m) {
      const list = m.milestones || [];
      const at = new Map();
      list.forEach((ms, i) => {
        const a = i * 2.39996;
        const reach = Math.sqrt((i + 0.6) / list.length) * 0.42;
        at.set(ms.id, [box.cx + Math.cos(a) * reach * box.w * 0.95, box.cy + Math.sin(a) * reach * box.h]);
      });
      c.lineWidth = 1;
      c.strokeStyle = withAlpha(token('--mj-line', '#445'), 0.8);
      for (const ms of list) {
        for (const dep of ms.depends_on || []) {
          if (!at.has(dep)) continue;
          c.beginPath();
          c.moveTo(...at.get(ms.id));
          c.lineTo(...at.get(dep));
          c.stroke();
        }
      }
      let done = 0;
      for (const ms of list) {
        const [x, y] = at.get(ms.id);
        const r = box.u * (0.5 + Math.sqrt(ms.total || 0) * 0.16);
        const share = ms.total ? (ms.done || 0) / ms.total : null;
        if (ms.status === 'DONE') done += 1;
        c.beginPath();
        c.arc(x, y, r, 0, TAU);
        c.fillStyle = withAlpha(colour(ms.status), 0.16);
        c.fill();
        c.lineWidth = box.u * 0.12;
        c.strokeStyle = withAlpha(colour(ms.status), 0.35);
        c.stroke();
        if (share !== null) {
          c.beginPath();
          c.arc(x, y, r, -Math.PI / 2, -Math.PI / 2 + share * TAU);
          c.strokeStyle = colour(ms.status);
          c.stroke();
        }
        if (ms.id === m.now || ms.id === m.next || ms.status === 'ACTIVE') {
          label(c, box, `${ms.id}${ms.id === m.now ? ' · now' : ms.id === m.next ? ' · next' : ''}`, x, y + r + box.u * 0.9, 0.55);
        }
      }
      return `${list.length} milestone(s) · ${done} done · now ${m.now || 'none'} · next ${m.next || 'none'}`;
    },

    tokens(c, box, m) {
      const runs = m.runs || [];
      const width = (box.w * 0.7) / Math.max(runs.length, 1);
      const amounts = runs.map((r) => (typeof r.total_tokens === 'number' ? r.total_tokens : null));
      const most = Math.max(1, ...amounts.filter((n) => n !== null));
      runs.forEach((run, i) => {
        const amount = amounts[i];
        if (amount === null) return;
        const h = (amount / most) * box.h * 0.5;
        c.fillStyle = tone(['violet', 'cyan', 'blue'][i % 3]);
        c.fillRect(box.x + box.w * 0.15 + i * width, box.cy + box.h * 0.25 - h, width * 0.7, h);
      });
      const stated = amounts.filter((n) => n !== null).length;
      return `${runs.length} recorded run(s) · ${stated} state a token total`;
    },

    heartbeat(c, box, m, t, moving) {
      const checks = m.checks || [];
      const cx = box.x + box.w * 0.36;
      const tally = {};
      checks.forEach((check, i) => {
        tally[check.status] = (tally[check.status] || 0) + 1;
        const breathe = moving ? Math.sin(t * 0.6 + i * 0.7) * box.u * 0.08 : 0;
        const r = box.u * (1.6 + i * 0.95) + breathe;
        c.beginPath();
        c.arc(cx, box.cy, r, 0, TAU);
        c.lineWidth = box.u * 0.32;
        c.strokeStyle = withAlpha(colour(check.status), check.status === 'unknown' ? 0.4 : 0.9);
        if (check.status === 'unknown') c.setLineDash([box.u * 0.5, box.u * 0.5]);
        c.stroke();
        c.setLineDash([]);
        const y = box.y + box.h * 0.2 + i * box.u * 1.7;
        c.fillStyle = colour(check.status);
        c.fillRect(box.x + box.w * 0.66, y - box.u * 0.5, box.u * 0.5, box.u * 0.5);
        label(c, box, `${check.label} · ${check.status}`, box.x + box.w * 0.66 + box.u * 1, y, 0.6, 'left');
      });
      const words = Object.keys(tally).sort().map((w) => `${tally[w]} ${w}`).join(' · ');
      return `${checks.length} dimension(s): ${words} · the report as a whole: ${m.status || 'unknown'}`;
    },

    delivery(c, box, m) {
      const list = [...(m.releases || [])].reverse();
      const base = box.y + box.h * 0.86;
      const tip = box.y + box.h * 0.16;
      c.strokeStyle = tone('cyan');
      c.lineWidth = box.u * 0.22;
      c.beginPath();
      c.moveTo(box.cx, base);
      c.lineTo(box.cx, tip);
      c.stroke();
      const every = Math.ceil(list.length / 14);
      list.forEach((release, i) => {
        const y = base - ((i + 1) / (list.length + 1)) * (base - tip);
        const side = i % 2 ? 1 : -1;
        const reach = box.w * (0.08 + 0.16 * unit(release.version, 6));
        c.strokeStyle = release.yanked ? colour('fail') : withAlpha(tone('cyan'), 0.75);
        c.lineWidth = box.u * 0.1;
        c.beginPath();
        c.moveTo(box.cx, y);
        c.quadraticCurveTo(box.cx + side * reach * 0.5, y, box.cx + side * reach, y - box.u * 1.2);
        c.stroke();
        c.beginPath();
        c.arc(box.cx + side * reach, y - box.u * 1.2, box.u * 0.26, 0, TAU);
        c.fillStyle = release.yanked ? colour('fail') : tone('cyan');
        c.fill();
        if (i % every === 0 || i === list.length - 1) {
          label(c, box, release.version, box.cx + side * (reach + box.u * 0.8), y - box.u * 1.0, 0.55, side > 0 ? 'left' : 'right');
        }
      });
      if (m.next) {
        c.beginPath();
        c.arc(box.cx, tip, box.u * 0.5, 0, TAU);
        c.strokeStyle = tone('violet');
        c.lineWidth = box.u * 0.12;
        c.stroke();
        label(c, box, `${m.next} · declared, not published`, box.cx, tip - box.u * 1.1, 0.6);
      }
      const last = list[list.length - 1];
      const pending = typeof m.changes === 'number' ? ` · ${m.changes} change(s) since` : '';
      return `${m.count} published release(s) · latest ${last.version} on ${String(last.published_at).slice(0, 10)}${pending}`;
    },

    // The blackboard's workers (I2985): a board peer on the inner ring and a mesh session on
    // the outer one, each placed by its key, one dancer wherever the blackboard joined a peer
    // and a session. Every dancer, ribbon, line, thread and spark is a fact of
    // blackboard.snapshot as the server projected it; the sway of a dancer that is here, the
    // travel of a spark along its thread and the turning of the sparks at the centre are
    // decoration.
    coop(c, box, m, t, moving) {
      // a model that is not the blackboard's is not drawn as nobody working: it is a failure
      if (!Array.isArray(m.workers)) throw new Error('the cooperation model lists no workers');
      const workers = m.workers;
      const byKey = (a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0);
      const rings = [
        ['board', workers.filter((w) => w.origin === 'board').sort(byKey)],
        ['mesh', workers.filter((w) => w.origin !== 'board').sort(byKey)],
      ].filter(([, list]) => list.length);
      const at = new Map();
      const isHere = (w) => w.presence === 'attached' || w.presence === 'active';
      rings.forEach(([origin, list], ring) => {
        const f = rings.length === 2 ? (ring === 0 ? 0.52 : 0.95) : 0.8;
        const rx = box.w * 0.44 * f;
        const ry = box.h * 0.36 * f;
        const turn = unit(origin, 5) * TAU;
        list.forEach((w, i) => {
          const a = turn + (i / list.length) * TAU;
          const sway = moving && isHere(w) ? 1 + Math.sin(t * 0.5 + i) * 0.015 : 1;
          at.set(w.key, { x: box.cx + Math.cos(a) * rx * sway, y: box.cy + Math.sin(a) * ry * sway, a, w });
        });
        if (rings.length === 2) label(c, box, origin === 'board' ? 'boards' : 'mesh', box.cx, box.cy - ry - box.u * 0.9, 0.5);
      });
      // the claims that meet: solid when confirmed, dashed while potential
      let met = 0;
      for (const k of m.conflicts || []) {
        const p = at.get(k.first);
        const q = at.get(k.second);
        if (!p || !q) continue;
        met += 1;
        const confirmed = k.certainty === 'confirmed';
        c.save();
        c.beginPath();
        c.moveTo(p.x, p.y);
        c.lineTo(q.x, q.y);
        c.strokeStyle = withAlpha(tone(confirmed ? 'rose' : 'orange'), confirmed ? 0.95 : 0.75);
        c.lineWidth = box.u * (confirmed ? 0.16 : 0.09);
        if (!confirmed) c.setLineDash([box.u * 0.45, box.u * 0.3]);
        c.stroke();
        c.restore();
      }
      // a review, from the worker who asked to the worker it asks
      for (const th of m.threads || []) {
        const p = at.get(th.from);
        const q = at.get(th.to);
        if (!p || !q) continue;
        const mx = (p.x + q.x) / 2 + (box.cx - (p.x + q.x) / 2) * 0.5;
        const my = (p.y + q.y) / 2 + (box.cy - (p.y + q.y) / 2) * 0.5;
        c.beginPath();
        c.moveTo(p.x, p.y);
        c.quadraticCurveTo(mx, my, q.x, q.y);
        c.strokeStyle = withAlpha(tone('orange'), 0.45);
        c.lineWidth = box.u * 0.06;
        c.stroke();
        const s = moving ? (t * 0.2 + unit(`${th.from}>${th.to}`, 6)) % 1 : 0.5;
        c.beginPath();
        c.arc((1 - s) * (1 - s) * p.x + 2 * (1 - s) * s * mx + s * s * q.x,
          (1 - s) * (1 - s) * p.y + 2 * (1 - s) * s * my + s * s * q.y, box.u * 0.2, 0, TAU);
        c.fillStyle = tone('orange');
        c.fill();
      }
      const named = workers.length <= 48;
      let here = 0;
      for (const { x, y, a, w } of at.values()) {
        const present = isHere(w);
        if (present) here += 1;
        const claims = w.claims || [];
        claims.slice(0, 8).forEach((claim, k) => {
          c.beginPath();
          c.arc(x, y, box.u * (0.9 + k * 0.26), a - 0.9, a + 0.9);
          c.strokeStyle = claim.conflicted ? tone('rose')
            : withAlpha(tone(claim.mode === 'exclusive' ? 'blue' : 'violet'), 0.8);
          c.lineWidth = box.u * (claim.mode === 'exclusive' ? 0.17 : 0.09);
          c.stroke();
        });
        if (claims.length > 8) {
          label(c, box, `+${claims.length - 8}`, x + Math.cos(a) * box.u * 3.4, y + Math.sin(a) * box.u * 3.4, 0.5);
        }
        c.beginPath();
        c.arc(x, y, box.u * 0.55, 0, TAU);
        c.fillStyle = colour(w.presence);
        c.globalAlpha = present ? 1 : 0.4;
        c.fill();
        c.globalAlpha = 1;
        if (w.asked) {
          c.beginPath();
          c.arc(x, y, box.u * 0.72, 0, TAU);
          c.strokeStyle = tone('orange');
          c.lineWidth = box.u * 0.08;
          c.stroke();
        }
        for (let k = 0; k < Math.min(w.addressed || 0, 5); k += 1) {
          const b = a + Math.PI + (k - 2) * 0.35;
          c.beginPath();
          c.arc(x + Math.cos(b) * box.u * 1.05, y + Math.sin(b) * box.u * 1.05, box.u * 0.14, 0, TAU);
          c.fillStyle = tone('orange');
          c.fill();
        }
        if (named) {
          const words = workers.length <= 16 && w.client ? `${w.label} · ${w.client}` : w.label;
          // written toward the centre and away from the dancer, so neither covers the other
          const side = Math.cos(a) < -0.3 ? 'left' : Math.cos(a) > 0.3 ? 'right' : 'center';
          const dx = side === 'center' ? 0 : -Math.cos(a) * box.u * 1.3;
          const dy = side === 'center' ? -Math.sin(a) * box.u * 2 : box.u * 0.25;
          label(c, box, words, x + dx, y + dy, 0.55, side);
        }
      }
      // what waits for anyone: untaken handovers, and reviews asked of nobody drawn
      const handovers = Math.min(m.handovers || 0, 24);
      const free = Math.min(handovers + (m.unaddressed || 0), 32);
      for (let i = 0; i < free; i += 1) {
        const b = (i / free) * TAU + (moving ? t * 0.08 : 0);
        c.beginPath();
        c.arc(box.cx + Math.cos(b) * box.u * 4.2, box.cy + Math.sin(b) * box.u * 2.8, box.u * 0.16, 0, TAU);
        c.fillStyle = tone(i < handovers ? 'violet' : 'orange');
        c.fill();
      }
      const present = typeof m.present === 'number' ? m.present : here;
      label(c, box, `${workers.length} worker(s) · ${present} here`, box.cx, box.cy - box.u * 0.8, 0.85);
      label(c, box, `${m.handovers} handover(s) · ${m.unaddressed} review(s) wait for anyone`, box.cx, box.cy + box.u * 0.7, 0.5);
      const total = typeof m.conflicts_total === 'number' ? m.conflicts_total : met;
      const drawn = typeof m.known === 'number' && m.known > workers.length ? ` (${workers.length} of ${m.known} drawn)` : '';
      const unread = (m.unread || []).length ? ` · not read whole: ${m.unread.join(', ')}` : '';
      const tense = m.replayed ? ' when recorded' : '';
      return `${workers.length} worker(s)${drawn}, ${present} here${tense} · ${total} claim pair(s) meet · ${m.reviews} review(s) open · ${m.handovers} handover(s) waiting${unread}`;
    },

    ambient(c, box, m, t, moving) {
      for (let i = 0; i < 5; i += 1) {
        const r = box.u * (2 + i * 1.6) + (moving ? Math.sin(t * 0.25 + i) * box.u * 0.3 : 0);
        c.beginPath();
        c.arc(box.x + box.w * 0.34, box.cy, r, 0, TAU);
        c.strokeStyle = withAlpha(tone('violet'), 0.12 + 0.04 * i);
        c.lineWidth = box.u * 0.05;
        c.stroke();
      }
      const sources = m.sources || [];
      let answered = 0;
      sources.forEach((s, i) => {
        if (s.state === 'answered') answered += 1;
        const y = box.y + box.h * 0.22 + i * box.u * 1.6;
        c.fillStyle = colour(s.state);
        c.fillRect(box.x + box.w * 0.62, y - box.u * 0.45, box.u * 0.45, box.u * 0.45);
        label(c, box, `${s.capability} · ${s.state}`, box.x + box.w * 0.62 + box.u * 0.9, y, 0.6, 'left');
      });
      return `${answered} of ${sources.length} source(s) answered · the motion on this scene is decoration`;
    },
  };

  function label(c, box, text, x, y, scale, align) {
    c.font = `${Math.round(box.u * scale * 1.4)}px ${box.font}`;
    c.textAlign = align || 'center';
    c.fillStyle = token('--mj-fg', '#dde');
    c.globalAlpha = 0.9;
    c.fillText(String(text).slice(0, 90), x, y);
    c.globalAlpha = 1;
  }

  // ---------------------------------------------------------------- the display
  function mount(holder, options) {
    const snapshot = Boolean(options && options.snapshot);
    const canvas = holder.querySelector('canvas');
    if (!canvas || !canvas.getContext) return null;
    const c = canvas.getContext('2d');
    const query = new URLSearchParams(window.location.search);
    const still =
      query.get('motion') === 'reduced' ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    let data = read(holder.dataset.observatory);
    if (!data) return null;

    // The kiosk preset is this display filling the window on the dark theme, unattended: the
    // same projection and the same scenes. A query never grants it anything.
    const kiosk = holder.dataset.observatoryMode === 'kiosk';
    if (kiosk) {
      holder.classList.add('mj-obs--kiosk');
      document.documentElement.classList.add(document.body.dataset.themeClass || 'dark');
    }

    // the scenes of ADR 0160 are another file's: it registers them here, so this one is
    // not edited for each. A scene it has not registered yet is drawn as unavailable.
    const companion = holder.dataset.observatoryCompanion;
    if (companion && !registry.companion) {
      registry.companion = true;
      const tag = document.createElement('script');
      tag.src = companion;
      tag.async = true;
      document.head.append(tag);
    }

    const note = holder.querySelector('.mj-obs-noscript');
    if (note) note.remove();
    canvas.hidden = false;
    holder.classList.add('mj-obs--drawn');

    // the heads-up display: text the server gave, set as text
    const make = (tag, cls, text) => {
      const node = document.createElement(tag);
      node.className = cls;
      if (text) node.textContent = text;
      return node;
    };
    const head = make('div', 'mj-obs-head');
    const title = make('span', 'mj-obs-title', 'OBSERVATORY');
    const status = make('span', 'mj-obs-status');
    head.append(make('span', 'mj-obs-brand', 'PRISMATIC / MAJORDOMUS'), title, status);
    const foot = make('div', 'mj-obs-foot');
    const name = make('span', 'mj-obs-scene');
    const fact = make('span', 'mj-obs-fact');
    const dots = make('span', 'mj-obs-dots');
    foot.append(name, dots, fact);
    const legend = make('p', 'mj-obs-legend');
    legend.hidden = true;
    const controls = make('div', 'mj-obs-controls');
    const button = (text, hint, act) => {
      const b = make('button', 'mj-obs-button', text);
      b.type = 'button';
      b.title = hint;
      b.setAttribute('aria-label', hint);
      b.addEventListener('click', act);
      controls.append(b);
      return b;
    };
    holder.append(head, foot, legend, controls);

    // ------------------------------------------------------------ the director
    // The rotation is a function of the projection and the clock: the available scenes, in
    // the server's order, each for the seconds the server gave it. A reader's choice holds
    // for MANUAL_HOLD_S and then the rotation resumes. Every choice is kept, bounded, with
    // its reason.
    const trace = [];
    let current = 0;
    let previous = -1;
    let since = performance.now();
    let auto = kiosk || query.get('auto') !== '0';
    let held = 0;
    // A scene whose renderer threw is quarantined for the rest of this display's life: the
    // rotation skips it, the others go on, and the scene says why when a reader asks for it.
    const quarantined = new Map(); // scene id -> what it threw
    const eligible = () => data.scenes
      .map((s, i) => (s.available && !quarantined.has(s.id) ? i : -1))
      .filter((i) => i >= 0);
    function select(index, reason) {
      if (index === current && reason !== 'start') return;
      previous = current;
      current = index;
      since = performance.now();
      trace.push({ at: new Date().toISOString(), scene: data.scenes[index].id, reason });
      if (trace.length > TRACE) trace.shift();
      holder.dataset.scene = data.scenes[index].id;
    }
    function step(by, reason) {
      const list = reason === 'rotation' ? eligible() : data.scenes.map((_, i) => i);
      if (!list.length) return;
      const here = list.indexOf(current);
      select(list[(here + by + list.length) % list.length], reason);
    }
    const asked = holder.dataset.observatoryScene || query.get('scene');
    const first = data.scenes.findIndex((s) => s.id === asked);
    if (first >= 0) {
      held = performance.now();
      select(first, 'start');
    } else {
      select(eligible()[0] || 0, 'start');
    }

    button('◀', 'Previous scene', () => { held = performance.now(); step(-1, 'reader'); });
    const autoButton = button('AUTO', 'Rotate the scenes automatically', () => {
      auto = !auto;
      held = 0;
    });
    button('▶', 'Next scene', () => { held = performance.now(); step(1, 'reader'); });
    button('i', 'What the marks mean', () => { legend.hidden = !legend.hidden; });
    button('⛶', 'Fullscreen', () => {
      if (document.fullscreenElement) document.exitFullscreen();
      else if (holder.requestFullscreen) holder.requestFullscreen().catch(() => {});
    });
    const onKey = (e) => {
      if (e.target instanceof HTMLInputElement || e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === 'ArrowRight') { held = performance.now(); step(1, 'reader'); }
      else if (e.key === 'ArrowLeft') { held = performance.now(); step(-1, 'reader'); }
      else if (e.key === ' ') { auto = !auto; held = 0; e.preventDefault(); }
      else if (e.key === 'i') legend.hidden = !legend.hidden;
    };
    document.addEventListener('keydown', onKey);

    // ------------------------------------------------------------ reading the page again
    const born = new Map(); // event id -> when this display first read it
    const seen = new Set();
    function ingest(next, first_) {
      const river = next.scenes.find((s) => s.id === 'activity');
      for (const e of (river && river.model && river.model.events) || []) {
        if (seen.has(e.id)) continue;
        seen.add(e.id);
        if (!first_) born.set(e.id, performance.now());
      }
      if (seen.size > SEEN) {
        for (const id of [...seen].slice(0, seen.size - SEEN)) { seen.delete(id); born.delete(id); }
      }
      const id = data.scenes[current] && data.scenes[current].id;
      data = next;
      const kept = data.scenes.findIndex((s) => s.id === id);
      current = kept >= 0 ? kept : 0;
    }
    ingest(data, true);
    let readAt = Date.now();
    let failures = 0;
    let timer = null;
    let controller = null;
    // A reading that fell due while the page was hidden is not asked, so as not to spend the
    // server on a display nobody sees; it is owed, and asked the moment the page is seen
    // again. Until then the reading's age is the display's silence, not the server's.
    let pollOwed = false;
    async function readPage() {
      pollOwed = document.visibilityState !== 'visible';
      if (pollOwed) return;
      controller = new AbortController();
      const give = setTimeout(() => controller.abort(), POLL_MS);
      try {
        const search = window.location.search ? `${window.location.search}&` : '?';
        const response = await fetch(`${window.location.pathname}${search}fragment`, {
          headers: { Accept: 'text/html' },
          signal: controller.signal,
        });
        if (!response.ok) throw new Error(String(response.status));
        const page = new DOMParser().parseFromString(await response.text(), 'text/html');
        const fresh = page.querySelector('[data-observatory]');
        const next = fresh && read(fresh.dataset.observatory);
        if (!next) throw new Error('no projection');
        ingest(next, false);
        syncCursor();
        readAt = Date.now();
        failures = 0;
      } catch (e) {
        failures += 1;
      } finally {
        clearTimeout(give);
        controller = null;
      }
    }
    // One reading at a time, whoever asks for it: the minute, a frame of a live channel, a
    // resynchronised journal, the page being seen again. One asked while another is in flight
    // is made once more after it, so a later answer is never overwritten by an earlier one and
    // a frame that came during a reading is not lost.
    let reading = null;
    let readMore = false;
    let catchUpIn = CATCH_UP_MS;
    function poll() {
      if (reading) {
        readMore = true;
        return reading;
      }
      if (timer) clearTimeout(timer);
      timer = null;
      reading = (async () => {
        do {
          readMore = false;
          await readPage();
        } while (readMore);
      })().finally(() => {
        reading = null;
        plan();
      });
      return reading;
    }
    // The next reading: soon while a scene that follows a live channel came back catching up
    // (its source was read before the change that asked, and the frame that asked will not
    // come twice), after CATCH_UP_MS and twice as long each time up to CATCH_UP_MAX_MS; and
    // otherwise in a minute, backing off while the server does not answer.
    function plan() {
      if (snapshot || gone) return;
      if (timer) clearTimeout(timer);
      const behind = !pollOwed && failures === 0 && data.scenes.some((s) => s.follows && s.catching_up);
      let wait;
      if (behind) {
        wait = catchUpIn;
        catchUpIn = Math.min(catchUpIn * 2, CATCH_UP_MAX_MS);
      } else {
        catchUpIn = CATCH_UP_MS;
        wait = Math.min(POLL_MS * 2 ** Math.min(failures, 3), POLL_MAX_MS) + Math.random() * 1000;
      }
      timer = setTimeout(poll, wait);
    }
    if (!snapshot) timer = setTimeout(poll, POLL_MS);

    // ------------------------------------------------------------ following the journal
    // Between readings of the page, the river follows the journal from its cursor: only the
    // events above it come back, each by its identity, so one delivered twice is one mark.
    // A cursor the journal never reached (another runtime, a restart) is expired: the page is
    // read again at once, and the status says the display resynchronised.
    let cursor = null;
    let resyncedAt = 0;
    let interrupt = null; // new events not yet shown: { events }
    let interruptedAt = -Infinity;
    let streamTimer = null;
    let streamController = null;
    let streamFailures = 0;
    let streamOwed = false;
    const river = () => data.scenes.find((s) => s.id === 'activity');
    function syncCursor() {
      const r = river();
      cursor = r && r.available && !r.replay && r.model && typeof r.model.lamport === 'number' ? r.model.lamport : null;
    }
    syncCursor();
    async function follow() {
      streamTimer = null;
      const r = river();
      const due = cursor !== null && r && r.available && !r.replay;
      streamOwed = due && document.visibilityState !== 'visible';
      if (due && !streamOwed) {
        streamController = new AbortController();
        const give = setTimeout(() => streamController.abort(), STREAM_MS * 3);
        try {
          const response = await fetch(`/api/v1/observatory/events?after=${cursor}&limit=${HELD}`, {
            headers: { Accept: 'application/json' },
            signal: streamController.signal,
          });
          if (!response.ok) throw new Error(String(response.status));
          const page = await response.json();
          if (page.expired) {
            resyncedAt = Date.now();
            if (timer) clearTimeout(timer);
            await poll();
          } else {
            const fresh = (page.events || []).filter((e) => !seen.has(e.id));
            for (const e of fresh) { seen.add(e.id); born.set(e.id, performance.now()); }
            if (fresh.length) {
              r.model.events = [...fresh, ...(r.model.events || [])].slice(0, HELD);
              interrupt = { events: (interrupt ? interrupt.events : 0) + fresh.length };
            }
            if (typeof page.cursor === 'number') { cursor = page.cursor; r.model.lamport = page.cursor; }
            readAt = Date.now();
          }
          streamFailures = 0;
        } catch (e) {
          streamFailures += 1;
        } finally {
          clearTimeout(give);
          streamController = null;
        }
      }
      const wait = Math.min(STREAM_MS * 2 ** Math.min(streamFailures, 5), POLL_MAX_MS);
      streamTimer = setTimeout(follow, wait + Math.random() * 500);
    }
    if (!snapshot) streamTimer = setTimeout(follow, STREAM_MS);

    // ------------------------------------------------------------ following a live channel
    // A scene whose source has a live channel names it (`follows`, from the server's SCENES):
    // the cooperation scene follows the blackboard's (ADR 0176), as /ui/peers does. Every
    // snapshot frame reads the page again, a connection's first one too, because a change
    // between the page being served and the channel opening says so nowhere else; a resync
    // does the same. The channel is the one socket client the UI names on its body
    // (`data-socket-lib`), opened only where the page names the live channel (`data-events`)
    // and never on a snapshot; without it the minute's reading stands. The stage says how the
    // channel stands (`data-channel`: connecting, live, reconnecting or offline).
    const channels = [];
    let channelState = '';
    async function followChannels() {
      const body = document.body;
      const lib = body && body.dataset.socketLib;
      const paths = [...new Set(data.scenes.map((s) => s.follows).filter(Boolean))];
      if (snapshot || !lib || !body.dataset.events || !paths.length) return;
      channelState = 'connecting';
      holder.dataset.channel = channelState;
      let socket;
      try {
        socket = await import(lib);
      } catch (e) {
        channelState = 'offline';
        holder.dataset.channel = channelState;
        return;
      }
      if (gone) return;
      for (const path of paths) {
        channels.push(socket.follow(path, {
          message(frame) {
            if (frame.type === 'blackboard.snapshot' && frame.data) poll();
          },
          state(name) {
            channelState = name;
            holder.dataset.channel = name;
          },
          resync() {
            poll();
          },
        }));
      }
    }

    // ------------------------------------------------------------ the frame
    let width = 0;
    let height = 0;
    function fit() {
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      const rect = holder.getBoundingClientRect();
      width = Math.max(320, Math.round(rect.width));
      height = Math.max(180, Math.round(rect.height));
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      c.setTransform(ratio, 0, 0, ratio, 0, 0);
      tokenCache.clear();
    }
    const observer = new ResizeObserver(fit);
    observer.observe(holder);
    document.addEventListener('fullscreenchange', fit);
    fit();

    const dust = Array.from({ length: 70 }, (_, i) => ({ x: unit(`d${i}`, 7), y: unit(`d${i}`, 8), s: 0.2 + unit(`d${i}`, 9) }));
    let slow = 0;
    let last = performance.now();
    let frame = null;
    let shown = '';
    function paint(now) {
      frame = null;
      const dt = now - last;
      // a display that cannot keep up draws less decoration and every other frame
      slow = dt > 40 ? Math.min(slow + 1, 120) : Math.max(slow - 1, 0);
      const light = slow > 60;
      last = now;
      const t = now / 1000;
      const moving = !still;

      if (auto && (!held || (now - held) / 1000 > MANUAL_HOLD_S)) {
        held = 0;
        const river_ = data.scenes.findIndex((s) => s.id === 'activity');
        if (interrupt && current === river_) interrupt = null;
        if (interrupt && river_ >= 0 && !quarantined.has('activity')
            && (now - since) / 1000 >= MIN_DWELL_S && (now - interruptedAt) / 1000 >= INTERRUPT_COOLDOWN_S) {
          interruptedAt = now;
          select(river_, `interrupt: ${interrupt.events} new event(s)`);
          interrupt = null;
        }
        const scene = data.scenes[current];
        if ((now - since) / 1000 > scene.dwell_seconds || !scene.available || quarantined.has(scene.id)) step(1, 'rotation');
      }

      const u = Math.min(width, height) / 44;
      const drift = moving ? [Math.sin(t / 97) * u * 0.4, Math.cos(t / 131) * u * 0.4] : [0, 0];
      const box = {
        x: 0, y: 0, w: width, h: height, cx: width / 2, cy: height / 2, u,
        font: getComputedStyle(document.body).getPropertyValue('--font-mono').trim() || 'ui-monospace, monospace',
      };
      // the stage's background is the stylesheet's; the canvas is cleared to show it
      c.clearRect(0, 0, width, height);
      // decoration: dust that drifts whatever the sources say
      c.fillStyle = token('--mj-muted', '#778');
      const count = light ? 20 : dust.length;
      for (let i = 0; i < count; i += 1) {
        const d = dust[i];
        const x = ((d.x + (moving ? t * 0.002 * d.s : 0)) % 1) * width;
        c.globalAlpha = 0.18 + 0.12 * d.s;
        c.fillRect(x, d.y * height, u * 0.07 * d.s + 0.6, u * 0.07 * d.s + 0.6);
      }
      c.globalAlpha = 1;

      const scene = data.scenes[current];
      const fade = Math.min((now - since) / 1000 / FADE_S, 1);
      let line = '';
      c.save();
      c.globalAlpha = still ? 1 : fade;
      // a scene is the director's own, or one a companion script registered (ADR 0160)
      const painter = draw[scene.id] || registry.scenes[scene.id];
      if (quarantined.has(scene.id)) {
        label(c, box, 'QUARANTINED', box.cx, box.cy - u * 1.2, 1.5);
        label(c, box, `its renderer failed: ${quarantined.get(scene.id)}`, box.cx, box.cy + u * 1.2, 0.7);
        line = 'nothing is drawn: this scene\'s renderer failed, and the others go on';
      } else if (scene.available && painter) {
        // a replayed model says so to the scene that draws it, and its marks are not news
        const model = scene.replay ? { ...scene.model, replayed: true } : scene.model;
        try {
          line = painter(c, box, model, t, moving, scene.replay ? new Map() : born);
        } catch (e) {
          quarantined.set(scene.id, String((e && e.message) || e).slice(0, 120));
          trace.push({ at: new Date().toISOString(), scene: scene.id, reason: 'quarantined' });
          if (trace.length > TRACE) trace.shift();
          line = '';
        }
      } else {
        label(c, box, 'UNAVAILABLE', box.cx, box.cy - u * 1.2, 1.5);
        label(c, box, scene.reason || 'this display has no renderer for the scene', box.cx, box.cy + u * 1.2, 0.7);
        line = 'nothing is drawn: there is no fact to draw it from';
      }
      c.restore();

      // the words: set only when they change
      const age = Date.now() - readAt;
      // a replayed scene is a replay whatever the page is: it shows when it was recorded
      const resynced = Date.now() - resyncedAt < 10000;
      const word = scene.replay ? 'REPLAY' : snapshot ? 'SNAPSHOT' : resynced ? 'RESYNCED' : age < LIVE_WITHIN_MS ? 'LIVE' : 'STALE';
      // why a reading is old: only an asking that failed blames the server
      const silence = failures || streamFailures ? 'the server is not answering'
        : pollOwed || streamOwed ? 'not asked while the page was hidden'
          : 'asking again';
      const when = String(data.observed_at).replace('T', ' ');
      const recordedAt = scene.replay ? String(scene.replay.recorded_at).replace('T', ' ') : '';
      // a scene that follows a live channel says how it is fed, and nothing more than is true
      const fed = !scene.follows || !channelState || scene.replay || snapshot ? ''
        : {
          live: ' · pushed by the server',
          connecting: ' · opening its live channel',
          reconnecting: ' · its live channel is reconnecting',
        }[channelState] || ' · its live channel is closed, read every minute';
      const text = [
        word,
        scene.replay ? `recorded ${recordedAt}${scene.replay.revision ? ` at ${scene.replay.revision}` : ''} · not live`
          : snapshot ? `read once at ${data.revision || 'an unknown commit'} · ${when}` : `read ${when}${word === 'STALE' ? ` · ${Math.round(age / 1000)} s ago, ${silence}` : ''}${fed}`,
        `${String(current + 1).padStart(2, '0')} / ${String(data.scenes.length).padStart(2, '0')}  ${scene.label.toUpperCase()}`,
        line,
        auto && !held ? 'auto' : 'held',
      ].join('|');
      if (text !== shown) {
        shown = text;
        status.textContent = `${word} · ${text.split('|')[1]}`;
        status.dataset.state = word.toLowerCase();
        name.textContent = text.split('|')[2];
        fact.textContent = line;
        legend.textContent = `${scene.meaning} Background dust and slow motion are decoration. Source: ${scene.requires.join(', ') || 'none'}.`;
        autoButton.setAttribute('aria-pressed', String(auto));
        dots.textContent = data.scenes.map((s, i) => (i === current ? '◉' : s.available ? '●' : '○')).join(' ');
      }
      head.style.transform = `translate(${drift[0]}px, ${drift[1]}px)`;
      foot.style.transform = `translate(${-drift[0]}px, ${-drift[1]}px)`;
      schedule();
    }
    function schedule() {
      if (frame !== null || document.visibilityState !== 'visible') return;
      if (still) frame = setTimeout(() => paint(performance.now()), 1000);
      else frame = requestAnimationFrame(paint);
    }
    // A display that is watched, not touched, must not be put to sleep by the system: the
    // kiosk, and any display in full screen, holds a screen wake lock the way a video does.
    // The browser releases it whenever the page is hidden, so it is asked for again each
    // time the page is visible. Where the API is absent or refuses (an insecure context, a
    // battery saver), nothing is drawn differently and the status says the display may sleep.
    let wake = null;
    let wakePending = false; // a request is in flight: one at a time, or a second lock leaks
    let gone = false; // disposed: a request that resolves after this must let go at once
    let wantWake = kiosk || Boolean(document.fullscreenElement);
    const wakeState = (word) => { holder.dataset.awake = word; };
    wakeState(navigator.wakeLock ? 'idle' : 'unsupported');
    async function holdAwake() {
      if (gone || !wantWake || wake || wakePending || !navigator.wakeLock
        || document.visibilityState !== 'visible') return;
      wakePending = true;
      let lock;
      try {
        lock = await navigator.wakeLock.request('screen');
      } catch (e) {
        wakePending = false;
        if (!gone) wakeState('refused');
        return;
      }
      wakePending = false;
      // what was wanted when it was asked may not be wanted when it is granted (full screen
      // ended, the display was disposed): a lock nobody holds a reason for is given back
      if (gone || !wantWake) { lock.release().catch(() => {}); return; }
      wake = lock;
      wakeState('held');
      lock.addEventListener('release', () => {
        if (wake === lock) { wake = null; wakeState('idle'); }
      });
    }
    function releaseAwake() {
      if (wake) { wake.release().catch(() => {}); wake = null; }
      wakeState(navigator.wakeLock ? 'idle' : 'unsupported');
    }
    const onFullscreen = () => {
      wantWake = kiosk || Boolean(document.fullscreenElement);
      if (wantWake) holdAwake(); else releaseAwake();
    };
    document.addEventListener('fullscreenchange', onFullscreen);
    // Seen again: what fell due while hidden is asked now, each reader at most once at a time —
    // one already asking is left to finish, and its own timer is replaced, not doubled.
    const onVisible = () => {
      last = performance.now();
      holdAwake();
      if (document.visibilityState === 'visible') {
        if (pollOwed && controller === null) {
          if (timer) clearTimeout(timer);
          poll();
        }
        if (streamOwed && streamController === null) {
          if (streamTimer) clearTimeout(streamTimer);
          follow();
        }
      }
      schedule();
    };
    document.addEventListener('visibilitychange', onVisible);
    // some browsers grant it only after a gesture: the first one is enough
    const onGesture = () => { holdAwake(); };
    document.addEventListener('pointerdown', onGesture, { once: true });
    document.addEventListener('keydown', onGesture, { once: true });
    holdAwake();
    followChannels();
    schedule();

    return {
      trace: () => trace.slice(),
      // the projection the display is drawing now, and the scenes it quarantined: what an
      // inspector or an evidence run reads, never a second model
      data: () => data,
      quarantined: () => Object.fromEntries(quarantined),
      policy: { min_dwell_seconds: MIN_DWELL_S, interrupt_cooldown_seconds: INTERRUPT_COOLDOWN_S, manual_hold_seconds: MANUAL_HOLD_S },
      dispose() {
        if (timer) clearTimeout(timer);
        if (controller) controller.abort();
        if (streamTimer) clearTimeout(streamTimer);
        if (streamController) streamController.abort();
        for (const channel of channels) channel.close();
        if (frame !== null) { cancelAnimationFrame(frame); clearTimeout(frame); }
        observer.disconnect();
        document.removeEventListener('keydown', onKey);
        document.removeEventListener('visibilitychange', onVisible);
        document.removeEventListener('fullscreenchange', fit);
        document.removeEventListener('fullscreenchange', onFullscreen);
        document.removeEventListener('pointerdown', onGesture);
        document.removeEventListener('keydown', onGesture);
        gone = true;
        releaseAwake();
        for (const node of [head, foot, legend, controls]) node.remove();
      },
    };
  }

  function read(text) {
    try {
      const data = JSON.parse(text || 'null');
      return data && data.schema === 'observatory/v1' && Array.isArray(data.scenes) && data.scenes.length ? data : null;
    } catch (e) {
      return null;
    }
  }

  // What a companion script needs to draw in this display's own look: the stylesheet's
  // tokens, the tone of a state word, a stable place from an identity, the text label.
  const registry = {
    mount,
    scenes: {},
    companion: false,
    kit: { token, tone, colour, withAlpha, unit, label, TAU },
  };
  window.mjObservatory = registry;
})();
